//! Backup and WebDAV sync command group for `CommandApplication`.
//!
//! These arms all delegate to the shared backup owner or the WebDAV sync
//! owner. Keeping them together gives the dispatch table one coherent seam
//! and leaves the main match readable.

use super::*;
use infiltrator_contract::backup_restore::{
    BackupExportIntent, BackupOperationReceipt, BackupRestoreIntent,
};
use lurker_core_contract::error::ErrorCode;
use lurker_core_contract::identity::CoreScope;
use std::time::{SystemTime, UNIX_EPOCH};

impl CommandApplication {
    pub(super) async fn execute_backup_export(
        &self,
        scope: Option<&CoreScope>,
        intent: BackupExportIntent,
        passphrase: String,
    ) -> Result<(), Failure> {
        let application = self
            .backup_restore
            .as_ref()
            .ok_or_else(|| Failure::unsupported("this host injected no backup/restore owner"))?;
        backup_receipt(
            application
                .export_intent_in_scope(intent, &passphrase, now_unix_ms(), scope)
                .await,
        )
    }

    pub(super) async fn execute_backup_restore(
        &self,
        intent: BackupRestoreIntent,
        passphrase: String,
    ) -> Result<(), Failure> {
        let application = self
            .backup_restore
            .as_ref()
            .ok_or_else(|| Failure::unsupported("this host injected no backup/restore owner"))?;
        backup_receipt(
            application
                .restore_intent(intent, &passphrase, now_unix_ms())
                .await,
        )
    }

    pub(super) async fn execute_sync_now(&self) -> Result<(), Failure> {
        let settings = self.settings()?.load_hydrated().await?;
        let report = self
            .sync()?
            .sync(settings.webdav, settings.configs_dir)
            .await?;
        if report.failed_count > 0 {
            // The owner can complete a cycle with failed actions. Do not
            // erase that outcome or assume all failures share one cause.
            return Err(Failure::new(
                ErrorCode::NotReady,
                format!(
                    "Synchronization incomplete: {} actions succeeded, {} failed ({} planned)",
                    report.success_count, report.failed_count, report.total_actions
                ),
                true,
            ));
        }
        Ok(())
    }
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn backup_receipt(receipt: BackupOperationReceipt) -> Result<(), Failure> {
    match receipt {
        BackupOperationReceipt::ExportSucceeded { .. }
        | BackupOperationReceipt::RestoreSucceeded { .. } => Ok(()),
        BackupOperationReceipt::Idle => Err(Failure::new(
            ErrorCode::InvalidState,
            "backup owner returned no receipt",
            true,
        )),
        BackupOperationReceipt::Failed { failure, .. } => {
            Err(Failure::new(ErrorCode::Storage, failure.summary_zh(), true))
        }
    }
}
