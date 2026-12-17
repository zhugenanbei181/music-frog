//! Behavioral replay of Settings -> Sync over a read-only synthetic owner.

use async_trait::async_trait;
use infiltrator_contract::backup_restore::{
    BackupDeliveryTarget, BackupOperationReceipt, BackupOwnerObservation, BackupRestoreSnapshot,
    BackupVerificationFailure,
};
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::sync::SyncStatus;
use infiltrator_contract::sync_snapshot::SyncPageSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::{PageData, PageStatus};
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(4);
const UNAVAILABLE: &str = "id:sync-local-archive-unavailable";
const OBSERVED: &str = "id:sync-local-archive-observed";
const CONFIRMED: &str = "id:sync-local-archive-confirmed";
const SYNTHETIC_PATH: &str = "/private/fixture-archive-path/music-frog-backup.encpkg";
const SYNTHETIC_DIGEST: &str = "fixture-archive-digest-not-for-display";
static MOUNT: Mutex<()> = Mutex::new(());

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submissions: AtomicUsize,
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        self.submissions.fetch_add(1, Ordering::SeqCst);
        Err(PortError::Rejected(Failure::unsupported(
            "this synthetic owner only publishes observations",
        )))
    }
}

struct Fixture {
    app: Headless,
    owner: Arc<Owner>,
    _mount: MutexGuard<'static, ()>,
}

impl Fixture {
    fn start(backup: BackupRestoreSnapshot) -> Self {
        let mount = MOUNT.lock().unwrap_or_else(|err| err.into_inner());
        let mut snapshot = SurfaceSnapshot::unavailable(
            SURFACE,
            HostKind::Desktop,
            Failure::unsupported("fixture"),
        );
        snapshot.core.identity = Some(identity("archive-observation-a"));
        snapshot.core.generation = 5;
        snapshot.core.lifecycle = CoreLifecycle::Stopped;
        snapshot.core.failure = None;
        snapshot.pages.sync = PageData::ready(SyncPageSnapshot {
            status: SyncStatus::Disconnected,
            server_url: String::new(),
            username: String::new(),
            last_sync: None,
            auto_sync: false,
            conflict: None,
            snapshots: Vec::new(),
            history_status: PageStatus::Empty,
        });
        snapshot.backup_restore = backup;
        let owner = Arc::new(Owner {
            snapshot: Mutex::new(snapshot),
            submissions: AtomicUsize::new(0),
        });
        queue_host(owner.clone());
        let mut config = EngineConfig::new(Root::of::<App>());
        config.environment.os = Os::Linux;
        config.environment.idiom = Idiom::Desktop;
        config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
        let mut app = Headless::start(config).unwrap();
        app.set_viewport(Size {
            width: px(1100.),
            height: px(740.),
        })
        .unwrap();
        app.wait_for("id:shell-side-settings").unwrap();
        app.press("id:shell-side-settings").unwrap();
        app.wait_for("id:settings-link-cmd_nav_sync").unwrap();
        app.press("id:settings-link-cmd_nav_sync").unwrap();
        app.wait_for("id:sync-summary").unwrap();
        Self {
            app,
            owner,
            _mount: mount,
        }
    }

    fn publish(&self, update: impl FnOnce(&mut SurfaceSnapshot)) {
        let mut snapshot = self.owner.snapshot.lock().unwrap();
        update(&mut snapshot);
        snapshot.revision += 1;
    }

    fn no_commands_or_secret_surface(&self) {
        assert_eq!(self.owner.submissions.load(Ordering::SeqCst), 0);
        for text in self.app.screen().texts() {
            assert!(
                [
                    "fixture-archive-path",
                    SYNTHETIC_DIGEST,
                    "fixture-export-error",
                    "导出加密备份包",
                    "导入加密备份包",
                    "Export Encrypted Package",
                    "Import Encrypted Package",
                    "Backup passphrase",
                    "备份保护密码",
                ]
                .iter()
                .all(|forbidden| !text.contains(forbidden))
            );
        }
    }
}

fn identity(id: &str) -> CoreIdentity {
    CoreIdentity::new(EngineId::mihomo(), CoreInstanceId::new(id).unwrap(), None)
}

fn local_export() -> BackupOperationReceipt {
    BackupOperationReceipt::ExportSucceeded {
        target: BackupDeliveryTarget::LocalFile,
        destination: SYNTHETIC_PATH.into(),
        bundle_version: "2.0.0".into(),
        sha256_digest: SYNTHETIC_DIGEST.into(),
        profile_count: 1,
        exported_at_unix_ms: 1000,
    }
}

#[test]
fn a_ready_sync_page_does_not_imply_a_local_archive_owner() {
    let mut fixture = Fixture::start(BackupRestoreSnapshot::default());
    fixture.no_commands_or_secret_surface();
    fixture
        .app
        .wait_for(UNAVAILABLE)
        .expect("the real Sync page must distinguish an unobserved archive owner");
    fixture.no_commands_or_secret_surface();
}

#[test]
fn a_legacy_receipt_without_published_owner_observation_is_not_a_success() {
    let mut fixture = Fixture::start(BackupRestoreSnapshot {
        revision: 12,
        last_receipt: local_export(),
        ..BackupRestoreSnapshot::default()
    });
    fixture.no_commands_or_secret_surface();
    fixture
        .app
        .wait_for(UNAVAILABLE)
        .expect("an unscoped legacy receipt cannot confirm a local export");
    fixture.no_commands_or_secret_surface();
}

fn observed_snapshot() -> BackupRestoreSnapshot {
    BackupRestoreSnapshot {
        observation: BackupOwnerObservation::Observed {
            local_export_scope: None,
        },
        ..BackupRestoreSnapshot::default()
    }
}

fn publish_scoped_export(snapshot: &mut SurfaceSnapshot) {
    let backup = &mut snapshot.backup_restore;
    backup.last_receipt = local_export();
    backup.observation = BackupOwnerObservation::Observed {
        local_export_scope: snapshot.core.scope(),
    };
    backup.revision += 1;
}

#[test]
fn an_explicit_idle_owner_is_observed_even_at_revision_zero() {
    let mut fixture = Fixture::start(observed_snapshot());
    assert_eq!(
        fixture
            .owner
            .snapshot
            .lock()
            .unwrap()
            .backup_restore
            .revision,
        0
    );
    fixture.app.wait_for(OBSERVED).unwrap();
    fixture.app.wait_for_gone(UNAVAILABLE, WAIT).unwrap();
    fixture.app.wait_for_gone(CONFIRMED, WAIT).unwrap();
    fixture.no_commands_or_secret_surface();
}

#[test]
fn only_a_current_scoped_local_export_confirms_and_an_owner_switch_retires_it() {
    let mut fixture = Fixture::start(observed_snapshot());
    fixture.app.wait_for(OBSERVED).unwrap();
    fixture.publish(publish_scoped_export);
    fixture.app.wait_for(CONFIRMED).unwrap();
    fixture.no_commands_or_secret_surface();

    // Keep the prior receipt and its stamp in the new payload on purpose.
    // A greater outer revision and an equal engine are not proof of scope.
    fixture.publish(|snapshot| {
        snapshot.core.identity = Some(identity("archive-observation-b"));
    });
    fixture.app.wait_for(OBSERVED).unwrap();
    fixture.app.wait_for_gone(CONFIRMED, WAIT).unwrap();
    fixture.no_commands_or_secret_surface();

    fixture.publish(publish_scoped_export);
    fixture.app.wait_for(CONFIRMED).unwrap();
    fixture.no_commands_or_secret_surface();

    // Same identity, different activation: do not pretend this is the new
    // generation's export even when the receipt arrives with the next poll.
    fixture.publish(|snapshot| {
        snapshot.core.generation += 1;
        snapshot.backup_restore.revision += 1;
    });
    fixture.app.wait_for(OBSERVED).unwrap();
    fixture.app.wait_for_gone(CONFIRMED, WAIT).unwrap();
    fixture.no_commands_or_secret_surface();
}

#[test]
fn remote_and_failure_receipts_never_confirm_or_render_their_contents() {
    let mut fixture = Fixture::start(observed_snapshot());
    fixture.app.wait_for(OBSERVED).unwrap();
    fixture.publish(publish_scoped_export);
    fixture.app.wait_for(CONFIRMED).unwrap();

    fixture.publish(|snapshot| {
        let BackupOperationReceipt::ExportSucceeded { target, .. } =
            &mut snapshot.backup_restore.last_receipt
        else {
            panic!("synthetic local receipt expected");
        };
        *target = BackupDeliveryTarget::WebDav;
        snapshot.backup_restore.revision += 1;
    });
    fixture.app.wait_for(OBSERVED).unwrap();
    fixture.app.wait_for_gone(CONFIRMED, WAIT).unwrap();
    fixture.no_commands_or_secret_surface();

    fixture.publish(publish_scoped_export);
    fixture.app.wait_for(CONFIRMED).unwrap();
    fixture.publish(|snapshot| {
        snapshot.backup_restore.last_receipt = BackupOperationReceipt::Failed {
            failure: BackupVerificationFailure::DeliveryFailed {
                target: BackupDeliveryTarget::LocalFile,
                detail: "fixture-export-error".into(),
            },
            attempted_at_unix_ms: 2000,
        };
        snapshot.backup_restore.revision += 1;
    });
    fixture.app.wait_for(OBSERVED).unwrap();
    fixture.app.wait_for_gone(CONFIRMED, WAIT).unwrap();
    fixture.no_commands_or_secret_surface();
}
