//! test-intent: behavior
//! Drive the mounted NSH Sync snapshot-restore confirmation against a synthetic
//! owner: prepare the shared review, confirm it, release it, or read the
//! owner's typed refusal. No real snapshot files, restore or sync transfer.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::snapshot_history::{SnapshotEntry, SnapshotHistorySnapshot};
use infiltrator_contract::snapshot_restore::{
    SnapshotRestoreCancelDisposition, SnapshotRestoreCancelled, SnapshotRestoreIdentity,
    SnapshotRestoreReceipt, SnapshotRestoreReview, SnapshotRestoreTarget,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::sync::SyncStatus;
use infiltrator_contract::sync_snapshot::{SnapshotItemSnapshot, SyncPageSnapshot};
use infiltrator_domain::myers_diff::compute_diff;
use infiltrator_domain::profile_source::hash_document_bytes;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::{PageData, PageStatus};
use lurker_core_contract::profile_document_identity::{
    ProfileDocumentIdentity, ProfileDocumentRevision, ProfileDocumentSourceIdentity,
    ProfileDocumentSourceKind, ProfileFormatId, ProfileId, ProfileSchemaVersion,
    ProfileSidecarRevision, ProfileSourceId, ProfileWorkspaceIdentity,
};
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const SETTINGS: &str = "id:shell-side-settings";
const SYNC_LINK: &str = "id:settings-link-cmd_nav_sync";
const SYNC_SUMMARY: &str = "id:sync-summary";
const REVIEW_BUTTON: &str = "role:button[Review snapshot]";
const REVIEW_TITLE: &str = "text:Review snapshot restoration";
const CONFIRM: &str = "role:button[Restore profile]";
const CANCEL: &str = "role:button[Cancel]";
const RETRY: &str = "role:button[Retry restoration]";
const COMMITTED: &str = "text:Restoration transaction committed";

const PROFILE: &str = "restore-confirm-fixture";
const SNAPSHOT_ID: &str = "restore-confirm-snapshot";
const BEFORE: &str = "mixed-port: 7890\n";
const AFTER: &str = "mixed-port: 7891\n";

fn restore_target() -> SnapshotRestoreTarget {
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
                ProfileSourceId::new("restore-confirm-source").unwrap(),
            ),
            ProfileDocumentRevision::new(revision).unwrap(),
            ProfileFormatId::new("mihomo-yaml").unwrap(),
            ProfileSchemaVersion::new(1).unwrap(),
        ),
        ProfileSidecarRevision::Absent,
    )
}

fn review() -> SnapshotRestoreReview {
    let identity = SnapshotRestoreIdentity {
        owner: 21,
        sequence: 1,
        snapshot_hash: hash_document_bytes(AFTER),
        workspace_identity: workspace(&hash_document_bytes(BEFORE)),
    };
    SnapshotRestoreReview {
        identity,
        target: restore_target(),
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
        file_name: "restore-confirm-preview.yaml".into(),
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
        Failure::unsupported("synthetic restore-confirm fixture"),
    );
    state.language_settings.preference = Some(LanguagePreference::English);
    state.revision = 10;
    state.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("restore-confirm-activation").unwrap(),
        None,
    ));
    state.core.generation = 7;
    state.core.session_token = Some(SessionToken::new(11));
    state.core.lifecycle = CoreLifecycle::Running;
    state.core.failure = None;
    state.pages.sync = PageData::ready(SyncPageSnapshot {
        status: SyncStatus::Configured,
        server_url: String::new(),
        username: "restore-confirm-fixture".into(),
        last_sync: None,
        auto_sync: false,
        conflict: None,
        snapshots: vec![SnapshotItemSnapshot {
            profile: PROFILE.into(),
            id: SNAPSHOT_ID.into(),
            timestamp: "1970-01-01T00:00:00Z".into(),
            device: "synthetic history row".into(),
            size_bytes: None,
        }],
        history_status: PageStatus::Ready,
    });
    state.profile_editor.snapshot_history = Some(history());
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

#[async_trait::async_trait]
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
        let output = match &intent {
            CommandIntent::PrepareSnapshotRestore { target } => {
                assert_eq!(*target, restore_target());
                CommandOutput::SnapshotRestorePrepared(Box::new(review()))
            }
            CommandIntent::ConfirmSnapshotRestore { identity } => {
                assert_eq!(*identity, review().identity);
                CommandOutput::SnapshotRestored(receipt())
            }
            CommandIntent::CancelSnapshotRestore { identity } => {
                assert_eq!(*identity, review().identity);
                CommandOutput::SnapshotRestoreCancelled(cancelled())
            }
            other => panic!("the restore review does not dispatch {other:?}"),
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
        width: px(1180.),
        height: px(1200.),
    };
    Headless::start(config).unwrap()
}

fn reveal_in_scroll(app: &mut Headless, selector: &str) {
    let actual_layout = |screen: &Screen| {
        let id = screen.id(selector).unwrap();
        let nodes = screen.layout_nodes();
        let field = nodes.iter().find(|node| node.id == id).unwrap();
        let mut ancestor = field;
        while let Some(parent) = nodes.iter().find(|node| node.id == ancestor.parent) {
            if parent.scroll.is_some() {
                return (parent.id, parent.bounds, field.bounds.center());
            }
            ancestor = parent;
        }
        panic!("{selector} is not inside the real sync scroll view");
    };
    let (scroll, viewport, center) = actual_layout(app.screen());
    if !viewport.contains(&center) {
        app.scroll(&format!("view:{scroll}"), center.y - viewport.center().y)
            .unwrap();
    }
    let (_, viewport, center) = actual_layout(app.screen());
    assert!(
        viewport.contains(&center),
        "{selector} center {center:?} is still outside sync viewport {viewport:?}"
    );
}

/// Open the Sync page and start the shared review from the snapshot row.
/// The prepare command is the first owner request; the review panel appears
/// only after the owner's prepared review reaches the workbench.
fn open_review(app: &mut Headless, owner: &Arc<Owner>) {
    app.wait_for(SETTINGS).unwrap();
    app.press(SETTINGS).unwrap();
    app.wait_for(SYNC_LINK).unwrap();
    app.press(SYNC_LINK).unwrap();
    app.wait_for(SYNC_SUMMARY).unwrap();
    reveal_in_scroll(app, REVIEW_BUTTON);
    app.press(REVIEW_BUTTON).unwrap();
    app.wait_until("the owner received the prepare", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    let CommandIntent::PrepareSnapshotRestore { target } =
        owner.submitted.lock().unwrap()[0].1.clone()
    else {
        panic!("expected a prepare request before the review opens");
    };
    assert_eq!(target, restore_target());
    app.wait_for(REVIEW_TITLE).unwrap();
    app.wait_for(CONFIRM).unwrap();
}

#[test]
fn mounted_sync_restore_confirm_commits_the_reviewed_profile() {
    let owner = fixture(Reply::Accept);
    let expected_scope = owner.snapshot.lock().unwrap().core.scope().unwrap();
    let mut app = start(owner.clone());
    open_review(&mut app, &owner);
    reveal_in_scroll(&mut app, CONFIRM);
    app.press(CONFIRM).unwrap();
    app.wait_until("the owner received the restore", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 2
    })
    .unwrap();
    let (scope, intent) = owner.submitted.lock().unwrap()[1].clone();
    assert_eq!(scope, Some(expected_scope));
    let CommandIntent::ConfirmSnapshotRestore { identity } = intent else {
        panic!("expected a typed restore confirmation, received {intent:?}");
    };
    assert_eq!(identity, review().identity);
    app.wait_for(COMMITTED).unwrap();
    assert!(!app.screen().matches(CONFIRM).unwrap());
    assert_eq!(owner.submitted.lock().unwrap().len(), 2);
}

#[test]
fn mounted_sync_restore_cancel_releases_the_reviewed_profile() {
    let owner = fixture(Reply::Accept);
    let expected_scope = owner.snapshot.lock().unwrap().core.scope().unwrap();
    let mut app = start(owner.clone());
    open_review(&mut app, &owner);
    reveal_in_scroll(&mut app, CANCEL);
    app.press(CANCEL).unwrap();
    app.wait_until("the owner received the cancel", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 2
    })
    .unwrap();
    let (scope, intent) = owner.submitted.lock().unwrap()[1].clone();
    assert_eq!(scope, Some(expected_scope));
    let CommandIntent::CancelSnapshotRestore { identity } = intent else {
        panic!("expected a typed restore cancel, received {intent:?}");
    };
    assert_eq!(identity, review().identity);
    app.wait_for_gone(REVIEW_TITLE, WAIT).unwrap();
    assert!(!app.screen().matches(CONFIRM).unwrap());
    assert_eq!(owner.submitted.lock().unwrap().len(), 2);
}

#[test]
fn mounted_sync_restore_refusal_keeps_the_review_and_retries_the_same_identity() {
    let owner = fixture(Reply::RejectConfirm(Failure::new(
        ErrorCode::Permission,
        "fixture restore refused",
        true,
    )));
    let mut app = start(owner.clone());
    open_review(&mut app, &owner);
    reveal_in_scroll(&mut app, CONFIRM);
    app.press(CONFIRM).unwrap();
    app.wait_until("the owner received the restore", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 2
    })
    .unwrap();
    app.wait_for("text:/Restoration failed: fixture restore refused/")
        .unwrap();
    // A retryable refusal keeps the review and re-confirms the same identity.
    app.wait_for(RETRY).unwrap();
    reveal_in_scroll(&mut app, RETRY);
    app.press(RETRY).unwrap();
    app.wait_until("the owner received the retry", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 3
    })
    .unwrap();
    let calls = owner.submitted.lock().unwrap();
    assert_eq!(calls[1].1, calls[2].1);
    assert_eq!(
        calls[1].1,
        CommandIntent::ConfirmSnapshotRestore {
            identity: review().identity
        }
    );
}
