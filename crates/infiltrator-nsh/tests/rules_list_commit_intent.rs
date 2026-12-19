//! test-intent: behavior
//! The whole rule-list commit carries the owner's published source and the
//! editor's staged rows. A row edit is required before a save is offered.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::rule_document::{RuleDefinition, RuleDocumentSnapshot};
use infiltrator_contract::rule_snapshot::RuleSnapshot;
use infiltrator_contract::rule_source::RuleSourceIdentity;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{RulesPageSnapshot, SurfaceSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const COMMIT: &str = "id:rules-list-commit";
static BOOT: Mutex<()> = Mutex::new(());

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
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
        self.submitted.lock().unwrap().push((scope, intent));
        Ok(CommandResult::Completed {
            request_id: RequestId(1),
        })
    }
}

fn document() -> RuleDocumentSnapshot {
    RuleDocumentSnapshot {
        source: RuleSourceIdentity {
            profile: "rules-fixture.yaml".into(),
            document_hash: "owner-source".into(),
        },
        rules: vec![RuleDefinition {
            rule: "DOMAIN,one.example.test,DIRECT".into(),
            enabled: true,
        }],
        sub_rules: Default::default(),
        targets: vec!["DIRECT".into()],
    }
}

fn fixture() -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic rule commit owner"),
    );
    snapshot.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("rules-list-commit").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.session_token = Some(SessionToken::new(1));
    snapshot.core.failure = None;
    let source_hash = document().source.document_hash.clone();
    snapshot.pages.rules = PageData::ready(RulesPageSnapshot {
        document: Some(document()),
        total_rules: 1,
        default_action: "DIRECT".into(),
        providers: Vec::new(),
        rules: vec![RuleSnapshot {
            id: 0,
            raw: "DOMAIN,one.example.test,DIRECT".into(),
            is_enabled: true,
            ..Default::default()
        }],
        tracer: Default::default(),
        mrs_acceleration: Default::default(),
        hit_audit: None,
        rule_publish_limit: 1,
        provider_cache: Default::default(),
        etag_support: Default::default(),
        json_documents: Vec::new(),
    });
    assert_eq!(source_hash, "owner-source");
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
    })
}

struct Fixture {
    app: Headless,
    owner: Arc<Owner>,
    _boot: MutexGuard<'static, ()>,
}

fn start(owner: Arc<Owner>) -> Fixture {
    let boot = BOOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.viewport = Size {
        width: px(1180.),
        height: px(1200.),
    };
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:shell-side-rules").unwrap();
    app.press("id:shell-side-rules").unwrap();
    app.wait_for("id:rules-toggle-0").unwrap();
    Fixture {
        app,
        owner,
        _boot: boot,
    }
}

#[test]
fn a_staged_row_is_committed_with_the_owner_source() {
    let mut fixture = start(fixture());

    // A clean document has nothing to commit.
    assert!(fixture.app.press(COMMIT).is_err());

    // The shared editor stages the toggle; the save button then produces a
    // fenced whole-document commit from that staged state.
    fixture.app.press("id:rules-list-stage-toggle").unwrap();
    fixture.app.wait_for(COMMIT).unwrap();
    fixture.app.press(COMMIT).unwrap();
    fixture
        .app
        .wait_until("the owner received the rule commit", WAIT, |_| {
            fixture.owner.submitted.lock().unwrap().len() == 1
        })
        .unwrap();
    let (scope, intent) = fixture.owner.submitted.lock().unwrap()[0].clone();
    assert!(scope.is_some());
    let CommandIntent::CommitRuleList { request } = intent else {
        panic!("expected a rule list commit");
    };
    assert_eq!(request.expected_source.document_hash, "owner-source");
    assert_eq!(request.rules.len(), 1);
    assert!(!request.rules[0].enabled);
}
