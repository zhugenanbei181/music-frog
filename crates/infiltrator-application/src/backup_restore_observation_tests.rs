//! Exercise the owner's read model with synthetic typed metadata only.

use super::BackupRestoreApplication;
use async_trait::async_trait;
use infiltrator_contract::backup_restore::{
    BackupBundleHeader, BackupDeliveryTarget, BackupOperationReceipt, BackupOwnerObservation,
    BackupRestoreScope, BackupVerificationFailure,
};
use infiltrator_domain::backup::BackupBundle;
use infiltrator_ports::backup_restore::BackupRestorePort;
use lurker_core_contract::identity::{
    CoreGeneration, CoreIdentity, CoreInstanceId, CoreScope, EngineId,
};
use lurker_core_ports::error::PortError;
use std::sync::Arc;

struct NoArchiveIo;

#[async_trait]
impl BackupRestorePort for NoArchiveIo {
    async fn capture_current_bundle(&self) -> Result<BackupBundle, PortError> {
        panic!("an observation test must not capture data");
    }

    async fn deliver_encrypted_archive(
        &self,
        _: BackupDeliveryTarget,
        _: &str,
        _: &[u8],
    ) -> Result<String, PortError> {
        panic!("an observation test must not deliver an archive");
    }

    async fn fetch_encrypted_archive(
        &self,
        _: BackupDeliveryTarget,
        _: &str,
    ) -> Result<Vec<u8>, PortError> {
        panic!("an observation test must not fetch an archive");
    }

    async fn apply_restored_bundle(
        &self,
        _: &BackupBundle,
        _: BackupRestoreScope,
    ) -> Result<usize, PortError> {
        panic!("an observation test must not apply an archive");
    }
}

#[test]
fn archive_observation_binds_only_the_shared_owners_latest_scoped_local_export() {
    let owner = BackupRestoreApplication::new(Arc::new(NoArchiveIo));
    let empty = BackupOwnerObservation::Observed {
        local_export_scope: None,
    };
    assert_eq!(owner.snapshot().observation, empty);
    let scope = CoreScope {
        identity: CoreIdentity::new(
            EngineId::mihomo(),
            CoreInstanceId::new("synthetic-archive-owner").unwrap(),
            None,
        ),
        generation: CoreGeneration::new(7),
        session_token: None,
    };
    let record = |target, scope| {
        owner.record_export(
            BackupBundleHeader {
                schema_version: "2.0.0".into(),
                created_at_unix_ms: 1000,
                client_version: "synthetic".into(),
                sha256_digest: String::new(),
                profile_count: 0,
                engine_id: None,
            },
            BackupOperationReceipt::ExportSucceeded {
                target,
                destination: "synthetic.encpkg".into(),
                bundle_version: "2.0.0".into(),
                sha256_digest: String::new(),
                profile_count: 0,
                exported_at_unix_ms: 1000,
            },
            scope,
        )
    };
    let local = || {
        let receipt = record(BackupDeliveryTarget::LocalFile, Some(&scope));
        let snapshot = owner.snapshot();
        assert_eq!(snapshot.last_receipt, receipt);
        assert_eq!(
            snapshot.observation,
            BackupOwnerObservation::Observed {
                local_export_scope: Some(scope.clone()),
            }
        );
    };

    local();
    record(BackupDeliveryTarget::WebDav, Some(&scope));
    assert_eq!(owner.snapshot().observation, empty);

    local();
    record(BackupDeliveryTarget::LocalFile, None);
    assert_eq!(owner.snapshot().observation, empty);

    local();
    owner.record_receipt(BackupOperationReceipt::Failed {
        failure: BackupVerificationFailure::WrongPassphraseOrAuthTag,
        attempted_at_unix_ms: 2000,
    });
    assert_eq!(owner.snapshot().observation, empty);

    local();
    owner.record_receipt(BackupOperationReceipt::RestoreSucceeded {
        target: BackupDeliveryTarget::LocalFile,
        scope: BackupRestoreScope::ConfigOnly,
        restored_profiles: 0,
        restored_at_unix_ms: 3000,
    });
    assert_eq!(owner.snapshot().observation, empty);
}
