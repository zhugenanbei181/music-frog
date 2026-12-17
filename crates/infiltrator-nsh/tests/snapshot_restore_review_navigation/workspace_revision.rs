//! Mount the Editor read→re-review seam for an inactive profile. The only
//! adapters are synthetic memory; a real Restore command is never pressed.

use super::{
    AFTER, BEFORE, MOUNT, PROFILE, REVIEW_BUTTON, REVIEW_TITLE, SYNC_BODY, WAIT, document_load,
    history, history_load, prepare, pressable_confirm, review, snapshot, workspace,
};
use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::profile_document::ProfileDocumentSnapshot;
use infiltrator_contract::profile_editor_read::ProfileReadStatus;
use infiltrator_contract::snapshot_restore::{
    SnapshotRestoreCancelDisposition, SnapshotRestoreCancelled,
};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_domain::profile_source::hash_document_bytes;
use infiltrator_nsh::App;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageStatus;
use lurker_core_contract::profile_document_identity::{
    ProfileDocumentRevision, ProfileWorkspaceIdentity,
};
use lurker_core_contract::profile_protection::ProfileWriteProtection;
use lurker_core_ports::error::PortError;
use nsh_core::ViewKind;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

const ACTIVE: &str = "synthetic-active-a-review-guard";
const ACTIVE_SNAPSHOT: &str = "synthetic-active-a-snapshot";
const B2_YAML: &str = "mixed-port: 7932\n# independent synthetic B2\n";
const B_PICKER: &str = "text:Restore review fixture";
const CANCEL: &str = "text:Cancel";
const RETRY: &str = "text:Retry restoration";
const UNVERIFIED: &str =
    "text:The current history cannot verify this review. Reload history or cancel the review.";

fn b2_workspace() -> ProfileWorkspaceIdentity {
    let mut identity = workspace();
    identity.document.revision =
        ProfileDocumentRevision::new(hash_document_bytes(B2_YAML)).unwrap();
    identity
}

fn active_a_with_editor_b1() -> SurfaceSnapshot {
    let mut published = snapshot();
    let saved = published.pages.profiles.data.as_mut().unwrap();
    saved.profiles[0].is_active = false;
    let mut active = saved.profiles[0].clone();
    active.id = ACTIVE.into();
    active.name = "Active A, not the reviewed profile".into();
    active.is_active = true;
    saved.profiles.push(active);

    let mut active_history = history();
    active_history.profile = ACTIVE.into();
    active_history.entries[0].id = ACTIVE_SNAPSHOT.into();
    saved.snapshot_history = Some(active_history);

    let sync = published.pages.sync.data.as_mut().unwrap();
    sync.snapshots[0].profile = ACTIVE.into();
    sync.snapshots[0].id = ACTIVE_SNAPSHOT.into();
    assert_eq!(sync.history_status, PageStatus::Ready);
    published
}

struct Published {
    snapshot: SurfaceSnapshot,
    observe_b2_on_next_load: bool,
    opaque_prepared: bool,
    commands: Vec<(CoreScope, CommandIntent)>,
}

impl Published {
    fn observe_b2(&mut self) -> ProfileDocumentSnapshot {
        let editor = &mut self.snapshot.profile_editor;
        let identity = b2_workspace();
        let document = ProfileDocumentSnapshot::new(
            identity.clone(),
            B2_YAML,
            ProfileWriteProtection::Editable,
        );
        editor.document = Some(document.clone());
        editor.read.profile = Some(PROFILE.into());
        editor.read.verified_workspace_identity = Some(identity.clone());
        editor.read.observed_workspace_identity = Some(identity);
        editor.read.document = ProfileReadStatus::Ready;
        editor.snapshot_history = Some(history());
        self.snapshot.revision += 1;
        document
    }
}

struct WorkspaceOwner(Mutex<Published>);

#[async_trait]
impl NshHost for WorkspaceOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.0.lock().unwrap().snapshot.clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("this mounted owner requires an observed Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let mut state = self.0.lock().unwrap();
        let scope = scope.expect("rendered scope");
        assert_eq!(state.snapshot.core.scope().as_ref(), Some(&scope));
        state.commands.push((scope, intent.clone()));
        let output = if intent == document_load() {
            let document = if state.observe_b2_on_next_load {
                state.observe_b2_on_next_load = false;
                state.observe_b2()
            } else {
                state.snapshot.profile_editor.document.clone().unwrap()
            };
            CommandOutput::ProfileDocumentLoaded(Box::new(document))
        } else if intent == history_load() {
            CommandOutput::SnapshotHistoryLoaded(history())
        } else if intent == prepare() {
            assert!(!state.opaque_prepared);
            assert_eq!(
                state.snapshot.profile_editor.read.verified_workspace(),
                Some(&workspace())
            );
            state.opaque_prepared = true;
            CommandOutput::SnapshotRestorePrepared(Box::new(review()))
        } else if let CommandIntent::CancelSnapshotRestore { identity } = intent {
            assert!(state.opaque_prepared);
            assert_eq!(identity, review().identity);
            state.opaque_prepared = false;
            CommandOutput::SnapshotRestoreCancelled(SnapshotRestoreCancelled {
                identity,
                disposition: SnapshotRestoreCancelDisposition::Released,
            })
        } else {
            panic!(
                "only the two read intents, review and explicit Cancel are permitted: {intent:?}"
            );
        };
        Ok(CommandResult::Produced {
            request_id: RequestId::new(state.commands.len() as u64),
            output: Box::new(output),
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
struct ReviewActions {
    confirm: bool,
    retry: bool,
    preview: bool,
    cancel: bool,
}

impl ReviewActions {
    const CLEANUP_ONLY: Self = Self {
        confirm: false,
        retry: false,
        preview: false,
        cancel: true,
    };

    fn read(screen: &Screen) -> Self {
        Self {
            confirm: pressable_confirm(screen),
            retry: screen.press_target(RETRY).unwrap().is_some(),
            preview: screen
                .texts()
                .iter()
                .any(|text| text.contains(AFTER.trim())),
            cancel: screen.press_target(CANCEL).unwrap().is_some(),
        }
    }
}

fn mounted_b2(screen: &Screen) -> bool {
    screen.layout_nodes().iter().any(|node| {
        if node.kind != ViewKind::Input || node.hidden {
            return false;
        }
        screen.input_text(&format!("view:{}", node.id)).unwrap() == Some(B2_YAML)
    })
}

#[test]
fn a_new_verified_workspace_cannot_revive_the_previous_editor_restore_review() {
    let _mount = MOUNT.lock().unwrap_or_else(|e| e.into_inner());
    let published = active_a_with_editor_b1();
    let scope = published.core.scope().unwrap();
    let owner = Arc::new(WorkspaceOwner(Mutex::new(Published {
        snapshot: published,
        observe_b2_on_next_load: false,
        opaque_prepared: false,
        commands: Vec::new(),
    })));
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:shell-workspace").unwrap();
    assert!(app.window_state("main").unwrap().unwrap().visible);
    app.set_viewport(Size {
        width: px(1180.0),
        height: px(960.0),
    })
    .unwrap();

    app.wait_for("id:shell-side-profiles").unwrap();
    app.press("id:shell-side-profiles").unwrap();
    let active_card = format!("id:profile-activate-{ACTIVE}");
    app.wait_for(&active_card).unwrap();
    // Resolve the two real Edit buttons through Profiles' actual search,
    // not by choosing a positional button in the catalog.
    app.wait_for("id:profiles-search").unwrap();
    app.type_text("id:profiles-search", "Restore review fixture")
        .unwrap();
    app.wait_for_gone(&active_card, WAIT).unwrap();
    app.wait_for(&format!("id:profile-activate-{PROFILE}"))
        .unwrap();
    assert_eq!(app.screen().count("text:Edit").unwrap(), 1);
    app.press("text:Edit").unwrap();
    app.wait_for("text:Config Editor").unwrap();
    app.wait_for("text:Profile history").unwrap();
    app.press("text:Profile history").unwrap();
    app.wait_for(REVIEW_BUTTON).unwrap();
    app.press(REVIEW_BUTTON).unwrap();
    app.wait_for(REVIEW_TITLE).unwrap();
    app.wait_until(
        "B1's typed preview can be reviewed without restoring it",
        WAIT,
        |screen| {
            let shown = ReviewActions::read(screen);
            shown.preview && shown.confirm && shown.cancel && !shown.retry
        },
    )
    .unwrap();

    // The verified workspace changes, while the still-published document
    // retains B1's observation. As in the real publisher, there is no
    // history readback while these two workspace identities disagree.
    {
        let mut state = owner.0.lock().unwrap();
        state.observe_b2_on_next_load = true;
        state.snapshot.revision += 1;
        let editor = &mut state.snapshot.profile_editor;
        assert_eq!(editor.document.as_ref().unwrap().content, BEFORE);
        editor.read.verified_workspace_identity = Some(b2_workspace());
        editor.snapshot_history = None;
    }
    app.wait_for(UNVERIFIED).unwrap();
    assert_eq!(
        ReviewActions::read(app.screen()),
        ReviewActions::CLEANUP_ONLY
    );

    // Actual picker on the mounted Editor, not a direct store call. Only
    // this Load with B's exact ID causes the fake owner to publish B2 Ready.
    app.wait_for(B_PICKER).unwrap();
    app.press(B_PICKER).unwrap();
    app.wait_until(
        "the native YAML input is bound to the genuinely reloaded B2",
        WAIT,
        mounted_b2,
    )
    .unwrap();
    let _ = app.settle();
    {
        let observed = owner.0.lock().unwrap();
        assert_eq!(observed.snapshot.core.scope().as_ref(), Some(&scope));
        assert!(!observed.observe_b2_on_next_load);
        assert_eq!(
            observed.snapshot.profile_editor.read.verified_workspace(),
            Some(&b2_workspace())
        );
        assert_eq!(
            observed.snapshot.profile_editor.verified_snapshot_history(),
            Some(&history())
        );
        assert_eq!(
            observed.commands.last(),
            Some(&(scope.clone(), document_load()))
        );
    }
    let after_editor_reload = ReviewActions::read(app.screen());

    app.wait_for("id:shell-side-settings").unwrap();
    app.press("id:shell-side-settings").unwrap();
    app.wait_for("id:settings-link-cmd_nav_sync").unwrap();
    app.press("id:settings-link-cmd_nav_sync").unwrap();
    app.wait_for(SYNC_BODY).unwrap();
    app.wait_for(&format!("text:{ACTIVE}")).unwrap();
    app.wait_for(REVIEW_TITLE).unwrap();
    let _ = app.settle();
    let after_crossing_to_active_a = ReviewActions::read(app.screen());

    // The only permitted terminal gesture is cancelling this exact held
    // review. An old-code replay can safely collect both bad UI states
    // above and still finish its cleanup before its behavioral assertion.
    app.wait_for(CANCEL).unwrap();
    app.press(CANCEL).unwrap();
    app.wait_for_gone(REVIEW_TITLE, WAIT).unwrap();
    let cancel = CommandIntent::CancelSnapshotRestore {
        identity: review().identity,
    };
    let expected: Vec<_> = [
        document_load(),
        history_load(),
        prepare(),
        document_load(),
        cancel,
    ]
    .into_iter()
    .map(|intent| (scope.clone(), intent))
    .collect();
    let state = owner.0.lock().unwrap();
    assert_eq!(state.commands, expected);
    assert!(!state.opaque_prepared);
    assert_eq!(
        (after_editor_reload, after_crossing_to_active_a),
        (ReviewActions::CLEANUP_ONLY, ReviewActions::CLEANUP_ONLY),
        "the retired B1 preview or a write affordance revived after the same profile reloaded B2"
    );
}
