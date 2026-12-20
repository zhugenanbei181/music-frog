//! test-intent: behavior
//! Drive the mounted NSH Rules tracer tab against a synthetic owner: type a
//! query, submit the typed trace intent, and read the owner's published
//! decision chain or typed refusal. No network, packets or real profile files.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::rule_source::RuleSourceIdentity;
use infiltrator_contract::rule_trace_run::{RuleTraceExecution, RuleTraceOperation};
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
use nsh_core::ViewKind;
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
const LIST_TAB: &str = "id:rules-tab-list";
const TRACER_VIEWPORT: &str = "id:rules-tracer-viewport";
const TRACER_TITLE: &str = "text:Visual Rule Tracer Sandbox";
const RUN: &str = "role:button[Trace Route]";
const NOTICE: &str =
    "text:Local rule simulation; no packets were sent and sniffing was not observed.";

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
        panic!("the tracer must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push((scope, intent.clone()));
        let CommandIntent::SimulateRuleTrace { operation, request } = &intent else {
            panic!("expected a typed rule trace, received {intent:?}");
        };
        let rejection = match &*self.reply.lock().unwrap() {
            Reply::Accept => None,
            Reply::Reject(failure) => Some(failure.clone()),
        };
        if let Some(failure) = rejection {
            return Err(PortError::Rejected(failure));
        }
        let report = report(&request.query);
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.rule_trace = RuleTraceExecution {
            revision: 1,
            operation_id: Some(*operation),
            report_id: Some(*operation),
            operation: RuleTraceOperation::Completed,
            report: Some(report.clone()),
            failure: None,
            issue: None,
            owner: Default::default(),
        };
        if let Some(page) = snapshot.pages.rules.data.as_mut() {
            page.tracer = report;
        }
        snapshot.revision += 1;
        Ok(CommandResult::Completed {
            request_id: RequestId(1),
        })
    }
}

/// The owner's published trace report for the typed query: the shared demo
/// decision chain with the report fence matching the request the surface sent.
fn report(query: &str) -> RuleTracerSnapshot {
    let mut report = RuleTracerSnapshot::demo_fixture();
    report.generation = 1;
    report.revision = 7;
    report.status = RuleTracerStatus::Ready;
    report.runtime_mode = RuleTraceRuntimeMode::Offline;
    report.active_query = query.to_owned();
    report.simulated_context = TrafficContextSnapshot {
        domain: Some(query.to_owned()),
        ..Default::default()
    };
    report.source = Some(RuleSourceIdentity {
        profile: "rules-fixture.yaml".into(),
        document_hash: "owner-source".into(),
    });
    report.presets = Vec::new();
    report
}

fn fixture(reply: Reply) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic tracer owner"),
    );
    snapshot.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("rules-tracer-drawer").unwrap(),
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
        tracer: RuleTracerSnapshot::default(),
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

fn open_tracer(app: &mut Headless) {
    app.wait_for(RULES_NAV).unwrap();
    app.press(RULES_NAV).unwrap();
    app.wait_for(TRACER_TAB).unwrap();
    app.press(TRACER_TAB).unwrap();
    app.wait_for(TRACER_VIEWPORT).unwrap();
}

/// The single visible input inside the tracer panel, addressed by the view id
/// the layout publishes rather than an implementation hook.
fn input_selector(screen: &Screen) -> Option<String> {
    let viewport = screen.id(TRACER_VIEWPORT).ok()?;
    let nodes = screen.layout_nodes();
    let mut inputs = nodes
        .iter()
        .filter(|node| node.kind == ViewKind::Input && !node.hidden)
        .filter(|node| {
            let mut ancestor = *node;
            while let Some(parent) = nodes
                .iter()
                .find(|candidate| candidate.id == ancestor.parent)
            {
                if parent.id == viewport {
                    return true;
                }
                ancestor = parent;
            }
            false
        })
        .map(|node| format!("view:{}", node.id));
    let first = inputs.next()?;
    if inputs.next().is_some() {
        return None;
    }
    Some(first)
}

fn tracer_input(app: &mut Headless) -> String {
    app.wait_until("one visible tracer query input", WAIT, |screen| {
        input_selector(screen).is_some()
    })
    .unwrap();
    input_selector(app.screen()).unwrap()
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

fn submit_query(app: &mut Headless, input: &str, query: &str) {
    app.type_text(input, query).unwrap();
    app.wait_until("the query draft reaches the input", WAIT, |screen| {
        screen.input_text(input).unwrap() == Some(query)
    })
    .unwrap();
    reveal_in_scroll(app, RUN);
    app.press(RUN).unwrap();
}

#[test]
fn mounted_tracer_submits_the_typed_trace_and_projects_the_owner_chain() {
    let owner = fixture(Reply::Accept);
    let expected_scope = owner.snapshot.lock().unwrap().core.scope().unwrap();
    let mut app = start(owner.clone());
    open_tracer(&mut app);
    let input = tracer_input(&mut app);
    app.wait_for(NOTICE).unwrap();
    submit_query(&mut app, &input, "github.com");
    app.wait_until("the owner received the trace", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    {
        let calls = owner.submitted.lock().unwrap();
        let (scope, intent) = &calls[0];
        assert_eq!(scope, &Some(expected_scope));
        let CommandIntent::SimulateRuleTrace { request, .. } = intent else {
            panic!("expected a typed rule trace, received {intent:?}");
        };
        assert_eq!(request.query, "github.com");
        assert_eq!(request.context, TrafficContextSnapshot::default());
    }

    app.wait_for("text:/Matched rule #42: DOMAIN-SUFFIX,github\\.com,PROXY → PROXY/")
        .unwrap();
    app.wait_for("text:This simulation result").unwrap();
    app.wait_for("text:/3 · Rule evaluation/").unwrap();
    app.wait_for("text:/#42 · DOMAIN-SUFFIX,github\\.com,PROXY → PROXY/")
        .unwrap();
    let _ = app.settle();
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}

#[test]
fn leaving_the_tracer_tab_closes_the_panel_without_an_owner_command() {
    let owner = fixture(Reply::Accept);
    let mut app = start(owner.clone());
    open_tracer(&mut app);
    let input = tracer_input(&mut app);
    app.wait_for(TRACER_TITLE).unwrap();
    app.wait_for(RUN).unwrap();
    assert_eq!(owner.submitted.lock().unwrap().len(), 0);

    app.press(LIST_TAB).unwrap();
    app.wait_for("id:rules-viewport").unwrap();
    app.wait_for_gone(TRACER_VIEWPORT, WAIT).unwrap();
    app.wait_for_gone(TRACER_TITLE, WAIT).unwrap();
    app.wait_for_gone(&input, WAIT).unwrap();
    assert!(!app.screen().matches(RUN).unwrap());
    assert_eq!(owner.submitted.lock().unwrap().len(), 0);
}

#[test]
fn tracer_owner_refusal_reaches_the_status_and_keeps_the_draft() {
    let owner = fixture(Reply::Reject(Failure::new(
        ErrorCode::NotReady,
        "fixture trace refused",
        true,
    )));
    let mut app = start(owner.clone());
    open_tracer(&mut app);
    let input = tracer_input(&mut app);
    submit_query(&mut app, &input, "github.com");
    app.wait_until("the owner received the trace", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();

    app.wait_for("text:Simulation failed: fixture trace refused")
        .unwrap();
    assert_eq!(app.screen().input_text(&input).unwrap(), Some("github.com"));
    assert!(!app.screen().matches("text:/Matched rule/").unwrap());
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}
