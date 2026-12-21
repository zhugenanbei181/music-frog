//! test-intent: behavior
//! The mounted Editor renders a bounded window of a large profile document,
//! follows its caret to the far end and commits an edit through the owner.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::profile_document::{ProfileDocumentSaved, ProfileDocumentSnapshot};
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
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const PROFILE: &str = "large-editor-fixture";
const PROFILE_NAV: &str = "id:shell-side-profiles";
const PROFILE_ROW: &str = "id:profile-activate-large-editor-fixture";
const EDIT: &str = "text:Edit";
const SAVE: &str = "text:Save";
const UNSAVED: &str = "text:Unsaved changes";
const COMMITTED: &str = "text:The reviewed changes were committed";
const FIRST_LINE: &str = "first: alphamarkerstart";
const LAST_LINE: &str = "last: omegamarkerend";
const LINES: usize = 4000;
/// The widget keeps a bounded RowWindow (its visible page plus overscan),
/// never the thousands of document rows.
const BOUNDED_ROWS: usize = 200;

/// One 4,000-line YAML document with distinct first and last lines.
fn large_document() -> String {
    let mut lines = Vec::with_capacity(LINES);
    lines.push(FIRST_LINE.to_owned());
    for _ in 1..LINES - 1 {
        lines.push("item: filler".to_owned());
    }
    lines.push(LAST_LINE.to_owned());
    lines.join("\n")
}

fn identity() -> ProfileWorkspaceIdentity {
    ProfileWorkspaceIdentity::new(
        ProfileDocumentIdentity::new(
            ProfileId::new(PROFILE).unwrap(),
            EngineId::mihomo(),
            ProfileDocumentSourceIdentity::new(
                ProfileDocumentSourceKind::Local,
                ProfileSourceId::new("synthetic-large-source").unwrap(),
            ),
            ProfileDocumentRevision::new("synthetic-large-revision").unwrap(),
            ProfileFormatId::new("mihomo-yaml").unwrap(),
            ProfileSchemaVersion::new(1).unwrap(),
        ),
        ProfileSidecarRevision::Absent,
    )
}

fn editor_snapshot(content: &str) -> ProfileEditorSnapshot {
    let workspace = identity();
    ProfileEditorSnapshot {
        document: Some(ProfileDocumentSnapshot::new(
            workspace.clone(),
            content,
            ProfileWriteProtection::Editable,
        )),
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

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
}

impl Owner {
    fn scope(&self) -> CoreScope {
        self.snapshot.lock().unwrap().core.scope().unwrap()
    }

    fn saved(&self) -> usize {
        self.submitted
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, intent)| matches!(intent, CommandIntent::SaveProfileDocument { .. }))
            .count()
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
        self.submitted.lock().unwrap().push((scope, intent.clone()));
        match intent {
            CommandIntent::LoadProfileDocument { .. } => Ok(CommandResult::Completed {
                request_id: RequestId(1),
            }),
            CommandIntent::SaveProfileDocument {
                workspace_identity,
                content,
                ..
            } => {
                let document = ProfileDocumentSnapshot::new(
                    workspace_identity.clone(),
                    content,
                    ProfileWriteProtection::Editable,
                );
                let saved = ProfileDocumentSaved {
                    previous: workspace_identity,
                    document,
                };
                {
                    let mut snapshot = self.snapshot.lock().unwrap();
                    snapshot.profile_editor.document = Some(saved.document.clone());
                    snapshot.profile_editor.read = editor_snapshot(&saved.document.content).read;
                    snapshot.revision += 1;
                }
                Ok(CommandResult::Produced {
                    request_id: RequestId(1),
                    output: Box::new(CommandOutput::ProfileDocumentSaved(Box::new(saved))),
                })
            }
            other => panic!("unexpected owner command: {other:?}"),
        }
    }
}

fn fixture() -> Arc<Owner> {
    let mut snapshot =
        SurfaceSnapshot::unavailable(SURFACE, HostKind::Desktop, Failure::unsupported("fixture"));
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("synthetic-large-document-instance").unwrap(),
        None,
    ));
    snapshot.core.generation = 7;
    snapshot.core.session_token = Some(SessionToken::new(11));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.failure = None;
    snapshot.pages.profiles = PageData::ready(ProfilesPageSnapshot {
        profiles: vec![ProfileSnapshot {
            id: PROFILE.into(),
            name: "Large document fixture".into(),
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
    snapshot.profile_editor = editor_snapshot(&large_document());
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
    })
}

/// The actual editor publishes the complete large document as its semantic
/// input value, while its rows render only the bounded visible window.
fn document(screen: &Screen) -> Option<(String, String)> {
    let mut documents = screen
        .layout_nodes()
        .into_iter()
        .filter(|node| node.kind == ViewKind::Input && !node.hidden)
        .filter_map(|node| {
            let selector = format!("view:{}", node.id);
            let value = screen.input_text(&selector).unwrap()?;
            value
                .starts_with("first: alphamarkerstart")
                .then(|| (selector, value.to_owned()))
        });
    let actual = documents.next()?;
    assert!(documents.next().is_none(), "ambiguous document input");
    Some(actual)
}

fn mounted_document(app: &mut Headless) -> (String, String) {
    app.wait_until(
        "the editor input carries the complete large document",
        WAIT,
        |screen| document(screen).is_some(),
    )
    .unwrap();
    document(app.screen()).unwrap()
}

fn shows_fragment(screen: &Screen, needle: &str) -> bool {
    screen.texts().iter().any(|text| text.contains(needle))
}

fn visible_filler_rows(screen: &Screen) -> usize {
    screen
        .texts()
        .iter()
        .filter(|text| text.contains("filler"))
        .count()
}

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:shell-workspace").unwrap();
    app.set_viewport(Size {
        width: px(1180.0),
        height: px(1000.0),
    })
    .unwrap();
    app.wait_for(PROFILE_NAV).unwrap();
    app.press(PROFILE_NAV).unwrap();
    app.wait_for(PROFILE_ROW).unwrap();
    app.wait_for(EDIT).unwrap();
    app.press(EDIT).unwrap();
    app
}

#[test]
fn mounted_editor_renders_a_bounded_window_of_a_large_document_and_follows_the_caret_end() {
    let owner = fixture();
    let mut app = start(owner);
    let (yaml, loaded) = mounted_document(&mut app);
    assert_eq!(loaded, large_document());
    app.wait_until(
        "the large document title reports all lines",
        WAIT,
        |screen| {
            screen
                .texts()
                .iter()
                .any(|text| text.contains("(4000 lines)"))
        },
    )
    .unwrap();

    // The visible window renders only the start of the large document: the
    // first line and a bounded set of filler rows, never the far end.
    assert!(shows_fragment(app.screen(), "alphamarkerstart"));
    assert!(!shows_fragment(app.screen(), "omegamarkerend"));
    let initial_rows = visible_filler_rows(app.screen());
    assert!(initial_rows > 0, "the editor rendered no visible rows");
    assert!(
        initial_rows <= BOUNDED_ROWS,
        "the editor rendered {initial_rows} filler rows instead of a bounded window"
    );

    // Moving the caret to the document end makes the window follow it, so
    // the last line is rendered and the first line leaves the window.
    app.type_text(&yaml, "").unwrap();
    app.press_key("ctrl+end").unwrap();
    app.wait_until(
        "the bounded editor window follows the caret to the last line",
        WAIT,
        |screen| shows_fragment(screen, "omegamarkerend"),
    )
    .unwrap();
    assert!(!shows_fragment(app.screen(), "alphamarkerstart"));
    let end_rows = visible_filler_rows(app.screen());
    assert!(
        end_rows <= BOUNDED_ROWS,
        "the followed editor window rendered {end_rows} filler rows"
    );
    assert_eq!(
        app.screen().input_text(&yaml).unwrap(),
        Some(large_document().as_str()),
        "moving the caret must not edit the large document"
    );
}

#[test]
fn mounted_editor_commits_an_edit_at_the_end_of_a_large_document() {
    let owner = fixture();
    let expected_scope = owner.scope();
    let mut app = start(owner.clone());
    let (yaml, loaded) = mounted_document(&mut app);
    assert_eq!(loaded, large_document());
    let edited = format!("{} # tail", large_document());

    app.type_text(&yaml, "").unwrap();
    app.press_key("ctrl+end").unwrap();
    app.wait_until(
        "the bounded editor window follows the caret to the last line",
        WAIT,
        |screen| shows_fragment(screen, "omegamarkerend"),
    )
    .unwrap();
    app.type_text(&yaml, " # tail").unwrap();
    app.wait_until(
        "the full edit of the large document reached the editor input",
        WAIT,
        |screen| screen.input_text(&yaml).unwrap() == Some(edited.as_str()),
    )
    .unwrap();
    app.wait_for(UNSAVED).unwrap();

    app.wait_for(SAVE).unwrap();
    app.press(SAVE).unwrap();
    app.wait_until("the owner received the large document save", WAIT, |_| {
        owner.saved() == 1
    })
    .unwrap();
    let submitted = owner.submitted.lock().unwrap();
    let (scope, intent) = submitted
        .iter()
        .find(|(_, intent)| matches!(intent, CommandIntent::SaveProfileDocument { .. }))
        .cloned()
        .expect("save intent");
    assert_eq!(scope, Some(expected_scope));
    match intent {
        CommandIntent::SaveProfileDocument {
            workspace_identity,
            content,
            ..
        } => {
            assert_eq!(workspace_identity, identity());
            assert_eq!(content, edited);
        }
        other => panic!("expected SaveProfileDocument, got {other:?}"),
    }
    drop(submitted);

    app.wait_for(COMMITTED).unwrap();
    app.wait_for_gone(UNSAVED, WAIT).unwrap();
    assert_eq!(
        owner
            .snapshot
            .lock()
            .unwrap()
            .profile_editor
            .document
            .as_ref()
            .map(|doc| doc.content.clone()),
        Some(edited.clone())
    );
}
