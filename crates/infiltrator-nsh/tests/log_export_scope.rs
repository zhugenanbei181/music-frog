//! test-intent: behavior
//! Exercise the mounted Logs review with scoped, in-memory fixture records.
//! The fake can prepare a summary, but there is no file writer or real log source.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::logs::{
    LogBindingSnapshot, LogFactsSnapshot, LogObservationSnapshot, LogSession, LogStreamState,
    RawLogRecord,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_domain::log_export::prepare_log_export;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use infiltrator_presentation::log_projection::project_log_facts;
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{Points, Size, px, size};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(4);
const VIEWPORT: Size<Points> = size(px(1180.0), px(780.0));
const OPEN_LOGS: &str = "id:shell-side-logs";
const PREPARE: &str = "role:button[导出日志]";
const SAVE: &str = "role:button[保存快照]";
const FIRST_A: &str = "Cedar fixture owner A log";
const TAIL_A: &str = "Cedar fixture owner A next log";
const FIRST_B: &str = "Birch fixture owner B log";
const A: SessionToken = SessionToken::new(71);
const B: SessionToken = SessionToken::new(72);

#[derive(Debug, PartialEq)]
struct Call {
    scope: Option<CoreScope>,
    intent: CommandIntent,
}

struct ReadOnlyOwner {
    snapshot: Mutex<SurfaceSnapshot>,
    calls: Sender<Call>,
}

#[async_trait]
impl NshHost for ReadOnlyOwner {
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
        self.calls
            .send(Call {
                scope: scope.clone(),
                intent: intent.clone(),
            })
            .unwrap();
        if intent != CommandIntent::PrepareLogExport {
            return Err(PortError::Rejected(Failure::unsupported(
                "synthetic owner cannot save, cancel, or write",
            )));
        }
        let snapshot = self.snapshot.lock().unwrap();
        if scope != snapshot.core.scope() {
            return Err(PortError::Rejected(Failure::unsupported(
                "synthetic prepare requires the matching rendered scope",
            )));
        }
        let data = snapshot.pages.logs.data.as_ref().unwrap();
        let records = data
            .entries
            .iter()
            .map(|row| (row.id, row.raw.clone().unwrap()))
            .collect::<Vec<_>>();
        let artifact = prepare_log_export(log_session(&snapshot), 1, &records, &[]).unwrap();
        Ok(CommandResult::Produced {
            request_id: RequestId::new(1),
            output: Box::new(CommandOutput::LogExportPrepared(artifact.summary)),
        })
    }
}

fn log_session(snapshot: &SurfaceSnapshot) -> LogSession {
    LogSession::from_core_scope(snapshot.core.scope().unwrap()).unwrap()
}

fn publish_logs(snapshot: &mut SurfaceSnapshot, messages: &[&str]) {
    let session = log_session(snapshot);
    let facts = LogFactsSnapshot {
        binding: LogBindingSnapshot::CoreBound(session.clone()),
        observation: LogObservationSnapshot::Observed {
            session,
            stream: LogStreamState::Live,
            records: messages
                .iter()
                .enumerate()
                .map(|(i, message)| RawLogRecord {
                    id: i as u64 + 1,
                    raw: format!("INFO[12:00:00] {message}"),
                })
                .collect(),
        },
        active_level: None,
    };
    snapshot.pages.logs = project_log_facts(&snapshot.core, &facts);
    snapshot.revision += 1;
    snapshot.core.revision += 1;
}

fn snapshot() -> SurfaceSnapshot {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("fixture publishes only lifecycle and logs"),
    );
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("fixture-log-export-scope").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.failure = None;
    snapshot.core.generation = 7;
    snapshot.core.session_token = Some(A);
    publish_logs(&mut snapshot, &[FIRST_A]);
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

fn save_enabled(screen: &Screen) -> bool {
    screen
        .accessibility(Some(SAVE))
        .unwrap()
        .is_some_and(|button| !button.disabled)
}

#[test]
fn prepared_log_review_stops_offering_save_when_a_new_core_session_publishes_logs() {
    let snapshot = snapshot();
    let original_scope = snapshot.core.scope().unwrap();
    let (calls, ledger) = channel();
    let owner = Arc::new(ReadOnlyOwner {
        snapshot: Mutex::new(snapshot),
        calls,
    });
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.viewport = VIEWPORT;
    let mut app = Headless::start(config).unwrap();
    app.wait_for(OPEN_LOGS).unwrap();
    app.wait_until("actual Linux desktop 1180×780", WAIT, |screen| {
        window_size(screen) == Some(VIEWPORT)
    })
    .unwrap();
    app.press(OPEN_LOGS).unwrap();
    app.wait_for(FIRST_A).unwrap();

    // Only the read-only Prepare gesture is pressed. The Save button is
    // observed, never clicked, even if the old product leaves it enabled.
    app.press(PREPARE).unwrap();
    assert_eq!(
        ledger.recv_timeout(WAIT).expect("A received Prepare"),
        Call {
            scope: Some(original_scope.clone()),
            intent: CommandIntent::PrepareLogExport,
        }
    );
    app.wait_for("保存前请确认此快照。已知凭据和凭据字段均已脱敏。")
        .unwrap();
    app.wait_until("A has a visibly enabled Save button", WAIT, |screen| {
        save_enabled(screen)
            && screen.layout(SAVE).unwrap().is_some_and(|layout| {
                !layout.hidden
                    && !layout.clipped
                    && layout.bounds.size.width.0 > 0.0
                    && layout.bounds.size.height.0 > 0.0
            })
    })
    .unwrap();

    // Growth of A's buffer is not an owner change: its intentionally
    // frozen one-record review must still be offered.
    publish_logs(&mut owner.snapshot.lock().unwrap(), &[FIRST_A, TAIL_A]);
    app.wait_for(TAIL_A).unwrap();
    assert!(save_enabled(app.screen()));
    app.wait_for("text:/1 条缓冲记录/").unwrap();

    let replacement_scope = {
        let mut next = owner.snapshot.lock().unwrap();
        next.core.generation += 1;
        next.core.session_token = Some(B);
        publish_logs(&mut next, &[FIRST_B]);
        next.core.scope().unwrap()
    };
    assert_eq!(replacement_scope.identity, original_scope.identity);
    assert_ne!(replacement_scope, original_scope);
    app.wait_for(FIRST_B).unwrap();
    app.wait_for_gone(FIRST_A, WAIT).unwrap();
    app.wait_for_gone(TAIL_A, WAIT).unwrap();

    let guard = app.wait_until("B does not offer Save for A's review", WAIT, |screen| {
        !save_enabled(screen)
    });
    assert!(
        matches!(
            ledger.recv_timeout(Duration::from_millis(250)),
            Err(RecvTimeoutError::Timeout)
        ),
        "observing the replacement must not submit a new command"
    );
    guard.unwrap_or_else(|error| {
        panic!(
            "{error}; B logs are visible but A's Save remains enabled; Save layout: {:?}",
            app.screen().layout(SAVE).unwrap()
        );
    });
}
