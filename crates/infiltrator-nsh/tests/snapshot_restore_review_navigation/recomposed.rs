//! One transport, but a newly composed snapshot owner with its own review ID
//! namespace. No actual profile, snapshot, network, or restoration is used.

use super::super::{
    AFTER, MOUNT, REVIEW_BUTTON, REVIEW_TITLE, SYNC_BODY, WAIT, prepare, pressable_confirm,
    snapshot,
};
use super::{CANCEL, NEW_PREVIEW, ObservedCall, RETRY, opaque_review, preview_has};
use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::snapshot_restore::{
    SnapshotRestoreCancelDisposition, SnapshotRestoreCancelled, SnapshotRestoreIdentity,
    SnapshotRestoreReview,
};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::App;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::page::PageStatus;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::SystemTime;
use tokio::sync::oneshot;

const B_OWNER: u64 = 31;
const B_ACCOUNT: &str = "text:Account: recomposed-owner-fixture";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BSlot {
    Idle,
    Preparing,
    PreparedOther,
    WrongEcho,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum CancelObservation {
    Receipt(SnapshotRestoreCancelled),
    Refused(Failure),
}

impl BSlot {
    fn cancel(self, requested: &SnapshotRestoreIdentity) -> CancelObservation {
        if self == Self::Preparing {
            return CancelObservation::Refused(Failure::new(
                ErrorCode::InvalidState,
                "Snapshot restoration is pending",
                false,
            ));
        }
        let mut identity = requested.clone();
        if self == Self::WrongEcho {
            // Only the opaque owner changes, not the target or any hash.
            // This is a forged synthetic echo to test the receipt fence.
            identity.owner = B_OWNER;
        }
        CancelObservation::Receipt(SnapshotRestoreCancelled {
            identity,
            disposition: SnapshotRestoreCancelDisposition::AlreadyAbsent,
        })
    }
}

fn b_review() -> SnapshotRestoreReview {
    let mut review = opaque_review(2);
    review.identity.owner = B_OWNER;
    review.identity.sequence = 1;
    review
}

struct Binding {
    snapshot: SurfaceSnapshot,
    a_prepared: Option<SnapshotRestoreIdentity>,
    b: Option<BSlot>,
    b_prepared: Option<SnapshotRestoreIdentity>,
    returned: Option<(BSlot, CancelObservation)>,
    requests: Vec<(CoreScope, CommandIntent)>,
}

struct ComposedHost {
    binding: Mutex<Binding>,
    calls: Sender<ObservedCall>,
}

#[async_trait]
impl NshHost for ComposedHost {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.binding.lock().unwrap().snapshot.clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("expected the rendered scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let scope = scope.expect("scoped command");
        let request_id = {
            let mut binding = self.binding.lock().unwrap();
            assert_eq!(binding.snapshot.core.scope().as_ref(), Some(&scope));
            binding.requests.push((scope.clone(), intent.clone()));
            RequestId::new(binding.requests.len() as u64)
        };
        let (release, reply) = oneshot::channel();
        self.calls
            .send(ObservedCall {
                scope: scope.clone(),
                intent: intent.clone(),
                release,
            })
            .map_err(|error| PortError::Failed(error.to_string()))?;
        reply
            .await
            .map_err(|error| PortError::Failed(error.to_string()))?;
        let mut binding = self.binding.lock().unwrap();
        assert_eq!(binding.snapshot.core.scope().as_ref(), Some(&scope));
        if let CommandIntent::CancelSnapshotRestore { identity } = &intent {
            let slot = binding
                .b
                .expect("explicit Cancel should reach recomposed B");
            assert_eq!(binding.a_prepared.as_ref(), Some(identity));
            assert_ne!(identity.owner, B_OWNER);
            assert_eq!(binding.b_prepared.is_some(), slot == BSlot::PreparedOther);
            let result = slot.cancel(identity);
            binding.returned = Some((slot, result.clone()));
            return match result {
                CancelObservation::Receipt(receipt) => Ok(CommandResult::Produced {
                    request_id,
                    output: Box::new(CommandOutput::SnapshotRestoreCancelled(receipt)),
                }),
                CancelObservation::Refused(failure) => Err(PortError::Rejected(failure)),
            };
        }
        assert_eq!(
            intent,
            prepare(),
            "this owner never handles Confirm or writes"
        );
        let result = match binding.b {
            None => {
                assert!(binding.a_prepared.is_none());
                let review = opaque_review(1);
                binding.a_prepared = Some(review.identity.clone());
                review
            }
            Some(BSlot::Idle) => {
                assert!(binding.b_prepared.is_none());
                let review = b_review();
                binding.b_prepared = Some(review.identity.clone());
                review
            }
            Some(other) => panic!("the test must not automatically Prepare for B: {other:?}"),
        };
        Ok(CommandResult::Produced {
            request_id,
            output: Box::new(CommandOutput::SnapshotRestorePrepared(Box::new(result))),
        })
    }
}

struct Rehearsal {
    app: Headless,
    host: Arc<ComposedHost>,
    commands: Receiver<ObservedCall>,
    a_scope: CoreScope,
    b_scope: CoreScope,
    cancel_a: CommandIntent,
    _mount: MutexGuard<'static, ()>,
}

impl Rehearsal {
    fn after_explicit_cleanup(slot: BSlot) -> Self {
        let mount = MOUNT.lock().unwrap_or_else(|error| error.into_inner());
        let source = snapshot();
        let a_scope = source.core.scope().unwrap();
        let (calls, commands) = channel();
        let host = Arc::new(ComposedHost {
            binding: Mutex::new(Binding {
                snapshot: source,
                a_prepared: None,
                b: None,
                b_prepared: None,
                returned: None,
                requests: Vec::new(),
            }),
            calls,
        });
        // Install exactly once; replacement exchanges the owned binding,
        // not the UI's observed NshHost Arc.
        queue_host(host.clone());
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
        app.wait_for(REVIEW_BUTTON).unwrap();
        app.press(REVIEW_BUTTON).unwrap();
        respond(&commands, &a_scope, &prepare());
        app.wait_until(
            "A's authorized review was mounted without restoring",
            WAIT,
            |s| pressable_confirm(s) && preview_has(s, AFTER),
        )
        .unwrap();

        let b_scope = {
            let mut binding = host.binding.lock().unwrap();
            binding.b = Some(slot);
            binding.b_prepared = (slot == BSlot::PreparedOther).then(|| b_review().identity);
            let published = &mut binding.snapshot;
            published.revision += 1;
            // Real recomposition creates a new Core instance *and* a new
            // SnapshotApplication salt, unlike the in-place restart test.
            published.core.identity = Some(CoreIdentity::new(
                EngineId::mihomo(),
                CoreInstanceId::new("synthetic-recomposed-mihomo-owner").unwrap(),
                None,
            ));
            published.core.session_token = Some(SessionToken::new(71));
            let sync = published.pages.sync.data.as_mut().unwrap();
            assert_eq!(sync.history_status, PageStatus::Ready);
            sync.username = "recomposed-owner-fixture".into();
            published.core.scope().unwrap()
        };
        assert!(!a_scope.identity.same_instance(&b_scope.identity));
        app.wait_for(B_ACCOUNT).unwrap();
        app.wait_for(REVIEW_BUTTON).unwrap();
        assert!(app.screen().matches(SYNC_BODY).unwrap());
        assert!(!pressable_confirm(app.screen()));
        assert!(!preview_has(app.screen(), AFTER));

        let cancel_a = CommandIntent::CancelSnapshotRestore {
            identity: opaque_review(1).identity,
        };
        app.wait_for(CANCEL).unwrap();
        app.press(CANCEL).unwrap();
        let call = commands.recv_timeout(WAIT).unwrap();
        assert_eq!(call.scope, b_scope);
        assert_eq!(call.intent, cancel_a);
        app.wait_for_gone(CANCEL, WAIT).unwrap();
        call.respond();
        app.wait_until(
            "the real panel settles the held Cancel receipt or refusal",
            WAIT,
            |screen| {
                !screen.matches(REVIEW_TITLE).unwrap()
                    || screen.press_target(CANCEL).unwrap().is_some()
            },
        )
        .unwrap();
        assert_eq!(
            host.binding.lock().unwrap().returned,
            Some((slot, slot.cancel(&opaque_review(1).identity)))
        );
        assert!(!pressable_confirm(app.screen()));
        assert!(app.screen().press_target(RETRY).unwrap().is_none());
        assert!(!preview_has(app.screen(), AFTER));
        Self {
            app,
            host,
            commands,
            a_scope,
            b_scope,
            cancel_a,
            _mount: mount,
        }
    }

    fn assert_attempts(&self, replaced: bool) {
        let mut expected = vec![
            (self.a_scope.clone(), prepare()),
            (self.b_scope.clone(), self.cancel_a.clone()),
        ];
        if replaced {
            expected.push((self.b_scope.clone(), prepare()));
        }
        assert_eq!(self.host.binding.lock().unwrap().requests, expected);
    }
}

fn respond(commands: &Receiver<ObservedCall>, scope: &CoreScope, intent: &CommandIntent) {
    let call = commands.recv_timeout(WAIT).unwrap();
    assert_eq!(&call.scope, scope);
    assert_eq!(&call.intent, intent);
    call.respond();
}

#[test]
fn already_absent_cleanup_allows_a_fresh_review_after_recomposition() {
    let mut app = Rehearsal::after_explicit_cleanup(BSlot::Idle);
    app.assert_attempts(false);
    app.app
        .wait_until(
            "the retired opening no longer blocks the ready replacement's review row",
            WAIT,
            |screen| screen.press_target(REVIEW_BUTTON).unwrap().is_some(),
        )
        .unwrap();
    app.app.press(REVIEW_BUTTON).unwrap();
    respond(&app.commands, &app.b_scope, &prepare());
    app.app
        .wait_until(
            "only B's fresh preview now authorizes its own review",
            WAIT,
            |s| pressable_confirm(s) && preview_has(s, NEW_PREVIEW) && !preview_has(s, AFTER),
        )
        .unwrap();
    app.assert_attempts(true);
}

#[test]
fn busy_cancel_does_not_close_the_retired_opening() {
    assert_cleanup_not_confirmed(BSlot::Preparing);
}

#[test]
fn an_already_absent_echo_from_a_different_opaque_owner_is_not_a_matching_receipt() {
    assert_cleanup_not_confirmed(BSlot::WrongEcho);
}

fn assert_cleanup_not_confirmed(slot: BSlot) {
    let app = Rehearsal::after_explicit_cleanup(slot);
    assert!(app.app.screen().matches(REVIEW_TITLE).unwrap());
    assert!(app.app.screen().press_target(CANCEL).unwrap().is_some());
    assert!(
        app.app
            .screen()
            .press_target(REVIEW_BUTTON)
            .unwrap()
            .is_none()
    );
    app.assert_attempts(false);
}

#[test]
fn acknowledging_a_absent_does_not_cancel_or_confirm_the_current_owners_other_review() {
    let mut app = Rehearsal::after_explicit_cleanup(BSlot::PreparedOther);
    app.app.wait_for_gone(REVIEW_TITLE, WAIT).unwrap();
    assert_eq!(
        app.host.binding.lock().unwrap().b_prepared.as_ref(),
        Some(&b_review().identity),
        "acknowledging that A is absent did not release B's distinct review"
    );
    app.assert_attempts(false);
}
