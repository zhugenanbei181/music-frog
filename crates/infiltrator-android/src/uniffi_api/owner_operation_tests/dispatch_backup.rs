use super::*;
use infiltrator_contract::backup_restore::{BackupOperationReceipt, BackupRestoreSnapshot};
use infiltrator_core::settings_store::for_current_home;
use infiltrator_domain::settings::AppSettings;
use infiltrator_ports::settings_store::SettingsStore;

#[tokio::test]
async fn backup_owner_dispatches_typed_export_restore_and_snapshot() {
    let _guard = TEST_LOCK.lock().await;
    let previous_bridge = get_android_bridge();
    clear_android_bridge();
    let home = test_home();
    let _environment = TestOwnerEnvironment {
        home: home.clone(),
        previous_bridge,
    };
    set_home_dir_override(home.clone());

    let manager =
        ConfigManager::with_home_and_store(home.clone(), DefaultCredentialStore::default())
            .expect("config manager uses the isolated owner home");
    manager
        .save_inactive_profile("main", "mode: rule\n")
        .await
        .expect("create the active profile for the owner store");
    super::select_profile(&manager, "main").await;

    let settings = for_current_home().expect("settings store uses the isolated owner home");
    let exported_settings = AppSettings {
        close_to_tray: true,
        ..AppSettings::default()
    };
    settings
        .save(&exported_settings)
        .await
        .expect("save the exported settings fixture");

    let initial_revision = android_owner_data_revision();
    let snapshot_operation = AndroidOwnerOperation::BackupSnapshot;
    let snapshot_result = execute_operation(
        snapshot_operation.clone(),
        test_context(initial_revision),
        0,
    )
    .await;
    let snapshot_reply: AndroidOwnerOperationReply =
        serde_json::from_str(&snapshot_result.outcome_json).expect("backup snapshot decodes");
    let snapshot_reply = validate_owner_operation_reply(&snapshot_operation, snapshot_reply)
        .expect("typed client accepts a fenced backup snapshot readback");
    assert_eq!(
        snapshot_reply.data_domain,
        Some(AndroidOwnerDataDomain::Backup)
    );
    assert_eq!(snapshot_reply.data_revision, initial_revision);
    let snapshot_readback = match &snapshot_reply.readback {
        AndroidOwnerOperationReadback::Backup(result) => result,
        other => panic!("unexpected backup readback: {other:?}"),
    };
    assert_eq!(snapshot_readback.status.code, FfiErrorCode::Ok);
    let decoded: BackupRestoreSnapshot = serde_json::from_str(&snapshot_readback.snapshot_json)
        .expect("backup snapshot JSON carries the contract read model");
    assert_eq!(decoded.last_receipt, BackupOperationReceipt::Idle);

    let export_operation = AndroidOwnerOperation::BackupExport {
        destination: AndroidBackupDestinationKind::LocalFile,
        path: "daily/main.encpkg".to_owned(),
        scope: AndroidBackupScope::ConfigOnly,
        passphrase: "correct-horse".to_owned(),
    };
    let export_result =
        execute_operation(export_operation.clone(), test_context(initial_revision), 0).await;
    let export_reply: AndroidOwnerOperationReply =
        serde_json::from_str(&export_result.outcome_json).expect("backup export decodes");
    let export_reply = validate_owner_operation_reply(&export_operation, export_reply)
        .expect("typed client accepts a fenced backup export readback");
    assert_eq!(export_reply.data_revision, initial_revision + 1);
    assert!(matches!(
        export_reply.readback,
        AndroidOwnerOperationReadback::Backup(AndroidBackupResult {
            status: FfiStatus {
                code: FfiErrorCode::Ok,
                ..
            },
            ref snapshot_json,
        }) if snapshot_json.contains("export_succeeded")
    ));

    let mut live_settings = settings.load().await.expect("live settings load");
    live_settings.close_to_tray = false;
    settings
        .save(&live_settings)
        .await
        .expect("mutate the live settings before restore");

    let restore_operation = AndroidOwnerOperation::BackupRestore {
        destination: AndroidBackupDestinationKind::LocalFile,
        path: "daily/main.encpkg".to_owned(),
        scope: AndroidBackupScope::ConfigOnly,
        passphrase: "correct-horse".to_owned(),
    };
    let restore_result = execute_operation(
        restore_operation.clone(),
        test_context(initial_revision + 1),
        0,
    )
    .await;
    let restore_reply: AndroidOwnerOperationReply =
        serde_json::from_str(&restore_result.outcome_json).expect("backup restore decodes");
    let restore_reply = validate_owner_operation_reply(&restore_operation, restore_reply)
        .expect("typed client accepts a fenced backup restore readback");
    assert_eq!(restore_reply.data_revision, initial_revision + 2);
    assert!(matches!(
        restore_reply.readback,
        AndroidOwnerOperationReadback::Backup(AndroidBackupResult {
            status: FfiStatus {
                code: FfiErrorCode::Ok,
                ..
            },
            ref snapshot_json,
        }) if snapshot_json.contains("restore_succeeded")
    ));
    assert!(
        settings
            .load()
            .await
            .expect("restored settings load")
            .close_to_tray,
        "ConfigOnly restore restores the exported settings",
    );

    let wrong_passphrase_operation = AndroidOwnerOperation::BackupRestore {
        destination: AndroidBackupDestinationKind::LocalFile,
        path: "daily/main.encpkg".to_owned(),
        scope: AndroidBackupScope::ConfigOnly,
        passphrase: "wrong-passphrase".to_owned(),
    };
    let wrong_result = execute_operation(
        wrong_passphrase_operation.clone(),
        test_context(initial_revision + 2),
        0,
    )
    .await;
    let wrong_reply: AndroidOwnerOperationReply =
        serde_json::from_str(&wrong_result.outcome_json).expect("failed restore decodes");
    let wrong_reply = validate_owner_operation_reply(&wrong_passphrase_operation, wrong_reply)
        .expect("typed client preserves a typed restore failure");
    assert_eq!(wrong_reply.data_revision, initial_revision + 3);
    assert!(matches!(
        wrong_reply.readback,
        AndroidOwnerOperationReadback::Backup(AndroidBackupResult {
            status: FfiStatus {
                code: FfiErrorCode::Auth,
                ..
            },
            ..
        })
    ));

    let invalid_destination_operation = AndroidOwnerOperation::BackupExport {
        destination: AndroidBackupDestinationKind::LocalFile,
        path: "/tmp/escape.encpkg".to_owned(),
        scope: AndroidBackupScope::ConfigOnly,
        passphrase: "correct-horse".to_owned(),
    };
    let invalid_result = execute_operation(
        invalid_destination_operation.clone(),
        test_context(initial_revision + 3),
        0,
    )
    .await;
    let invalid_reply: AndroidOwnerOperationReply =
        serde_json::from_str(&invalid_result.outcome_json).expect("invalid destination decodes");
    let invalid_reply =
        validate_owner_operation_reply(&invalid_destination_operation, invalid_reply)
            .expect("typed client preserves a typed destination failure");
    assert_eq!(invalid_reply.data_revision, initial_revision + 4);
    assert!(matches!(
        invalid_reply.readback,
        AndroidOwnerOperationReadback::Backup(AndroidBackupResult {
            status: FfiStatus {
                code: FfiErrorCode::InvalidInput,
                ..
            },
            ..
        })
    ));
}
