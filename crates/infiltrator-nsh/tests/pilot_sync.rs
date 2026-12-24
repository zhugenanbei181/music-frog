//! test-intent: behavior
//! Mount the real Sync workspace against a synthetic owner. No network or
//! actual snapshot files, sync transfers, credentials or writes are used.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::snapshot_history::{SNAPSHOT_DEFAULT_KEEP, SnapshotHistorySnapshot};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::sync::SyncStatus;
use infiltrator_contract::sync_snapshot::{SnapshotItemSnapshot, SyncPageSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::page::{PageData, PageStatus};
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};
use tokio::sync::oneshot;

const WAIT: Duration = Duration::from_secs(4);
const NONE_EXPECTED: Duration = Duration::from_millis(200);
const SYNC: &str = "text:立即同步";
const FIXTURE_DAV: &str = "https://sync-fixture.invalid/dav";
static MOUNT: Mutex<()> = Mutex::new(());

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    calls: Sender<Call>,
}

struct Call {
    scope: Option<CoreScope>,
    intent: CommandIntent,
    terminal: oneshot::Sender<CommandResult>,
}

impl Call {
    fn refuse(self, reason: &str, retryable: bool) {
        self.terminal
            .send(CommandResult::Rejected {
                request_id: RequestId(1),
                failure: Failure::new(ErrorCode::Network, reason, retryable),
            })
            .unwrap();
    }

    fn complete(self) {
        self.terminal
            .send(CommandResult::Completed {
                request_id: RequestId(1),
            })
            .unwrap();
    }
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the real Sync page must submit a rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let (terminal, reply) = oneshot::channel();
        self.calls
            .send(Call {
                scope,
                intent,
                terminal,
            })
            .map_err(|error| PortError::Failed(error.to_string()))?;
        reply
            .await
            .map_err(|error| PortError::Failed(error.to_string()))
    }
}

struct Fixture {
    app: Headless,
    owner: Arc<Owner>,
    calls: Receiver<Call>,
    _mount: MutexGuard<'static, ()>,
}

impl Fixture {
    fn new() -> Self {
        let mount = MOUNT.lock().unwrap_or_else(|error| error.into_inner());
        let mut snapshot = SurfaceSnapshot::unavailable(
            infiltrator_nsh::SURFACE,
            HostKind::Desktop,
            Failure::unsupported("synthetic Sync workspace owner"),
        );
        snapshot.core.identity = Some(CoreIdentity::new(
            EngineId::concord(),
            CoreInstanceId::new("sync-pilot").unwrap(),
            None,
        ));
        snapshot.core.generation = 7;
        snapshot.pages.sync = PageData::ready(sync_page());
        let (calls, received) = channel();
        let owner = Arc::new(Owner {
            snapshot: Mutex::new(snapshot),
            calls,
        });
        queue_host(owner.clone());
        let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
        config.environment.os = Os::Linux;
        config.environment.idiom = Idiom::Desktop;
        config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
        config.viewport = Size {
            width: px(1100.),
            height: px(740.),
        };
        let mut app = Headless::start(config).unwrap();
        app.wait_for("id:shell-side-settings").unwrap();
        app.press("id:shell-side-settings").unwrap();
        app.wait_for("id:settings-link-cmd_nav_sync").unwrap();
        app.press("id:settings-link-cmd_nav_sync").unwrap();
        app.wait_for(SYNC).unwrap();
        Self {
            app,
            owner,
            calls: received,
            _mount: mount,
        }
    }

    fn update(&self, apply: impl FnOnce(&mut SurfaceSnapshot)) {
        let mut snapshot = self.owner.snapshot.lock().unwrap();
        apply(&mut snapshot);
        snapshot.revision += 1;
    }

    fn expect_call(&self, intent: CommandIntent) -> Call {
        let call = self.calls.recv_timeout(WAIT).expect("user owner command");
        assert_eq!(call.intent, intent);
        assert_eq!(call.scope, self.owner.snapshot.lock().unwrap().core.scope(),);
        call
    }

    fn expect_no_call(&self) {
        if let Ok(call) = self.calls.recv_timeout(NONE_EXPECTED) {
            panic!("sent an unintended second owner command: {:?}", call.intent);
        }
    }
}

fn sync_page() -> SyncPageSnapshot {
    SyncPageSnapshot {
        status: SyncStatus::Configured,
        server_url: FIXTURE_DAV.into(),
        username: "fixture-user".into(),
        last_sync: None,
        auto_sync: false,
        conflict: None,
        snapshots: vec![SnapshotItemSnapshot {
            id: "synthetic-opaque-snapshot".into(),
            profile: "Fixture history row".into(),
            timestamp: "2026-12-15T09:00:00Z".into(),
            device: "fixture".into(),
            size_bytes: Some(4096),
        }],
        history_status: PageStatus::Ready,
    }
}

#[test]
fn a_pending_manual_sync_cannot_be_sent_twice_and_can_retry_the_owner_refusal() {
    let mut fixture = Fixture::new();
    fixture.app.press(SYNC).unwrap();
    let first = fixture.expect_call(CommandIntent::SyncNow);
    // The first receipt is still waiting. A real second press must never
    // dispatch a second transfer, whether the control is busy or disabled.
    let _ = fixture.app.press(SYNC);
    fixture.expect_no_call();

    // Leaving by keyboard doesn't cancel the owner's transfer or re-arm it
    // when Enter opens the workspace again.
    fixture.app.press_key("Alt+Left").unwrap();
    fixture
        .app
        .wait_for("id:settings-link-cmd_nav_sync")
        .unwrap();
    fixture.app.press_key("Enter").unwrap();
    fixture.app.wait_for("id:sync-command-feedback").unwrap();
    let _ = fixture.app.press(SYNC);
    fixture.expect_no_call();

    first.refuse("fixture transport unavailable", true);
    fixture
        .app
        .wait_for("text:fixture transport unavailable")
        .unwrap();
    fixture
        .app
        .wait_for("id:sync-command >> text:重试")
        .unwrap();
    fixture.app.press("id:sync-command >> text:重试").unwrap();
    fixture.expect_call(CommandIntent::SyncNow).complete();
    fixture
        .app
        .wait_for_gone("id:sync-command >> text:重试", WAIT)
        .unwrap();
    // The terminal isn't a fabricated successful connection or timestamp.
    // The summary publishes its status and its last-sync as separate fields,
    // so each is asserted on its own rather than as one glued line.
    fixture
        .app
        .wait_for("数据同步 · 已配置 · 连接未验证")
        .unwrap();
    fixture.app.wait_for("最近同步: 未观测").unwrap();
    fixture.expect_no_call();
}

#[test]
fn a_failed_workspace_read_does_not_authorize_actions_from_the_old_payload() {
    let mut fixture = Fixture::new();
    fixture.update(|snapshot| {
        snapshot.pages.sync.status = PageStatus::Failed {
            failure: Failure::new(ErrorCode::Storage, "fixture account read refused", true),
        };
    });
    fixture
        .app
        .wait_for("无法读取数据同步：fixture account read refused")
        .unwrap();
    assert!(!fixture.app.screen().matches(SYNC).unwrap());
    assert!(
        !fixture
            .app
            .screen()
            .matches("text:Fixture history row")
            .unwrap()
    );

    fixture.app.pause_clock().unwrap();
    fixture.update(|snapshot| snapshot.pages.sync = PageData::ready(sync_page()));
    fixture.app.press("id:workspace-read-retry").unwrap();
    fixture.app.wait_for(SYNC).unwrap();
    fixture.expect_no_call();
}

#[test]
fn a_failed_history_read_keeps_cached_rows_from_authorizing_restore_or_prune() {
    let mut fixture = Fixture::new();
    fixture.app.wait_for("text:Fixture history row").unwrap();
    fixture.update(|snapshot| {
        snapshot.pages.sync.data.as_mut().unwrap().history_status = PageStatus::Failed {
            failure: Failure::new(ErrorCode::Storage, "fixture history read refused", true),
        };
    });
    fixture
        .app
        .wait_for("text:快照历史不可用：fixture history read refused")
        .unwrap();
    for selector in ["text:Fixture history row", "text:审阅快照", "text:立即修剪"] {
        assert!(
            !fixture.app.screen().matches(selector).unwrap(),
            "{selector}"
        );
    }
    assert!(fixture.app.screen().matches(SYNC).unwrap());
    fixture.update(|snapshot| {
        snapshot.pages.sync.data.as_mut().unwrap().history_status = PageStatus::Ready;
    });
    fixture.app.wait_for("text:Fixture history row").unwrap();
    fixture.expect_no_call();
}

fn load_history() -> CommandIntent {
    CommandIntent::LoadSnapshotHistory {
        profile: None,
        keep: SNAPSHOT_DEFAULT_KEEP,
    }
}

#[test]
fn a_pending_history_reload_does_not_submit_the_same_local_read_twice() {
    let mut fixture = Fixture::new();
    let reload = "text:刷新列表";
    fixture.app.wait_for(reload).unwrap();
    fixture.app.press(reload).unwrap();
    let first = fixture.expect_call(load_history());

    // The first real button press is still awaiting the owner. A second
    // press may hit either the still-mounted control or its busy rendering.
    let _ = fixture.app.press(reload);
    fixture.expect_no_call();
    first
        .terminal
        .send(CommandResult::Produced {
            request_id: RequestId(1),
            output: Box::new(CommandOutput::SnapshotHistoryLoaded(
                SnapshotHistorySnapshot::empty("history-fixture"),
            )),
        })
        .unwrap();
}

#[test]
fn a_refused_history_reload_has_a_local_retry_and_waits_for_owner_history() {
    let mut fixture = Fixture::new();
    fixture.app.wait_for("text:Fixture history row").unwrap();
    fixture.update(|snapshot| {
        snapshot.pages.sync.data.as_mut().unwrap().history_status = PageStatus::Failed {
            failure: Failure::new(
                ErrorCode::Storage,
                "fixture local inventory unavailable",
                true,
            ),
        };
    });
    fixture
        .app
        .wait_for("text:快照历史不可用：fixture local inventory unavailable")
        .unwrap();
    fixture.app.press("text:刷新列表").unwrap();
    fixture
        .expect_call(load_history())
        .terminal
        .send(CommandResult::Rejected {
            request_id: RequestId(1),
            failure: Failure::new(ErrorCode::Storage, "fixture reread refused", true),
        })
        .unwrap();

    fixture
        .app
        .wait_for("id:sync-history-feedback >> text:fixture reread refused")
        .unwrap();
    fixture
        .app
        .press("id:sync-history-reload >> text:重试")
        .unwrap();
    fixture
        .expect_call(load_history())
        .terminal
        .send(CommandResult::Produced {
            request_id: RequestId(2),
            output: Box::new(CommandOutput::SnapshotHistoryLoaded(
                SnapshotHistorySnapshot::empty("history-fixture"),
            )),
        })
        .unwrap();
    fixture
        .app
        .wait_for_gone("id:sync-history-feedback", WAIT)
        .unwrap();

    // The typed output is not the separately published inventory. The
    // owner still says failed and its retained payload cannot authorize writes.
    fixture
        .app
        .wait_for("text:快照历史不可用：fixture local inventory unavailable")
        .unwrap();
    for selector in ["text:Fixture history row", "text:审阅快照", "text:立即修剪"] {
        assert!(
            !fixture.app.screen().matches(selector).unwrap(),
            "{selector}"
        );
    }
    fixture.update(|snapshot| {
        let history = snapshot.pages.sync.data.as_mut().unwrap();
        history.history_status = PageStatus::Ready;
        history.snapshots[0].profile = "Fresh history row".into();
        history.snapshots[0].id = "fresh-history-fixture".into();
    });
    fixture.app.wait_for("text:Fresh history row").unwrap();
    assert!(
        !fixture
            .app
            .screen()
            .matches("text:Fixture history row")
            .unwrap(),
        "previous row is retired, not restored from the restart token"
    );
    fixture.expect_no_call();
}
