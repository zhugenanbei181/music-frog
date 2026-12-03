//! Android owner backup DTOs and dispatch.
//!
//! The shared `BackupRestoreApplication` remains the only backup owner. This
//! module only adapts its contract intents and snapshot to the Android
//! request/reply boundary; no second store or archive format lives here.

use super::{
    AndroidOwnerDataDomain, AndroidOwnerDataSnapshot, AndroidOwnerDataSnapshotData,
    AndroidOwnerOperationReadback, FfiErrorCode, FfiStatus,
};
use crate::host_support::backup_restore_application;
use infiltrator_contract::backup_restore::{
    BackupDestination, BackupExportIntent, BackupOperationReceipt, BackupRestoreIntent,
    BackupRestoreScope, BackupRestoreSnapshot, BackupVerificationFailure,
};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// Restore scope strategy exposed over the Android owner IPC boundary.
///
/// Mirrors the contract [`infiltrator_contract::backup_restore::BackupRestoreScope`]
/// without letting contract types cross the UniFFI boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(deny_unknown_fields)]
pub enum AndroidBackupScope {
    ConfigOnly,
    FullData,
}

impl AndroidBackupScope {
    pub(super) fn into_contract(self) -> BackupRestoreScope {
        match self {
            Self::ConfigOnly => BackupRestoreScope::ConfigOnly,
            Self::FullData => BackupRestoreScope::FullData,
        }
    }
}

/// Delivery target kind for an encrypted backup archive.
///
/// Mirrors the contract [`infiltrator_contract::backup_restore::BackupDeliveryTarget`]
/// without letting contract types cross the UniFFI boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(deny_unknown_fields)]
pub enum AndroidBackupDestinationKind {
    LocalFile,
    WebDav,
}

/// Typed receipt for an Android backup export or restore operation.
///
/// `snapshot_json` carries the authoritative contract
/// [`infiltrator_contract::backup_restore::BackupRestoreSnapshot`] so the UI
/// surface never needs a second business source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(deny_unknown_fields)]
pub struct AndroidBackupResult {
    pub status: FfiStatus,
    pub snapshot_json: String,
}

/// Map a contract backup failure into a typed Android FFI status.
pub(super) fn backup_failure_status(failure: &BackupVerificationFailure) -> FfiStatus {
    let code = match failure {
        BackupVerificationFailure::PassphraseTooShort { .. } => FfiErrorCode::InvalidInput,
        BackupVerificationFailure::WrongPassphraseOrAuthTag => FfiErrorCode::Auth,
        BackupVerificationFailure::CorruptedPayload { .. } => FfiErrorCode::InvalidState,
        BackupVerificationFailure::IncompatibleSchemaVersion { .. } => FfiErrorCode::NotSupported,
        BackupVerificationFailure::IntegrityDigestMismatch { .. } => FfiErrorCode::InvalidState,
        BackupVerificationFailure::DeliveryFailed { .. } => FfiErrorCode::Io,
        BackupVerificationFailure::PartialRestoreAborted { .. } => FfiErrorCode::InvalidState,
    };
    FfiStatus::err(code, failure.summary_zh())
}

/// Build the typed Android backup result from a contract receipt and snapshot.
pub(super) fn backup_receipt_status(receipt: &BackupOperationReceipt) -> FfiStatus {
    match receipt {
        BackupOperationReceipt::ExportSucceeded { .. }
        | BackupOperationReceipt::RestoreSucceeded { .. } => FfiStatus::ok(),
        BackupOperationReceipt::Idle => FfiStatus::err(
            FfiErrorCode::InvalidState,
            "backup owner returned no receipt",
        ),
        BackupOperationReceipt::Failed { failure, .. } => backup_failure_status(failure),
    }
}

/// Serialize the authoritative contract backup snapshot for the typed wire.
pub(super) fn backup_snapshot_json(snapshot: &BackupRestoreSnapshot) -> String {
    serde_json::to_string_pretty(snapshot).unwrap_or_else(|error| {
        log::error!("Android backup snapshot serialization failed: {error}");
        String::new()
    })
}

fn backup_now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn backup_destination(
    kind: AndroidBackupDestinationKind,
    path: &str,
) -> Result<BackupDestination, FfiStatus> {
    match kind {
        AndroidBackupDestinationKind::LocalFile => {
            BackupDestination::local_relative(path).map_err(|error| {
                FfiStatus::err(
                    FfiErrorCode::InvalidInput,
                    format!("invalid local backup destination: {error:?}"),
                )
            })
        }
        AndroidBackupDestinationKind::WebDav => {
            BackupDestination::webdav_relative(path).map_err(|error| {
                FfiStatus::err(
                    FfiErrorCode::InvalidInput,
                    format!("invalid WebDAV backup destination: {error:?}"),
                )
            })
        }
    }
}

pub(super) fn backup_error_readback(
    status: FfiStatus,
) -> (
    AndroidOwnerOperationReadback,
    Option<AndroidOwnerDataSnapshot>,
) {
    let result = AndroidBackupResult {
        status,
        snapshot_json: String::new(),
    };
    (
        AndroidOwnerOperationReadback::Backup(result.clone()),
        Some(AndroidOwnerDataSnapshot {
            domain: AndroidOwnerDataDomain::Backup,
            data: AndroidOwnerDataSnapshotData::Backup(result),
        }),
    )
}

pub(super) fn backup_readback(
    operation_status: FfiStatus,
    snapshot_json: String,
) -> (
    AndroidOwnerOperationReadback,
    Option<AndroidOwnerDataSnapshot>,
) {
    let readback = AndroidBackupResult {
        status: operation_status,
        snapshot_json: snapshot_json.clone(),
    };
    let snapshot = AndroidBackupResult {
        status: FfiStatus::ok(),
        snapshot_json,
    };
    (
        AndroidOwnerOperationReadback::Backup(readback),
        Some(AndroidOwnerDataSnapshot {
            domain: AndroidOwnerDataDomain::Backup,
            data: AndroidOwnerDataSnapshotData::Backup(snapshot),
        }),
    )
}

/// Mutually exclusive backup mutations; the typed transition keeps export and
/// restore from collapsing into a boolean switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BackupMutation {
    Export,
    Restore,
}

pub(super) async fn backup_mutation_readback(
    mutation: BackupMutation,
    kind: AndroidBackupDestinationKind,
    path: String,
    scope: AndroidBackupScope,
    passphrase: String,
) -> (
    AndroidOwnerOperationReadback,
    Option<AndroidOwnerDataSnapshot>,
) {
    let app = match backup_restore_application().await {
        Ok(app) => app,
        Err(status) => return backup_error_readback(status),
    };
    let contract_destination = match backup_destination(kind, &path) {
        Ok(destination) => destination,
        Err(status) => return backup_error_readback(status),
    };
    let receipt = match mutation {
        BackupMutation::Export => {
            app.export_intent(
                BackupExportIntent {
                    destination: contract_destination,
                    scope: scope.into_contract(),
                },
                &passphrase,
                backup_now_unix_ms(),
            )
            .await
        }
        BackupMutation::Restore => {
            app.restore_intent(
                BackupRestoreIntent {
                    source: contract_destination,
                    scope: scope.into_contract(),
                },
                &passphrase,
                backup_now_unix_ms(),
            )
            .await
        }
    };
    backup_readback(
        backup_receipt_status(&receipt),
        backup_snapshot_json(&app.snapshot()),
    )
}
