//! test-intent: behavior
//! Drive the mounted NSH Editor profile-history snapshot-restore
//! confirmation against a synthetic owner: open the shared review from a
//! history row, confirm it, cancel it, or read the owner's typed refusal.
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
use infiltrator_contract::snapshot_restore::{
    SnapshotRestoreCancelDisposition, SnapshotRestoreCancelled, SnapshotRestoreIdentity,
    SnapshotRestoreReceipt, SnapshotRestoreReview, SnapshotRestoreTarget,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{
    ProfileSnapshot, ProfilesPageSnapshot, SurfaceSnapshot,
};
use infiltrator_domain::myers_diff::compute_diff;
use infiltrator_domain::profile_source::hash_document_bytes;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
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
const PROFILE: &str = "editor-restore-confirm-fixture";
const SNAPSHOT_ID: &str = "editor-restore-confirm-snapshot";
const BEFORE: &str = "mixed-port: 7890\n";
const AFTER: &str = "mixed-port: 7891\n";
const REVIEW_BUTTON: &str = "text:Review snapshot";
const REVIEW_TITLE: &str = "text:Review snapshot restoration";
const CONFIRM: &str = "text:Restore profile";
const CANCEL: &str = "text:Cancel";
const RETRY: &str = "text:Retry restoration";
const COMMITTED: &str = "text:Restoration transaction committed";

fn target() -> SnapshotRestoreTarget {
    SnapshotRestoreTarget {
        profile: PROFILE.into(),
        snapshot_id: SNAPSHOT_ID.into(),
    }
}

fn workspace(revision: &str) -> ProfileWorkspaceIdentity {
    ProfileWorkspaceIdentity::new(
        ProfileDocumentIdentity::new(
            ProfileId::new(PROFILE).unwrap(),
            EngineId::mihomo(),
            ProfileDocumentSourceIdentity::new(
                ProfileDocumentSourceKind::Local,
                ProfileSourceId::new("editor-restore-confirm-source").unwrap(),
            ),
            ProfileDocumentRevision::new(revision).unwrap(),
            ProfileFormatId::new("mihomo-yaml").unwrap(),
            ProfileSchemaVersion::new(1).unwrap(),
        ),
        ProfileSidecarRevision::Absent,
    )
}

fn review() -> SnapshotRestoreReview {
    SnapshotRestoreReview {
        identity: SnapshotRestoreIdentity {
            owner: 21,
            sequence: 1,
            snapshot_hash: hash_document_bytes(AFTER),
            workspace_identity: workspace(&hash_document_bytes(BEFORE)),
        },
        target: target(),
        before_yaml: BEFORE.into(),
        restored_yaml: AFTER.into(),
        difference: compute_diff(BEFORE, AFTER, PROFILE, PROFILE).with_source_path(SNAPSHOT_ID),
    }
}

fn receipt() -> SnapshotRestoreReceipt {
    let identity = review().identity;
    let hash = identity.snapshot_hash.clone();
    SnapshotRestoreReceipt {
        identity,
        committed: workspace(&hash),
    }
}

fn cancelled() -> SnapshotRestoreCancelled {
    SnapshotRestoreCancelled {
        identity: review().identity,
        disposition: SnapshotRestoreCancelDisposition::Released,
    }
}

fn history() -> SnapshotHistorySnapshot {
    let mut history = SnapshotHistorySnapshot::empty(PROFILE);
    history.entries.push(SnapshotEntry {
        id: SNAPSHOT_ID.into(),
        file_name: "editor-restore-confirm-preview.yaml".into(),
        timestamp_millis: 0,
        sha256: hash_document_bytes(AFTER),
        is_newest: true,
        is_duplicate: false,
    });
    history
}

fn snapshot() -> SurfaceSnapshot {
    let mut state = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic editor restore-confirm fixture"),
    );
    state.language_settings.preference = Some(LanguagePreference::English);
    state.revision = 10;
    state.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("editor-restore-confirm-activation").unwrap(),
        None,
    ));
    state.core.generation = 7;
    state.core.session_token = Some(SessionToken::new(11));
    state.core.lifecycle = CoreLifecycle::Running;
    state.core.failure = None;
    state.pages.profiles = PageData::ready(ProfilesPageSnapshot {
        profiles: vec![ProfileSnapshot {
            id: PROFILE.into(),
            name: "Editor restore confirm fixture".into(),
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
    let identity = workspace(&hash_document_bytes(BEFORE));
    state.profile_editor = ProfileEditorSnapshot {
        document: Some(ProfileDocumentSnapshot::new(
            identity.clone(),
            BEFORE,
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

enum Reply {
    Accept,
    RejectConfirm(Failure),
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    reply: Mutex<Reply>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
}

fn expected_replies(intent: &CommandIntent) -> Option<CommandOutput> {
    match intent {
        CommandIntent::LoadProfileDocument { profile } => {
            assert_eq!(profile.as_deref(), Some(PROFILE));
            None
        }
        CommandIntent::LoadSnapshotHistory { profile, keep } => {
            assert_eq!(profile.as_deref(), Some(PROFILE));
            assert_eq!(*keep, SNAPSHOT_DEFAULT_KEEP);
            None
        }
        CommandIntent::PrepareSnapshotRestore { target } => {
            assert_eq!(*target, self::target());
            Some(CommandOutput::SnapshotRestorePrepared(Box::new(review())))
        }
        CommandIntent::ConfirmSnapshotRestore { identity } => {
            assert_eq!(*identity, review().identity);
            Some(CommandOutput::SnapshotRestored(receipt()))
        }
        CommandIntent::CancelSnapshotRestore { identity } => {
            assert_eq!(*identity, review().identity);
            Some(CommandOutput::SnapshotRestoreCancelled(cancelled()))
        }
        other => panic!("the editor restore review does not dispatch {other:?}"),
    }
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the restore confirmation must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push((scope, intent.clone()));
        let rejection = match &*self.reply.lock().unwrap() {
            Reply::Accept => None,
            Reply::RejectConfirm(failure)
                if matches!(intent, CommandIntent::ConfirmSnapshotRestore { .. }) =>
            {
                Some(failure.clone())
            }
            Reply::RejectConfirm(_) => None,
        };
        if let Some(failure) = rejection {
            return Err(PortError::Rejected(failure));
        }
        let output = match expected_replies(&intent) {
            Some(output) => output,
            None => match &intent {
                CommandIntent::LoadProfileDocument { .. } => {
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
                CommandIntent::LoadSnapshotHistory { .. } => {
                    CommandOutput::SnapshotHistoryLoaded(history())
                }
                other => panic!("unhandled editor restore intent {other:?}"),
            },
        };
        Ok(CommandResult::Produced {
            request_id: RequestId(1),
            output: Box::new(output),
        })
    }
}

fn fixture(reply: Reply) -> Arc<Owner> {
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot()),
        reply: Mutex::new(reply),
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

fn open_editor_history_and_review(app: &mut Headless, owner: &Arc<Owner>) {
    app.wait_for("id:shell-side-profiles").unwrap();
    app.press("id:shell-side-profiles").unwrap();
    app.wait_for(&format!("id:profile-activate-{PROFILE}"))
        .unwrap();
    app.wait_for("text:Edit").unwrap();
    app.press("text:Edit").unwrap();
    app.wait_for("text:Config Editor").unwrap();
    app.wait_for("text:Profile history").unwrap();
    app.press("text:Profile history").unwrap();
    app.wait_for(REVIEW_BUTTON).unwrap();
    app.press(REVIEW_BUTTON).unwrap();
    app.wait_until("the owner received the prepare", WAIT, |_| {
        owner
            .submitted
            .lock()
            .unwrap()
            .iter()
            .any(|(_, intent)| matches!(intent, CommandIntent::PrepareSnapshotRestore { .. }))
    })
    .unwrap();
    app.wait_for(REVIEW_TITLE).unwrap();
    app.wait_for(CONFIRM).unwrap();
}

fn assert_history_context(owner: &Arc<Owner>, prepares: usize) {
    let calls = owner.submitted.lock().unwrap();
    let count = calls
        .iter()
        .filter(|(_, intent)| matches!(intent, CommandIntent::PrepareSnapshotRestore { .. }))
        .count();
    assert_eq!(count, prepares);
    let scope = owner.snapshot.lock().unwrap().core.scope();
    for (call_scope, _) in calls.iter() {
        assert_eq!(call_scope.as_ref(), scope.as_ref());
    }
}

#[test]
fn mounted_editor_restore_confirm_commits_the_reviewed_profile() {
    let owner = fixture(Reply::Accept);
    let mut app = start(owner.clone());
    open_editor_history_and_review(&mut app, &owner);
    let before = owner.submitted.lock().unwrap().len();
    app.press(CONFIRM).unwrap();
    app.wait_until("the owner received the restore", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == before + 1
    })
    .unwrap();
    let confirmed = owner.submitted.lock().unwrap()[before].1.clone();
    let CommandIntent::ConfirmSnapshotRestore { identity } = confirmed else {
        panic!("expected a typed restore confirmation, received {confirmed:?}");
    };
    assert_eq!(identity, review().identity);
    app.wait_for(COMMITTED).unwrap();
    assert!(!app.screen().matches(CONFIRM).unwrap());
    assert_history_context(&owner, 1);
}

#[test]
fn mounted_editor_restore_cancel_releases_the_reviewed_profile() {
    let owner = fixture(Reply::Accept);
    let mut app = start(owner.clone());
    open_editor_history_and_review(&mut app, &owner);
    let before = owner.submitted.lock().unwrap().len();
    app.press(CANCEL).unwrap();
    app.wait_until("the owner received the cancel", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == before + 1
    })
    .unwrap();
    let cancelled = owner.submitted.lock().unwrap()[before].1.clone();
    let CommandIntent::CancelSnapshotRestore { identity } = cancelled else {
        panic!("expected a typed restore cancel, received {cancelled:?}");
    };
    assert_eq!(identity, review().identity);
    app.wait_for_gone(REVIEW_TITLE, WAIT).unwrap();
    assert!(!app.screen().matches(CONFIRM).unwrap());
    assert_history_context(&owner, 1);
}

#[test]
fn mounted_editor_restore_refusal_keeps_the_review_and_retries_the_same_identity() {
    let owner = fixture(Reply::RejectConfirm(Failure::new(
        ErrorCode::Permission,
        "editor restore refused",
        true,
    )));
    let mut app = start(owner.clone());
    open_editor_history_and_review(&mut app, &owner);
    let before = owner.submitted.lock().unwrap().len();
    app.press(CONFIRM).unwrap();
    app.wait_until("the owner received the restore", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == before + 1
    })
    .unwrap();
    app.wait_for("text:/Restoration failed: editor restore refused/")
        .unwrap();
    // A retryable refusal keeps the review and re-confirms the same identity.
    app.wait_for(RETRY).unwrap();
    app.press(RETRY).unwrap();
    app.wait_until("the owner received the retry", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == before + 2
    })
    .unwrap();
    let calls = owner.submitted.lock().unwrap();
    assert_eq!(calls[before].1, calls[before + 1].1);
    assert_eq!(
        calls[before].1,
        CommandIntent::ConfirmSnapshotRestore {
            identity: review().identity,
        }
    );
    drop(calls);
    assert_history_context(&owner, 1);
}
