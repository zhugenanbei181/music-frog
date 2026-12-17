//! Drive the actual row's keyboard target while a synthetic document read is held.

use super::{
    CATALOG, EDIT, ORIGINAL, PROFILE_NAV, ReadOnlyOwner, WAIT, document, fixture, mounted_document,
    press_edit,
};
use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::{
    App,
    store::{NshHost, queue_host},
};
use lurker_core_contract::identity::CoreScope;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{Size, px};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::Headless;
use std::slice::from_ref;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::time::{Duration, SystemTime};
use tokio::sync::oneshot;

struct GateOwner {
    inner: ReadOnlyOwner,
    // Only the next read can be gated. A duplicate is visible in the ledger
    // even if it is fast and the original callback has not been released.
    gate: Mutex<Option<oneshot::Receiver<()>>>,
    delivered: AtomicUsize,
}

#[async_trait]
impl NshHost for GateOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        self.inner.read_snapshot().await
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        self.submit_rendered(None, intent).await
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let response = self.inner.record(scope, intent);
        let gate = self.gate.lock().unwrap().take();
        if let Some(gate) = gate {
            gate.await
                .map_err(|_| PortError::Io("synthetic gate canceled".into()))?;
        }
        self.delivered.fetch_add(1, Ordering::SeqCst);
        response
    }
}

struct Mounted {
    app: Headless,
    owner: Arc<GateOwner>,
    first: CoreScope,
    release: oneshot::Sender<()>,
}

fn delayed_reopen() -> Mounted {
    let owner = Arc::new(GateOwner {
        inner: fixture(),
        gate: Mutex::new(None),
        delivered: AtomicUsize::new(0),
    });
    let first = owner.inner.scope();
    queue_host(owner.clone());
    let mut cfg = EngineConfig::new(Root::of::<App>());
    cfg.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    cfg.environment.os = Os::Linux;
    cfg.environment.idiom = Idiom::Desktop;
    cfg.viewport = Size {
        width: px(1180.0),
        height: px(900.0),
    };
    let mut app = Headless::start(cfg).unwrap();
    app.wait_for(PROFILE_NAV).unwrap();
    app.press(PROFILE_NAV).unwrap();
    press_edit(&mut app);
    let (yaml, contents) = mounted_document(&mut app);
    assert_eq!(contents, ORIGINAL);
    app.press_key("Alt+Left").unwrap();
    app.wait_for(CATALOG).unwrap();
    app.wait_for_gone(&yaml, WAIT).unwrap();
    owner.inner.assert_loads(from_ref(&first));
    assert_eq!(owner.delivered.load(Ordering::SeqCst), 1);

    let (release, gate) = oneshot::channel();
    *owner.gate.lock().unwrap() = Some(gate);
    // Back focused Edit. Open with Enter alone then hold the read.
    app.press_key("Enter").unwrap();
    app.wait_until(
        "the same Edit keyboard target actually started the gated read",
        WAIT,
        |_| owner.inner.ledger.lock().unwrap().len() == 2,
    )
    .unwrap();
    owner.inner.assert_loads(&[first.clone(), first.clone()]);
    assert_eq!(owner.delivered.load(Ordering::SeqCst), 1);
    assert!(app.screen().matches(CATALOG).unwrap());
    assert!(app.screen().matches(EDIT).unwrap());
    assert!(document(app.screen()).is_none());
    Mounted {
        app,
        owner,
        first,
        release,
    }
}

#[test]
fn repeated_enter_does_not_resubmit_a_pending_profile_document_read() {
    let Mounted {
        mut app,
        owner,
        first,
        release,
    } = delayed_reopen();
    app.press_key("Enter").unwrap();
    // Sample the settled product, not the unresolved fixture's source state.
    app.wait(Duration::from_millis(220)).unwrap();
    let before_release = owner.inner.ledger.lock().unwrap().len();
    let opened_early = document(app.screen()).is_some();
    assert_eq!(
        (before_release, opened_early),
        (2, false),
        "while the first keyboard read is held: (number of owner reads including setup, YAML already mounted)"
    );
    release.send(()).expect("current row owns the pending read");
    let (_, returned) = mounted_document(&mut app);
    assert_eq!(returned, ORIGINAL);
    assert_eq!(owner.delivered.load(Ordering::SeqCst), 2);
    owner.inner.assert_loads(&[first.clone(), first.clone()]);

    // Having suppressed a repeat while pending must not disable future opens.
    app.press_key("Alt+Left").unwrap();
    app.wait_for(CATALOG).unwrap();
    app.press_key("Enter").unwrap();
    let _ = mounted_document(&mut app);
    owner
        .inner
        .assert_loads(&[first.clone(), first.clone(), first]);
}

#[test]
fn finishing_or_canceling_a_pending_read_does_not_reopen_an_abandoned_editor() {
    let Mounted {
        mut app,
        owner,
        first,
        release,
    } = delayed_reopen();
    const SETTINGS: &str = "id:shell-side-settings";
    const VISIBLE: &str = "id:settings-link-cmd_nav_sync";
    app.wait_for(SETTINGS).unwrap();
    app.press(SETTINGS).unwrap();
    app.wait_for(VISIBLE).unwrap();
    app.wait_for_gone(CATALOG, WAIT).unwrap();

    // Unmount may cancel the pending task. If it survives the route switch,
    // deliver the real response; neither outcome may issue another command
    // or take the user off their chosen, genuinely mounted page.
    if release.send(()).is_ok() {
        app.wait_until("the gate released to a surviving reader", WAIT, |_| {
            owner.delivered.load(Ordering::SeqCst) == 2
        })
        .unwrap();
    }
    app.wait(Duration::from_millis(220)).unwrap();
    assert!(app.screen().matches(VISIBLE).unwrap());
    assert!(document(app.screen()).is_none());
    owner.inner.assert_loads(&[first.clone(), first]);
}

#[test]
fn failed_pending_read_keeps_keyboard_focus_for_an_explicit_retry() {
    let Mounted {
        mut app,
        owner,
        first,
        release,
    } = delayed_reopen();
    const BUTTON: &str = "role:button[Edit]";
    app.wait_until(
        "accessibility marks the focused Edit action busy, not disabled",
        WAIT,
        |s| {
            s.accessibility(Some(BUTTON))
                .unwrap()
                .is_some_and(|a| a.busy && !a.disabled)
        },
    )
    .unwrap();
    // The fixture returns a typed transport error, rather than acknowledging.
    drop(release);
    app.wait_until(
        "the same Edit action is retryable after the read error",
        WAIT,
        |s| {
            s.accessibility(Some(BUTTON))
                .unwrap()
                .is_some_and(|a| !a.busy && !a.disabled)
        },
    )
    .unwrap();
    owner.inner.assert_loads(&[first.clone(), first.clone()]);
    assert!(app.screen().matches(CATALOG).unwrap());
    assert!(document(app.screen()).is_none());
    app.press_key("Enter").unwrap();
    let (_, contents) = mounted_document(&mut app);
    assert_eq!(contents, ORIGINAL);
    owner
        .inner
        .assert_loads(&[first.clone(), first.clone(), first]);
}

#[test]
fn a_pending_retired_reader_does_not_lock_the_same_id_on_the_new_core() {
    let Mounted {
        mut app,
        owner,
        first,
        release,
    } = delayed_reopen();
    let replacement = owner.inner.advance_core_owner();
    app.wait_until(
        "replacement owner is rendered, not just put in the fake",
        WAIT,
        |s| {
            s.accessibility(Some(super::PROFILE_ROW))
                .unwrap()
                .is_some_and(|a| a.name.contains(super::REPLACEMENT))
        },
    )
    .unwrap();
    let button = app
        .screen()
        .accessibility(Some("role:button[Edit]"))
        .unwrap()
        .unwrap();
    assert!(!button.busy && !button.disabled);
    app.press(EDIT).unwrap();
    let (yaml, contents) = mounted_document(&mut app);
    assert_eq!(contents, ORIGINAL);
    let expected = [first.clone(), first, replacement];
    owner.inner.assert_loads(&expected);
    if release.send(()).is_ok() {
        app.wait_until("retired reader returned", WAIT, |_| {
            owner.delivered.load(Ordering::SeqCst) == 3
        })
        .unwrap();
    }
    app.wait(Duration::from_millis(220)).unwrap();
    assert_eq!(app.screen().input_text(&yaml).unwrap(), Some(ORIGINAL));
    owner.inner.assert_loads(&expected);
}
