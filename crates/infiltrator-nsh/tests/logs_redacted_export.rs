//! test-intent: behavior
//! Drive the mounted NSH Logs redacted export workbench with a synthetic
//! owner. No network, proxy process, log file or filesystem write happens.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::log_export::{LogExportIdentity, LogExportReceipt, LogExportSummary};
use infiltrator_contract::logs::{LogSession, LogStreamState};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{LogSnapshot, LogsPageSnapshot, SurfaceSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{px, size};
use nsh_core::platform::{Idiom, Os};
use nsh_core::time::Clock;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tokio::sync::oneshot;

const WAIT: Duration = Duration::from_secs(5);
const LOGS: &str = "id:shell-side-logs";
const EXPORT: &str = "role:button[Export logs]";
const SAVE: &str = "role:button[Save snapshot]";
const CANCEL: &str = "role:button[Cancel]";
const CLOSE: &str = "role:button[Close]";
const RETRY: &str = "role:button[Retry]";
const TITLE: &str = "text:Export redacted logs";
const REVIEW: &str = "text:/Review this snapshot before saving/";
const PREPARING: &str = "text:/Preparing a fixed snapshot of buffered logs/";
const SAVING: &str = "text:/Saving the reviewed snapshot/";
const DISCARDING: &str = "text:/Discarding the prepared export/";

struct Call {
    scope: Option<CoreScope>,
    intent: CommandIntent,
    reply: oneshot::Sender<Result<CommandResult, PortError>>,
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    calls: Sender<Call>,
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("log export must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let (reply, result) = oneshot::channel();
        self.calls
            .send(Call {
                scope,
                intent,
                reply,
            })
            .unwrap();
        result
            .await
            .unwrap_or_else(|_| Err(PortError::Failed("fixture caller dropped".into())))
    }
}

fn row(id: u64, level: &str, message: &str) -> LogSnapshot {
    LogSnapshot {
        id,
        raw: None,
        timestamp: "12:00:00".into(),
        level: level.into(),
        tag: "fixture".into(),
        message: message.into(),
    }
}

fn logs_page(level: Option<&str>) -> PageData<LogsPageSnapshot> {
    let mut entries = vec![
        row(2, "warn", "upstream queue slow"),
        row(3, "error", "TLS peer refused"),
    ];
    if level.is_none() {
        entries.insert(0, row(1, "info", "DNS cache primed"));
    }
    PageData::ready(LogsPageSnapshot {
        stream: LogStreamState::Live,
        total_entries: 3,
        active_level: level.map(str::to_owned),
        entries,
    })
}

fn snapshot(level: Option<&str>) -> SurfaceSnapshot {
    let mut state = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic log export fixture"),
    );
    state.language_settings.preference = Some(LanguagePreference::English);
    state.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("logs-export-fixture").unwrap(),
        None,
    ));
    state.core.lifecycle = CoreLifecycle::Running;
    state.core.failure = None;
    state.core.generation = 9;
    state.core.session_token = Some(SessionToken::new(91));
    state.pages.logs = logs_page(level);
    state
}

fn fixture(level: Option<&str>) -> (Headless, Arc<Owner>, Receiver<Call>) {
    let (sender, calls) = channel();
    let owner = Arc::new(Owner {
        snapshot: Mutex::new(snapshot(level)),
        calls: sender,
    });
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = size(px(1180.0), px(780.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for(LOGS).unwrap();
    app.press(LOGS).unwrap();
    app.wait_for(EXPORT).unwrap();
    (app, owner, calls)
}

fn expect_call(calls: &Receiver<Call>, intent: &CommandIntent, scope: &Option<CoreScope>) -> Call {
    let call = calls.recv_timeout(WAIT).expect("expected an owner command");
    assert_eq!(call.scope, *scope);
    assert_eq!(call.intent, *intent);
    call
}

fn summary(scope: &CoreScope, records: usize, bytes: usize) -> LogExportSummary {
    let summary = LogExportSummary {
        identity: LogExportIdentity {
            session: LogSession::from_core_scope(scope.clone()).unwrap(),
            sequence: 1,
            sha256: "a".repeat(64),
        },
        records,
        bytes,
        first_record: Some(1),
        last_record: Some(records as u64),
    };
    summary.validate().unwrap();
    summary
}

fn receipt(summary: &LogExportSummary) -> LogExportReceipt {
    LogExportReceipt {
        summary: summary.clone(),
        path: "/tmp/logs-export/redacted.log".into(),
        bytes_written: summary.bytes,
    }
}

fn reply_produced(call: Call, output: CommandOutput) {
    call.reply
        .send(Ok(CommandResult::Produced {
            request_id: RequestId::new(1),
            output: Box::new(output),
        }))
        .unwrap();
}

fn reply_failure(call: Call, failure: Failure) {
    call.reply.send(Err(PortError::Rejected(failure))).unwrap();
}

fn scope_of(owner: &Owner) -> Option<CoreScope> {
    owner.snapshot.lock().unwrap().core.scope()
}

fn prepare_review(
    app: &mut Headless,
    calls: &Receiver<Call>,
    scope: &Option<CoreScope>,
    summary: &LogExportSummary,
) {
    app.press(EXPORT).unwrap();
    let call = expect_call(calls, &CommandIntent::PrepareLogExport, scope);
    app.wait_for(PREPARING).unwrap();
    reply_produced(call, CommandOutput::LogExportPrepared(summary.clone()));
    app.wait_for(REVIEW).unwrap();
}

#[test]
fn mounted_logs_export_saves_the_reviewed_snapshot() {
    let (mut app, owner, calls) = fixture(None);
    let scope = scope_of(&owner);
    let summary = summary(scope.as_ref().unwrap(), 3, 120);

    app.press(EXPORT).unwrap();
    let prepare = expect_call(&calls, &CommandIntent::PrepareLogExport, &scope);
    app.wait_for(PREPARING).unwrap();
    assert!(!app.screen().matches(SAVE).unwrap());
    assert!(!app.screen().matches(CANCEL).unwrap());
    reply_produced(prepare, CommandOutput::LogExportPrepared(summary.clone()));
    app.wait_for(REVIEW).unwrap();
    app.wait_for("text:/3 buffered records/").unwrap();
    app.wait_for("text:/120 bytes/").unwrap();
    app.wait_for(SAVE).unwrap();

    app.press(SAVE).unwrap();
    let save = expect_call(
        &calls,
        &CommandIntent::SaveLogExport {
            identity: summary.identity.clone(),
        },
        &scope,
    );
    app.wait_for(SAVING).unwrap();
    assert!(!app.screen().matches(SAVE).unwrap());
    assert!(!app.screen().matches(CANCEL).unwrap());
    reply_produced(save, CommandOutput::LogExportSaved(receipt(&summary)));
    app.wait_for("text:Redacted logs saved").unwrap();
    app.wait_for("text:/logs-export/").unwrap();
    app.wait_for(CLOSE).unwrap();
}

#[test]
fn mounted_logs_export_cancel_discards_the_prepared_export() {
    let (mut app, owner, calls) = fixture(None);
    let scope = scope_of(&owner);
    let summary = summary(scope.as_ref().unwrap(), 3, 120);
    prepare_review(&mut app, &calls, &scope, &summary);

    app.wait_for(CANCEL).unwrap();
    app.press(CANCEL).unwrap();
    let cancel = expect_call(
        &calls,
        &CommandIntent::CancelLogExport {
            identity: summary.identity.clone(),
        },
        &scope,
    );
    app.wait_for(DISCARDING).unwrap();
    assert!(!app.screen().matches(SAVE).unwrap());
    assert!(!app.screen().matches(CANCEL).unwrap());
    reply_produced(cancel, CommandOutput::Unit);
    app.wait_for_gone(TITLE, WAIT).unwrap();
    app.wait_for(EXPORT).unwrap();
    assert!(calls.try_recv().is_err());
}

#[test]
fn mounted_logs_export_failure_offers_retry_of_the_same_identity() {
    let (mut app, owner, calls) = fixture(None);
    let scope = scope_of(&owner);
    let summary = summary(scope.as_ref().unwrap(), 3, 120);
    prepare_review(&mut app, &calls, &scope, &summary);

    app.press(SAVE).unwrap();
    let failed = expect_call(
        &calls,
        &CommandIntent::SaveLogExport {
            identity: summary.identity.clone(),
        },
        &scope,
    );
    reply_failure(
        failed,
        Failure::new(ErrorCode::Network, "fixture log save refused", true),
    );
    app.wait_for("text:/Log export failed: fixture log save refused/")
        .unwrap();
    app.wait_for(RETRY).unwrap();
    app.press(RETRY).unwrap();
    let retry = expect_call(
        &calls,
        &CommandIntent::SaveLogExport {
            identity: summary.identity.clone(),
        },
        &scope,
    );
    reply_produced(retry, CommandOutput::LogExportSaved(receipt(&summary)));
    app.wait_for("text:Redacted logs saved").unwrap();
    app.wait_for(CLOSE).unwrap();
}

#[test]
fn mounted_logs_export_unsupported_failure_closes_locally() {
    let (mut app, owner, calls) = fixture(None);
    let scope = scope_of(&owner);

    app.press(EXPORT).unwrap();
    let prepare = expect_call(&calls, &CommandIntent::PrepareLogExport, &scope);
    reply_failure(
        prepare,
        Failure::unsupported("the host has no log export adapter"),
    );
    app.wait_for("text:/Log export failed: the host has no log export adapter/")
        .unwrap();
    assert!(!app.screen().matches(RETRY).unwrap());
    assert!(!app.screen().matches(SAVE).unwrap());
    app.wait_for(CANCEL).unwrap();
    app.press(CANCEL).unwrap();
    app.wait_for_gone(TITLE, WAIT).unwrap();
    assert!(calls.try_recv().is_err());
}

#[test]
fn mounted_logs_export_keeps_the_owner_snapshot_under_an_active_filter() {
    let (mut app, owner, calls) = fixture(Some("warn"));
    let scope = scope_of(&owner);
    let summary = summary(scope.as_ref().unwrap(), 3, 120);

    app.wait_for("upstream queue slow").unwrap();
    assert!(!app.screen().matches("text:DNS cache primed").unwrap());
    prepare_review(&mut app, &calls, &scope, &summary);
    app.wait_for("text:/3 buffered records/").unwrap();
    app.wait_for("text:/Viewer filters do not restrict this export/")
        .unwrap();
    app.wait_for(SAVE).unwrap();
}
