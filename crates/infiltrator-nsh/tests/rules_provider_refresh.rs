//! test-intent: behavior
//! One provider, a fake owner, and delayed state/readbacks. No real provider
//! or network configuration is started by this test.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::core_capabilities::{
    AdapterCapabilityDecision, AdapterRevision, CoreCapabilityEntry, CoreCapabilityMatrix,
    CoreCapabilityScope, CoreCapabilitySnapshot, CoreOperation, EngineCapabilityDecision,
    HostCapabilityDecision, ProviderOperation,
};
use infiltrator_contract::rule_provider_runtime::{RuleProviderId, RuleProviderRevision};
use infiltrator_contract::rule_provider_snapshot::{
    RuleProviderControllerReference, RuleProviderSnapshot,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{RulesPageSnapshot, SurfaceSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{
    CoreIdentity, CoreInstanceId, CoreScope, CoreVersion, EngineId,
};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::{PageData, PageStatus};
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use tokio::sync::oneshot;

const WAIT: Duration = Duration::from_secs(5);
const LIST: &str = "id:rules-tab-list";
const PROVIDERS: &str = "id:rules-tab-providers";
const BULK: &str = "id:rules-provider-refresh";
const WEST: &str = "id:rules-provider-one-west";
const WEST_REVIEW: &str = "id:rules-provider-one-west-confirm";
const WEST_CANCEL: &str = "id:rules-provider-one-west-cancel";
const WEST_RETRY: &str = "id:rules-provider-one-west-retry";
const WEST_STATUS: &str = "id:rules-provider-one-west-status";
const EAST: &str = "id:rules-provider-one-east";
const EAST_REVIEW: &str = "id:rules-provider-one-east-confirm";
const EAST_STATUS: &str = "id:rules-provider-one-east-status";

struct Call {
    scope: Option<CoreScope>,
    reference: RuleProviderControllerReference,
    reply: oneshot::Sender<CommandResult>,
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    received: mpsc::Sender<Call>,
}

impl Owner {
    fn observe(&self, update: impl FnOnce(&mut SurfaceSnapshot)) {
        let mut snapshot = self.snapshot.lock().unwrap();
        update(&mut snapshot);
        snapshot.revision += 1;
    }
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("provider refresh bypassed its rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let CommandIntent::RefreshRuleProvider { reference } = intent else {
            panic!("single-provider user action dispatched {intent:?}");
        };
        let (reply, received) = oneshot::channel();
        self.received
            .send(Call {
                scope,
                reference,
                reply,
            })
            .ok()
            .unwrap();
        received.await.map_err(|e| PortError::Failed(e.to_string()))
    }
}

fn reference(name: &str, revision: u64) -> RuleProviderControllerReference {
    RuleProviderControllerReference {
        id: RuleProviderId::new(EngineId::mihomo(), name).unwrap(),
        inventory_revision: RuleProviderRevision::new(revision).unwrap(),
    }
}

fn provider(
    name: &str,
    revision: u64,
    updated_at: &str,
    rule_count: usize,
) -> RuleProviderSnapshot {
    RuleProviderSnapshot {
        name: name.into(),
        provider_type: "Rule".into(),
        behavior: "domain".into(),
        vehicle_type: "File".into(),
        updated_at: updated_at.into(),
        rule_count,
        controller: (name != "local-only").then(|| reference(name, revision)),
        source_url: None,
        refresh_interval_secs: None,
        cache_fingerprint: None,
    }
}

fn page(revision: u64, east: &str, west: &str, west_count: usize) -> RulesPageSnapshot {
    RulesPageSnapshot {
        document: None,
        total_rules: 0,
        default_action: "DIRECT".into(),
        providers: vec![
            provider("east", revision, east, 3),
            provider("west", revision, west, west_count),
            provider("local-only", revision, "no live controller", 1),
        ],
        rules: Vec::new(),
        tracer: Default::default(),
        mrs_acceleration: Default::default(),
        hit_audit: None,
        rule_publish_limit: 0,
        provider_cache: Default::default(),
        etag_support: Default::default(),
        json_documents: Vec::new(),
    }
}

fn fixture() -> (Arc<Owner>, CoreScope, mpsc::Receiver<Call>) {
    let host = HostKind::Desktop;
    let mut s = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        host,
        Failure::unsupported("synthetic provider owner"),
    );
    let version = CoreVersion::new("1.19.12").unwrap();
    s.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("rules-provider-owner-fixture").unwrap(),
        Some(version.clone()),
    ));
    s.core.lifecycle = CoreLifecycle::Running;
    s.core.session_token = Some(SessionToken::new(41));
    s.core.generation = 3;
    s.pages.rules = PageData::ready(page(1, "east before", "west before", 4));
    let matrix = CoreCapabilityMatrix::new(
        CoreCapabilityScope::new(
            EngineId::mihomo(),
            Some(version),
            host,
            AdapterRevision::new(1),
        ),
        [ProviderOperation::ListRule, ProviderOperation::UpdateRule]
            .into_iter()
            .map(|operation| {
                CoreCapabilityEntry::new(
                    CoreOperation::Provider(operation),
                    EngineCapabilityDecision::Supported,
                    HostCapabilityDecision::Supported,
                    AdapterCapabilityDecision::Supported,
                )
            })
            .collect(),
    )
    .unwrap();
    s.core_capability_snapshot = PageData::ready(CoreCapabilitySnapshot::from_matrix(&matrix));
    let scope = s.core.scope().unwrap();
    let (received, calls) = mpsc::channel();
    (
        Arc::new(Owner {
            snapshot: Mutex::new(s),
            received,
        }),
        scope,
        calls,
    )
}

fn press(app: &mut Headless, selector: &str) {
    app.wait_for_within(selector, WAIT).unwrap();
    app.press(selector).unwrap();
}

fn status(app: &mut Headless, selector: &str, line: &str) {
    app.wait_until(line, WAIT, |screen| {
        screen
            .accessibility(Some(selector))
            .ok()
            .flatten()
            .is_some_and(|selected| selected.name.contains(line))
    })
    .unwrap();
}

/// The provider row's two facts are separate text nodes: the update line
/// and the rule count are each waited for on their own.
fn provider_line(app: &mut Headless, updated: &str, count: usize) {
    app.wait_for(&format!("text:更新: {updated}")).unwrap();
    app.wait_for(&format!("text:{count}")).unwrap();
}

fn completed(id: u64) -> CommandResult {
    CommandResult::Completed {
        request_id: RequestId::new(id),
    }
}

fn call(calls: &mpsc::Receiver<Call>, scope: &CoreScope, name: &str, rev: u64) -> Call {
    let call = calls
        .recv_timeout(WAIT)
        .expect("one typed provider command");
    assert_eq!(call.scope.as_ref(), Some(scope));
    assert_eq!(call.reference, reference(name, rev));
    call
}

#[test]
fn mounted_rule_provider_selects_one_retries_fenced_and_waits_for_owner_readback() {
    let (owner, old, calls) = fixture();
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.viewport = Size {
        width: px(1120.),
        height: px(860.),
    };
    let mut app = Headless::start(config).unwrap();
    press(&mut app, "id:shell-side-rules");
    press(&mut app, PROVIDERS);
    press(&mut app, WEST);
    app.wait_until("a review before any provider command", WAIT, |screen| {
        if let Ok(call) = calls.try_recv() {
            panic!(
                "provider {} was sent before confirmation",
                call.reference.id.name()
            );
        }
        screen.matches(WEST_REVIEW).unwrap()
    })
    .unwrap();
    status(&mut app, WEST_STATUS, "从当前内核刷新以下规则集：west");
    assert!(
        !app.screen()
            .matches("id:rules-provider-one-local-only")
            .unwrap()
    );
    assert!(calls.try_recv().is_err(), "review sends no update");
    owner.observe(|s| s.pages.rules = PageData::ready(page(2, "east before", "west before", 4)));
    status(&mut app, WEST_STATUS, "规则集清单已变化");
    assert!(app.press(WEST_REVIEW).is_err());
    press(&mut app, WEST_CANCEL);
    assert!(calls.try_recv().is_err());

    press(&mut app, WEST);
    press(&mut app, WEST_REVIEW);
    let rejected = call(&calls, &old, "west", 2);
    press(&mut app, LIST);
    press(&mut app, PROVIDERS);
    assert!(app.press(WEST).is_err());
    assert!(app.press(EAST).is_err());
    assert!(app.press(BULK).is_err());
    assert!(calls.try_recv().is_err());
    rejected
        .reply
        .send(CommandResult::Rejected {
            request_id: RequestId::new(1),
            failure: Failure::new(ErrorCode::Network, "fixture provider offline", true),
        })
        .unwrap();
    status(&mut app, WEST_STATUS, "fixture provider offline");
    provider_line(&mut app, "west before", 4);
    press(&mut app, WEST_RETRY);
    let retry = call(&calls, &old, "west", 2);
    owner.observe(|s| s.pages.rules.status = PageStatus::Loading);
    retry.reply.send(completed(2)).unwrap();
    status(&mut app, WEST_STATUS, "等待宿主状态回读");
    assert!(!app.screen().shows("内核已完成规则集刷新。"));
    owner.observe(|s| {
        s.pages.rules = PageData::ready(page(3, "east before", "west owner readback", 7))
    });
    status(&mut app, WEST_STATUS, "内核已完成规则集刷新");
    provider_line(&mut app, "west owner readback", 7);

    press(&mut app, EAST);
    press(&mut app, EAST_REVIEW);
    let late = call(&calls, &old, "east", 3);
    owner.observe(|s| {
        s.core.session_token = Some(SessionToken::new(42));
        s.pages.rules = PageData::ready(page(3, "new activation", "west owner readback", 7));
    });
    let new = owner.snapshot.lock().unwrap().core.scope().unwrap();
    assert_ne!(old, new);
    provider_line(&mut app, "new activation", 3);
    press(&mut app, EAST);
    late.reply.send(completed(3)).unwrap();
    status(&mut app, EAST_STATUS, "从当前内核刷新以下规则集：east");
    press(&mut app, EAST_REVIEW);
    let current = call(&calls, &new, "east", 3);
    current.reply.send(completed(4)).unwrap();
    status(&mut app, EAST_STATUS, "等待宿主状态回读");
    // A provider may legitimately report unchanged facts; a later Ready
    // snapshot explicitly publishes them instead of inventing a new revision.
    owner.observe(|_| {});
    status(&mut app, EAST_STATUS, "内核已完成规则集刷新");
    assert!(calls.try_recv().is_err());
}
