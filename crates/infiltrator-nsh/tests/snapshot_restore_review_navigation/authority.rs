//! Mounted opaque-review cleanup, with no profile/snapshot write adapter.

use super::{
    AFTER, HISTORY_FAILURE, HISTORY_NOTICE, MOUNT, REPLACEMENT_ACCOUNT, REVIEW_BUTTON,
    REVIEW_TITLE, SNAPSHOT_ID, SYNC_BODY, WAIT, prepare, pressable_confirm, review, snapshot,
};
use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::snapshot_restore::{
    SnapshotRestoreCancelDisposition, SnapshotRestoreCancelled, SnapshotRestoreIdentity,
    SnapshotRestoreReview,
};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_domain::myers_diff::compute_diff;
use infiltrator_domain::profile_source::hash_document_bytes;
use infiltrator_nsh::App;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageStatus;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::SystemTime;
use tokio::sync::oneshot;

const CANCEL: &str = "text:Cancel";
const RETRY: &str = "text:Retry restoration";
const NEW_PREVIEW: &str = "mixed-port: 7892\n";

fn opaque_review(sequence: u64) -> SnapshotRestoreReview {
    let mut result = review();
    result.identity.sequence = sequence;
    if sequence > 1 {
        // Distinct synthetic bytes distinguish the new Prepare from a
        // resurrected earlier preview. No storage service is simulated.
        result.restored_yaml = NEW_PREVIEW.into();
        result.identity.snapshot_hash = hash_document_bytes(NEW_PREVIEW);
        result.difference = compute_diff(
            &result.before_yaml,
            NEW_PREVIEW,
            &result.target.profile,
            &result.target.profile,
        )
        .with_source_path(SNAPSHOT_ID);
    }
    result
}

#[derive(Debug, PartialEq, Eq)]
enum OpaqueReview {
    Idle,
    Preparing(SnapshotRestoreIdentity),
    Prepared(SnapshotRestoreIdentity),
    Cancelling(SnapshotRestoreIdentity),
}

struct OwnerState {
    snapshot: SurfaceSnapshot,
    last_sequence: u64,
    review: OpaqueReview,
    requests: Vec<(CoreScope, CommandIntent)>,
}

struct AuthorityOwner {
    state: Mutex<OwnerState>,
    called: Sender<ObservedCall>,
}

struct ObservedCall {
    scope: CoreScope,
    intent: CommandIntent,
    release: oneshot::Sender<()>,
}

impl ObservedCall {
    fn respond(self) {
        self.release.send(()).unwrap();
    }
}

enum LocalReply {
    Prepared(Box<SnapshotRestoreReview>),
    Cancelled(SnapshotRestoreIdentity),
}

#[async_trait]
impl NshHost for AuthorityOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.state.lock().unwrap().snapshot.clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the real review controls must submit at the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let scope = scope.expect("scoped review command");
        let (id, output) = {
            let mut state = self.state.lock().unwrap();
            state.requests.push((scope.clone(), intent.clone()));
            assert_eq!(state.snapshot.core.scope().as_ref(), Some(&scope));
            let output = match &intent {
                CommandIntent::PrepareSnapshotRestore { target } => {
                    assert_eq!(state.review, OpaqueReview::Idle);
                    state.last_sequence += 1;
                    let review = opaque_review(state.last_sequence);
                    assert_eq!(&review.target, target);
                    state.review = OpaqueReview::Preparing(review.identity.clone());
                    LocalReply::Prepared(Box::new(review))
                }
                CommandIntent::CancelSnapshotRestore { identity } => {
                    assert_eq!(state.review, OpaqueReview::Prepared(identity.clone()));
                    state.review = OpaqueReview::Cancelling(identity.clone());
                    LocalReply::Cancelled(identity.clone())
                }
                _ => panic!("only synthetic Prepare and opaque Cancel are permitted: {intent:?}"),
            };
            (RequestId::new(state.requests.len() as u64), output)
        };
        let (release, held) = oneshot::channel();
        self.called
            .send(ObservedCall {
                scope,
                intent,
                release,
            })
            .map_err(|error| PortError::Failed(error.to_string()))?;
        held.await
            .map_err(|error| PortError::Failed(error.to_string()))?;
        let output = {
            let mut state = self.state.lock().unwrap();
            match output {
                LocalReply::Prepared(review) => {
                    // Use the admitted opening, even if a new activation
                    // has published while that response is held in flight.
                    assert_eq!(
                        state.review,
                        OpaqueReview::Preparing(review.identity.clone())
                    );
                    state.review = OpaqueReview::Prepared(review.identity.clone());
                    CommandOutput::SnapshotRestorePrepared(review)
                }
                LocalReply::Cancelled(identity) => {
                    assert_eq!(state.review, OpaqueReview::Cancelling(identity.clone()));
                    state.review = OpaqueReview::Idle;
                    CommandOutput::SnapshotRestoreCancelled(SnapshotRestoreCancelled {
                        identity,
                        disposition: SnapshotRestoreCancelDisposition::Released,
                    })
                }
            }
        };
        Ok(CommandResult::Produced {
            request_id: id,
            output: Box::new(output),
        })
    }
}

fn preview_has(screen: &Screen, content: &str) -> bool {
    screen
        .texts()
        .iter()
        .any(|text| text.contains(content.trim()))
}

struct Replay {
    app: Headless,
    owner: Arc<AuthorityOwner>,
    calls: Receiver<ObservedCall>,
    first_scope: CoreScope,
    _mount: MutexGuard<'static, ()>,
}

impl Replay {
    fn new() -> Self {
        let mount = MOUNT.lock().unwrap_or_else(|error| error.into_inner());
        let published = snapshot();
        let first_scope = published.core.scope().unwrap();
        let (called, calls) = channel();
        let owner = Arc::new(AuthorityOwner {
            state: Mutex::new(OwnerState {
                snapshot: published,
                last_sequence: 0,
                review: OpaqueReview::Idle,
                requests: Vec::new(),
            }),
            called,
        });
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
        app.wait_for("id:shell-side-settings").unwrap();
        app.press("id:shell-side-settings").unwrap();
        app.wait_for("id:settings-link-cmd_nav_sync").unwrap();
        app.press("id:settings-link-cmd_nav_sync").unwrap();
        app.wait_for(SYNC_BODY).unwrap();
        Self {
            app,
            owner,
            calls,
            first_scope,
            _mount: mount,
        }
    }

    fn publish(&self, edit: impl FnOnce(&mut SurfaceSnapshot)) {
        let mut state = self.owner.state.lock().unwrap();
        edit(&mut state.snapshot);
        state.snapshot.revision += 1;
    }

    fn call(&self, scope: &CoreScope, intent: CommandIntent) -> ObservedCall {
        let seen = self.calls.recv_timeout(WAIT).unwrap();
        assert_eq!(&seen.scope, scope);
        assert_eq!(seen.intent, intent);
        seen
    }

    fn begin_review(&mut self, scope: &CoreScope) -> ObservedCall {
        self.app.wait_for(REVIEW_BUTTON).unwrap();
        self.app.press(REVIEW_BUTTON).unwrap();
        self.app.wait_for(REVIEW_TITLE).unwrap();
        self.call(scope, prepare())
    }

    fn expect_preview(&mut self, bytes: &str) {
        self.app
            .wait_until(
                "an actionable preview for the exact prepared bytes",
                WAIT,
                |screen| pressable_confirm(screen) && preview_has(screen, bytes),
            )
            .unwrap();
    }

    fn expect_only_cleanup(&mut self) {
        // Cancel being pressable proves a held Prepare actually finished in
        // the workbench; it is unavailable during its Pending phase.
        self.app.wait_for(CANCEL).unwrap();
        assert!(self.app.screen().press_target(CANCEL).unwrap().is_some());
        assert!(!pressable_confirm(self.app.screen()));
        assert!(self.app.screen().press_target(RETRY).unwrap().is_none());
        assert!(!preview_has(self.app.screen(), AFTER));
    }

    fn explicit_cleanup(&mut self, scope: &CoreScope) -> CommandIntent {
        let intent = CommandIntent::CancelSnapshotRestore {
            identity: opaque_review(1).identity,
        };
        self.app.press(CANCEL).unwrap();
        let cancel = self.call(scope, intent.clone());
        self.app.wait_for_gone(CANCEL, WAIT).unwrap();
        assert!(self.app.screen().matches(REVIEW_TITLE).unwrap());
        assert!(
            self.app
                .screen()
                .press_target(REVIEW_BUTTON)
                .unwrap()
                .is_none()
        );
        assert!(!pressable_confirm(self.app.screen()));
        cancel.respond();
        self.app.wait_for_gone(REVIEW_TITLE, WAIT).unwrap();
        assert_eq!(self.owner.state.lock().unwrap().review, OpaqueReview::Idle);
        intent
    }

    fn expect_requests(&self, requests: impl IntoIterator<Item = (CoreScope, CommandIntent)>) {
        let expected: Vec<_> = requests.into_iter().collect();
        assert_eq!(
            self.owner.state.lock().unwrap().requests.as_slice(),
            expected.as_slice(),
            "only the actual Prepare/Cancel gestures may reach the fake owner"
        );
    }
}

#[test]
fn failed_history_still_allows_explicit_cleanup_and_a_fresh_review_after_ready() {
    let mut replay = Replay::new();
    let scope = replay.first_scope.clone();
    replay.begin_review(&scope).respond();
    replay.expect_preview(AFTER);
    replay.publish(|snapshot| {
        let sync = snapshot.pages.sync.data.as_mut().unwrap();
        sync.history_status = PageStatus::Failed {
            failure: Failure::new(ErrorCode::Storage, HISTORY_FAILURE, true),
        };
    });
    replay.app.wait_for(HISTORY_NOTICE).unwrap();
    replay.expect_requests([(scope.clone(), prepare())]);
    replay.expect_only_cleanup();

    let cancelled = replay.explicit_cleanup(&scope);
    // Cleanup cannot create authority while history is still withdrawn.
    assert!(
        replay
            .app
            .screen()
            .press_target(REVIEW_BUTTON)
            .unwrap()
            .is_none()
    );
    replay.publish(|snapshot| {
        snapshot.pages.sync.data.as_mut().unwrap().history_status = PageStatus::Ready;
    });
    replay.begin_review(&scope).respond();
    replay.expect_preview(NEW_PREVIEW);
    assert!(!preview_has(replay.app.screen(), AFTER));
    replay.expect_requests([
        (scope.clone(), prepare()),
        (scope.clone(), cancelled),
        (scope, prepare()),
    ]);
}

#[test]
fn a_late_prepare_cannot_show_its_preview_in_a_new_scope_and_can_only_be_cleaned_up() {
    let mut replay = Replay::new();
    let first = replay.first_scope.clone();
    let late = replay.begin_review(&first);
    assert!(replay.app.screen().press_target(CANCEL).unwrap().is_none());
    replay.publish(|snapshot| {
        // Same host, profile, workspace and Ready history. Only activation
        // changes while the admitted Prepare result is held.
        snapshot.core.generation += 1;
        snapshot.core.session_token = Some(SessionToken::new(12));
        snapshot.pages.sync.data.as_mut().unwrap().username = "replacement-scope-fixture".into();
    });
    let replacement = replay
        .owner
        .state
        .lock()
        .unwrap()
        .snapshot
        .core
        .scope()
        .unwrap();
    assert_ne!(first, replacement);
    replay
        .app
        .wait_for(&format!("text:{REPLACEMENT_ACCOUNT}"))
        .unwrap();
    assert!(replay.app.screen().press_target(CANCEL).unwrap().is_none());
    replay.expect_requests([(first.clone(), prepare())]);

    late.respond();
    replay.expect_only_cleanup();
    replay.expect_requests([(first.clone(), prepare())]);
    // Same live host can release A's exact opaque ID through B. This never
    // submits a Confirm, rewrites text, or rebinds the old preview to B.
    let cancelled = replay.explicit_cleanup(&replacement);
    replay.begin_review(&replacement).respond();
    replay.expect_preview(NEW_PREVIEW);
    assert!(!preview_has(replay.app.screen(), AFTER));
    replay.expect_requests([
        (first, prepare()),
        (replacement.clone(), cancelled),
        (replacement, prepare()),
    ]);
}

#[test]
fn a_verified_editor_review_does_not_require_a_duplicate_in_the_active_sync_list() {
    let mut fixture = super::Fixture::new();
    fixture.open_editor_history();
    fixture.prepare_in_visible_history();
    fixture.owner_update(|snapshot| {
        let history = snapshot.pages.sync.data.as_mut().unwrap();
        history.snapshots[0].profile = "synthetic-other-active-profile".into();
        history.snapshots[0].id = "synthetic-other-active-snapshot".into();
    });

    fixture.open_sync();
    fixture
        .app
        .wait_for("text:synthetic-other-active-profile")
        .unwrap();
    fixture.expect_current_review();
    fixture.expect_requests([super::document_load(), super::history_load(), prepare()]);
}

#[path = "recomposed.rs"]
mod recomposed;
