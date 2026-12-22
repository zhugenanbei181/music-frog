//! test-intent: behavior
//! The mounted NSH Editor splices shared YAML snippets at the real widget
//! caret through the host's document codec: a valid splice edits the draft
//! and places the caret at the owner-reported position without a Core write,
//! while a splice that would break a valid document keeps the draft intact
//! and shows the owner's typed validation through the shared projection.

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
use infiltrator_nsh::store::{NshHost, ProfileSnippetRequest, queue_host};
use infiltrator_nsh::{App, SURFACE};
use infiltrator_presentation::profile_editor_projection::document_inspection;
use infiltrator_shared::locales::Lang;
use infiltrator_test_support::profile_document_codec_fixtures::ProfileDocumentCodecCapture;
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
use lurker_core_ports::profile_document_codec::{
    ProfileDocumentCaret, ProfileDocumentCodecPort, ProfileDocumentSnippetOutcome,
};
use nsh_core::ViewKind;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const PROFILE: &str = "editor-snippet-fixture";
const PROFILE_NAV: &str = "id:shell-side-profiles";
const PROFILE_ROW: &str = "id:profile-activate-editor-snippet-fixture";
const EDIT: &str = "text:Edit";
const SNIPPET_GEOIP: &str = "id:editor-snippet-rule-geoip";
const SNIPPET_SELECT: &str = "id:editor-snippet-select";
const STATUS: &str = "id:editor-snippet-status";
const ORIGINAL: &str = "first: one\nsecond: two\n";
const EXPECTED: &str = "first: one\nsecond: two\n  - GEOIP,CN,DIRECT\n";
const EXPECTED_TAIL: &str = "first: one\nsecond: two\n  - GEOIP,CN,DIRECT\ntail";
const BROKEN: &str = "mode: rule\n";
static BOOT: Mutex<()> = Mutex::new(());

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
    snippets: Mutex<Vec<ProfileSnippetRequest>>,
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

    async fn insert_profile_snippet(
        &self,
        request: ProfileSnippetRequest,
    ) -> Result<ProfileDocumentSnippetOutcome, PortError> {
        self.snippets.lock().unwrap().push(request.clone());
        ProfileDocumentCodecCapture::with_snippets().insert_snippet(
            &request.content,
            &request.snippet_id,
            ProfileDocumentCaret {
                line: request.line,
                column: request.column,
            },
        )
    }
}

fn identity() -> ProfileWorkspaceIdentity {
    ProfileWorkspaceIdentity::new(
        ProfileDocumentIdentity::new(
            ProfileId::new(PROFILE).unwrap(),
            EngineId::mihomo(),
            ProfileDocumentSourceIdentity::new(
                ProfileDocumentSourceKind::Local,
                ProfileSourceId::new("synthetic-snippet-source").unwrap(),
            ),
            ProfileDocumentRevision::new("synthetic-snippet-revision").unwrap(),
            ProfileFormatId::new("mihomo-yaml").unwrap(),
            ProfileSchemaVersion::new(1).unwrap(),
        ),
        ProfileSidecarRevision::Absent,
    )
}

fn editor_snapshot(content: &str) -> ProfileEditorSnapshot {
    let workspace = identity();
    let document =
        ProfileDocumentSnapshot::new(workspace.clone(), content, ProfileWriteProtection::Editable)
            .with_inspection(DocumentInspection::Inspected(DocumentValidation::Valid));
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

fn fixture(content: &str) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic snippet fixture"),
    );
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("synthetic-snippet-instance").unwrap(),
        None,
    ));
    snapshot.core.generation = 5;
    snapshot.core.session_token = Some(SessionToken::new(9));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.failure = None;
    snapshot.pages.profiles = PageData::ready(ProfilesPageSnapshot {
        profiles: vec![ProfileSnapshot {
            id: PROFILE.into(),
            name: "Snippet fixture".into(),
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
    snapshot.profile_editor = editor_snapshot(content);
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
        snippets: Mutex::new(Vec::new()),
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

fn document_input(screen: &Screen, prefix: &str) -> Option<(String, String)> {
    let mut documents = screen
        .layout_nodes()
        .into_iter()
        .filter(|node| node.kind == ViewKind::Input && !node.hidden)
        .filter_map(|node| {
            let selector = format!("view:{}", node.id);
            let value = screen.input_text(&selector).unwrap()?;
            value
                .starts_with(prefix)
                .then(|| (selector, value.to_owned()))
        });
    let actual = documents.next()?;
    assert!(documents.next().is_none(), "ambiguous document input");
    Some(actual)
}

fn mounted_document(app: &mut Headless, prefix: &str) -> (String, String) {
    app.wait_until(
        "the mounted editor carries the fixture document",
        WAIT,
        |screen| document_input(screen, prefix).is_some(),
    )
    .unwrap();
    document_input(app.screen(), prefix).unwrap()
}

#[test]
fn mounted_editor_inserts_a_snippet_at_the_current_caret() {
    let owner = fixture(ORIGINAL);
    let mut fixture = start(owner.clone());
    let (yaml, loaded) = mounted_document(&mut fixture.app, "first: one");
    assert_eq!(loaded, ORIGINAL);
    fixture.app.wait_for(SNIPPET_GEOIP).unwrap();

    // Move the real widget caret to the document end before pressing the
    // shared catalogue control; the owner receives that one-based line and
    // character column.
    fixture.app.type_text(&yaml, "").unwrap();
    fixture.app.press_key("ctrl+end").unwrap();
    fixture.app.press(SNIPPET_GEOIP).unwrap();
    fixture
        .app
        .wait_until(
            "the owner-spliced snippet reached the editor draft",
            WAIT,
            |screen| {
                document_input(screen, "first: one").is_some_and(|(_, value)| value == EXPECTED)
            },
        )
        .unwrap();

    let requests = owner.snippets.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.identity, identity().document);
    assert_eq!(request.content, ORIGINAL);
    assert_eq!(request.snippet_id, "rule-geoip");
    assert_eq!(request.line, 3);
    assert_eq!(request.column, 0);
    assert_eq!(
        fixture.app.screen().input_text(&yaml).unwrap(),
        Some(EXPECTED)
    );
    assert!(
        owner.writes().is_empty(),
        "snippet insertion edits the draft and never submits a Core write"
    );

    // The owner-reported post-splice caret is where typing continues.
    fixture.app.type_text(&yaml, "tail").unwrap();
    fixture
        .app
        .wait_until(
            "typing continues at the owner-reported caret",
            WAIT,
            |screen| {
                document_input(screen, "first: one")
                    .is_some_and(|(_, value)| value == EXPECTED_TAIL)
            },
        )
        .unwrap();
}

#[test]
fn mounted_editor_rejects_a_snippet_that_would_break_the_document() {
    let expected = ProfileDocumentCodecCapture::with_snippets()
        .insert_snippet(
            BROKEN,
            "select",
            ProfileDocumentCaret { line: 1, column: 6 },
        )
        .expect("the fixture splice is a typed outcome");
    let validation = match expected {
        ProfileDocumentSnippetOutcome::Rejected { validation } => validation,
        other => panic!("the fixture splice must be rejected, got {other:?}"),
    };
    let inspection = DocumentInspection::Inspected(validation);
    let expected_status = document_inspection(Some(&inspection), &Lang("en-US")).0;

    let owner = fixture(BROKEN);
    let mut fixture = start(owner.clone());
    let (yaml, loaded) = mounted_document(&mut fixture.app, "mode: rule");
    assert_eq!(loaded, BROKEN);
    fixture.app.wait_for(SNIPPET_SELECT).unwrap();

    fixture.app.type_text(&yaml, "").unwrap();
    fixture.app.press_key("ctrl+home").unwrap();
    for _ in 0..6 {
        fixture.app.press_key("right").unwrap();
    }
    fixture.app.press(SNIPPET_SELECT).unwrap();
    fixture
        .app
        .wait_until("the owner's rejected splice is shown", WAIT, |screen| {
            screen.matches(STATUS).unwrap_or(false) && shows_fragment(screen, &expected_status)
        })
        .unwrap();

    let requests = owner.snippets.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.identity, identity().document);
    assert_eq!(request.content, BROKEN);
    assert_eq!(request.snippet_id, "select");
    assert_eq!(request.line, 1);
    assert_eq!(request.column, 6);
    assert_eq!(
        fixture.app.screen().input_text(&yaml).unwrap(),
        Some(BROKEN),
        "a rejected splice must leave the draft untouched"
    );
    assert!(
        owner.writes().is_empty(),
        "a rejected splice must not submit a Core write"
    );
}
