//! test-intent: behavior
//! The mounted Sync archive controls submit only the typed backup intents
//! derived from the owner's selected target and scope.

use infiltrator_contract::backup_restore::{
    BackupDestination, BackupExportIntent, BackupOwnerObservation, BackupRestoreIntent,
    BackupRestoreScope, BackupRestoreSnapshot,
};
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::sync::SyncStatus;
use infiltrator_contract::sync_snapshot::SyncPageSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use infiltrator_presentation::backup_restore_projection::CANONICAL_BACKUP_ARCHIVE;
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::page::PageStatus;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(5);
const PASSPHRASE: &str = "id:sync-backup-passphrase";
const EXPORT: &str = "id:sync-backup-export";
const RESTORE: &str = "id:sync-backup-restore";
static MOUNT: Mutex<()> = Mutex::new(());

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<CommandIntent>>,
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the surface must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        _scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push(intent);
        Ok(CommandResult::Completed {
            request_id: RequestId(1),
        })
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
        snapshot.core.identity = Some(CoreIdentity::new(
            EngineId::mihomo(),
            CoreInstanceId::new("backup-controls").unwrap(),
            None,
        ));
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
            submitted: Mutex::new(Vec::new()),
        });
        queue_host(owner.clone());
        let mut config = EngineConfig::new(Root::of::<App>());
        config.environment.os = Os::Linux;
        config.environment.idiom = Idiom::Desktop;
        config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
        config.viewport = Size {
            width: px(1100.),
            height: px(740.),
        };
        let mut app = Headless::start(config).unwrap();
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
}

fn observed() -> BackupRestoreSnapshot {
    BackupRestoreSnapshot {
        observation: BackupOwnerObservation::Observed {
            local_export_scope: None,
        },
        ..BackupRestoreSnapshot::default()
    }
}

#[test]
fn export_and_restore_submit_the_canonical_typed_intents() {
    let mut fixture = Fixture::start(observed());
    fixture.app.wait_for(PASSPHRASE).unwrap();
    fixture
        .app
        .type_text(PASSPHRASE, "correct horse battery")
        .unwrap();
    fixture.app.press(EXPORT).unwrap();
    fixture
        .app
        .wait_until("the owner received the export", WAIT, |_| {
            fixture.owner.submitted.lock().unwrap().len() == 1
        })
        .unwrap();
    assert_eq!(
        fixture.owner.submitted.lock().unwrap()[0],
        CommandIntent::ExportBackup {
            intent: BackupExportIntent {
                destination: BackupDestination::LocalRelative {
                    path: CANONICAL_BACKUP_ARCHIVE.to_owned(),
                },
                scope: BackupRestoreScope::FullData,
            },
            passphrase: "correct horse battery".to_owned(),
        }
    );

    fixture.app.wait_for(PASSPHRASE).unwrap();
    fixture
        .app
        .type_text(PASSPHRASE, "correct horse battery")
        .unwrap();
    fixture.app.press(RESTORE).unwrap();
    fixture
        .app
        .wait_until("the owner received the restore", WAIT, |_| {
            fixture.owner.submitted.lock().unwrap().len() == 2
        })
        .unwrap();
    assert_eq!(
        fixture.owner.submitted.lock().unwrap()[1],
        CommandIntent::RestoreBackup {
            intent: BackupRestoreIntent {
                source: BackupDestination::LocalRelative {
                    path: CANONICAL_BACKUP_ARCHIVE.to_owned(),
                },
                scope: BackupRestoreScope::FullData,
            },
            passphrase: "correct horse battery".to_owned(),
        }
    );
}

#[test]
fn an_unobserved_archive_owner_offers_no_backup_write() {
    let mut fixture = Fixture::start(BackupRestoreSnapshot::default());
    fixture
        .app
        .wait_for("id:sync-local-archive-unavailable")
        .unwrap();
    assert!(fixture.app.press(EXPORT).is_err());
    assert!(fixture.owner.submitted.lock().unwrap().is_empty());
}
