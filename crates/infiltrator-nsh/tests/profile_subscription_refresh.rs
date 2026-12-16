//! These replays press the mounted NSH controls. The fake only replaces
//! the owner: command terminals and catalog readbacks can arrive separately.
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{
    ProfileSnapshot, ProfilesPageSnapshot, SurfaceSnapshot,
};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::profile_protection::ProfileWriteProtection;
use lurker_core_ports::error::PortError;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::{Semaphore, oneshot};

const WAIT: Duration = Duration::from_secs(4);
const ID: &str = "opaque-refresh-id";
const FIRST: &str = "Juniper subscription · 订阅";
const SECOND: &str = "Replacement owner · 订阅";
const ROW: &str = "id:profile-refresh";
const ALL: &str = "id:profiles-refresh-all";
const SEARCH: &str = "id:profiles-search";
const CLEAR: &str = "id:profiles-search-clear";
const FIRST_UPDATE: &str = "2026-05-10T10:00:00Z";
const NEXT_UPDATE: &str = "2026-05-10T11:00:00Z";
const SUCCESS: &str = "订阅更新成功";
const UNCHANGED: &str = "刷新已结束，尚未看到新的订阅版本。";
const READING: &str = "正在读取最新订阅状态…";
const READ_FAILED: &str = "暂时无法读取最新订阅状态。可重新读取，不会再次下载。";
const REFUSAL: &str = "Synthetic refresh timed out";
static BOOT: Mutex<()> = Mutex::new(());

struct Request {
    intent: CommandIntent,
    scope: CoreScope,
    terminal: oneshot::Sender<CommandResult>,
    delivered: Receiver<()>,
}

impl Request {
    fn complete(self) {
        self.finish(Ok(()));
    }

    fn refuse(self) {
        self.finish(Err(Failure::new(ErrorCode::Network, REFUSAL, true)));
    }

    fn finish(self, outcome: Result<(), Failure>) {
        let request_id = RequestId(1);
        self.terminal
            .send(match outcome {
                Ok(()) => CommandResult::Completed { request_id },
                Err(failure) => CommandResult::Rejected {
                    request_id,
                    failure,
                },
            })
            .unwrap();
        // The next rendered check must not race a terminal still sitting
        // unsent in the fake owner's channel.
        self.delivered.recv_timeout(WAIT).unwrap();
    }
}

#[derive(Clone, Default)]
enum Reads {
    #[default]
    Live,
    Held(Arc<Semaphore>),
    Failed,
}

struct Fake {
    snapshot: Mutex<SurfaceSnapshot>,
    calls: Sender<Request>,
    reads: Mutex<Reads>,
}

#[async_trait::async_trait]
impl NshHost for Fake {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        let mode = self.reads.lock().unwrap().clone();
        match mode {
            Reads::Live => {}
            Reads::Held(gate) => {
                // Closing this gate releases every read, including a poll
                // that happened to begin before the gesture's own read.
                let _ = gate.acquire().await;
            }
            Reads::Failed => return Err(PortError::Failed("Synthetic read failed".into())),
        }
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("a refresh must carry the exact rendered owner scope")
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        assert_eq!(scope, self.snapshot.lock().unwrap().core.scope());
        let (terminal, reply) = oneshot::channel();
        let (ack, delivered) = channel();
        self.calls
            .send(Request {
                intent,
                scope: scope.unwrap(),
                terminal,
                delivered,
            })
            .unwrap();
        let result = reply
            .await
            .map_err(|_| PortError::Failed("No synthetic terminal was supplied".into()))?;
        let _ = ack.send(());
        Ok(result)
    }
}

impl Fake {
    fn hold_reads(&self) -> Arc<Semaphore> {
        let gate = Arc::new(Semaphore::new(0));
        *self.reads.lock().unwrap() = Reads::Held(Arc::clone(&gate));
        gate
    }

    fn resume_reads(&self) {
        *self.reads.lock().unwrap() = Reads::Live;
    }

    fn publish_version(&self) {
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.core.generation += 1;
        let row = &mut snapshot.pages.profiles.data.as_mut().unwrap().profiles[0];
        row.updated_at = NEXT_UPDATE.into();
        row.etag = Some("fixture-revision-2".into());
        snapshot.revision += 1;
    }

    fn replace_owner(&self) {
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.core.identity = Some(identity("replacement-refresh-owner"));
        // The same profile id, subscription URL and generation can be reused
        // by a different owner. The old terminal must still be discarded.
        snapshot.pages.profiles.data.as_mut().unwrap().profiles[0].name =
            "Replacement owner".into();
        snapshot.revision += 1;
    }
}

fn identity(instance: &str) -> CoreIdentity {
    CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new(instance).unwrap(),
        None,
    )
}

fn start() -> (
    MutexGuard<'static, ()>,
    Headless,
    Arc<Fake>,
    Receiver<Request>,
) {
    let boot = BOOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut snapshot =
        SurfaceSnapshot::unavailable(SURFACE, HostKind::Desktop, Failure::unsupported("fixture"));
    snapshot.core.identity = Some(identity("initial-refresh-owner"));
    snapshot.core.generation = 8;
    snapshot.core.lifecycle = CoreLifecycle::Stopped;
    snapshot.core.failure = None;
    snapshot.pages.profiles = PageData::ready(ProfilesPageSnapshot {
        profiles: vec![ProfileSnapshot {
            id: ID.into(),
            name: "Juniper subscription".into(),
            url: "https://profiles.example.test/never-fetched.yaml".into(),
            updated_at: FIRST_UPDATE.into(),
            upload_bytes: None,
            download_bytes: None,
            total_bytes: None,
            is_active: true,
            user_agent: String::new(),
            insecure_skip_verify: false,
            etag: Some("fixture-revision-1".into()),
            last_modified: None,
            has_backup: false,
            cron_expression: None,
            auto_update_enabled: false,
            update_interval_hours: None,
            next_update: None,
            auto_reload_core: true,
            filter: Default::default(),
            filter_source: Err(Failure::unsupported("not used in these replays")),
            write_protection: ProfileWriteProtection::RemoteSubscription,
        }],
        auto_update_interval_hours: 0,
        updating: false,
        aggregation: None,
        aggregation_templates: Vec::new(),
        aggregation_templates_available: false,
        snapshot_history: None,
        apply_transaction: None,
        named_overrides: Default::default(),
    });
    let (calls, observed) = channel();
    let owner = Arc::new(Fake {
        snapshot: Mutex::new(snapshot),
        calls,
        reads: Mutex::new(Reads::Live),
    });
    queue_host(owner.clone());
    let mut app = Headless::start(EngineConfig::new(Root::of::<App>())).unwrap();
    app.wait_for("核心概览").unwrap();
    app.press("配置订阅").unwrap();
    app.wait_for(FIRST).unwrap();
    (boot, app, owner, observed)
}

fn next_row(calls: &Receiver<Request>) -> Request {
    let request = calls.recv_timeout(WAIT).unwrap();
    assert_eq!(
        request.intent,
        CommandIntent::UpdateProfile {
            profile_id: ID.into(),
        }
    );
    request
}

fn no_command(app: &mut Headless, calls: &Receiver<Request>) {
    app.wait(Duration::from_millis(80)).unwrap();
    assert!(matches!(calls.try_recv(), Err(TryRecvError::Empty)));
}

fn timestamp(app: &mut Headless, value: &str) {
    app.wait_until(value, WAIT, |screen| {
        screen.texts().iter().any(|text| text.contains(value))
    })
    .unwrap();
}

#[test]
fn row_refresh_survives_filtering_and_waits_for_owner_version() {
    let (_boot, mut app, owner, calls) = start();
    app.press(ROW).unwrap();
    let request = next_row(&calls);
    app.type_text(SEARCH, "filter this row out").unwrap();
    app.wait_for_gone(ROW, WAIT).unwrap();
    app.press(CLEAR).unwrap();
    app.wait_for(ROW).unwrap();
    assert!(!app.screen().enabled(ROW).unwrap());
    assert!(app.press(ROW).is_err());
    assert!(!app.screen().enabled(ALL).unwrap());
    assert!(app.press(ALL).is_err());
    no_command(&mut app, &calls);

    let gate = owner.hold_reads();
    request.complete();
    app.wait_for(READING).unwrap();
    timestamp(&mut app, FIRST_UPDATE);
    assert!(!app.shows(SUCCESS));
    assert!(!app.screen().enabled(ROW).unwrap());
    assert!(app.press(ROW).is_err());
    no_command(&mut app, &calls);

    owner.resume_reads();
    gate.close();
    app.wait_for(UNCHANGED).unwrap();
    assert!(!app.shows(SUCCESS));
    assert!(
        app.screen().enabled(ROW).unwrap(),
        "a 304-compatible result must not deadlock the row"
    );
    owner.publish_version();
    timestamp(&mut app, NEXT_UPDATE);
    app.wait_for(SUCCESS).unwrap();
    no_command(&mut app, &calls);
}

#[test]
fn retry_is_exact_and_readback_failure_offers_a_read_not_a_second_download() {
    let (_boot, mut app, owner, calls) = start();
    app.press(ROW).unwrap();
    let first = next_row(&calls);
    let scope = first.scope.clone();
    first.refuse();
    app.wait_for(REFUSAL).unwrap();
    app.wait_for("重试").unwrap();
    assert!(!app.shows(SUCCESS));
    app.press(ROW).unwrap();
    let retry = next_row(&calls);
    assert_eq!(retry.scope, scope);

    *owner.reads.lock().unwrap() = Reads::Failed;
    retry.complete();
    app.wait_for(READ_FAILED).unwrap();
    app.wait_for("重新读取状态").unwrap();
    assert!(!app.shows(SUCCESS));
    owner.resume_reads();
    owner.publish_version();
    app.press(ROW).unwrap();
    timestamp(&mut app, NEXT_UPDATE);
    app.wait_for(SUCCESS).unwrap();
    no_command(&mut app, &calls);
}

#[test]
fn late_failure_from_replaced_owner_does_not_touch_the_new_same_id_attempt() {
    let (_boot, mut app, owner, calls) = start();
    app.press(ROW).unwrap();
    let old = next_row(&calls);
    owner.replace_owner();
    app.wait_for(SECOND).unwrap();
    assert!(app.screen().enabled(ROW).unwrap());
    app.press(ROW).unwrap();
    let new = next_row(&calls);
    assert_ne!(new.scope, old.scope);

    old.refuse();
    no_command(&mut app, &calls);
    assert!(!app.shows(REFUSAL));
    assert!(!app.shows(SUCCESS));
    assert!(!app.screen().enabled(ROW).unwrap());
    new.complete();
    app.wait_for(UNCHANGED).unwrap();
    assert!(!app.shows(REFUSAL));
    no_command(&mut app, &calls);
}

#[test]
fn batch_and_rows_do_not_submit_overlapping_refreshes() {
    let (_boot, mut app, _, calls) = start();
    // Use the label on cbb as well: the old button really did let
    // a second gesture through while the owner's first batch was in flight.
    let all = if app.screen().matches(ALL).unwrap() {
        ALL
    } else {
        "一键更新全部订阅"
    };
    app.press(all).unwrap();
    let batch = calls.recv_timeout(WAIT).unwrap();
    assert_eq!(batch.intent, CommandIntent::UpdateAllSubscriptions);
    assert!(!app.screen().enabled(all).unwrap());
    assert!(!app.screen().enabled(ROW).unwrap());
    assert!(app.press(all).is_err());
    assert!(app.press(ROW).is_err());
    no_command(&mut app, &calls);

    batch.complete();
    app.wait_for("批量刷新已结束。请在各订阅中查看最新状态。")
        .unwrap();
    assert!(
        !app.shows(SUCCESS),
        "a batch terminal contains no per-profile summary"
    );
    no_command(&mut app, &calls);
}
