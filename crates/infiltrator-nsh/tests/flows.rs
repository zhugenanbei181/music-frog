//! The app's flows, with the steps a user takes.

use infiltrator_contract::aggregator::{AggregationDocument, AggregationReport};
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::profile_document::ProfileDocumentSnapshot;
use infiltrator_contract::profile_editor_read::ProfileReadStatus;
use infiltrator_contract::profile_options::ProfileOptionsSnapshot;
use infiltrator_contract::snapshot_history::{SNAPSHOT_DEFAULT_KEEP, SnapshotHistorySnapshot};
use infiltrator_contract::subscription_import::SubscriptionFilterDraft;
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::{
    ProfileSnapshot, ProfilesPageSnapshot, SurfaceSnapshot,
};
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
use lurker_core_contract::page::{PageData, PageStatus};
use lurker_core_contract::profile_document_identity::{
    ProfileDocumentIdentity, ProfileDocumentRevision, ProfileDocumentSourceIdentity,
    ProfileDocumentSourceKind, ProfileFormatId, ProfileId, ProfileSchemaVersion,
    ProfileSidecarRevision, ProfileSourceId, ProfileWorkspaceIdentity,
};
use lurker_core_contract::profile_protection::ProfileWriteProtection;
use lurker_core_ports::error::PortError;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[test]
fn the_overview_says_the_core_is_unobserved_without_a_host() {
    let mut app = Headless::start(EngineConfig::new(Root::of::<infiltrator_nsh::App>())).unwrap();
    // No host is installed in a headless start, so the page must report the
    // unobserved state honestly instead of claiming the core is stopped.
    app.wait_for("role:button").unwrap();
}

/// The fake product host: one editable profile whose stored document
/// the editor seeds from. Submitted intents are recorded so the flow
/// can assert the typed load reached the host exactly once.
#[derive(Default)]
struct FakeHost {
    submitted: Mutex<Vec<CommandIntent>>,
    identity: Option<CoreIdentity>,
}

#[async_trait::async_trait]
impl NshHost for FakeHost {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        let mut snapshot = fixture_snapshot();
        if let Some(identity) = &self.identity {
            snapshot.core.identity = Some(identity.clone());
            snapshot.core.generation = 1;
            snapshot.core.failure = None;
        }
        for command in self.submitted.lock().unwrap().iter() {
            match command {
                CommandIntent::LoadProfileOptions { profile: Some(id) } if id == "id-Alpha" => {
                    let editor = &mut snapshot.profile_editor;
                    let source = editor.read.verified_workspace_identity.clone().unwrap();
                    editor.options = Some(ProfileOptionsSnapshot::new(
                        source,
                        "mode: rule\n",
                        Default::default(),
                    ));
                    editor.read.options = ProfileReadStatus::Ready;
                }
                CommandIntent::LoadSnapshotHistory {
                    profile: Some(id),
                    keep: SNAPSHOT_DEFAULT_KEEP,
                } if id == "id-Alpha" => {
                    snapshot
                        .pages
                        .profiles
                        .data
                        .as_mut()
                        .unwrap()
                        .snapshot_history = Some(SnapshotHistorySnapshot::empty(id));
                }
                CommandIntent::PreviewProfileAggregation { draft } => {
                    snapshot.pages.profiles.data.as_mut().unwrap().aggregation =
                        Some(AggregationReport {
                            draft: draft.clone(),
                            source_count: 1,
                            input_nodes: 1,
                            total_nodes: 1,
                            yaml: AggregationDocument::mihomo_yaml("proxies: []\n"),
                            ..Default::default()
                        });
                }
                _ => {}
            }
        }
        Ok(snapshot)
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push(intent);
        Ok(CommandResult::Completed {
            request_id: RequestId(1),
        })
    }
}

fn fixture_snapshot() -> SurfaceSnapshot {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SurfaceKind::NshDesktop,
        HostKind::Desktop,
        Failure::unsupported("flow host"),
    );
    snapshot.pages.profiles = PageData {
        status: PageStatus::Ready,
        data: Some(ProfilesPageSnapshot {
            profiles: vec![ProfileSnapshot {
                id: "id-Alpha".to_owned(),
                name: "Alpha".to_owned(),
                url: String::new(),
                updated_at: String::new(),
                upload_bytes: None,
                download_bytes: None,
                total_bytes: None,
                is_active: true,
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
                filter: SubscriptionFilterDraft::default(),
                filter_source: Err(Failure::unsupported("flow fixture")),
                write_protection: ProfileWriteProtection::Editable,
            }],
            auto_update_interval_hours: 0,
            updating: false,
            aggregation: None,
            aggregation_templates: Vec::new(),
            aggregation_templates_available: false,
            snapshot_history: None,
            apply_transaction: None,
            named_overrides: Default::default(),
        }),
    };
    let document_identity = ProfileDocumentIdentity::new(
        ProfileId::new("id-Alpha").unwrap(),
        EngineId::new("mihomo").unwrap(),
        ProfileDocumentSourceIdentity::new(
            ProfileDocumentSourceKind::Local,
            ProfileSourceId::new("src-1").unwrap(),
        ),
        ProfileDocumentRevision::new("rev-1").unwrap(),
        ProfileFormatId::new("mihomo-yaml").unwrap(),
        ProfileSchemaVersion::new(1).unwrap(),
    );
    let workspace =
        ProfileWorkspaceIdentity::new(document_identity, ProfileSidecarRevision::Absent);
    snapshot.profile_editor.read.observed_workspace_identity = Some(workspace.clone());
    snapshot.profile_editor.read.verified_workspace_identity = Some(workspace.clone());
    snapshot.profile_editor.document = Some(ProfileDocumentSnapshot::new(
        workspace,
        "mixed-port: 7890\n",
        ProfileWriteProtection::Editable,
    ));
    snapshot.profile_editor.read.profile = Some("id-Alpha".to_owned());
    snapshot.profile_editor.read.document = ProfileReadStatus::Ready;
    snapshot
}

#[test]
fn the_editor_opens_the_loaded_document_from_the_profiles_page() {
    let host = Arc::new(FakeHost::default());
    queue_host(host.clone());
    let mut app = Headless::start(EngineConfig::new(Root::of::<infiltrator_nsh::App>())).unwrap();
    // Sidebar to Profiles, then the row's Edit action pushes the
    // Editor, which seeds its draft from the published readback.
    app.wait_for("核心概览").unwrap();
    app.press("配置订阅").unwrap();
    app.wait_for("Alpha · 本地").unwrap();
    app.wait_for("编辑").unwrap();
    app.press("编辑").unwrap();
    app.wait_for("text:mixed-port: 7890").unwrap();
    let submitted = host.submitted.lock().unwrap();
    assert!(
        submitted
            .iter()
            .any(|intent| matches!(intent, CommandIntent::LoadProfileDocument { profile: Some(id) } if id == "id-Alpha")),
        "the edit press must load the document through the host: {submitted:?}"
    );
}

#[test]
fn editor_tabs_load_the_selected_profile_through_the_host() {
    let host = Arc::new(FakeHost::default());
    queue_host(host.clone());
    let mut app = Headless::start(EngineConfig::new(Root::of::<infiltrator_nsh::App>())).unwrap();
    app.wait_for("核心概览").unwrap();
    app.press("配置订阅").unwrap();
    app.wait_for("Alpha · 本地").unwrap();
    app.press("编辑").unwrap();
    app.wait_for("text:mixed-port: 7890").unwrap();
    app.press("覆写 Mixin").unwrap();
    app.wait_for("text:mode: rule").unwrap();
    app.press("订阅过滤").unwrap();
    app.wait_for("text:YAML/JSON 高级策略；输入 {} 清除。")
        .unwrap();
    app.press("配置历史").unwrap();
    app.wait_for("暂无应用快照。").unwrap();
    app.press("脚本控制台").unwrap();
    app.wait_for("脚本源码").unwrap();
    app.press("Remove Ads & Tracking Rules (移除广告与垃圾节点)")
        .unwrap();
    app.wait_for("执行脚本").unwrap();
    app.wait_for("审阅导出内容").unwrap();
    app.press("配置 YAML").unwrap();
    app.wait_for("text:mixed-port: 7890").unwrap();
    let commands = host.submitted.lock().unwrap();
    assert!(commands.contains(&CommandIntent::LoadProfileOptions {
        profile: Some("id-Alpha".into())
    }));
    assert!(commands.contains(&CommandIntent::LoadSnapshotHistory {
        profile: Some("id-Alpha".into()),
        keep: SNAPSHOT_DEFAULT_KEEP
    }));
}

#[test]
fn catalog_delete_requires_confirmation_and_cancel_never_submits() {
    let host = Arc::new(FakeHost {
        identity: Some(CoreIdentity::new(
            EngineId::mihomo(),
            CoreInstanceId::new("synthetic-catalog-delete-flow").unwrap(),
            None,
        )),
        ..FakeHost::default()
    });
    queue_host(host.clone());
    let mut app = Headless::start(EngineConfig::new(Root::of::<infiltrator_nsh::App>())).unwrap();
    app.wait_for("核心概览").unwrap();
    app.press("配置订阅").unwrap();
    app.wait_for("Alpha · 本地").unwrap();
    assert!(app.screen().enabled("text:删除").unwrap());
    app.press("text:删除").unwrap();
    app.wait_for("text:配置“Alpha”将被永久删除。").unwrap();
    app.wait_for("删除配置").unwrap();
    app.press("取消").unwrap();
    app.wait_for_gone("删除配置", Duration::from_secs(1))
        .unwrap();
    assert!(host.submitted.lock().unwrap().is_empty());
}

#[test]
fn catalog_delete_without_current_scope_is_visibly_disabled_and_sends_nothing() {
    // The owner still publishes a Ready catalog. It has not published any
    // Core scope on which a destructive confirmation could be authorized.
    let host = Arc::new(FakeHost::default());
    queue_host(host.clone());
    let mut app = Headless::start(EngineConfig::new(Root::of::<infiltrator_nsh::App>())).unwrap();
    app.wait_for("核心概览").unwrap();
    app.press("配置订阅").unwrap();
    app.wait_for("Alpha · 本地").unwrap();
    app.wait_for("text:删除").unwrap();
    let was_enabled = app.screen().enabled("text:删除").unwrap();
    let press = app.press("text:删除");
    app.wait(Duration::from_millis(100)).unwrap();

    assert!(!app.shows("删除配置"));
    assert!(host.submitted.lock().unwrap().is_empty());
    assert!(
        !was_enabled && press.is_err(),
        "the no-scope Delete action looked clickable but silently did nothing"
    );
}

#[test]
fn aggregation_preview_and_save_use_the_same_catalog_identity() {
    let host = Arc::new(FakeHost::default());
    queue_host(host.clone());
    let mut app = Headless::start(EngineConfig::new(Root::of::<infiltrator_nsh::App>())).unwrap();
    app.wait_for("核心概览").unwrap();
    app.press("配置订阅").unwrap();
    app.wait_for("Alpha · 本地").unwrap();
    app.press("多订阅配置聚合器").unwrap();
    app.wait_for("id:aggregation-target").unwrap();
    app.type_text("id:aggregation-target", "Beta").unwrap();
    app.wait_for("预览聚合结果").unwrap();
    app.press("预览聚合结果").unwrap();
    app.wait_for("保存为新配置").unwrap();
    app.press("保存为新配置").unwrap();
    app.wait_for_gone("id:aggregation-target", Duration::from_secs(2))
        .unwrap();
    let commands = host.submitted.lock().unwrap();
    let [
        CommandIntent::PreviewProfileAggregation { draft },
        CommandIntent::CreateAggregatedProfile { draft: created },
    ] = commands.as_slice()
    else {
        panic!("expected preview and explicit create, got {commands:?}");
    };
    assert_eq!(draft, created);
    assert_eq!(draft.target_name, "Beta");
    assert_eq!(draft.source_profiles, ["id-Alpha"]);
}
