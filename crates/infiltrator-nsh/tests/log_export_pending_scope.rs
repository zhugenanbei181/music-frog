//! test-intent: behavior
//! Hold two real view-initiated prepares at a purely synthetic owner. The
//! fixture can return typed summaries out of order, but cannot save a file.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::logs::LogSession;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_domain::log_export::prepare_log_export;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use infiltrator_presentation::log_projection::page_from_log_records;
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{Points, Size, px, size};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

const WAIT: Duration = Duration::from_secs(4);
const VIEWPORT: Size<Points> = size(px(1180.0), px(780.0));
const LOGS: &str = "id:shell-side-logs";
const PREPARE: &str = "role:button[导出日志]";
const PREPARING: &str = "正在准备缓冲日志的固定快照…";
const SAVE: &str = "role:button[保存快照]";
const NEW_ROW: &str = "Birch replacement log two";
const B: SessionToken = SessionToken::new(92);

struct Prepared {
    deliver: oneshot::Sender<CommandResult>,
    result: CommandResult,
}

impl Prepared {
    fn return_to_view(self) {
        self.deliver
            .send(self.result)
            .expect("the previous scoped future must receive the fixture terminal");
    }
}

struct HeldOwner {
    snapshot: Mutex<SurfaceSnapshot>,
    calls: Sender<(Option<CoreScope>, CommandIntent)>,
    replies: Sender<Prepared>,
    delivered: AtomicUsize,
}

#[async_trait]
impl NshHost for HeldOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        self.submit_rendered(None, intent).await
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.calls.send((scope.clone(), intent.clone())).unwrap();
        if intent != CommandIntent::PrepareLogExport {
            return Err(PortError::Rejected(Failure::unsupported(
                "fixture is read-only",
            )));
        }
        let result = {
            let snapshot = self.snapshot.lock().unwrap();
            assert_eq!(scope, snapshot.core.scope());
            let session = LogSession::from_core_scope(scope.unwrap()).unwrap();
            let records = snapshot
                .pages
                .logs
                .data
                .as_ref()
                .unwrap()
                .entries
                .iter()
                .map(|row| (row.id, row.raw.clone().unwrap()))
                .collect::<Vec<_>>();
            let summary = prepare_log_export(session, 1, &records, &[])
                .unwrap()
                .summary;
            CommandResult::Produced {
                request_id: RequestId::new(1),
                output: Box::new(CommandOutput::LogExportPrepared(summary)),
            }
        };
        let (deliver, receive) = oneshot::channel();
        self.replies.send(Prepared { deliver, result }).unwrap();
        let result = receive
            .await
            .map_err(|error| PortError::Failed(error.to_string()));
        self.delivered.fetch_add(1, Ordering::SeqCst);
        result
    }
}

fn snapshot() -> SurfaceSnapshot {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("fixture provides only logs"),
    );
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("fixture-delayed-log-review").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.failure = None;
    snapshot.core.generation = 9;
    snapshot.core.session_token = Some(SessionToken::new(91));
    snapshot.pages.logs = page_from_log_records(["INFO[12:00:00] Cedar initial log"].into_iter());
    snapshot
}

fn window_size(screen: &Screen) -> Option<Size<Points>> {
    let nodes = screen.layout_nodes();
    let mut window = nodes
        .iter()
        .find(|node| node.test_id.as_deref() == Some("shell-workspace"))?;
    while let Some(parent) = nodes.iter().find(|node| node.id == window.parent) {
        window = parent;
    }
    Some(window.bounds.size)
}

#[test]
fn late_prepare_from_a_cannot_complete_the_replacement_review_in_b() {
    let (calls, ledger) = channel();
    let (replies, held) = channel();
    let initial = snapshot();
    let a = initial.core.scope();
    let owner = Arc::new(HeldOwner {
        snapshot: Mutex::new(initial),
        calls,
        replies,
        delivered: AtomicUsize::new(0),
    });
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.viewport = VIEWPORT;
    let mut app = Headless::start(config).unwrap();
    app.wait_for(LOGS).unwrap();
    app.wait_until("actual Linux desktop 1180×780", WAIT, |s| {
        window_size(s) == Some(VIEWPORT)
    })
    .unwrap();
    app.press(LOGS).unwrap();
    app.wait_for("Cedar initial log").unwrap();

    app.press(PREPARE).unwrap();
    app.wait_for(PREPARING).unwrap();
    assert_eq!(
        ledger.recv_timeout(WAIT).unwrap(),
        (a, CommandIntent::PrepareLogExport)
    );
    let first = held.recv_timeout(WAIT).unwrap();

    let b = {
        let mut snapshot = owner.snapshot.lock().unwrap();
        snapshot.core.generation += 1;
        snapshot.core.session_token = Some(B);
        snapshot.core.revision += 1;
        snapshot.revision += 1;
        snapshot.pages.logs = page_from_log_records(
            [
                "INFO[12:00:00] Birch replacement log one",
                "INFO[12:00:01] Birch replacement log two",
            ]
            .into_iter(),
        );
        snapshot.core.scope()
    };
    app.wait_for(NEW_ROW).unwrap();
    app.wait_for_gone(PREPARING, WAIT).unwrap();

    app.press(PREPARE).unwrap();
    app.wait_for(PREPARING).unwrap();
    assert_eq!(
        ledger.recv_timeout(WAIT).unwrap(),
        (b, CommandIntent::PrepareLogExport)
    );
    let second = held.recv_timeout(WAIT).unwrap();

    first.return_to_view();
    let deadline = Instant::now() + WAIT;
    while owner.delivered.load(Ordering::SeqCst) != 1 {
        assert!(
            Instant::now() < deadline,
            "A terminal never reached the fake receiver"
        );
        app.next_change(Duration::from_millis(20)).unwrap();
    }
    assert!(
        app.settle(),
        "engaged Headless did not settle after A's terminal"
    );
    assert!(
        app.shows(PREPARING),
        "B's pending review was overwritten by A"
    );
    assert!(!app.shows(SAVE), "A's one-record receipt enabled Save in B");

    second.return_to_view();
    app.wait_for("text:/2 条缓冲记录/").unwrap();
    app.wait_until("B enables Save only with B's own review", WAIT, |screen| {
        screen
            .accessibility(Some(SAVE))
            .unwrap()
            .is_some_and(|node| !node.disabled)
    })
    .unwrap();
    assert!(!app.shows("text:/1 条缓冲记录/"));
    assert!(
        matches!(
            ledger.recv_timeout(Duration::from_millis(250)),
            Err(RecvTimeoutError::Timeout)
        ),
        "only the two deliberate Prepare presses are commands"
    );
}
