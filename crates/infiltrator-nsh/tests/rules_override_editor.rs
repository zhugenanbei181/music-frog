//! test-intent: behavior
//! Drive the mounted NSH Rules tracer's reverse-apply override editor against
//! a synthetic owner: prepare the shared confirmation, cancel it without a
//! write, or apply the exact typed request and read the owner's terminal.
//! No network, packets or real profile files are touched.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::rule_source::RuleSourceIdentity;
use infiltrator_contract::rule_tracer::{
    RuleTraceRuntimeMode, RuleTracerSnapshot, RuleTracerStatus, TrafficContextSnapshot,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{RulesPageSnapshot, SurfaceSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const RULES_NAV: &str = "id:shell-side-rules";
const TRACER_TAB: &str = "id:rules-tab-tracer";
const TRACER_VIEWPORT: &str = "id:rules-tracer-viewport";
const HEADLINE: &str = "text:/Matched rule #42: DOMAIN-SUFFIX,github\\.com,PROXY → PROXY/";
const PREPARE: &str = "role:button[Reverse-apply outbound (edit this rule)]";
const CONFIRM_TITLE: &str = "text:Apply this rule override?";
const APPLY: &str = "role:button[Apply confirmed override]";
const CANCEL: &str = "role:button[Cancel]";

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
        panic!("the override editor must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push((scope, intent));
        let rejection = match &*self.reply.lock().unwrap() {
            Reply::Accept => None,
            Reply::Reject(failure) => Some(failure.clone()),
        };
        if let Some(failure) = rejection {
            return Err(PortError::Rejected(failure));
        }
        Ok(CommandResult::Completed {
            request_id: RequestId(1),
        })
    }
}

/// The owner's published report: the shared demo chain carries one concrete
/// non-fallback hit whose rule can be reverse-applied with the suggested
/// outbound target.
fn report() -> RuleTracerSnapshot {
    let mut report = RuleTracerSnapshot::demo_fixture();
    report.generation = 1;
    report.revision = 7;
    report.status = RuleTracerStatus::Ready;
    report.runtime_mode = RuleTraceRuntimeMode::Offline;
    report.active_query = "github.com".to_owned();
    report.simulated_context = TrafficContextSnapshot {
        domain: Some("github.com".to_owned()),
        ..Default::default()
    };
    report.source = Some(RuleSourceIdentity {
        profile: "rules-fixture.yaml".into(),
        document_hash: "owner-source".into(),
    });
    report.suggested_override_target = Some("DIRECT".into());
    report.can_reverse_apply = true;
    report.presets = Vec::new();
    report
}

fn fixture(reply: Reply) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic override editor owner"),
    );
    snapshot.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("rules-override-editor").unwrap(),
        None,
    ));
    snapshot.core.session_token = Some(SessionToken::new(1));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.failure = None;
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.pages.rules = PageData::ready(RulesPageSnapshot {
        document: None,
        total_rules: 0,
        default_action: "DIRECT".into(),
        providers: Vec::new(),
        rules: Vec::new(),
        tracer: report(),
        mrs_acceleration: Default::default(),
        hit_audit: None,
        rule_publish_limit: 0,
        provider_cache: Default::default(),
        etag_support: Default::default(),
        json_documents: Vec::new(),
    });
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        reply: Mutex::new(reply),
        submitted: Mutex::new(Vec::new()),
    })
}

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.viewport = Size {
        width: px(1180.),
        height: px(1200.),
    };
    Headless::start(config).unwrap()
}

fn reveal_in_scroll(app: &mut Headless, selector: &str) {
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
        panic!("{selector} is not inside the real tracer scroll view");
    };
    let (scroll, viewport, center) = actual_layout(app.screen());
    if !viewport.contains(&center) {
        app.scroll(&format!("view:{scroll}"), center.y - viewport.center().y)
            .unwrap();
    }
    let (_, viewport, center) = actual_layout(app.screen());
    assert!(
        viewport.contains(&center),
        "{selector} center {center:?} is still outside tracer viewport {viewport:?}"
    );
}

/// Open the tracer tab with the owner's report already published, then press
/// the reverse-apply prepare control so the shared confirmation row is shown.
fn open_confirmation(app: &mut Headless) {
    app.wait_for(RULES_NAV).unwrap();
    app.press(RULES_NAV).unwrap();
    app.wait_for(TRACER_TAB).unwrap();
    app.press(TRACER_TAB).unwrap();
    app.wait_for(TRACER_VIEWPORT).unwrap();
    app.wait_for(HEADLINE).unwrap();
    reveal_in_scroll(app, PREPARE);
    app.press(PREPARE).unwrap();
    app.wait_for(CONFIRM_TITLE).unwrap();
}

#[test]
fn mounted_override_confirmation_applies_the_typed_request_to_the_owner() {
    let owner = fixture(Reply::Accept);
    let expected_scope = owner.snapshot.lock().unwrap().core.scope().unwrap();
    let mut app = start(owner.clone());
    open_confirmation(&mut app);
    app.wait_for("text:/Profile: rules-fixture\\.yaml/")
        .unwrap();
    app.wait_for("text:/New outbound: DIRECT/").unwrap();
    reveal_in_scroll(&mut app, APPLY);
    app.press(APPLY).unwrap();
    app.wait_until("the owner received the override", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    let (scope, intent) = owner.submitted.lock().unwrap()[0].clone();
    assert_eq!(scope, Some(expected_scope));
    let CommandIntent::ApplyTracerRuleOverride { request } = intent else {
        panic!("expected a typed tracer override, received {intent:?}");
    };
    assert_eq!(request.rule_index, 41);
    assert_eq!(request.new_target, "DIRECT");
    assert_eq!(request.expected_rule, "DOMAIN-SUFFIX,github.com,PROXY");
    assert_eq!(request.expected_source.profile, "rules-fixture.yaml");
    assert_eq!(request.expected_source.document_hash, "owner-source");
    assert_eq!(request.rule_table, None);
    app.wait_for_gone(CONFIRM_TITLE, WAIT).unwrap();
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}

#[test]
fn mounted_override_cancel_closes_the_confirmation_without_a_write() {
    let owner = fixture(Reply::Accept);
    let mut app = start(owner.clone());
    open_confirmation(&mut app);
    reveal_in_scroll(&mut app, CANCEL);
    app.press(CANCEL).unwrap();
    app.wait_for_gone(CONFIRM_TITLE, WAIT).unwrap();
    assert_eq!(owner.submitted.lock().unwrap().len(), 0);
    // The prepare control is still offered after cancelling the confirmation.
    app.wait_for(PREPARE).unwrap();
}

#[test]
fn override_owner_refusal_reaches_the_confirmation_and_keeps_it_retryable() {
    let owner = fixture(Reply::Reject(Failure::new(
        ErrorCode::NotReady,
        "fixture override rejected",
        true,
    )));
    let mut app = start(owner.clone());
    open_confirmation(&mut app);
    reveal_in_scroll(&mut app, APPLY);
    app.press(APPLY).unwrap();
    app.wait_until("the owner received the override", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    app.wait_for("text:fixture override rejected").unwrap();
    // The failed confirmation stays open so Apply retries the same request.
    assert!(app.screen().matches(CONFIRM_TITLE).unwrap());
    reveal_in_scroll(&mut app, APPLY);
    app.press(APPLY).unwrap();
    app.wait_until("the owner received the retry", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 2
    })
    .unwrap();
    let calls = owner.submitted.lock().unwrap();
    assert_eq!(calls[0].1, calls[1].1);
}
