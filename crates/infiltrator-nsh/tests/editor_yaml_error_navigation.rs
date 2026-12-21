//! test-intent: behavior
//! The mounted NSH Editor renders the owner's shared document inspection: a
//! valid document shows the shared valid status without diagnostic navigation,
//! and an invalid document lists the owner's diagnostics whose press moves the
//! editor caret and viewport to the reported line without editing the document.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::profile_document::{DocumentInspection, ProfileDocumentSnapshot};
use infiltrator_contract::profile_editor_read::{
    ProfileEditorReadSnapshot, ProfileEditorSnapshot, ProfileReadStatus,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{
    ProfileSnapshot, ProfilesPageSnapshot, SurfaceSnapshot,
};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::profile_document::{DocumentDiagnosticSnapshot, DocumentValidation};
use lurker_core_contract::profile_document_identity::{
    ProfileDocumentIdentity, ProfileDocumentRevision, ProfileDocumentSourceIdentity,
    ProfileDocumentSourceKind, ProfileFormatId, ProfileId, ProfileSchemaVersion,
    ProfileSidecarRevision, ProfileSourceId, ProfileWorkspaceIdentity,
};
use lurker_core_contract::profile_protection::ProfileWriteProtection;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::ViewKind;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const PROFILE: &str = "editor-inspection-fixture";
const PROFILE_NAV: &str = "id:shell-side-profiles";
const PROFILE_ROW: &str = "id:profile-activate-editor-inspection-fixture";
const EDIT: &str = "text:Edit";
const STATUS: &str = "id:editor-inspection-status";
const DIAGNOSTIC_0: &str = "id:editor-diagnostic-0";
const DIAGNOSTIC_1: &str = "id:editor-diagnostic-1";
const ERROR_LINE: usize = 1500;
const ERROR_MARKER: &str = "errormarkerend";
static BOOT: Mutex<()> = Mutex::new(());

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the mounted editor must submit the rendered Core scope");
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

impl Owner {
    fn writes(&self) -> Vec<CommandIntent> {
        self.submitted
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, intent)| !matches!(intent, CommandIntent::LoadProfileDocument { .. }))
            .map(|(_, intent)| intent.clone())
            .collect()
    }
}

fn document() -> String {
    let mut lines: Vec<String> = (0..2000)
        .map(|index| format!("item-{index}: value-{index}"))
        .collect();
    lines[ERROR_LINE] = "badline: errormarkerend".to_owned();
    lines.join("\n")
}

fn identity() -> ProfileWorkspaceIdentity {
    ProfileWorkspaceIdentity::new(
        ProfileDocumentIdentity::new(
            ProfileId::new(PROFILE).unwrap(),
            EngineId::mihomo(),
            ProfileDocumentSourceIdentity::new(
                ProfileDocumentSourceKind::Local,
                ProfileSourceId::new("synthetic-inspection-source").unwrap(),
            ),
            ProfileDocumentRevision::new("synthetic-inspection-revision").unwrap(),
            ProfileFormatId::new("mihomo-yaml").unwrap(),
            ProfileSchemaVersion::new(1).unwrap(),
        ),
        ProfileSidecarRevision::Absent,
    )
}

fn editor_snapshot(content: &str, inspection: DocumentInspection) -> ProfileEditorSnapshot {
    let workspace = identity();
    let document =
        ProfileDocumentSnapshot::new(workspace.clone(), content, ProfileWriteProtection::Editable)
            .with_inspection(inspection);
    ProfileEditorSnapshot {
        document: Some(document),
        read: ProfileEditorReadSnapshot {
            profile: Some(PROFILE.into()),
            observed_workspace_identity: Some(workspace.clone()),
            verified_workspace_identity: Some(workspace),
            document: ProfileReadStatus::Ready,
            ..Default::default()
        },
        options: None,
        snapshot_history: None,
    }
}

fn fixture(inspection: DocumentInspection) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic inspection fixture"),
    );
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("synthetic-inspection-instance").unwrap(),
        None,
    ));
    snapshot.core.generation = 3;
    snapshot.core.session_token = Some(SessionToken::new(7));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.failure = None;
    snapshot.pages.profiles = PageData::ready(ProfilesPageSnapshot {
        profiles: vec![ProfileSnapshot {
            id: PROFILE.into(),
            name: "Inspection fixture".into(),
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
            auto_reload_core: false,
            filter: Default::default(),
            filter_source: Err(Failure::unsupported("one synthetic YAML document")),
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
    });
    snapshot.profile_editor = editor_snapshot(&document(), inspection);
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
    })
}

struct Fixture {
    app: Headless,
    _boot: MutexGuard<'static, ()>,
}

fn start(owner: Arc<Owner>) -> Fixture {
    let boot = BOOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:shell-workspace").unwrap();
    app.set_viewport(Size {
        width: px(1180.),
        height: px(1000.),
    })
    .unwrap();
    app.wait_for(PROFILE_NAV).unwrap();
    app.press(PROFILE_NAV).unwrap();
    app.wait_for(PROFILE_ROW).unwrap();
    app.wait_for(EDIT).unwrap();
    app.press(EDIT).unwrap();
    Fixture { app, _boot: boot }
}

fn shows_fragment(screen: &Screen, needle: &str) -> bool {
    screen.texts().iter().any(|text| text.contains(needle))
}

/// The mounted editor publishes the complete document as its semantic input.
fn editor_value(screen: &Screen) -> Option<String> {
    screen
        .layout_nodes()
        .into_iter()
        .filter(|node| node.kind == ViewKind::Input && !node.hidden)
        .filter_map(|node| {
            let selector = format!("view:{}", node.id);
            let value = screen.input_text(&selector).unwrap()?;
            value
                .starts_with("item-0: value-0")
                .then(|| value.to_owned())
        })
        .next()
}

#[test]
fn mounted_editor_reports_a_valid_document_without_error_navigation() {
    let owner = fixture(DocumentInspection::Inspected(DocumentValidation::Valid));
    let mut fixture = start(owner.clone());
    fixture.app.wait_for(STATUS).unwrap();
    fixture
        .app
        .wait_until("the valid inspection renders", WAIT, |screen| {
            shows_fragment(screen, "Document valid")
        })
        .unwrap();
    assert!(!fixture.app.screen().matches(DIAGNOSTIC_0).unwrap());
    assert!(shows_fragment(fixture.app.screen(), "item-0: value-0"));
    assert_eq!(
        editor_value(fixture.app.screen()).as_deref(),
        Some(document().as_str())
    );
    assert!(owner.writes().is_empty());
}

#[test]
fn mounted_editor_navigates_to_the_owner_diagnostic_line() {
    let owner = fixture(DocumentInspection::Inspected(DocumentValidation::Invalid {
        diagnostics: vec![
            DocumentDiagnosticSnapshot {
                line: Some(7),
                column: Some(2),
                message: "first problem".to_owned(),
            },
            DocumentDiagnosticSnapshot {
                line: Some(ERROR_LINE),
                column: Some(4),
                message: "unexpected mapping value".to_owned(),
            },
        ],
    }));
    let mut fixture = start(owner.clone());
    fixture.app.wait_for(STATUS).unwrap();
    fixture
        .app
        .wait_until("the report lists the owner diagnostics", WAIT, |screen| {
            shows_fragment(screen, "first problem")
                && shows_fragment(screen, "unexpected mapping value")
        })
        .unwrap();
    assert!(fixture.app.screen().matches(DIAGNOSTIC_0).unwrap());
    assert!(fixture.app.screen().matches(DIAGNOSTIC_1).unwrap());
    assert!(shows_fragment(
        fixture.app.screen(),
        "Line 1500 : Col 4 · unexpected mapping value"
    ));
    // The far diagnostic line is outside the initial editor viewport.
    assert!(!shows_fragment(fixture.app.screen(), ERROR_MARKER));

    fixture.app.press(DIAGNOSTIC_1).unwrap();
    fixture
        .app
        .wait_until("the editor jumps to the diagnostic line", WAIT, |screen| {
            shows_fragment(screen, ERROR_MARKER)
        })
        .unwrap();
    assert_eq!(
        editor_value(fixture.app.screen()).as_deref(),
        Some(document().as_str()),
        "jumping to a diagnostic must never edit the document"
    );
    assert!(owner.writes().is_empty());
}
