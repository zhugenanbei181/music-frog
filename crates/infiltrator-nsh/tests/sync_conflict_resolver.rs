//! test-intent: behavior
//! Drive the mounted NSH Sync conflict review: the local disclosure stays
//! local, the two resolution choices submit the typed owner intents, a
//! refusal reaches the shell notice and keeps the conflict visible.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::sync::SyncStatus;
use infiltrator_contract::sync_snapshot::{SyncConflictSnapshot, SyncPageSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::{PageData, PageStatus};
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(5);

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<CommandIntent>>,
    refusal: Mutex<Option<Failure>>,
}

impl Owner {
    fn publish_conflict(&self, conflict: Option<SyncConflictSnapshot>) {
        let mut snapshot = self.snapshot.lock().unwrap();
        let page = snapshot
            .pages
            .sync
            .data
            .as_mut()
            .expect("sync page fixture");
        page.conflict = conflict;
        snapshot.revision += 1;
    }
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("sync conflict resolution must keep the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        _scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push(intent);
        if let Some(failure) = self.refusal.lock().unwrap().take() {
            return Err(PortError::Rejected(failure));
        }
        Ok(CommandResult::Completed {
            request_id: RequestId(1),
        })
    }
}

fn conflict() -> SyncConflictSnapshot {
    SyncConflictSnapshot {
        remote_device: "laptop".to_owned(),
        conflict_time: "2026-10-20 11:38:00".to_owned(),
        conflicting_keys: vec![(
            "profiles".to_owned(),
            "local-line".to_owned(),
            "remote-line".to_owned(),
        )],
    }
}

fn fixture(with_conflict: bool) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic sync owner"),
    );
    snapshot.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("sync-conflict-fixture").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.failure = None;
    snapshot.pages.sync = PageData::ready(SyncPageSnapshot {
        status: SyncStatus::Connected,
        server_url: "https://dav.example.test".to_owned(),
        username: "alice".to_owned(),
        last_sync: Some("2026-10-20 11:40:00".to_owned()),
        auto_sync: true,
        conflict: with_conflict.then(conflict),
        snapshots: Vec::new(),
        history_status: PageStatus::Empty,
    });
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
        refusal: Mutex::new(None),
    })
}

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = Size {
        width: px(1180.),
        height: px(780.),
    };
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:shell-side-settings").unwrap();
    app.press("id:shell-side-settings").unwrap();
    app.wait_for("id:settings-link-cmd_nav_sync").unwrap();
    app.press("id:settings-link-cmd_nav_sync").unwrap();
    app.wait_for("id:sync-summary").unwrap();
    app
}

fn screen_has(screen: &nsh_testing::Screen, needle: &str) -> bool {
    screen.texts().iter().any(|text| text.contains(needle))
}

fn open_review(app: &mut Headless) {
    app.press("id:sync-conflict-open").unwrap();
    app.wait_for("id:sync-conflict-detail").unwrap();
    app.wait_until("the owner conflict detail is shown", WAIT, |screen| {
        screen_has(screen, "laptop")
    })
    .unwrap();
}

#[test]
fn mounted_sync_conflict_keeps_local_and_clears_the_conflict() {
    let owner = fixture(true);
    let mut app = start(owner.clone());
    open_review(&mut app);

    app.press("id:sync-conflict-keep-local").unwrap();
    app.wait_until("the owner received the keep-local intent", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap().as_slice(),
        &[CommandIntent::ResolveConflictKeepLocal]
    );

    owner.publish_conflict(None);
    app.wait_for_gone("id:sync-conflict-detail", WAIT).unwrap();
    app.wait_for_gone("id:sync-conflict-open", WAIT).unwrap();
}

#[test]
fn mounted_sync_conflict_takes_remote_and_clears_the_conflict() {
    let owner = fixture(true);
    let mut app = start(owner.clone());
    open_review(&mut app);

    app.press("id:sync-conflict-take-remote").unwrap();
    app.wait_until("the owner received the take-remote intent", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap().as_slice(),
        &[CommandIntent::ResolveConflictTakeRemote]
    );

    owner.publish_conflict(None);
    app.wait_for_gone("id:sync-conflict-detail", WAIT).unwrap();
    app.wait_for_gone("id:sync-conflict-open", WAIT).unwrap();
}

#[test]
fn mounted_sync_conflict_cancel_defers_without_a_write() {
    let owner = fixture(true);
    let mut app = start(owner.clone());
    open_review(&mut app);

    app.press("id:sync-conflict-cancel").unwrap();
    app.wait_for_gone("id:sync-conflict-detail", WAIT).unwrap();
    assert!(app.screen().matches("id:sync-conflict-open").unwrap());
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_sync_conflict_refusal_reaches_the_notice_and_keeps_the_conflict() {
    let owner = fixture(true);
    *owner.refusal.lock().unwrap() = Some(Failure::new(
        ErrorCode::Storage,
        "the remote refused the resolution",
        true,
    ));
    let mut app = start(owner.clone());
    open_review(&mut app);

    app.press("id:sync-conflict-keep-local").unwrap();
    app.wait_until("the refusal reaches the shell notice", WAIT, |screen| {
        screen_has(screen, "the remote refused the resolution")
    })
    .unwrap();
    assert!(owner.submitted.lock().unwrap().len() == 1);
    assert!(app.screen().matches("id:sync-conflict-detail").unwrap());
}
