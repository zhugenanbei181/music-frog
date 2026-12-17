//! User-path evidence for NSH profile operations. Every test drives the
//! production app controls. Only the host is replaced; it records typed
//! commands, chooses terminal outcomes, and authors independent readbacks.
use infiltrator_contract::aggregator::{AggregationDocument, AggregationReport};
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::profile_import::ProfileImportNetworkPolicy;
use infiltrator_contract::subscription_import::SubscriptionImportChannel;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{
    ProfileSnapshot, ProfilesPageSnapshot, SurfaceSnapshot,
};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::profile_protection::ProfileWriteProtection;
use lurker_core_ports::error::PortError;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(3);
const ORIGIN: &str = "origin-profile-id";
const ORIGIN_CARD: &str = "Origin catalog · 订阅";
const OLD_TIME: &str = "2026-07-10T01:00:00Z";
const NEW_TIME: &str = "2026-07-10T02:00:00Z";
const IMPORT_OPEN: &str = "多渠道导入 (URL / 本地 / 剪贴板)";
const IMPORT: &str = "id:profile-import-modal";
const NAME: &str = "id:profile-import-name";
const SOURCE: &str = "id:profile-import-source";
const CONFIRM: &str = "id:profile-import-confirm";
const GOOD_URL: &str = "https://profiles.example.test/new.yaml";
const OLD_OWNER_URL: &str = "https://profiles.example.test/old-owner.yaml";
const BAD_URL: &str = "https://profiles.example.test/unsupported.txt";
const ECHO_URL: &str =
    "https://profiles.example.test/synthetic-only-path-grove?opaque=synthetic-only-query-dune";
const FIXTURE_PATH_MARKER: &str = "synthetic-only-path-grove";
const FIXTURE_QUERY_MARKER: &str = "synthetic-only-query-dune";
const IMPORT_REFUSAL: &str = "The imported document is not a supported config";
const REFRESH_REFUSAL: &str = "Subscription provider did not respond";
const AGGREGATE_OPEN: &str = "多订阅配置聚合器";
const TARGET: &str = "id:aggregation-target";
const PREVIEW: &str = "预览聚合结果";
const CREATE: &str = "保存为新配置";
const PREVIEW_READBACK: &str = "owner-published-aggregate-node";
const PREVIEW_REFUSAL: &str = "Owner refused the selected aggregation";
const CREATE_REFUSAL: &str = "Owner refused to save the rendered aggregation";
static BOOT: Mutex<()> = Mutex::new(());

struct ProfileOwner {
    scope: CoreScope,
    inner: Mutex<State>,
}

struct State {
    generation_offset: u64,
    profiles: ProfilesPageSnapshot,
    submitted: Vec<CommandIntent>,
    refuse_refresh_once: bool,
    refuse_create: bool,
}

#[async_trait::async_trait]
impl NshHost for ProfileOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        let mut snapshot =
            SurfaceSnapshot::unavailable(SURFACE, HostKind::Desktop, Failure::unsupported("test"));
        let state = self.inner.lock().unwrap();
        let scope = self.scope_for(&state);
        snapshot.core.identity = Some(scope.identity.clone());
        snapshot.core.generation = scope.generation.value();
        snapshot.core.lifecycle = CoreLifecycle::Stopped;
        snapshot.core.failure = None;
        assert_eq!(snapshot.core.scope(), Some(scope));
        snapshot.pages.profiles = PageData::ready(state.profiles.clone());
        Ok(snapshot)
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("an NSH profile action must carry its rendered owner scope")
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let mut state = self.inner.lock().unwrap();
        assert_eq!(scope, Some(self.scope_for(&state)));
        state.submitted.push(intent.clone());
        let request_id = RequestId(state.submitted.len() as u64);
        let failure = match intent {
            CommandIntent::ImportSubscription {
                profile_id,
                channel: SubscriptionImportChannel::Url,
                source,
                network_policy: ProfileImportNetworkPolicy::Direct,
            } => match source.as_str() {
                GOOD_URL => {
                    state.profiles.profiles.push(profile(
                        &profile_id,
                        "Imported by the owner",
                        GOOD_URL,
                    ));
                    None
                }
                OLD_OWNER_URL => {
                    // Return the just-retired owner's Completed, but let the
                    // post-command read observe a different generation.
                    state.generation_offset += 1;
                    None
                }
                ECHO_URL => {
                    let attempts = state
                        .submitted
                        .iter()
                        .filter(|intent| {
                            matches!(intent, CommandIntent::ImportSubscription { source, .. } if source == ECHO_URL)
                        })
                        .count();
                    if attempts == 1 {
                        // Match the shape of the real request adapter's
                        // error, but never construct a client or send a request.
                        Some(Failure::new(
                            ErrorCode::Network,
                            format!("error sending request for url ({source})"),
                            true,
                        ))
                    } else {
                        state.profiles.profiles.push(profile(
                            &profile_id,
                            "Imported after a manual retry",
                            ECHO_URL,
                        ));
                        None
                    }
                }
                BAD_URL => Some(Failure::new(
                    ErrorCode::Configuration,
                    IMPORT_REFUSAL,
                    false,
                )),
                _ => panic!("unexpected import: {profile_id} / {source}"),
            },
            CommandIntent::ImportSubscription {
                profile_id,
                channel: SubscriptionImportChannel::Clipboard,
                source,
                network_policy: ProfileImportNetworkPolicy::Direct,
            } => {
                assert!(
                    source.is_empty(),
                    "only the owner can read the submitted clipboard"
                );
                state
                    .profiles
                    .profiles
                    .push(profile(&profile_id, "Owner's clipboard", ""));
                None
            }
            CommandIntent::UpdateProfile { profile_id } => {
                assert_eq!(profile_id, ORIGIN);
                if state.refuse_refresh_once {
                    state.refuse_refresh_once = false;
                    Some(Failure::new(ErrorCode::Network, REFRESH_REFUSAL, true))
                } else {
                    let observed = &mut state.profiles.profiles[0];
                    observed.updated_at = NEW_TIME.into();
                    observed.etag = Some("\"owner-v2\"".to_owned());
                    None
                }
            }
            CommandIntent::PreviewProfileAggregation { draft } => {
                assert_eq!(draft.source_profiles, [ORIGIN]);
                if draft.target_name == "Rejected preview" {
                    Some(Failure::new(
                        ErrorCode::InvalidState,
                        PREVIEW_REFUSAL,
                        false,
                    ))
                } else {
                    state.profiles.aggregation = Some(AggregationReport {
                        draft,
                        source_count: 1,
                        input_nodes: 1,
                        total_nodes: 1,
                        yaml: AggregationDocument::mihomo_yaml(format!(
                            "proxies:\n  - name: {PREVIEW_READBACK}\n    type: http\n"
                        )),
                        ..Default::default()
                    });
                    None
                }
            }
            CommandIntent::CreateAggregatedProfile { draft } => {
                assert_eq!(
                    state
                        .profiles
                        .aggregation
                        .as_ref()
                        .map(|report| &report.draft),
                    Some(&draft),
                    "create must carry the exact draft read back and reviewed"
                );
                if state.refuse_create {
                    Some(Failure::new(ErrorCode::InvalidState, CREATE_REFUSAL, true))
                } else {
                    state.profiles.profiles.push(profile(
                        &draft.target_name,
                        "Created by the owner",
                        "",
                    ));
                    None
                }
            }
            other => panic!("unexpected owner command: {other:?}"),
        };
        Ok(match failure {
            Some(failure) => CommandResult::Rejected {
                request_id,
                failure,
            },
            None => CommandResult::Completed { request_id },
        })
    }
}

impl ProfileOwner {
    fn scope_for(&self, state: &State) -> CoreScope {
        let mut scope = self.scope.clone();
        scope.generation = (scope.generation.value() + state.generation_offset).into();
        scope
    }

    fn submitted(&self) -> Vec<CommandIntent> {
        self.inner.lock().unwrap().submitted.clone()
    }

    fn catalog_len(&self) -> usize {
        self.inner.lock().unwrap().profiles.profiles.len()
    }
}

fn profile(id: &str, name: &str, url: &str) -> ProfileSnapshot {
    ProfileSnapshot {
        id: id.into(),
        name: name.into(),
        url: url.into(),
        updated_at: OLD_TIME.into(),
        upload_bytes: None,
        download_bytes: None,
        total_bytes: None,
        is_active: id == ORIGIN,
        user_agent: String::new(),
        insecure_skip_verify: false,
        etag: None,
        last_modified: None,
        has_backup: false,
        cron_expression: None,
        auto_update_enabled: false,
        update_interval_hours: None,
        next_update: None,
        auto_reload_core: true,
        filter: Default::default(),
        filter_source: Err(Failure::unsupported("not exercised")),
        write_protection: ProfileWriteProtection::Editable,
    }
}

fn start(refuse_create: bool) -> (MutexGuard<'static, ()>, Headless, Arc<ProfileOwner>) {
    let lock = BOOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let owner = Arc::new(ProfileOwner {
        scope: CoreScope {
            identity: CoreIdentity::new(
                EngineId::mihomo(),
                CoreInstanceId::new("pilot-data").unwrap(),
                None,
            ),
            generation: 42_u64.into(),
            session_token: None,
        },
        inner: Mutex::new(State {
            generation_offset: 0,
            profiles: ProfilesPageSnapshot {
                profiles: vec![profile(
                    ORIGIN,
                    "Origin catalog",
                    "https://test.example/origin",
                )],
                auto_update_interval_hours: 0,
                updating: false,
                aggregation: None,
                aggregation_templates: Vec::new(),
                aggregation_templates_available: false,
                snapshot_history: None,
                apply_transaction: None,
                named_overrides: Default::default(),
            },
            submitted: Vec::new(),
            refuse_refresh_once: true,
            refuse_create,
        }),
    });
    queue_host(owner.clone());
    let mut app = Headless::start(EngineConfig::new(Root::of::<App>())).unwrap();
    app.wait_for("核心概览").unwrap();
    app.press("配置订阅").unwrap();
    app.wait_for(ORIGIN_CARD).unwrap();
    (lock, app, owner)
}

fn type_import(app: &mut Headless, name: &str, url: &str) {
    app.press(IMPORT_OPEN).unwrap();
    app.wait_for(IMPORT).unwrap();
    app.type_text(NAME, name).unwrap();
    app.type_text(SOURCE, url).unwrap();
}

fn import_request(name: &str, url: &str) -> CommandIntent {
    CommandIntent::ImportSubscription {
        profile_id: name.into(),
        channel: SubscriptionImportChannel::Url,
        source: url.into(),
        network_policy: ProfileImportNetworkPolicy::Direct,
    }
}

fn assert_field(app: &Headless, selector: &str, expected: &str) {
    assert_eq!(
        app.screen().input_field_text(selector).unwrap(),
        Some(expected)
    );
}

fn assert_panel_text(app: &mut Headless, id: &str, expected: &str) {
    app.wait_until(expected, TIMEOUT, |screen| {
        screen.layout_nodes().iter().any(|node| {
            node.test_id.as_deref() == Some(id)
                && !node.hidden
                && node
                    .text
                    .as_ref()
                    .is_some_and(|t| t.text.visible_text().contains(expected))
        })
    })
    .unwrap();
}

fn assert_row_timestamp(app: &mut Headless, timestamp: &str) {
    app.wait_until(timestamp, TIMEOUT, |screen| {
        screen.texts().iter().any(|text| text.contains(timestamp))
    })
    .unwrap();
}

#[test]
fn profiles_import_modal_success_submits_and_shows_the_owner_catalog() {
    let (_boot, mut app, owner) = start(false);
    type_import(&mut app, "  New catalog ID  ", GOOD_URL);
    assert!(owner.submitted().is_empty());
    app.press(CONFIRM).unwrap();

    app.wait_for_gone(IMPORT, TIMEOUT).unwrap();
    app.wait_for("Imported by the owner · 订阅").unwrap();
    assert_eq!(
        owner.submitted(),
        [import_request("New catalog ID", GOOD_URL)]
    );
    assert_eq!(owner.catalog_len(), 2);
}

#[test]
fn profiles_import_modal_cancel_discards_its_draft_without_owner_write() {
    let (_boot, mut app, owner) = start(false);
    type_import(&mut app, "Discarded draft", GOOD_URL);
    app.press("id:profile-import-modal >> 取消").unwrap();
    app.wait_for_gone(IMPORT, TIMEOUT).unwrap();
    app.wait_for(ORIGIN_CARD).unwrap();
    assert_eq!(owner.catalog_len(), 1);
    assert!(owner.submitted().is_empty());

    app.press(IMPORT_OPEN).unwrap();
    app.wait_for(IMPORT).unwrap();
    assert_field(&app, NAME, "");
    assert_field(&app, SOURCE, "");
    assert!(!app.screen().enabled(CONFIRM).unwrap());
}

#[test]
fn profiles_import_modal_error_keeps_the_draft_and_the_owner_catalog() {
    let (_boot, mut app, owner) = start(false);
    type_import(&mut app, "Invalid document", BAD_URL);
    app.press(CONFIRM).unwrap();
    assert_panel_text(&mut app, "profile-import-error", "配置无效");

    assert_field(&app, NAME, "Invalid document");
    assert_field(&app, SOURCE, BAD_URL);
    assert!(app.screen().enabled(CONFIRM).unwrap());
    assert_eq!(
        owner.submitted(),
        [import_request("Invalid document", BAD_URL)]
    );
    assert_eq!(owner.catalog_len(), 1);
}

#[test]
fn profiles_import_modal_retired_core_success_cannot_dismiss_or_resubmit() {
    let (_boot, mut app, owner) = start(false);
    type_import(&mut app, "Old owner draft", OLD_OWNER_URL);
    app.press(CONFIRM).unwrap();

    assert_panel_text(&mut app, "profile-import-error", "内核已切换");
    assert!(app.screen().matches(IMPORT).unwrap());
    assert!(!app.screen().enabled(CONFIRM).unwrap());
    assert!(app.press(CONFIRM).is_err());
    assert_eq!(
        owner.submitted(),
        [import_request("Old owner draft", OLD_OWNER_URL)]
    );
    assert_eq!(owner.catalog_len(), 1);

    app.press("id:profile-import-modal >> 取消").unwrap();
    app.wait_for_gone(IMPORT, TIMEOUT).unwrap();
    type_import(&mut app, "Fresh owner draft", GOOD_URL);
    app.press(CONFIRM).unwrap();
    app.wait_for("Imported by the owner · 订阅").unwrap();
    assert_eq!(
        owner.submitted(),
        [
            import_request("Old owner draft", OLD_OWNER_URL),
            import_request("Fresh owner draft", GOOD_URL),
        ]
    );
}

#[test]
fn profiles_import_modal_clipboard_is_authoritative_only_on_confirm() {
    let (_boot, mut app, owner) = start(false);
    app.set_clipboard(Some("NSH VM clipboard, not the owner's".into()));
    app.press(IMPORT_OPEN).unwrap();
    app.wait_for(IMPORT).unwrap();
    app.press("从剪贴板导入").unwrap();
    app.wait_for("确认后将读取系统剪贴板中的内容。").unwrap();
    app.wait_for_gone(SOURCE, TIMEOUT).unwrap();
    app.type_text(NAME, "Clipboard import").unwrap();
    assert!(owner.submitted().is_empty());

    app.press(CONFIRM).unwrap();
    app.wait_for_gone(IMPORT, TIMEOUT).unwrap();
    app.wait_for("Owner's clipboard · 本地").unwrap();
    assert_eq!(
        owner.submitted(),
        [CommandIntent::ImportSubscription {
            profile_id: "Clipboard import".into(),
            channel: SubscriptionImportChannel::Clipboard,
            source: String::new(),
            network_policy: ProfileImportNetworkPolicy::Direct,
        }]
    );
}

fn fail_refresh(app: &mut Headless) -> CommandIntent {
    assert_row_timestamp(app, OLD_TIME);
    app.press("id:profile-refresh").unwrap();
    assert_panel_text(app, "profile-refresh-result", REFRESH_REFUSAL);
    app.wait_for("重试").unwrap();
    assert_row_timestamp(app, OLD_TIME);
    CommandIntent::UpdateProfile {
        profile_id: ORIGIN.into(),
    }
}

#[test]
fn profiles_subscription_error_displays_the_exact_rows_owner_refusal() {
    let (_boot, mut app, owner) = start(false);
    let refresh = fail_refresh(&mut app);
    assert_eq!(owner.submitted(), [refresh]);
    assert!(!app.shows("订阅更新成功"));
    assert_eq!(owner.catalog_len(), 1);
}

#[test]
fn profiles_subscription_error_retry_reads_the_owners_new_version() {
    let (_boot, mut app, owner) = start(false);
    let refresh = fail_refresh(&mut app);
    app.press("重试").unwrap();

    assert_panel_text(&mut app, "profile-refresh-result", "订阅更新成功");
    assert_row_timestamp(&mut app, NEW_TIME);
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|text| text.contains(REFRESH_REFUSAL))
    );
    assert_eq!(owner.submitted(), [refresh.clone(), refresh]);
}

fn begin_aggregation(app: &mut Headless, name: &str) {
    app.press(AGGREGATE_OPEN).unwrap();
    app.wait_for(TARGET).unwrap();
    app.type_text(TARGET, name).unwrap();
    app.wait_for(PREVIEW).unwrap();
    app.press(PREVIEW).unwrap();
}

fn assert_preview(app: &mut Headless) {
    assert_panel_text(app, "aggregation-preview", PREVIEW_READBACK);
    app.wait_for(CREATE).unwrap();
}

#[test]
fn profiles_aggregator_preview_success_saves_the_owner_reviewed_draft() {
    let (_boot, mut app, owner) = start(false);
    begin_aggregation(&mut app, "  Merge ID  ");
    assert_preview(&mut app);
    assert_eq!(owner.catalog_len(), 1);
    app.press(CREATE).unwrap();

    app.wait_for_gone(TARGET, TIMEOUT).unwrap();
    app.wait_for("Created by the owner · 本地").unwrap();
    let commands = owner.submitted();
    let [
        CommandIntent::PreviewProfileAggregation { draft },
        CommandIntent::CreateAggregatedProfile { draft: saved },
    ] = commands.as_slice()
    else {
        panic!("unexpected owner commands: {commands:?}");
    };
    assert_eq!(draft, saved);
    assert_eq!(draft.source_profiles, [ORIGIN]);
    assert_eq!(draft.target_name, "Merge ID");
    assert!(!draft.activate_after_create);
}

#[test]
fn profiles_aggregator_preview_cancel_never_saves_or_reuses_the_preview() {
    let (_boot, mut app, owner) = start(false);
    begin_aggregation(&mut app, "Discarded merge");
    assert_preview(&mut app);
    app.press("取消").unwrap();
    app.wait_for_gone(TARGET, TIMEOUT).unwrap();

    app.press(AGGREGATE_OPEN).unwrap();
    app.wait_for(TARGET).unwrap();
    assert_field(&app, TARGET, "");
    app.type_text(TARGET, "Discarded merge").unwrap();
    app.wait_for(PREVIEW).unwrap();
    assert!(!app.shows(CREATE));
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|text| text.contains(PREVIEW_READBACK))
    );
    assert!(matches!(
        owner.submitted().as_slice(),
        [CommandIntent::PreviewProfileAggregation { draft }] if draft.target_name == "Discarded merge"
    ));
    assert_eq!(owner.catalog_len(), 1);
}

#[test]
fn profiles_aggregator_preview_error_does_not_authorize_creation() {
    let (_boot, mut app, owner) = start(false);
    begin_aggregation(&mut app, "Rejected preview");
    assert_panel_text(&mut app, "aggregation-error", PREVIEW_REFUSAL);
    assert_field(&app, TARGET, "Rejected preview");
    assert!(!app.shows(CREATE));
    assert_eq!(owner.catalog_len(), 1);
    assert!(matches!(
        owner.submitted().as_slice(),
        [CommandIntent::PreviewProfileAggregation { draft }] if draft.target_name == "Rejected preview"
    ));
}

#[test]
fn profiles_aggregator_preview_save_refusal_keeps_the_catalog_unchanged() {
    let (_boot, mut app, owner) = start(true);
    begin_aggregation(&mut app, "Rejected save");
    assert_preview(&mut app);
    app.press(CREATE).unwrap();

    assert_panel_text(&mut app, "aggregation-error", CREATE_REFUSAL);
    assert_field(&app, TARGET, "Rejected save");
    assert!(!app.shows(CREATE));
    assert_eq!(owner.catalog_len(), 1);
    assert!(matches!(
        owner.submitted().as_slice(),
        [CommandIntent::PreviewProfileAggregation { draft },
        CommandIntent::CreateAggregatedProfile { draft: saved }] if draft == saved
    ));
}

fn has_echoed_source(text: &str) -> bool {
    text.contains(FIXTURE_PATH_MARKER) || text.contains(FIXTURE_QUERY_MARKER)
}

#[test]
fn profiles_import_diagnostics_do_not_repeat_the_source_in_the_error_panel() {
    let (_boot, mut app, owner) = start(false);
    type_import(&mut app, "Private source draft", ECHO_URL);
    app.press(CONFIRM).unwrap();
    app.wait_for("id:profile-import-error").unwrap();
    assert_field(&app, NAME, "Private source draft");
    assert_field(&app, SOURCE, ECHO_URL);
    assert_eq!(
        owner.submitted(),
        [import_request("Private source draft", ECHO_URL)]
    );
    assert_eq!(owner.catalog_len(), 1);

    let nodes = app.screen().layout_nodes();
    let visible_error = nodes
        .iter()
        .find(|node| node.test_id.as_deref() == Some("profile-import-error") && !node.hidden)
        .and_then(|node| node.text.as_ref())
        .expect("the mounted form must explain the refusal")
        .text
        .visible_text();
    assert!(!visible_error.trim().is_empty());
    assert!(
        !has_echoed_source(visible_error.as_ref()),
        "the refusal repeated private source details outside the intentional input"
    );
}

#[test]
fn profiles_import_diagnostics_do_not_leave_the_source_in_the_shell_after_cancel() {
    let (_boot, mut app, owner) = start(false);
    type_import(&mut app, "Cancelled source draft", ECHO_URL);
    app.press(CONFIRM).unwrap();
    app.wait_for("id:profile-import-error").unwrap();

    app.press("id:profile-import-modal >> 取消").unwrap();
    app.wait_for_gone(IMPORT, TIMEOUT).unwrap();
    app.wait_for(ORIGIN_CARD).unwrap();
    assert_eq!(
        owner.submitted(),
        [import_request("Cancelled source draft", ECHO_URL)]
    );
    assert_eq!(owner.catalog_len(), 1);
    assert!(
        app.screen()
            .texts()
            .iter()
            .all(|text| !has_echoed_source(text)),
        "the shell kept private import details after the form was cancelled"
    );
}

#[test]
fn profiles_import_diagnostics_keep_the_exact_input_for_one_explicit_retry() {
    let (_boot, mut app, owner) = start(false);
    type_import(&mut app, "Explicit retry draft", ECHO_URL);
    app.press(CONFIRM).unwrap();
    app.wait_for("id:profile-import-error").unwrap();
    assert_field(&app, NAME, "Explicit retry draft");
    assert_field(&app, SOURCE, ECHO_URL);
    assert_eq!(
        owner.submitted(),
        [import_request("Explicit retry draft", ECHO_URL)]
    );

    app.press(CONFIRM).unwrap();
    app.wait_for_gone(IMPORT, TIMEOUT).unwrap();
    app.wait_for("Imported after a manual retry · 订阅")
        .unwrap();
    let request = import_request("Explicit retry draft", ECHO_URL);
    assert_eq!(owner.submitted(), [request.clone(), request]);
    assert_eq!(owner.catalog_len(), 2);
}
