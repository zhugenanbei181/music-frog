//! Exercise the mounted Editor over a fake owner. The fake never writes a profile.
//! The only clock advances are explicit headless steps, not machine timings.

use super::{
    EDITED, ORIGINAL, PROFILE_NAV, ReadOnlyOwner, SaveReply, UNSAVED, WAIT, back_to_catalog,
    edit_document, fixture, load, mounted_document, press_edit,
};
use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::profile_editor_read::ProfileReadStatus;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::App;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::profile_protection::ProfileWriteAuthorization;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tokio::sync::Notify;

#[derive(Clone, Copy)]
enum ReadbackFault {
    Transport,
    Document,
    OldReady,
    DelayedReady,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadbackDelivered {
    TransportError,
    FailedDocument(u64),
    OldReady(u64),
}

#[derive(Default)]
struct RefusalReads {
    before_save: Option<SurfaceSnapshot>,
    ordinary_ready: Option<u64>,
    recheck_started: bool,
    delivered: Option<ReadbackDelivered>,
    new_sample_released: bool,
    new_sample_reads: u64,
}

struct RefusalReadbackOwner {
    owner: ReadOnlyOwner,
    fault: ReadbackFault,
    reads: Mutex<RefusalReads>,
    release_recheck: Notify,
}

#[async_trait]
impl NshHost for RefusalReadbackOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        let mut snapshot = self.owner.read_snapshot().await?;
        let after_refusal = matches!(
            self.owner.ledger.lock().unwrap().last(),
            Some((_, CommandIntent::SaveProfileDocument { .. }))
        );
        let (first_recheck, before) = {
            let mut reads = self.reads.lock().unwrap();
            if !after_refusal {
                if reads.ordinary_ready.is_none() && snapshot.profile_editor.read.source_current() {
                    reads.before_save = Some(snapshot.clone());
                }
                return Ok(snapshot);
            }
            let before = reads.before_save.clone().unwrap();
            if matches!(self.fault, ReadbackFault::DelayedReady) {
                // The new verified producer sample isn't visible to NSH yet.
                // A manual test step releases it later into normal host reads.
                reads.ordinary_ready.get_or_insert(before.revision);
                if reads.new_sample_released {
                    reads.new_sample_reads += 1;
                    return Ok(snapshot);
                }
                return Ok(before);
            }
            if reads.ordinary_ready.is_none() {
                // Even new Ready data from the ordinary command refresh
                // cannot replace the independent confirmation.
                assert_eq!(
                    snapshot.profile_editor.read.document,
                    ProfileReadStatus::Ready
                );
                assert!(snapshot.profile_editor.read.source_current());
                reads.ordinary_ready = Some(snapshot.revision);
                return Ok(snapshot);
            }
            let first = !reads.recheck_started;
            reads.recheck_started = true;
            (first, before)
        };
        if first_recheck {
            self.release_recheck.notified().await;
        }
        let (delivered, reply) = match self.fault {
            ReadbackFault::Transport => (
                ReadbackDelivered::TransportError,
                Err(PortError::Io("synthetic verification read failed".into())),
            ),
            ReadbackFault::Document => {
                snapshot.revision += 1;
                snapshot.core.revision = snapshot.revision;
                // A newer revision alone isn't Ready; leave the earlier
                // bytes attached but the document verification failed.
                snapshot.profile_editor.read.document = ProfileReadStatus::Failed(Failure::new(
                    ErrorCode::Storage,
                    "synthetic document recheck failed",
                    true,
                ));
                (
                    ReadbackDelivered::FailedDocument(snapshot.revision),
                    Ok(snapshot),
                )
            }
            ReadbackFault::OldReady => (ReadbackDelivered::OldReady(before.revision), Ok(before)),
            ReadbackFault::DelayedReady => unreachable!("delayed snapshots return above"),
        };
        if first_recheck {
            self.reads.lock().unwrap().delivered = Some(delivered);
        }
        reply
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        self.owner.submit(intent).await
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.owner.submit_rendered(scope, intent).await
    }
}

fn editor_save_failed(screen: &Screen) -> bool {
    screen.layout_nodes().into_iter().any(|node| {
        !node.hidden
            && node
                .text
                .is_some_and(|view| view.text.text.starts_with("Save failed:"))
    })
}

struct MountedRefusal {
    app: Headless,
    owner: Arc<RefusalReadbackOwner>,
    scope: CoreScope,
    staged: CommandIntent,
    yaml: String,
}

impl MountedRefusal {
    fn start(fault: ReadbackFault) -> Self {
        let mut original = fixture();
        original.save_reply = SaveReply::ExplicitRefusal;
        let scope = original.scope();
        let staged = CommandIntent::SaveProfileDocument {
            workspace_identity: original
                .editor
                .read
                .verified_workspace_identity
                .clone()
                .unwrap(),
            content: EDITED.into(),
            authorization: ProfileWriteAuthorization::RequireUnlock,
        };
        let owner = Arc::new(RefusalReadbackOwner {
            owner: original,
            fault,
            reads: Mutex::new(RefusalReads::default()),
            release_recheck: Notify::new(),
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
            height: px(900.0),
        })
        .unwrap();
        app.wait_for(PROFILE_NAV).unwrap();
        app.press(PROFILE_NAV).unwrap();
        press_edit(&mut app);
        let (yaml, loaded) = mounted_document(&mut app);
        assert_eq!(loaded, ORIGINAL);
        edit_document(&mut app, &yaml, EDITED);
        let save = "text:Save";
        app.wait_for(save).unwrap();

        // Holding the clock keeps the background poll from posing as the
        // command's read. Only the explicit test steps advance it.
        app.pause_clock().unwrap();
        app.press(save).unwrap();
        app.wait_until("the ordinary post-command mirror read", WAIT, |_| {
            owner.reads.lock().unwrap().ordinary_ready.is_some()
        })
        .unwrap();
        assert_eq!(
            *owner.owner.ledger.lock().unwrap(),
            [
                (Some(scope.clone()), load()),
                (Some(scope.clone()), staged.clone())
            ]
        );

        Self {
            app,
            owner,
            scope,
            staged,
            yaml,
        }
    }

    fn wait_for_terminal(&mut self) {
        self.app
            .wait_until(
                "the real editor shows the refused Save",
                WAIT,
                editor_save_failed,
            )
            .unwrap();
        assert_eq!(
            self.app.screen().input_text(&self.yaml).unwrap(),
            Some(EDITED)
        );
    }

    fn reopen(mut self, expected: &str) {
        self.app.resume_clock().unwrap();
        back_to_catalog(&mut self.app, &self.yaml);
        press_edit(&mut self.app);
        let (_, reopened) = mounted_document(&mut self.app);
        assert_eq!(reopened, expected);
        if expected == EDITED {
            self.app.wait_for(UNSAVED).unwrap();
        } else {
            assert!(!self.app.screen().matches(UNSAVED).unwrap());
        }
        assert_eq!(
            *self.owner.owner.ledger.lock().unwrap(),
            [
                (Some(self.scope.clone()), load()),
                (Some(self.scope.clone()), self.staged),
                (Some(self.scope), load()),
            ],
            "back and reopen must not repeat the save"
        );
    }
}

fn check_unverified_refusal(fault: ReadbackFault) {
    let mut mounted = MountedRefusal::start(fault);
    mounted
        .app
        .wait_until("the explicit post-refusal check is held", WAIT, |_| {
            mounted.owner.reads.lock().unwrap().recheck_started
        })
        .unwrap();
    let expected_delivery = {
        let reads = mounted.owner.reads.lock().unwrap();
        let before = reads.before_save.as_ref().unwrap().revision;
        let ordinary = reads.ordinary_ready.unwrap();
        assert!(ordinary > before);
        assert_eq!(reads.delivered, None);
        match fault {
            ReadbackFault::Transport => ReadbackDelivered::TransportError,
            ReadbackFault::Document => ReadbackDelivered::FailedDocument(ordinary + 1),
            ReadbackFault::OldReady => ReadbackDelivered::OldReady(before),
            ReadbackFault::DelayedReady => unreachable!("only immediate readback faults"),
        }
    };
    assert!(!editor_save_failed(mounted.app.screen()));
    mounted.owner.release_recheck.notify_one();
    mounted.wait_for_terminal();
    assert_eq!(
        mounted.owner.reads.lock().unwrap().delivered,
        Some(expected_delivery)
    );
    mounted.reopen(ORIGINAL);
}

#[test]
fn a_refused_save_does_not_revive_the_draft_after_a_readback_transport_error() {
    check_unverified_refusal(ReadbackFault::Transport);
}

#[test]
fn a_refused_save_does_not_revive_the_draft_after_a_failed_document_readback() {
    check_unverified_refusal(ReadbackFault::Document);
}

#[test]
fn a_refused_save_does_not_revive_the_draft_from_an_older_ready_snapshot() {
    check_unverified_refusal(ReadbackFault::OldReady);
}

#[test]
fn a_refused_save_keeps_the_draft_after_a_delayed_new_verified_mirror_sample() {
    let mut mounted = MountedRefusal::start(ReadbackFault::DelayedReady);
    {
        let reads = mounted.owner.reads.lock().unwrap();
        assert_eq!(
            reads.ordinary_ready,
            Some(reads.before_save.as_ref().unwrap().revision)
        );
    }
    // Longer than the old 500 ms wait and short enough to remain inside
    // the new deadline. This is a synthetic clock, not a native latency.
    mounted.app.run_for(Duration::from_millis(800)).unwrap();
    assert!(!editor_save_failed(mounted.app.screen()));
    {
        let mut reads = mounted.owner.reads.lock().unwrap();
        assert_eq!(reads.new_sample_reads, 0);
        reads.new_sample_released = true;
    }
    // One ordinary 500 ms poll can now publish the new sample and the
    // explicit confirmation can verify it without a second Save.
    mounted.app.run_for(Duration::from_millis(620)).unwrap();
    mounted.wait_for_terminal();
    assert!(mounted.owner.reads.lock().unwrap().new_sample_reads >= 2);
    mounted.reopen(EDITED);
}

#[test]
fn a_refused_save_without_any_new_mirror_sample_finishes_without_restoring() {
    let mut mounted = MountedRefusal::start(ReadbackFault::DelayedReady);
    mounted.app.run_for(Duration::from_millis(1600)).unwrap();
    mounted.wait_for_terminal();
    assert_eq!(mounted.owner.reads.lock().unwrap().new_sample_reads, 0);
    mounted.reopen(ORIGINAL);
}
