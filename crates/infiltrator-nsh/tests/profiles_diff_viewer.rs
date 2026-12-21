//! test-intent: behavior
//! Drive the mounted NSH Editor history diff viewer against a synthetic
//! owner: open the snapshot diff from a history row and read the owner's
//! published diff, or close the view without another owner write.
//! No real snapshot files, restore or profile write.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::profile_document::ProfileDocumentSnapshot;
use infiltrator_contract::profile_editor_read::{
    ProfileEditorReadSnapshot, ProfileEditorSnapshot, ProfileReadStatus,
};
use infiltrator_contract::snapshot_history::{
    SNAPSHOT_DEFAULT_KEEP, SnapshotEntry, SnapshotHistorySnapshot,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{
    ProfileSnapshot, ProfilesPageSnapshot, SurfaceSnapshot,
};
use infiltrator_contract::yaml_ast_diff::{DiffKind, DiffLine, YamlAstDiffSnapshot};
use infiltrator_domain::profile_source::hash_document_bytes;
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
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const PROFILE: &str = "editor-diff-fixture";
const SNAPSHOT_ID: &str = "editor-diff-snapshot";

fn workspace() -> ProfileWorkspaceIdentity {
    ProfileWorkspaceIdentity::new(
        ProfileDocumentIdentity::new(
            ProfileId::new(PROFILE).unwrap(),
            EngineId::mihomo(),
            ProfileDocumentSourceIdentity::new(
                ProfileDocumentSourceKind::Local,
                ProfileSourceId::new("editor-diff-source").unwrap(),
            ),
            ProfileDocumentRevision::new(hash_document_bytes("mixed-port: 7890\n")).unwrap(),
            ProfileFormatId::new("mihomo-yaml").unwrap(),
            ProfileSchemaVersion::new(1).unwrap(),
        ),
        ProfileSidecarRevision::Absent,
    )
}

fn history() -> SnapshotHistorySnapshot {
    let mut history = SnapshotHistorySnapshot::empty(PROFILE);
    history.entries.push(SnapshotEntry {
        id: SNAPSHOT_ID.into(),
        file_name: "editor-diff-preview.yaml".into(),
        timestamp_millis: 0,
        sha256: hash_document_bytes("mixed-port: 7891\n"),
        is_newest: true,
        is_duplicate: false,
    });
    history
}

fn diff() -> YamlAstDiffSnapshot {
    let mut diff = YamlAstDiffSnapshot {
        source_id: "current".into(),
        target_id: PROFILE.into(),
        source_path: Some(SNAPSHOT_ID.into()),
        ..Default::default()
    };
    diff.stats.additions = 1;
    diff.unified_lines.push(DiffLine::new(
        None,
        Some(3),
        DiffKind::Insert,
        "mixed-port: 7891",
    ));
    diff
}

fn snapshot() -> SurfaceSnapshot {
    let mut state = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic editor diff fixture"),
    );
    state.language_settings.preference = Some(LanguagePreference::English);
    state.revision = 10;
    state.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("editor-diff-activation").unwrap(),
        None,
    ));
    state.core.generation = 7;
    state.core.session_token = Some(SessionToken::new(11));
    state.core.lifecycle = CoreLifecycle::Running;
    state.core.failure = None;
    state.pages.profiles = PageData::ready(ProfilesPageSnapshot {
        profiles: vec![ProfileSnapshot {
            id: PROFILE.into(),
            name: "Editor diff fixture".into(),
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
            filter_source: Err(Failure::unsupported("local preview fixture")),
            write_protection: ProfileWriteProtection::Editable,
        }],
        auto_update_interval_hours: 0,
        updating: false,
        aggregation: None,
        aggregation_templates: Vec::new(),
        aggregation_templates_available: false,
        snapshot_history: Some(history()),
        apply_transaction: None,
        named_overrides: Default::default(),
    });
    let identity = workspace();
    state.profile_editor = ProfileEditorSnapshot {
        document: Some(ProfileDocumentSnapshot::new(
            identity.clone(),
            "mixed-port: 7890\n",
            ProfileWriteProtection::Editable,
        )),
        read: ProfileEditorReadSnapshot {
            profile: Some(PROFILE.into()),
            observed_workspace_identity: Some(identity.clone()),
            verified_workspace_identity: Some(identity),
            document: ProfileReadStatus::Ready,
            ..Default::default()
        },
        options: None,
        snapshot_history: Some(history()),
    };
    state
}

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
        panic!("the diff viewer must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push((scope, intent.clone()));
        let output = match &intent {
            CommandIntent::LoadProfileDocument { profile } => {
                assert_eq!(profile.as_deref(), Some(PROFILE));
                let document = self
                    .snapshot
                    .lock()
                    .unwrap()
                    .profile_editor
                    .document
                    .clone()
                    .expect("fixture document");
                CommandOutput::ProfileDocumentLoaded(Box::new(document))
            }
            CommandIntent::LoadSnapshotHistory { profile, keep } => {
                assert_eq!(profile.as_deref(), Some(PROFILE));
                assert_eq!(*keep, SNAPSHOT_DEFAULT_KEEP);
                CommandOutput::SnapshotHistoryLoaded(history())
            }
            CommandIntent::LoadSnapshotDiff {
                profile,
                snapshot_id,
            } => {
                assert_eq!(profile.as_deref(), Some(PROFILE));
                assert_eq!(snapshot_id.as_deref(), Some(SNAPSHOT_ID));
                CommandOutput::SnapshotDiffLoaded(Some(Box::new(diff())))
            }
            other => panic!("the editor diff viewer does not dispatch {other:?}"),
        };
        Ok(CommandResult::Produced {
            request_id: RequestId(1),
            output: Box::new(output),
        })
    }
}

fn fixture() -> Arc<Owner> {
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot()),
        submitted: Mutex::new(Vec::new()),
    })
}

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.viewport = Size {
        width: px(1180.0),
        height: px(960.0),
    };
    Headless::start(config).unwrap()
}

fn open_editor_history(app: &mut Headless, owner: &Arc<Owner>) {
    app.wait_for("id:shell-side-profiles").unwrap();
    app.press("id:shell-side-profiles").unwrap();
    app.wait_for(&format!("id:profile-activate-{PROFILE}"))
        .unwrap();
    app.wait_for("text:Edit").unwrap();
    app.press("text:Edit").unwrap();
    app.wait_for("text:Config Editor").unwrap();
    app.wait_for("text:Profile history").unwrap();
    app.press("text:Profile history").unwrap();
    app.wait_until("the owner received the history load", WAIT, |_| {
        owner
            .submitted
            .lock()
            .unwrap()
            .iter()
            .any(|(_, intent)| matches!(intent, CommandIntent::LoadSnapshotHistory { .. }))
    })
    .unwrap();
    app.wait_for("text:Diff").unwrap();
}

fn open_diff(app: &mut Headless, owner: &Arc<Owner>) {
    app.wait_for("text:Diff").unwrap();
    app.press("text:Diff").unwrap();
    app.wait_until("the owner received the diff request", WAIT, |_| {
        owner
            .submitted
            .lock()
            .unwrap()
            .iter()
            .any(|(_, intent)| matches!(intent, CommandIntent::LoadSnapshotDiff { .. }))
    })
    .unwrap();
    app.wait_for("text:/added/").unwrap();
    app.wait_for("text:/→ 3/").unwrap();
}

#[test]
fn mounted_editor_diff_loads_the_owner_diff_and_shows_the_summary() {
    let owner = fixture();
    let mut app = start(owner.clone());
    open_editor_history(&mut app, &owner);
    open_diff(&mut app, &owner);
    let calls = owner.submitted.lock().unwrap();
    let (scope, intent) = calls
        .iter()
        .find(|(_, intent)| matches!(intent, CommandIntent::LoadSnapshotDiff { .. }))
        .expect("diff request recorded");
    assert_eq!(
        scope.as_ref(),
        owner.snapshot.lock().unwrap().core.scope().as_ref()
    );
    assert_eq!(
        *intent,
        CommandIntent::LoadSnapshotDiff {
            profile: Some(PROFILE.into()),
            snapshot_id: Some(SNAPSHOT_ID.into()),
        }
    );
    // The owner's published diff is shown and the changed value is masked.
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|text| text.contains("mixed-port: 7891"))
    );
    assert!(app.screen().matches("text:Close").unwrap());
}

#[test]
fn mounted_editor_diff_close_dismisses_the_view_without_another_write() {
    let owner = fixture();
    let mut app = start(owner.clone());
    open_editor_history(&mut app, &owner);
    open_diff(&mut app, &owner);
    let writes_before = owner.submitted.lock().unwrap().len();
    app.press("text:Close").unwrap();
    app.wait_for_gone("text:/added/", WAIT).unwrap();
    app.wait_for_gone("text:/→ 3/", WAIT).unwrap();
    assert!(!app.screen().matches("text:Close").unwrap());
    assert_eq!(owner.submitted.lock().unwrap().len(), writes_before);
}
