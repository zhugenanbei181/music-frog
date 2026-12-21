//! test-intent: behavior
//! The mounted NSH Rules list editor consumes the shared typed draft: a staged
//! row edit commits only through the source-fenced whole-list intent, cancel
//! writes nothing, a refusal keeps the draft for retry, a refreshed owner
//! readback updates the rows, a changed source marks the draft stale until an
//! explicit discard, and the draft survives a local re-render.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::rule_document::{RuleDefinition, RuleDocumentSnapshot};
use infiltrator_contract::rule_snapshot::RuleSnapshot;
use infiltrator_contract::rule_source::RuleSourceIdentity;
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
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const PROFILE: &str = "rules-fixture.yaml";
const STAGE: &str = "id:rules-list-stage-toggle";
const COMMIT: &str = "id:rules-list-commit";
const DISCARD: &str = "id:rules-list-discard";
const PREVIEW: &str = "id:rules-list-preview";
const TOGGLE0: &str = "id:rules-toggle-0";
const TAB_LIST: &str = "id:rules-tab-list";
const TAB_PROVIDERS: &str = "id:rules-tab-providers";
static BOOT: Mutex<()> = Mutex::new(());

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
    refusal: Mutex<Option<Failure>>,
}

impl Owner {
    fn document(&self) -> RuleDocumentSnapshot {
        self.snapshot
            .lock()
            .unwrap()
            .pages
            .rules
            .data
            .as_ref()
            .and_then(|data| data.document.clone())
            .expect("fixture document")
    }

    fn publish_hits(&self, hits: u64) {
        let mut snapshot = self.snapshot.lock().unwrap();
        if let Some(data) = snapshot.pages.rules.data.as_mut() {
            for row in &mut data.rules {
                row.hit_count = Some(hits);
            }
        }
        snapshot.revision += 1;
    }

    fn publish_changed_source(&self) {
        let mut snapshot = self.snapshot.lock().unwrap();
        let data = snapshot.pages.rules.data.as_mut().expect("rules fixture");
        let document = data.document.as_mut().expect("fixture document");
        document.source.document_hash = "owner-source-changed".into();
        document.rules[0].rule = "DOMAIN-SUFFIX,changed.example,PROXIES".into();
        data.rules[0].raw = "DOMAIN-SUFFIX,changed.example,PROXIES".into();
        data.rules[0].payload = "changed.example".into();
        snapshot.revision += 1;
    }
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
        match intent {
            CommandIntent::CommitRuleList { request } => {
                if let Some(failure) = self.refusal.lock().unwrap().take() {
                    return Err(PortError::Rejected(failure));
                }
                let mut snapshot = self.snapshot.lock().unwrap();
                let data = snapshot.pages.rules.data.as_mut().expect("rules fixture");
                let document = data.document.as_mut().expect("fixture document");
                if document.source != request.expected_source {
                    return Err(PortError::Rejected(Failure::new(
                        ErrorCode::NotReady,
                        "rule source changed",
                        true,
                    )));
                }
                document.rules = request.rules.clone();
                document.source.document_hash = "owner-source-saved".into();
                for (row, definition) in data.rules.iter_mut().zip(&document.rules) {
                    row.raw = definition.rule.clone();
                    row.is_enabled = definition.enabled;
                }
                data.total_rules = document.rules.len();
                snapshot.revision += 1;
                Ok(CommandResult::Completed {
                    request_id: RequestId::new(snapshot.revision),
                })
            }
            other => panic!("unexpected owner command: {other:?}"),
        }
    }
}

fn rule_row(
    id: usize,
    raw: &str,
    kind: &str,
    payload: &str,
    proxy: &str,
    enabled: bool,
) -> RuleSnapshot {
    RuleSnapshot {
        id,
        raw: raw.into(),
        rule_type: kind.into(),
        payload: payload.into(),
        proxy: proxy.into(),
        hit_count: Some(152),
        is_enabled: enabled,
        ..Default::default()
    }
}

fn document() -> RuleDocumentSnapshot {
    RuleDocumentSnapshot {
        source: RuleSourceIdentity {
            profile: PROFILE.into(),
            document_hash: "owner-source".into(),
        },
        rules: vec![
            RuleDefinition {
                rule: "DOMAIN-SUFFIX,github.com,PROXIES".into(),
                enabled: true,
            },
            RuleDefinition {
                rule: "GEOIP,CN,DIRECT".into(),
                enabled: true,
            },
            RuleDefinition {
                rule: "MATCH,PROXIES".into(),
                enabled: true,
            },
        ],
        sub_rules: Default::default(),
        targets: vec!["PROXIES".into(), "DIRECT".into()],
    }
}

fn rules_page() -> RulesPageSnapshot {
    RulesPageSnapshot {
        document: Some(document()),
        total_rules: 3,
        default_action: "PROXIES".into(),
        providers: Vec::new(),
        rules: vec![
            rule_row(
                1,
                "DOMAIN-SUFFIX,github.com,PROXIES",
                "DOMAIN-SUFFIX",
                "github.com",
                "PROXIES",
                true,
            ),
            rule_row(2, "GEOIP,CN,DIRECT", "GEOIP", "CN", "DIRECT", true),
            rule_row(3, "MATCH,PROXIES", "MATCH", "", "PROXIES", true),
        ],
        tracer: Default::default(),
        mrs_acceleration: Default::default(),
        hit_audit: None,
        rule_publish_limit: 500,
        provider_cache: Default::default(),
        etag_support: Default::default(),
        json_documents: Vec::new(),
    }
}

fn fixture() -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic rule list owner"),
    );
    snapshot.failure = None;
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("rules-list-editor").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.session_token = Some(SessionToken::new(1));
    snapshot.core.failure = None;
    snapshot.pages.rules = PageData::ready(rules_page());
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
        refusal: Mutex::new(None),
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
        height: px(900.),
    };
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:shell-side-rules").unwrap();
    app.press("id:shell-side-rules").unwrap();
    app.wait_for("id:rules-search").unwrap();
    app.wait_for("id:rules-list-editor").unwrap();
    Fixture {
        app,
        owner,
        _boot: boot,
    }
}

fn screen_has(screen: &Screen, needle: &str) -> bool {
    screen.texts().iter().any(|text| text.contains(needle))
}

fn commit_disabled(screen: &Screen) -> bool {
    screen
        .enabled(COMMIT)
        .map(|enabled| !enabled)
        .unwrap_or(false)
}

#[test]
fn mounted_rules_list_editor_stages_and_commits_the_whole_list() {
    let mut fixture = start(fixture());
    assert!(commit_disabled(fixture.app.screen()));
    assert!(screen_has(
        fixture.app.screen(),
        "Editing the applied document"
    ));

    fixture.app.press(STAGE).unwrap();
    fixture.app.wait_for(PREVIEW).unwrap();
    assert!(screen_has(fixture.app.screen(), "Unsaved changes for"));
    assert!(!fixture.app.screen().selected(TOGGLE0).unwrap());
    assert!(fixture.app.screen().enabled(COMMIT).unwrap());
    assert!(fixture.app.screen().enabled(DISCARD).unwrap());
    assert!(fixture.owner.submitted.lock().unwrap().is_empty());

    fixture.app.press(COMMIT).unwrap();
    fixture
        .app
        .wait_until("the owner received the whole-list commit", WAIT, |_| {
            fixture.owner.submitted.lock().unwrap().len() == 1
        })
        .unwrap();
    let (scope, intent) = fixture.owner.submitted.lock().unwrap()[0].clone();
    assert!(scope.is_some());
    let CommandIntent::CommitRuleList { request } = intent else {
        panic!("expected a whole-list commit intent");
    };
    assert_eq!(request.expected_source.profile, PROFILE);
    assert_eq!(request.expected_source.document_hash, "owner-source");
    assert_eq!(request.rules.len(), 3);
    assert!(!request.rules[0].enabled);
    assert!(request.rules[1].enabled);

    fixture
        .app
        .wait_until(
            "the committed list settles from owner readback",
            WAIT,
            |screen| commit_disabled(screen),
        )
        .unwrap();
    fixture.app.wait_for_gone(PREVIEW, WAIT).unwrap();
    assert!(screen_has(
        fixture.app.screen(),
        "Editing the applied document"
    ));
    assert!(!fixture.app.screen().selected(TOGGLE0).unwrap());
}

#[test]
fn mounted_rules_list_editor_discards_without_an_owner_write() {
    let mut fixture = start(fixture());
    fixture.app.press(STAGE).unwrap();
    fixture.app.wait_for(PREVIEW).unwrap();
    assert!(fixture.app.screen().enabled(DISCARD).unwrap());

    fixture.app.press(DISCARD).unwrap();
    fixture.app.wait_for_gone(PREVIEW, WAIT).unwrap();
    assert!(commit_disabled(fixture.app.screen()));
    assert!(fixture.app.screen().selected(TOGGLE0).unwrap());
    assert!(screen_has(
        fixture.app.screen(),
        "Editing the applied document"
    ));
    assert!(fixture.owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_rules_list_editor_keeps_the_draft_when_the_owner_refuses() {
    let owner = fixture();
    *owner.refusal.lock().unwrap() = Some(Failure::new(
        ErrorCode::Permission,
        "rules write denied",
        true,
    ));
    let mut fixture = start(owner.clone());
    fixture.app.press(STAGE).unwrap();
    fixture.app.wait_for(PREVIEW).unwrap();
    fixture.app.press(COMMIT).unwrap();

    fixture
        .app
        .wait_until("the refusal reaches the review status", WAIT, |screen| {
            screen_has(screen, "rules write denied")
        })
        .unwrap();
    assert!(screen_has(
        fixture.app.screen(),
        "The draft for rules-fixture.yaml was retained. Save failed: rules write denied"
    ));
    assert!(fixture.app.screen().matches(PREVIEW).unwrap());
    assert!(fixture.app.screen().enabled(COMMIT).unwrap());
    assert!(fixture.app.screen().shows("Retry"));
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
    assert_eq!(owner.document().source.document_hash, "owner-source");
}

#[test]
fn mounted_rules_list_editor_retries_a_refused_commit_with_the_same_draft() {
    let owner = fixture();
    *owner.refusal.lock().unwrap() = Some(Failure::new(
        ErrorCode::Permission,
        "rules write denied",
        true,
    ));
    let mut fixture = start(owner.clone());
    fixture.app.press(STAGE).unwrap();
    fixture.app.wait_for(PREVIEW).unwrap();
    fixture.app.press(COMMIT).unwrap();
    fixture
        .app
        .wait_until("first attempt refused", WAIT, |screen| {
            screen_has(screen, "rules write denied")
        })
        .unwrap();
    assert!(fixture.app.screen().enabled(COMMIT).unwrap());

    fixture.app.press(COMMIT).unwrap();
    fixture
        .app
        .wait_until("retry succeeded and settled", WAIT, |screen| {
            commit_disabled(screen)
        })
        .unwrap();
    let submitted = owner.submitted.lock().unwrap();
    assert_eq!(submitted.len(), 2);
    let requests: Vec<_> = submitted
        .iter()
        .map(|(scope, intent)| {
            assert!(scope.is_some());
            let CommandIntent::CommitRuleList { request } = intent else {
                panic!("expected a whole-list commit intent");
            };
            request.clone()
        })
        .collect();
    assert_eq!(requests[0], requests[1]);
    assert_eq!(requests[1].rules.len(), 3);
    assert!(!requests[1].rules[0].enabled);
    drop(submitted);
    fixture.app.wait_for_gone(PREVIEW, WAIT).unwrap();
}

#[test]
fn mounted_rules_list_editor_tracks_a_refreshed_owner_page_without_a_write() {
    let owner = fixture();
    let mut fixture = start(owner.clone());
    assert!(screen_has(fixture.app.screen(), "152 local trace hits"));

    owner.publish_hits(999);
    fixture
        .app
        .wait_until("the refreshed hit observation renders", WAIT, |screen| {
            screen_has(screen, "999 local trace hits")
        })
        .unwrap();
    assert!(screen_has(
        fixture.app.screen(),
        "Editing the applied document"
    ));
    assert!(commit_disabled(fixture.app.screen()));
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_rules_list_editor_marks_a_changed_source_stale_until_discard() {
    let owner = fixture();
    let mut fixture = start(owner.clone());
    fixture.app.press(STAGE).unwrap();
    fixture.app.wait_for(PREVIEW).unwrap();
    assert!(!fixture.app.screen().selected(TOGGLE0).unwrap());

    owner.publish_changed_source();
    fixture
        .app
        .wait_until("the changed source is reported", WAIT, |screen| {
            screen_has(screen, "The source for rules-fixture.yaml changed")
        })
        .unwrap();
    assert!(commit_disabled(fixture.app.screen()));
    assert!(!fixture.app.screen().enabled(STAGE).unwrap());
    assert!(!fixture.app.screen().selected(TOGGLE0).unwrap());
    assert!(fixture.app.screen().enabled(DISCARD).unwrap());

    fixture.app.press(DISCARD).unwrap();
    fixture
        .app
        .wait_until("discard rebinds to the current source", WAIT, |screen| {
            commit_disabled(screen)
        })
        .unwrap();
    fixture.app.wait_for_gone(PREVIEW, WAIT).unwrap();
    assert!(screen_has(
        fixture.app.screen(),
        "Editing the applied document"
    ));
    assert!(fixture.app.screen().selected(TOGGLE0).unwrap());
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_rules_list_editor_keeps_the_draft_across_a_local_rerender() {
    let owner = fixture();
    let mut fixture = start(owner.clone());
    fixture.app.press(STAGE).unwrap();
    fixture.app.wait_for(PREVIEW).unwrap();
    assert!(screen_has(fixture.app.screen(), "Unsaved changes for"));

    fixture.app.press(TAB_PROVIDERS).unwrap();
    fixture.app.wait_for_gone("id:rules-search", WAIT).unwrap();
    fixture.app.press(TAB_LIST).unwrap();
    fixture.app.wait_for("id:rules-search").unwrap();
    fixture.app.wait_for(PREVIEW).unwrap();
    assert!(fixture.app.screen().enabled(COMMIT).unwrap());
    assert!(!fixture.app.screen().selected(TOGGLE0).unwrap());
    assert!(screen_has(fixture.app.screen(), "Unsaved changes for"));
    assert!(owner.submitted.lock().unwrap().is_empty());
}
