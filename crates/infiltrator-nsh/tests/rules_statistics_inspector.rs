//! test-intent: behavior
//! The mounted NSH Rules page renders the shared local-trace statistics
//! inspector: unknown audits stay honestly unobserved, success renders
//! source-qualified rows and metrics, cleanup reviews and confirms a
//! typed draft edit without an owner write, cancel leaves the draft intact,
//! reset failures stay visible and retryable, an explicit refresh reads the
//! owner again, stale reads retain values while a changed source retires
//! them, an in-flight reset waits for its matching readback, and the shared
//! copy follows the surface locale.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::rule_document::{RuleDefinition, RuleDocumentSnapshot};
use infiltrator_contract::rule_hit_audit::{
    RuleDeadEntry, RuleDeadReason, RuleHitAuditSnapshot, RuleHitSummary,
};
use infiltrator_contract::rule_snapshot::RuleSnapshot;
use infiltrator_contract::rule_source::RuleSourceIdentity;
use infiltrator_contract::rule_statistics::RuleStatisticsResetReceipt;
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
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};
use tokio::sync::Notify;

const WAIT: Duration = Duration::from_secs(5);
const PROFILE: &str = "rules-statistics-fixture.yaml";
const PANEL: &str = "id:rules-stats-panel";
const STATUS: &str = "id:rules-stats-status";
const FEEDBACK: &str = "id:rules-stats-feedback";
const SUMMARY: &str = "id:rules-stats-summary";
const INSPECT: &str = "id:rules-stats-inspect";
const PREPARE: &str = "id:rules-stats-prepare";
const RESET: &str = "id:rules-stats-reset";
const REFRESH: &str = "id:rules-stats-refresh";
const TAB_SUMMARY: &str = "id:rules-stats-tab-summary";
const TAB_TOP: &str = "id:rules-stats-tab-top";
const TAB_INACTIVE: &str = "id:rules-stats-tab-inactive";
const PAGE: &str = "id:rules-stats-page";
const CLEANUP: &str = "id:rules-stats-cleanup";
const CLEANUP_PREVIEW: &str = "id:rules-stats-cleanup-preview";
const CLEANUP_CONFIRM: &str = "id:rules-stats-cleanup-confirm";
const CLEANUP_CANCEL: &str = "id:rules-stats-cleanup-cancel";
const CONFIRM_STATUS: &str = "id:rules-stats-confirmation-status";
const TOGGLE2: &str = "id:rules-toggle-2";
const LIST_PREVIEW: &str = "id:rules-list-preview";
const LIST_COMMIT: &str = "id:rules-list-commit";
static BOOT: Mutex<()> = Mutex::new(());

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
    refusals: Mutex<VecDeque<Failure>>,
    reads: AtomicUsize,
    hold_reset: AtomicBool,
    reset_gate: Notify,
    defer_reset_readback: AtomicBool,
    deferred_reset: Mutex<Option<(RuleSourceIdentity, u64)>>,
}

fn source() -> RuleSourceIdentity {
    RuleSourceIdentity {
        profile: PROFILE.into(),
        document_hash: "stats-source".into(),
    }
}

fn apply_reset(snapshot: &mut SurfaceSnapshot, revision: u64) {
    let data = snapshot
        .pages
        .rules
        .data
        .as_mut()
        .expect("rules statistics fixture page");
    let audit = data.hit_audit.as_mut().expect("rules statistics audit");
    audit.revision = revision;
    audit.total_hits = 0;
    audit.top_hits.clear();
    audit.dead_rules.clear();
    audit.cidr_overlaps.clear();
    audit.last_hit_rule = None;
    audit.last_hit_secs = None;
    audit.can_clear = false;
    for row in &mut data.rules {
        row.hit_count = Some(0);
    }
    snapshot.revision += 1;
}

impl Owner {
    fn publish_audit(&self, revision: u64, total_hits: u64) {
        let mut snapshot = self.snapshot.lock().unwrap();
        let data = snapshot.pages.rules.data.as_mut().expect("rules fixture");
        let audit = data.hit_audit.as_mut().expect("audit fixture");
        audit.revision = revision;
        audit.total_hits = total_hits;
        snapshot.revision += 1;
    }

    fn publish_deferred_reset(&self) {
        let Some((_, revision)) = self.deferred_reset.lock().unwrap().take() else {
            return;
        };
        let mut snapshot = self.snapshot.lock().unwrap();
        apply_reset(&mut snapshot, revision);
    }

    fn publish_failure(&self, message: &str) {
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.pages.rules =
            PageData::failed(Failure::new(ErrorCode::NotReady, message.to_owned(), true));
        snapshot.revision += 1;
    }

    fn publish_changed_source(&self) {
        let mut snapshot = self.snapshot.lock().unwrap();
        let mut page = rules_page(None);
        page.document
            .as_mut()
            .expect("document fixture")
            .source
            .document_hash = "stats-source-changed".into();
        snapshot.pages.rules = PageData::ready(page);
        snapshot.revision += 1;
    }

    fn publish_language(&self, preference: LanguagePreference) {
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.language_settings.preference = Some(preference);
        snapshot.revision += 1;
    }
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        let snapshot = self.snapshot.lock().unwrap().clone();
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(snapshot)
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the rules statistics inspector must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push((scope, intent.clone()));
        let CommandIntent::ResetRuleHitCounters { expected_source } = intent else {
            panic!("the rules statistics inspector must only reset hit counters: {intent:?}");
        };
        if let Some(failure) = self.refusals.lock().unwrap().pop_front() {
            return Err(PortError::Rejected(failure));
        }
        if self.hold_reset.load(Ordering::SeqCst) {
            self.reset_gate.notified().await;
        }
        let mut snapshot = self.snapshot.lock().unwrap();
        let data = snapshot.pages.rules.data.as_ref().expect("rules fixture");
        let audit = data.hit_audit.as_ref().expect("audit fixture");
        if audit.source.as_ref() != Some(&expected_source) {
            return Err(PortError::Rejected(Failure::new(
                ErrorCode::InvalidState,
                "reset source does not match the observed audit",
                false,
            )));
        }
        let revision = audit.revision + 1;
        let receipt = RuleStatisticsResetReceipt {
            source: expected_source.clone(),
            revision,
            removed_hits: audit.total_hits,
            removed_rows: audit.top_hits.len(),
        };
        if self.defer_reset_readback.load(Ordering::SeqCst) {
            *self.deferred_reset.lock().unwrap() = Some((expected_source, revision));
        } else {
            apply_reset(&mut snapshot, revision);
        }
        let request_id = RequestId::new(snapshot.revision);
        Ok(CommandResult::Produced {
            request_id,
            output: Box::new(CommandOutput::RuleStatisticsReset(receipt)),
        })
    }
}

fn rule_row(
    id: usize,
    raw: &str,
    kind: &str,
    payload: &str,
    proxy: &str,
    hits: u64,
) -> RuleSnapshot {
    RuleSnapshot {
        id,
        raw: raw.into(),
        rule_type: kind.into(),
        payload: payload.into(),
        proxy: proxy.into(),
        hit_count: Some(hits),
        is_enabled: true,
        ..Default::default()
    }
}

fn document() -> RuleDocumentSnapshot {
    RuleDocumentSnapshot {
        source: source(),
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

fn audit(revision: u64, total_hits: u64) -> RuleHitAuditSnapshot {
    RuleHitAuditSnapshot {
        source: Some(source()),
        revision,
        total_hits,
        tracked_rules: 3,
        top_hits: vec![
            RuleHitSummary {
                rule_index: Some(0),
                rule_raw: "DOMAIN-SUFFIX,github.com,PROXIES".into(),
                hit_count: 152,
                total_payload_bytes: Some(48_233_984),
                last_hit_secs: Some(1_700_000_012),
            },
            RuleHitSummary {
                rule_index: Some(1),
                rule_raw: "GEOIP,CN,DIRECT".into(),
                hit_count: total_hits.saturating_sub(152),
                total_payload_bytes: Some(12_884_901),
                last_hit_secs: Some(1_700_000_020),
            },
        ],
        dead_rules: vec![RuleDeadEntry {
            rule_index: Some(2),
            rule_raw: "MATCH,PROXIES".into(),
            hit_count: 0,
            reason: RuleDeadReason::ZeroHits,
            shadowed_by: None,
            detail: None,
            last_hit_secs: None,
        }],
        cidr_overlaps: Vec::new(),
        last_hit_rule: Some("GEOIP,CN,DIRECT".into()),
        last_hit_secs: Some(1_700_000_020),
        can_clear: true,
        trace_count: 128,
        avg_match_latency_us: Some(18.5),
        last_match_latency_us: Some(14),
    }
}

fn rules_page(hit_audit: Option<RuleHitAuditSnapshot>) -> RulesPageSnapshot {
    RulesPageSnapshot {
        document: Some(document()),
        total_rules: 3,
        default_action: "DIRECT".into(),
        providers: Vec::new(),
        rules: vec![
            rule_row(
                1,
                "DOMAIN-SUFFIX,github.com,PROXIES",
                "DOMAIN-SUFFIX",
                "github.com",
                "PROXIES",
                152,
            ),
            rule_row(2, "GEOIP,CN,DIRECT", "GEOIP", "CN", "DIRECT", 1509),
            rule_row(3, "MATCH,PROXIES", "MATCH", "", "PROXIES", 0),
        ],
        tracer: Default::default(),
        mrs_acceleration: Default::default(),
        hit_audit,
        rule_publish_limit: 500,
        provider_cache: Default::default(),
        etag_support: Default::default(),
        json_documents: Vec::new(),
    }
}

fn fixture_with(hit_audit: Option<RuleHitAuditSnapshot>) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic rules statistics owner"),
    );
    snapshot.failure = None;
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("rules-statistics-inspector").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.session_token = Some(SessionToken::new(1));
    snapshot.core.failure = None;
    snapshot.pages.rules = PageData::ready(rules_page(hit_audit));
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
        refusals: Mutex::new(VecDeque::new()),
        reads: AtomicUsize::new(0),
        hold_reset: AtomicBool::new(false),
        reset_gate: Notify::new(),
        defer_reset_readback: AtomicBool::new(false),
        deferred_reset: Mutex::new(None),
    })
}

fn fixture() -> Arc<Owner> {
    fixture_with(Some(audit(5, 1661)))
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
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = Size {
        width: px(1180.),
        height: px(900.),
    };
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:shell-side-rules").unwrap();
    app.press("id:shell-side-rules").unwrap();
    app.wait_for("id:rules-search").unwrap();
    app.wait_for(PANEL).unwrap();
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

fn wait_for_text(app: &mut Headless, what: &str, needle: &str) {
    app.wait_until(what, WAIT, |screen| screen_has(screen, needle))
        .unwrap();
}

/// The hit counter's cleared readback: the pre-reset total is gone from
/// every metric card (a bare "0" needle would match unrelated zeroes).
fn wait_for_hits_cleared(app: &mut Headless, what: &str) {
    app.wait_until(what, WAIT, |screen| !screen_has(screen, "1661"))
        .unwrap();
}

#[test]
fn mounted_rules_statistics_inspector_unknown_path() {
    let fixture = start(fixture_with(None));
    assert!(fixture.app.screen().matches(PANEL).unwrap());
    let screen = fixture.app.screen();
    assert!(screen.matches(STATUS).unwrap());
    assert!(screen_has(screen, "Local trace statistics · Not observed"));
    assert!(!screen.enabled(INSPECT).unwrap());
    assert!(!screen.enabled(PREPARE).unwrap());
    assert!(!screen.enabled(RESET).unwrap());
    assert!(!screen.matches(CLEANUP).unwrap());
    assert!(fixture.owner.submitted.lock().unwrap().is_empty());
    assert!(!screen_has(
        screen,
        "Local simulation statistics for the observed document"
    ));
}

#[test]
fn mounted_rules_statistics_inspector_success_path() {
    let mut fixture = start(fixture());
    let screen = fixture.app.screen();
    assert!(screen.matches(STATUS).unwrap());
    assert!(screen.matches(SUMMARY).unwrap());
    assert!(screen.matches(PAGE).unwrap());
    assert!(screen_has(
        screen,
        "Local simulation statistics for the observed document"
    ));
    for label in [
        "Total Rule Hits",
        "Dead & Shadowed Rules",
        "CIDR Mask Overlaps",
        "Avg Match Latency",
    ] {
        assert!(screen_has(screen, label), "metric label {label}");
    }
    assert!(screen_has(screen, "1661"));
    assert!(screen_has(screen, "18.5µs"));
    assert!(screen_has(screen, "Profile: rules-statistics-fixture.yaml"));
    // The last-hit line is two fields: the label and the matched rule.
    let last_hit = fixture
        .app
        .screen()
        .accessibility(Some("id:rules-stats-last-hit"))
        .unwrap()
        .expect("the last-hit line");
    assert!(
        last_hit.name.contains("Most Recent Hit"),
        "{}",
        last_hit.name
    );
    assert!(
        last_hit.name.contains("GEOIP,CN,DIRECT"),
        "{}",
        last_hit.name
    );
    assert!(screen_has(screen, "Page 1/1 · 0 rows"));
    assert!(screen.enabled(INSPECT).unwrap());
    assert!(screen.enabled(RESET).unwrap());

    fixture.app.press(TAB_TOP).unwrap();
    wait_for_text(
        &mut fixture.app,
        "top hit row renders",
        "DOMAIN-SUFFIX,github.com,PROXIES",
    );
    assert!(screen_has(fixture.app.screen(), "152"));
    assert!(screen_has(
        fixture.app.screen(),
        "Last hit (epoch seconds): 1700000012"
    ));
    assert!(screen_has(
        fixture.app.screen(),
        "Observed payload bytes: 48233984"
    ));
    assert!(screen_has(fixture.app.screen(), "Page 1/1 · 2 rows"));

    fixture.app.press(TAB_INACTIVE).unwrap();
    wait_for_text(
        &mut fixture.app,
        "inactive dead row renders",
        "MATCH,PROXIES",
    );
    assert!(screen_has(fixture.app.screen(), "No local simulation hits"));
    assert!(screen_has(fixture.app.screen(), "Page 1/1 · 1 rows"));

    fixture.app.press(TAB_SUMMARY).unwrap();
    wait_for_text(&mut fixture.app, "summary returns", "1661");
    assert!(screen_has(fixture.app.screen(), "Page 1/1 · 0 rows"));
    assert!(fixture.owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_rules_statistics_inspector_cleanup_path() {
    let owner = fixture();
    let mut fixture = start(owner.clone());
    assert!(fixture.app.screen().selected(TOGGLE2).unwrap());

    fixture.app.press(INSPECT).unwrap();
    wait_for_text(
        &mut fixture.app,
        "audit feedback renders",
        "Local trace audit: 1/3 rows have zero hits or are shadowed",
    );
    assert!(fixture.app.screen().enabled(PREPARE).unwrap());
    assert!(!fixture.app.screen().matches(CLEANUP).unwrap());

    fixture.app.press(PREPARE).unwrap();
    fixture.app.wait_for(CLEANUP).unwrap();
    wait_for_text(
        &mut fixture.app,
        "cleanup preview names the source",
        "Profile: rules-statistics-fixture.yaml · 1 rows",
    );
    assert!(fixture.app.screen().matches(CLEANUP_PREVIEW).unwrap());
    assert!(fixture.app.screen().enabled(CLEANUP_CONFIRM).unwrap());

    fixture.app.press(CLEANUP_CONFIRM).unwrap();
    fixture.app.wait_for_gone(CLEANUP, WAIT).unwrap();
    wait_for_text(
        &mut fixture.app,
        "cleanup reports the disabled draft row",
        "Disabled 1 audited draft rows",
    );
    assert!(fixture.app.screen().matches(FEEDBACK).unwrap());
    fixture.app.wait_for(LIST_PREVIEW).unwrap();
    assert!(!fixture.app.screen().selected(TOGGLE2).unwrap());
    assert!(fixture.app.screen().enabled(LIST_COMMIT).unwrap());
    assert!(fixture.app.screen().selected("id:rules-toggle-0").unwrap());
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_rules_statistics_inspector_cancel_path() {
    let owner = fixture();
    let mut fixture = start(owner.clone());
    fixture.app.press(INSPECT).unwrap();
    wait_for_text(
        &mut fixture.app,
        "audit feedback renders",
        "Local trace audit: 1/3 rows have zero hits or are shadowed",
    );
    fixture.app.press(PREPARE).unwrap();
    fixture.app.wait_for(CLEANUP).unwrap();

    fixture.app.press(CLEANUP_CANCEL).unwrap();
    fixture.app.wait_for_gone(CLEANUP, WAIT).unwrap();
    assert!(fixture.app.screen().selected(TOGGLE2).unwrap());
    assert!(!fixture.app.screen().matches(LIST_PREVIEW).unwrap());
    assert!(fixture.app.screen().enabled(PREPARE).unwrap());
    assert!(screen_has(
        fixture.app.screen(),
        "Local trace audit: 1/3 rows have zero hits or are shadowed"
    ));
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_rules_statistics_inspector_error_path() {
    let owner = fixture();
    owner.refusals.lock().unwrap().push_back(Failure::new(
        ErrorCode::Permission,
        "reset denied",
        false,
    ));
    let mut fixture = start(owner.clone());
    fixture.app.press(RESET).unwrap();
    wait_for_text(
        &mut fixture.app,
        "reset refusal reaches the inspector",
        "Local counts were not cleared: reset denied",
    );
    assert!(screen_has(fixture.app.screen(), "1661"));
    assert!(fixture.app.screen().enabled(RESET).unwrap());
    let submitted = owner.submitted.lock().unwrap();
    assert_eq!(submitted.len(), 1);
    assert!(submitted[0].0.is_some());
    match &submitted[0].1 {
        CommandIntent::ResetRuleHitCounters { expected_source } => {
            assert_eq!(expected_source, &source());
        }
        other => panic!("expected a reset intent, got {other:?}"),
    }
}

#[test]
fn mounted_rules_statistics_inspector_retry_path() {
    let owner = fixture();
    owner.refusals.lock().unwrap().push_back(Failure::new(
        ErrorCode::Permission,
        "reset denied",
        false,
    ));
    let mut fixture = start(owner.clone());
    fixture.app.press(RESET).unwrap();
    wait_for_text(
        &mut fixture.app,
        "first reset attempt is refused",
        "Local counts were not cleared: reset denied",
    );

    fixture.app.press(RESET).unwrap();
    wait_for_hits_cleared(&mut fixture.app, "retry clears the observed counts");
    assert!(screen_has(fixture.app.screen(), "Dead & Shadowed Rules"));
    assert!(!fixture.app.screen().enabled(RESET).unwrap());
    let submitted = owner.submitted.lock().unwrap();
    assert_eq!(submitted.len(), 2);
    for (scope, intent) in submitted.iter() {
        assert!(scope.is_some());
        match intent {
            CommandIntent::ResetRuleHitCounters { expected_source } => {
                assert_eq!(expected_source, &source());
            }
            other => panic!("expected a reset intent, got {other:?}"),
        }
    }
}

#[test]
fn mounted_rules_statistics_inspector_refresh_path() {
    let owner = fixture();
    let mut fixture = start(owner.clone());
    fixture.app.pause_clock().unwrap();
    assert!(screen_has(fixture.app.screen(), "1661"));

    owner.publish_audit(7, 42);
    let before = owner.reads.load(Ordering::SeqCst);
    fixture.app.press(REFRESH).unwrap();
    wait_for_text(
        &mut fixture.app,
        "explicit refresh renders the fresh audit",
        "42",
    );
    assert_eq!(owner.reads.load(Ordering::SeqCst), before + 1);
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_rules_statistics_inspector_stale_path() {
    let owner = fixture();
    let mut fixture = start(owner.clone());
    fixture.app.press(INSPECT).unwrap();
    wait_for_text(
        &mut fixture.app,
        "audit feedback renders",
        "Local trace audit: 1/3 rows have zero hits or are shadowed",
    );
    fixture.app.press(PREPARE).unwrap();
    fixture.app.wait_for(CLEANUP).unwrap();

    owner.publish_failure("source read failed");
    fixture.app.press(REFRESH).unwrap();
    wait_for_text(
        &mut fixture.app,
        "failed read retains values as stale",
        "Local statistics are stale: source read failed",
    );
    assert!(screen_has(fixture.app.screen(), "1661"));
    assert!(!fixture.app.screen().enabled(CLEANUP_CONFIRM).unwrap());
    assert!(!fixture.app.screen().enabled(RESET).unwrap());
    assert!(fixture.app.screen().matches(CLEANUP).unwrap());

    owner.publish_changed_source();
    fixture.app.press(REFRESH).unwrap();
    wait_for_text(
        &mut fixture.app,
        "changed source retires the old audit",
        "Local trace statistics · Not observed",
    );
    assert!(fixture.app.screen().matches(CONFIRM_STATUS).unwrap());
    assert!(screen_has(
        fixture.app.screen(),
        "The source or audited rows changed. Cancel and audit again."
    ));
    assert!(!fixture.app.screen().enabled(CLEANUP_CONFIRM).unwrap());
    assert!(!fixture.app.screen().enabled(INSPECT).unwrap());

    fixture.app.press(CLEANUP_CANCEL).unwrap();
    fixture.app.wait_for_gone(CLEANUP, WAIT).unwrap();
    assert!(fixture.app.screen().selected(TOGGLE2).unwrap());
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_rules_statistics_inspector_pending_path() {
    let owner = fixture();
    owner.hold_reset.store(true, Ordering::SeqCst);
    owner.defer_reset_readback.store(true, Ordering::SeqCst);
    let mut fixture = start(owner.clone());
    fixture.app.press(RESET).unwrap();
    fixture
        .app
        .wait_until("reset reaches the owner", WAIT, |_| {
            owner.submitted.lock().unwrap().len() == 1
        })
        .unwrap();
    wait_for_text(
        &mut fixture.app,
        "in-flight reset is visible",
        "Clearing local counts…",
    );
    assert!(!fixture.app.screen().enabled(RESET).unwrap());
    assert!(!fixture.app.screen().enabled(INSPECT).unwrap());
    assert!(screen_has(fixture.app.screen(), "1661"));

    owner.hold_reset.store(false, Ordering::SeqCst);
    owner.reset_gate.notify_one();
    wait_for_text(
        &mut fixture.app,
        "receipt waits for a fresh observation",
        "Counts cleared; waiting for a fresh observation",
    );
    assert!(!fixture.app.screen().enabled(RESET).unwrap());

    owner.publish_deferred_reset();
    fixture.app.press(REFRESH).unwrap();
    wait_for_hits_cleared(&mut fixture.app, "fresh readback completes the reset");
    assert!(screen_has(
        fixture.app.screen(),
        "Local simulation statistics for the observed document"
    ));
    assert!(!fixture.app.screen().enabled(RESET).unwrap());
}

#[test]
fn mounted_rules_statistics_inspector_locale_path() {
    let owner = fixture();
    let mut fixture = start(owner.clone());
    let screen = fixture.app.screen();
    assert!(screen_has(
        screen,
        "Local simulation statistics for the observed document"
    ));
    assert!(screen_has(screen, "Clear Hit Counters"));
    assert!(screen_has(screen, "1661"));

    owner.publish_language(LanguagePreference::SimplifiedChinese);
    fixture.app.press(REFRESH).unwrap();
    wait_for_text(
        &mut fixture.app,
        "Chinese statistics copy renders",
        "已观测文档的本地模拟统计",
    );
    let screen = fixture.app.screen();
    assert!(screen_has(screen, "1661"));
    assert!(screen_has(screen, "清空命中计数"));
    assert!(screen_has(screen, "本地追踪命中统计与规则审计"));
    assert!(!screen_has(
        screen,
        "Local simulation statistics for the observed document"
    ));
}
