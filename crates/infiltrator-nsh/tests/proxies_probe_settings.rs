//! test-intent: behavior
//! Drive the mounted NSH Proxies probe-settings editor against a synthetic
//! owner: the opened review edits the shared draft, applies the typed
//! `SetRuntimeProbeSettings` intent through the rendered Core scope, follows
//! the owner readback, cancels without a write, keeps a refused draft for
//! retry, and refreshes from the owner.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::runtime_settings::{RuntimeProbeSettings, RuntimeProbeSettingsState};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{px, size};
use nsh_core::platform::{Idiom, Os};
use nsh_core::time::Clock;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(5);
const NAV: &str = "id:shell-side-proxies";
const OPEN: &str = "id:proxies-probe-settings-open";
const EDITOR: &str = "id:proxies-probe-settings-editor";
const STATUS: &str = "id:proxies-probe-settings-status";
const URL: &str = "id:proxies-probe-settings-url";
const TIMEOUT: &str = "id:proxies-probe-settings-timeout";
const APPLY: &str = "id:proxies-probe-settings-apply";
const CANCEL: &str = "id:proxies-probe-settings-cancel";
const REFRESH: &str = "id:proxies-probe-settings-refresh";
const INITIAL_URL: &str = "https://probe.example.test/check";
const INITIAL_TIMEOUT: &str = "5000";
const CHANGED_URL: &str = "https://probe.example.test/changed";
static BOOT: Mutex<()> = Mutex::new(());

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
    refusals: Mutex<VecDeque<Failure>>,
    reads: AtomicUsize,
}

impl Owner {
    fn publish_settings(&self, settings: RuntimeProbeSettings) {
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.probe_settings = RuntimeProbeSettingsState::Available { settings };
        snapshot.revision += 1;
    }
}

fn initial_settings() -> RuntimeProbeSettings {
    RuntimeProbeSettings::new(INITIAL_URL, 5000).expect("fixture settings are valid")
}

fn fixture() -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic probes probe-settings owner"),
    );
    snapshot.failure = None;
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("proxies-probe-settings").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.session_token = Some(SessionToken::new(11));
    snapshot.core.failure = None;
    snapshot.revision = 30;
    snapshot.probe_settings = RuntimeProbeSettingsState::Available {
        settings: initial_settings(),
    };
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
        refusals: Mutex::new(VecDeque::new()),
        reads: AtomicUsize::new(0),
    })
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        let snapshot = self.snapshot.lock().unwrap().clone();
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(snapshot)
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the probe-settings editor must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted
            .lock()
            .unwrap()
            .push((scope.clone(), intent.clone()));
        if scope != self.snapshot.lock().unwrap().core.scope() {
            return Err(PortError::Rejected(Failure::new(
                ErrorCode::InvalidState,
                "rendered scope does not match the owner scope",
                false,
            )));
        }
        if let Some(failure) = self.refusals.lock().unwrap().pop_front() {
            return Err(PortError::Rejected(failure));
        }
        let CommandIntent::SetRuntimeProbeSettings { settings } = intent else {
            panic!("unexpected owner command: {intent:?}");
        };
        let mut snapshot = self.snapshot.lock().unwrap();
        if !matches!(
            snapshot.probe_settings,
            RuntimeProbeSettingsState::Available { .. }
        ) {
            return Err(PortError::Rejected(Failure::unsupported(
                "runtime probe settings are not available",
            )));
        }
        snapshot.probe_settings = RuntimeProbeSettingsState::Available { settings };
        snapshot.revision += 1;
        let request_id = RequestId::new(snapshot.revision);
        Ok(CommandResult::Produced {
            request_id,
            output: Box::new(CommandOutput::Unit),
        })
    }
}

struct Fixture {
    app: Headless,
    _boot: MutexGuard<'static, ()>,
}

fn start(owner: Arc<Owner>) -> Fixture {
    let boot = BOOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = size(px(1180.0), px(900.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for(NAV).unwrap();
    app.press(NAV).unwrap();
    app.wait_for(OPEN).unwrap();
    Fixture { app, _boot: boot }
}

fn screen_has(screen: &Screen, needle: &str) -> bool {
    screen.texts().iter().any(|text| text.contains(needle))
}

fn wait_for_text(app: &mut Headless, what: &str, needle: &str) {
    app.wait_until(what, WAIT, |screen| screen_has(screen, needle))
        .unwrap();
}

fn reveal_in_proxies(app: &mut Headless, selector: &str) {
    let actual_layout = |screen: &Screen| {
        let id = screen.id(selector).unwrap();
        let nodes = screen.layout_nodes();
        let field = nodes.iter().find(|node| node.id == id).unwrap();
        let mut ancestor = field;
        while let Some(parent) = nodes.iter().find(|node| node.id == ancestor.parent) {
            if parent.scroll.is_some() {
                return (parent.id, parent.bounds, field.bounds.center());
            }
            ancestor = parent;
        }
        panic!("{selector} is not inside the real Proxies scroll view");
    };
    let (scroll, viewport, center) = actual_layout(app.screen());
    if !viewport.contains(&center) {
        app.scroll(&format!("view:{scroll}"), center.y - viewport.center().y)
            .unwrap();
    }
    let (_, viewport, center) = actual_layout(app.screen());
    assert!(
        viewport.contains(&center),
        "{selector} center {center:?} is still outside Proxies viewport {viewport:?}"
    );
}

fn open_review(app: &mut Headless) {
    reveal_in_proxies(app, OPEN);
    app.press(OPEN).unwrap();
    app.wait_for(EDITOR).unwrap();
}

fn edit_url(app: &mut Headless, value: &str) {
    reveal_in_proxies(app, URL);
    app.clear(URL).unwrap();
    app.type_text(URL, value).unwrap();
}

fn edit_timeout(app: &mut Headless, value: &str) {
    reveal_in_proxies(app, TIMEOUT);
    app.clear(TIMEOUT).unwrap();
    app.type_text(TIMEOUT, value).unwrap();
}

fn press_visible(app: &mut Headless, selector: &str) {
    reveal_in_proxies(app, selector);
    app.press(selector).unwrap();
}

#[test]
fn mounted_proxies_probe_settings_success_path() {
    let owner = fixture();
    let expected_scope = owner.snapshot.lock().unwrap().core.scope();
    let mut fixture = start(owner.clone());
    open_review(&mut fixture.app);
    assert_eq!(
        fixture.app.screen().input_text(URL).unwrap(),
        Some(INITIAL_URL)
    );
    assert_eq!(
        fixture.app.screen().input_text(TIMEOUT).unwrap(),
        Some(INITIAL_TIMEOUT)
    );
    assert!(screen_has(
        fixture.app.screen(),
        "Probe settings observed from the host"
    ));
    assert!(fixture.app.screen().matches(STATUS).unwrap());

    edit_url(&mut fixture.app, CHANGED_URL);
    edit_timeout(&mut fixture.app, "7500");
    press_visible(&mut fixture.app, APPLY);
    fixture
        .app
        .wait_until("owner received the probe settings", WAIT, |_| {
            owner.submitted.lock().unwrap().len() == 1
        })
        .unwrap();
    {
        let calls = owner.submitted.lock().unwrap();
        assert_eq!(calls[0].0, expected_scope);
        assert_eq!(
            calls[0].1,
            CommandIntent::SetRuntimeProbeSettings {
                settings: RuntimeProbeSettings::new(CHANGED_URL, 7500).unwrap()
            }
        );
    }
    wait_for_text(
        &mut fixture.app,
        "the owner readback updates the editor",
        "Probe settings updated: https://probe.example.test/changed",
    );
    wait_for_text(
        &mut fixture.app,
        "the applied timeout is rendered",
        "7500 ms",
    );
    fixture
        .app
        .wait_until("the applied values are rendered", WAIT, |screen| {
            screen.input_text(URL).unwrap() == Some(CHANGED_URL)
                && screen.input_text(TIMEOUT).unwrap() == Some("7500")
        })
        .unwrap();
    assert!(matches!(
        owner.snapshot.lock().unwrap().probe_settings,
        RuntimeProbeSettingsState::Available { ref settings }
            if settings == &RuntimeProbeSettings::new(CHANGED_URL, 7500).unwrap()
    ));
}

#[test]
fn mounted_proxies_probe_settings_cancel_path() {
    let owner = fixture();
    let mut fixture = start(owner.clone());
    open_review(&mut fixture.app);
    edit_timeout(&mut fixture.app, "9000");
    fixture
        .app
        .wait_until("the edited timeout is rendered", WAIT, |screen| {
            screen.input_text(TIMEOUT).unwrap() == Some("9000")
        })
        .unwrap();

    press_visible(&mut fixture.app, CANCEL);
    fixture.app.wait_for_gone(EDITOR, WAIT).unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());

    open_review(&mut fixture.app);
    assert_eq!(
        fixture.app.screen().input_text(URL).unwrap(),
        Some(INITIAL_URL)
    );
    assert_eq!(
        fixture.app.screen().input_text(TIMEOUT).unwrap(),
        Some(INITIAL_TIMEOUT)
    );
    assert!(screen_has(
        fixture.app.screen(),
        "Probe settings observed from the host"
    ));
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_proxies_probe_settings_error_path() {
    let owner = fixture();
    owner.refusals.lock().unwrap().push_back(Failure::new(
        ErrorCode::Permission,
        "fixture probe write refused",
        false,
    ));
    let mut fixture = start(owner.clone());
    open_review(&mut fixture.app);
    edit_url(&mut fixture.app, CHANGED_URL);
    press_visible(&mut fixture.app, APPLY);
    fixture
        .app
        .wait_until("owner received the refused write", WAIT, |_| {
            owner.submitted.lock().unwrap().len() == 1
        })
        .unwrap();
    wait_for_text(
        &mut fixture.app,
        "the owner refusal reaches the editor",
        "Probe settings were not updated: fixture probe write refused",
    );
    assert_eq!(
        fixture.app.screen().input_text(URL).unwrap(),
        Some(CHANGED_URL),
        "the refused draft must remain visible for retry"
    );
    assert!(fixture.app.screen().enabled(APPLY).unwrap());
    wait_for_text(
        &mut fixture.app,
        "the retry affordance is labelled",
        "Retry",
    );
    assert!(matches!(
        owner.snapshot.lock().unwrap().probe_settings,
        RuntimeProbeSettingsState::Available { ref settings } if settings == &initial_settings()
    ));
}

#[test]
fn mounted_proxies_probe_settings_retry_path() {
    let owner = fixture();
    owner.refusals.lock().unwrap().push_back(Failure::new(
        ErrorCode::Permission,
        "fixture probe write refused",
        false,
    ));
    let mut fixture = start(owner.clone());
    open_review(&mut fixture.app);
    edit_url(&mut fixture.app, CHANGED_URL);
    press_visible(&mut fixture.app, APPLY);
    wait_for_text(
        &mut fixture.app,
        "first write is refused",
        "Probe settings were not updated: fixture probe write refused",
    );

    press_visible(&mut fixture.app, APPLY);
    fixture
        .app
        .wait_until("owner received the retried write", WAIT, |_| {
            owner.submitted.lock().unwrap().len() == 2
        })
        .unwrap();
    wait_for_text(
        &mut fixture.app,
        "the retried write reaches the readback",
        "Probe settings updated: https://probe.example.test/changed",
    );
    wait_for_text(
        &mut fixture.app,
        "the retried timeout is rendered",
        "5000 ms",
    );
    let calls = owner.submitted.lock().unwrap().clone();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0], calls[1]);
    assert!(calls[0].0.is_some());
    assert!(matches!(
        owner.snapshot.lock().unwrap().probe_settings,
        RuntimeProbeSettingsState::Available { ref settings }
            if settings == &RuntimeProbeSettings::new(CHANGED_URL, 5000).unwrap()
    ));
}

#[test]
fn mounted_proxies_probe_settings_refresh_path() {
    let owner = fixture();
    let mut fixture = start(owner.clone());
    open_review(&mut fixture.app);
    fixture.app.pause_clock().unwrap();
    let before = owner.reads.load(Ordering::SeqCst);
    let refreshed =
        RuntimeProbeSettings::new("https://probe.example.test/refreshed", 8000).unwrap();
    owner.publish_settings(refreshed);

    press_visible(&mut fixture.app, REFRESH);
    wait_for_text(
        &mut fixture.app,
        "explicit refresh reports the fresh read",
        "Probe settings refreshed from the host",
    );
    fixture
        .app
        .wait_until("refreshed values reach the editor", WAIT, |screen| {
            screen.input_text(URL).unwrap() == Some("https://probe.example.test/refreshed")
                && screen.input_text(TIMEOUT).unwrap() == Some("8000")
        })
        .unwrap();
    assert_eq!(owner.reads.load(Ordering::SeqCst), before + 1);
    assert!(owner.submitted.lock().unwrap().is_empty());
}
