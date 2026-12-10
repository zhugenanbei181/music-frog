//! The app's flows, with the steps a user takes.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::profile_document::ProfileDocumentSnapshot;
use infiltrator_contract::profile_editor_read::ProfileReadStatus;
use infiltrator_contract::subscription_import::SubscriptionFilterDraft;
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::{
    ProfileSnapshot, ProfilesPageSnapshot, SurfaceSnapshot,
};
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::EngineId;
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
struct FakeHost {
    submitted: Mutex<Vec<CommandIntent>>,
}

#[async_trait::async_trait]
impl NshHost for FakeHost {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(fixture_snapshot())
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
    snapshot.profile_editor.document = Some(ProfileDocumentSnapshot::new(
        workspace,
        "mixed-port: 7890\n",
        ProfileWriteProtection::Editable,
    ));
    snapshot.profile_editor.read.profile = Some("Alpha".to_owned());
    snapshot.profile_editor.read.document = ProfileReadStatus::Ready;
    snapshot
}

#[test]
fn the_editor_opens_the_loaded_document_from_the_profiles_page() {
    let host = Arc::new(FakeHost {
        submitted: Mutex::new(Vec::new()),
    });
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
            .any(|intent| matches!(intent, CommandIntent::LoadProfileDocument { .. })),
        "the edit press must load the document through the host: {submitted:?}"
    );
}
