//! test-intent: behavior
//! Real, mounted NSH Overview controls; only the scoped owner is replaced.
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::core_capabilities::{
    AdapterCapabilityDecision, AdapterRevision, CoreCapabilityEntry, CoreCapabilityMatrix,
    CoreCapabilityScope, CoreCapabilitySnapshot, CoreOperation, EngineCapabilityDecision,
    HostCapabilityDecision, ProxyControlOperation,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{
    CoreIdentity, CoreInstanceId, CoreScope, CoreVersion, EngineId,
};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::routing_intent::{
    RoutingIntent, RoutingIntentSnapshot, RoutingIntentStatus,
};
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::prelude::{Size, px};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

const WAIT: Duration = Duration::from_secs(5);
const CURRENT_RULES: &str = "规则模式";
const CURRENT_GLOBAL: &str = "全局模式";
const CURRENT_DIRECT: &str = "直连模式";
const PRIVATE_DIAGNOSTIC: &str = "internal-controller-token-value";

enum Reply {
    Apply,
    Delay(Arc<Notify>),
    Reject(Failure),
    Read(RoutingIntentSnapshot),
    AckOnly,
    WrongWriteReadback,
}

type Submission = (CoreScope, CommandIntent);

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    replies: Mutex<VecDeque<Reply>>,
    submissions: Mutex<Vec<Submission>>,
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the surface bypassed the owner scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let scope = scope.expect("the surface omitted the rendered scope");
        assert_eq!(
            Some(&scope),
            self.snapshot.lock().unwrap().core.scope().as_ref()
        );
        let request_id = {
            let mut submissions = self.submissions.lock().unwrap();
            submissions.push((scope.clone(), intent.clone()));
            RequestId(submissions.len() as u64)
        };
        let reply = self
            .replies
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected command");
        let write_mode = || match &intent {
            CommandIntent::SetRoutingIntent { intent } => intent.clone(),
            _ => panic!("expected a typed routing write, received {intent:?}"),
        };
        let output = match reply {
            Reply::Apply => {
                let mode = write_mode();
                self.observe(mode.clone());
                CommandOutput::RoutingIntentApplied { observed: mode }
            }
            // Deliberately deliver the deferred receipt without changing the
            // current owner, whose identity/readback may have been replaced.
            Reply::Delay(release) => {
                release.notified().await;
                CommandOutput::RoutingIntentApplied {
                    observed: write_mode(),
                }
            }
            Reply::Reject(failure) => {
                return Ok(CommandResult::Rejected {
                    request_id,
                    failure,
                });
            }
            Reply::Read(snapshot) => {
                assert_eq!(intent, CommandIntent::GetRoutingIntent);
                CommandOutput::RoutingIntentObserved { snapshot }
            }
            Reply::AckOnly => {
                let _ = write_mode();
                return Ok(CommandResult::Completed { request_id });
            }
            Reply::WrongWriteReadback => {
                let _ = write_mode();
                CommandOutput::RoutingIntentApplied {
                    observed: RoutingIntent::BypassProxy,
                }
            }
        };
        Ok(CommandResult::Produced {
            request_id,
            output: Box::new(output),
        })
    }
}

impl Owner {
    fn scope(&self) -> CoreScope {
        self.snapshot.lock().unwrap().core.scope().unwrap()
    }

    fn observe(&self, mode: RoutingIntent) {
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.core.routing_intent = readback(mode);
        snapshot.revision += 1;
    }

    fn replace_activation(&self) {
        let mut snapshot = self.snapshot.lock().unwrap();
        // Even for the same identity and generation, the session token
        // changed. The old request cannot be rebound or rendered as applied.
        snapshot.core.session_token = Some(SessionToken::new(43));
        snapshot.core.routing_intent = readback(RoutingIntent::BypassProxy);
        snapshot.revision += 1;
    }

    fn assert_submitted(&self, expected: &[(CoreScope, CommandIntent)]) {
        assert_eq!(&*self.submissions.lock().unwrap(), expected);
    }
}

fn fixture(supported: bool, replies: Vec<Reply>) -> (Headless, Arc<Owner>) {
    let engine = EngineId::concord();
    let version = CoreVersion::new("v0.1.0").unwrap();
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("fixture"),
    );
    snapshot.core.identity = Some(CoreIdentity::new(
        engine.clone(),
        CoreInstanceId::new("fixture").unwrap(),
        Some(version.clone()),
    ));
    snapshot.core.session_token = Some(SessionToken::new(42));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 7;
    snapshot.core.failure = None;
    snapshot.core.routing_intent = readback(RoutingIntent::FollowRules);
    let matrix = CoreCapabilityMatrix::new(
        CoreCapabilityScope::new(
            engine,
            Some(version),
            HostKind::Desktop,
            AdapterRevision::new(1),
        ),
        [
            ProxyControlOperation::GetRoutingIntent,
            ProxyControlOperation::SetRoutingIntent,
        ]
        .into_iter()
        .map(|operation| {
            let decision = if supported {
                EngineCapabilityDecision::Supported
            } else {
                EngineCapabilityDecision::Unsupported {
                    reason: "adapter evidence absent".into(),
                }
            };
            CoreCapabilityEntry::new(
                CoreOperation::ProxyControl(operation),
                decision,
                HostCapabilityDecision::Supported,
                AdapterCapabilityDecision::Supported,
            )
        })
        .collect(),
    )
    .unwrap();
    snapshot.core_capability_snapshot =
        PageData::ready(CoreCapabilitySnapshot::from_matrix(&matrix));
    let owner = Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        replies: Mutex::new(replies.into()),
        submissions: Mutex::new(Vec::new()),
    });
    queue_host(owner.clone());
    let mut app = Headless::start(EngineConfig::new(Root::of::<infiltrator_nsh::App>())).unwrap();
    wait_current(&mut app, CURRENT_RULES);
    (app, owner)
}

/// The routing card's current-mode readout: its `routing-current` node
/// publishes only the mode word (the card title is a separate fact), so
/// the current mode is read there rather than from a glued composite.
fn current_mode(app: &Headless) -> String {
    app.screen()
        .accessibility(Some("id:routing-current"))
        .ok()
        .flatten()
        .map(|node| node.name)
        .unwrap_or_default()
}

fn wait_current(app: &mut Headless, mode: &str) {
    app.wait_until(&format!("routing current mode is {mode}"), WAIT, |screen| {
        screen
            .accessibility(Some("id:routing-current"))
            .ok()
            .flatten()
            .is_some_and(|node| node.name == mode)
    })
    .unwrap();
}

fn readback(intent: RoutingIntent) -> RoutingIntentSnapshot {
    RoutingIntentSnapshot {
        current: Some(intent),
        status: RoutingIntentStatus::Ready,
        failure: None,
    }
}

fn desired() -> CommandIntent {
    CommandIntent::SetRoutingIntent {
        intent: RoutingIntent::RouteAllThroughProxy,
    }
}

fn review(app: &mut Headless) {
    app.press("id:routing-mode-global").unwrap();
    app.wait_for("切换路由意图").unwrap();
    app.wait_for("全局模式").unwrap();
}

fn request_write(app: &mut Headless) {
    review(app);
    app.press("id:routing-confirm").unwrap();
}

fn current_rules(app: &mut Headless) {
    wait_current(app, CURRENT_RULES);
    assert_ne!(current_mode(app), CURRENT_GLOBAL);
}

fn authentication_failure() -> Failure {
    Failure::new(ErrorCode::Authentication, PRIVATE_DIAGNOSTIC, true)
}

fn request_rejected_read(app: &mut Headless) {
    app.press("id:routing-refresh").unwrap();
    app.wait_for("无法读取流量路由意图：核心控制令牌被拒绝")
        .unwrap();
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|line| line.contains(PRIVATE_DIAGNOSTIC))
    );
}

#[test]
fn shell_routing_intent_control_success() {
    let (mut app, owner) = fixture(true, vec![Reply::Apply]);
    review(&mut app);
    current_rules(&mut app);
    owner.assert_submitted(&[]);
    app.press("id:routing-confirm").unwrap();
    wait_current(&mut app, CURRENT_GLOBAL);
    app.wait_for_gone("id:routing-review", WAIT).unwrap();
    owner.assert_submitted(&[(owner.scope(), desired())]);
}

#[test]
fn shell_routing_intent_control_error() {
    let (mut app, owner) = fixture(true, vec![Reply::WrongWriteReadback, Reply::AckOnly]);
    request_write(&mut app);
    app.wait_for("id:routing-error").unwrap();
    current_rules(&mut app);
    app.press("id:routing-dismiss").unwrap();

    request_write(&mut app);
    app.wait_for("id:routing-error").unwrap();
    current_rules(&mut app);
    owner.assert_submitted(&[(owner.scope(), desired()), (owner.scope(), desired())]);
}

#[test]
fn shell_routing_intent_control_retry() {
    let failure = Failure::new(ErrorCode::Network, "fixture temporary refusal", true);
    let (mut app, owner) = fixture(true, vec![Reply::Reject(failure), Reply::Apply]);
    request_write(&mut app);
    app.wait_for("切换到全局模式失败：fixture temporary refusal")
        .unwrap();
    current_rules(&mut app);
    app.press("id:routing-retry").unwrap();
    wait_current(&mut app, CURRENT_GLOBAL);
    app.wait_for_gone("id:routing-error", WAIT).unwrap();
    owner.assert_submitted(&[(owner.scope(), desired()), (owner.scope(), desired())]);
}

#[test]
fn shell_routing_intent_control_close() {
    let (mut app, owner) = fixture(true, vec![]);
    review(&mut app);
    app.press("id:routing-cancel").unwrap();
    app.wait_for_gone("id:routing-confirm", WAIT).unwrap();
    owner.assert_submitted(&[]);
    current_rules(&mut app);
}

#[test]
fn shell_routing_intent_control_stale() {
    let (mut app, owner) = fixture(true, vec![]);
    review(&mut app);
    owner.replace_activation();
    app.wait_for("id:routing-stale").unwrap();
    wait_current(&mut app, CURRENT_DIRECT);
    assert!(!app.screen().matches("id:routing-confirm").unwrap());
    app.press("id:routing-dismiss").unwrap();
    app.wait_for_gone("id:routing-stale", WAIT).unwrap();
    owner.assert_submitted(&[]);
}

#[test]
fn shell_routing_intent_control_late_receipt_is_not_rebound_to_new_scope() {
    let released = Arc::new(Notify::new());
    let (mut app, owner) = fixture(true, vec![Reply::Delay(released.clone())]);
    let old_scope = owner.scope();
    request_write(&mut app);
    app.wait_for("id:routing-pending").unwrap();
    app.wait_until("the old owner received the request", WAIT, |_| {
        !owner.submissions.lock().unwrap().is_empty()
    })
    .unwrap();
    owner.replace_activation();
    wait_current(&mut app, CURRENT_DIRECT);
    released.notify_one();
    app.wait_for("id:routing-stale").unwrap();
    assert_ne!(current_mode(&app), CURRENT_GLOBAL);
    owner.assert_submitted(&[(old_scope, desired())]);
}

#[test]
fn shell_routing_intent_control_refresh() {
    let (mut app, owner) = fixture(
        true,
        vec![Reply::Read(readback(RoutingIntent::BypassProxy))],
    );
    // Only the direct, typed Get receipt knows this mode until the next
    // owner sample. A generic snapshot refresh cannot pass this test.
    app.press("id:routing-refresh").unwrap();
    wait_current(&mut app, CURRENT_DIRECT);
    owner.assert_submitted(&[(owner.scope(), CommandIntent::GetRoutingIntent)]);
    owner.observe(RoutingIntent::RouteAllThroughProxy);
    wait_current(&mut app, CURRENT_GLOBAL);
}

#[test]
fn shell_routing_intent_control_pending() {
    let released = Arc::new(Notify::new());
    let (mut app, owner) = fixture(true, vec![Reply::Delay(released.clone())]);
    request_write(&mut app);
    app.wait_for("正在更新流量路由").unwrap();
    assert!(!app.screen().matches("id:routing-confirm").unwrap());
    assert_ne!(current_mode(&app), CURRENT_GLOBAL);
    // Attempting another gesture while pending must not submit again.
    let _ = app.press("id:routing-mode-direct");
    let _ = app.press("id:routing-refresh");
    released.notify_one();
    wait_current(&mut app, CURRENT_GLOBAL);
    app.wait_for_gone("id:routing-pending", WAIT).unwrap();
    owner.assert_submitted(&[(owner.scope(), desired())]);
}

#[test]
fn shell_routing_intent_control_unsupported() {
    let (mut app, owner) = fixture(false, vec![]);
    app.wait_for("当前核心不支持流量路由意图").unwrap();
    let _ = app.press("id:routing-mode-global");
    let _ = app.press("id:routing-refresh");
    assert!(!app.screen().matches("id:routing-review").unwrap());
    owner.assert_submitted(&[]);
}

#[test]
fn shell_routing_intent_control_guide() {
    let (mut app, owner) = fixture(true, vec![]);
    app.set_viewport(Size {
        width: px(500.),
        height: px(790.),
    })
    .unwrap();
    review(&mut app);
    app.press("id:routing-settings").unwrap();
    app.wait_for("外部控制器与核心").unwrap();
    owner.assert_submitted(&[]);
}

#[test]
fn shell_routing_intent_authentication_error() {
    let failure = RoutingIntentSnapshot {
        current: None,
        status: RoutingIntentStatus::Failed,
        failure: Some(authentication_failure()),
    };
    let (mut app, owner) = fixture(true, vec![Reply::Read(failure)]);
    request_rejected_read(&mut app);
    assert!(!app.screen().matches("id:routing-retry").unwrap());
    assert_ne!(current_mode(&app), CURRENT_GLOBAL);
    owner.assert_submitted(&[(owner.scope(), CommandIntent::GetRoutingIntent)]);
}

#[test]
fn shell_routing_intent_authentication_guide() {
    let (mut app, owner) = fixture(true, vec![Reply::Reject(authentication_failure())]);
    request_rejected_read(&mut app);
    app.press("id:routing-settings").unwrap();
    app.wait_for("外部控制器与核心").unwrap();
    owner.assert_submitted(&[(owner.scope(), CommandIntent::GetRoutingIntent)]);
}

#[test]
fn shell_routing_intent_authentication_close() {
    let (mut app, owner) = fixture(true, vec![Reply::Reject(authentication_failure())]);
    request_rejected_read(&mut app);
    app.press("id:routing-dismiss").unwrap();
    app.wait_for_gone("id:routing-error", WAIT).unwrap();
    app.wait_for_gone("id:routing-settings", WAIT).unwrap();
    owner.assert_submitted(&[(owner.scope(), CommandIntent::GetRoutingIntent)]);
}
