//! test-intent: behavior
//! Drive the mounted NSH Runtime rollback confirmation through the Overview
//! runtime entry. Only a synthetic owner: no core process, no binary install.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::core_capabilities::{
    AdapterCapabilityDecision, AdapterRevision, CoreCapabilityEntry, CoreCapabilityMatrix,
    CoreCapabilityScope, CoreCapabilitySnapshot, CoreOperation, EngineCapabilityDecision,
    HostCapabilityDecision, VersionOperation,
};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::version::{
    CoreArtifactVerification, CoreRollbackSnapshot, CoreVersionSnapshot,
};
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{
    CoreIdentity, CoreInstanceId, CoreScope, CoreVersion, EngineId,
};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{px, size};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const OPEN_RUNTIME: &str = "id:workspace-open-runtime";
const ROLLBACK: &str = "id:runtime-rollback";
const CONFIRM: &str = "id:runtime-confirm";
const CHECK: &str = "id:runtime-check";
const ARMED: &str = "1.19.12 → 1.19.10";

enum Reply {
    Accept,
    Reject(Failure),
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    reply: Mutex<Reply>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the surface must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push((scope, intent.clone()));
        let rejection = match &*self.reply.lock().unwrap() {
            Reply::Accept => None,
            Reply::Reject(failure) => Some(failure.clone()),
        };
        if let Some(failure) = rejection {
            return Err(PortError::Rejected(failure));
        }
        if intent == CommandIntent::RollbackCore {
            let mut snapshot = self.snapshot.lock().unwrap();
            if let Some(identity) = snapshot.core.identity.as_mut() {
                identity.version = Some(CoreVersion::new("1.19.10").unwrap());
            }
            snapshot.core.core_version = Some("1.19.10".to_owned());
            snapshot.versions.rollback.current = Some("1.19.10".to_owned());
            snapshot.versions.rollback.target = None;
            snapshot.versions.revision += 1;
            snapshot.revision += 1;
        }
        Ok(CommandResult::Completed {
            request_id: RequestId(1),
        })
    }
}

fn capability(operation: VersionOperation) -> CoreCapabilityEntry {
    CoreCapabilityEntry::new(
        CoreOperation::Version(operation),
        EngineCapabilityDecision::Supported,
        HostCapabilityDecision::Supported,
        AdapterCapabilityDecision::Supported,
    )
}

fn runtime_snapshot() -> SurfaceSnapshot {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic runtime owner"),
    );
    snapshot.failure = None;
    snapshot.core.failure = None;
    let engine = EngineId::mihomo();
    let version = CoreVersion::new("1.19.12").unwrap();
    snapshot.core.identity = Some(CoreIdentity::new(
        engine.clone(),
        CoreInstanceId::new("runtime-rollback").unwrap(),
        Some(version.clone()),
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 12;
    snapshot.core.session_token = Some(SessionToken::new(3));
    snapshot.core.core_version = Some("1.19.12".to_owned());
    snapshot.language_settings.preference = Some(LanguagePreference::SimplifiedChinese);
    snapshot.versions = CoreVersionSnapshot {
        engine_id: engine.clone(),
        revision: 7,
        channels: Vec::new(),
        channel_failure: None,
        verification: CoreArtifactVerification::Unknown,
        rollback: CoreRollbackSnapshot {
            engine_id: engine.clone(),
            current: Some("1.19.12".to_owned()),
            target: Some("1.19.10".to_owned()),
            history: vec!["1.19.10".to_owned()],
        },
    };
    let scope = CoreCapabilityScope::new(
        engine,
        Some(version),
        HostKind::Desktop,
        AdapterRevision::new(1),
    );
    let matrix = CoreCapabilityMatrix::new(
        scope,
        vec![
            capability(VersionOperation::Inspect),
            capability(VersionOperation::Rollback),
        ],
    )
    .unwrap();
    snapshot.core_capability_snapshot =
        PageData::ready(CoreCapabilitySnapshot::from_matrix(&matrix));
    snapshot
}

fn owner(snapshot: SurfaceSnapshot, reply: Reply) -> Arc<Owner> {
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        reply: Mutex::new(reply),
        submitted: Mutex::new(Vec::new()),
    })
}

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
    config.viewport = size(px(1180.0), px(780.0));
    Headless::start(config).unwrap()
}

fn open_runtime(app: &mut Headless) {
    app.wait_for(OPEN_RUNTIME).unwrap();
    app.press(OPEN_RUNTIME).unwrap();
    app.wait_for(ROLLBACK).unwrap();
}

#[test]
fn rollback_arms_confirms_once_and_reads_the_owner_activation() {
    let snapshot = runtime_snapshot();
    let expected_scope = snapshot.core.scope().unwrap();
    let owner = owner(snapshot, Reply::Accept);
    let mut app = start(owner.clone());
    open_runtime(&mut app);
    app.wait_for("可回滚至 1.19.10").unwrap();
    app.wait_for("mihomo\n内核版本 1.19.12").unwrap();
    assert!(!app.screen().enabled(CONFIRM).unwrap());
    app.press(ROLLBACK).unwrap();
    app.wait_for(ARMED).unwrap();
    assert!(app.screen().enabled(CONFIRM).unwrap());
    app.press(CONFIRM).unwrap();
    app.wait_until("the owner received the rollback", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    let (scope, intent) = owner.submitted.lock().unwrap()[0].clone();
    assert_eq!(scope, Some(expected_scope));
    assert_eq!(intent, CommandIntent::RollbackCore);
    app.wait_for("mihomo\n内核版本 1.19.10").unwrap();
    app.wait_for("没有可回滚的本地内核").unwrap();
    assert!(!app.screen().enabled(CONFIRM).unwrap());
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}

#[test]
fn rollback_cancel_closes_the_confirmation_without_a_command() {
    let owner = owner(runtime_snapshot(), Reply::Accept);
    let mut app = start(owner.clone());
    open_runtime(&mut app);
    app.press(ROLLBACK).unwrap();
    app.wait_for(ARMED).unwrap();
    assert!(app.screen().enabled(CONFIRM).unwrap());
    app.press("role:button[取消]").unwrap();
    app.wait_for_gone(ARMED, WAIT).unwrap();
    assert!(!app.screen().enabled(CONFIRM).unwrap());
    app.wait(Duration::from_millis(150)).unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn rollback_refusal_reaches_the_notice_and_keeps_the_candidate() {
    let snapshot = runtime_snapshot();
    let expected_scope = snapshot.core.scope().unwrap();
    let owner = owner(
        snapshot,
        Reply::Reject(Failure::new(
            ErrorCode::Permission,
            "rollback is not permitted",
            false,
        )),
    );
    let mut app = start(owner.clone());
    open_runtime(&mut app);
    app.press(ROLLBACK).unwrap();
    app.wait_for(ARMED).unwrap();
    app.press(CONFIRM).unwrap();
    app.wait_until("the owner refused the rollback", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    let (scope, intent) = owner.submitted.lock().unwrap()[0].clone();
    assert_eq!(scope, Some(expected_scope));
    assert_eq!(intent, CommandIntent::RollbackCore);
    app.wait_for("text:/rollback is not permitted/").unwrap();
    app.wait_for("mihomo\n内核版本 1.19.12").unwrap();
    app.wait_for("可回滚至 1.19.10").unwrap();
    app.wait_until("the rollback control is available again", WAIT, |screen| {
        screen.enabled(ROLLBACK).unwrap_or(false)
    })
    .unwrap();
    assert!(!app.screen().enabled(CONFIRM).unwrap());
    app.wait_for_gone(ARMED, WAIT).unwrap();
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}

#[test]
fn check_updates_dispatches_the_typed_command_with_the_rendered_scope() {
    let snapshot = runtime_snapshot();
    let expected_scope = snapshot.core.scope().unwrap();
    let owner = owner(snapshot, Reply::Accept);
    let mut app = start(owner.clone());
    open_runtime(&mut app);
    assert!(app.screen().enabled(CHECK).unwrap());
    app.press(CHECK).unwrap();
    app.wait_until("the owner received the update check", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    let (scope, intent) = owner.submitted.lock().unwrap()[0].clone();
    assert_eq!(scope, Some(expected_scope));
    assert_eq!(intent, CommandIntent::CheckUpdates);
    app.wait_until(
        "the update check control is available again",
        WAIT,
        |screen| screen.enabled(CHECK).unwrap_or(false),
    )
    .unwrap();
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}

#[test]
fn check_updates_refusal_reaches_the_notice_and_keeps_the_runtime_readback() {
    let owner = owner(
        runtime_snapshot(),
        Reply::Reject(Failure::new(
            ErrorCode::Permission,
            "update check refused",
            false,
        )),
    );
    let mut app = start(owner.clone());
    open_runtime(&mut app);
    app.press(CHECK).unwrap();
    app.wait_until("the owner refused the update check", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap()[0].1,
        CommandIntent::CheckUpdates
    );
    app.wait_for("text:/update check refused/").unwrap();
    app.wait_for("mihomo\n内核版本 1.19.12").unwrap();
    app.wait_for("可回滚至 1.19.10").unwrap();
    app.wait_until(
        "the update check control is available again",
        WAIT,
        |screen| screen.enabled(CHECK).unwrap_or(false),
    )
    .unwrap();
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}

#[test]
fn check_updates_is_disabled_without_the_inspect_capability() {
    let mut snapshot = runtime_snapshot();
    snapshot.core_capability_snapshot = PageData::unavailable(Failure::unsupported(
        "no capability matrix for this fixture",
    ));
    let owner = owner(snapshot, Reply::Accept);
    let mut app = start(owner.clone());
    open_runtime(&mut app);
    assert!(!app.screen().enabled(CHECK).unwrap());
    assert!(app.press(CHECK).is_err());
    app.wait(Duration::from_millis(150)).unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());
}
