//! test-intent: behavior
//! The store and command dispatcher are real. Only credentials, the idle
//! core process and the capability decision are in-memory test fixtures.
use infiltrator_application::command_application::CommandApplication;
use infiltrator_application::core_application::CoreApplication;
use infiltrator_application::core_capability_application::CoreCapabilityApplication;
use infiltrator_application::profile_application::ProfileApplication;
use infiltrator_composition::tokio_application_runtime;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::core_capabilities::*;
use infiltrator_contract::core_identity::CoreCommandRequest;
use infiltrator_contract::surface::HostKind;
use infiltrator_ports::active_profile_reference_store::ActiveProfileReferenceStore;
use infiltrator_ports::core_capability_provider::{
    CoreCapabilityProvider, CoreCapabilityProviderError,
};
use infiltrator_ports::profile_store::ProfileStore;
use infiltrator_test_support::core_process_fixtures::CoreCaptureProcess;
use infiltrator_test_support::memory_credential_store::MemoryCredentialStore;
use lurker_core_contract::active_profile_reference::{
    ActiveProfileReferenceTarget, ActiveProfileReferenceWriteAuthorization,
};
use lurker_core_contract::identity::{CoreScope, CoreVersion, EngineId};
use lurker_core_contract::profile_document_identity::ProfileId;
use mihomo_config::manager::ConfigManager;
use std::sync::Arc;
use tempfile::TempDir;

const ORIGINAL: &str = "mode: rule\n";
const EDITED: &str = "mode: direct\n";

struct TestCapabilities;

impl CoreCapabilityProvider for TestCapabilities {
    fn matrix_for(
        &self,
        id: &EngineId,
        version: Option<&CoreVersion>,
    ) -> Result<CoreCapabilityMatrix, CoreCapabilityProviderError> {
        CoreCapabilityMatrix::new(
            CoreCapabilityScope::new_for_target(
                id.clone(),
                version.cloned(),
                HostKind::Desktop,
                EngineBinaryTarget::current(),
                AdapterRevision::new(1),
            ),
            vec![CoreCapabilityEntry::new(
                CoreOperation::Profile(ProfileOperation::ApplyFeature),
                EngineCapabilityDecision::Supported,
                HostCapabilityDecision::Supported,
                AdapterCapabilityDecision::Supported,
            )],
        )
        .map_err(|error| CoreCapabilityProviderError::MatrixUnavailable {
            reason: error.to_string(),
        })
    }
}

struct Fixture {
    _home: TempDir,
    manager: ConfigManager<MemoryCredentialStore>,
    core: CoreApplication,
    process: Arc<CoreCaptureProcess>,
    scope: CoreScope,
}

impl Fixture {
    async fn new() -> Self {
        Self::new_with_core("mihomo").await
    }

    async fn new_with_core(engine: &str) -> Self {
        let home = tempfile::tempdir().unwrap();
        let manager = ConfigManager::with_home_and_store(
            home.path().to_owned(),
            MemoryCredentialStore::new(),
        )
        .unwrap();
        manager.initialize_profile_namespace().await.unwrap();
        let store = manager.shared_engine_profile_store();
        for profile in ["selected", "retained", "missing"] {
            store
                .save_inactive_profile(profile, ORIGINAL)
                .await
                .unwrap();
        }
        for profile in ["selected", "retained"] {
            store.save_inactive_profile(profile, EDITED).await.unwrap();
        }
        store
            .compare_and_set(
                ActiveProfileReferenceStore::read(store.as_ref())
                    .await
                    .unwrap()
                    .revision(),
                ActiveProfileReferenceTarget::selected(
                    EngineId::mihomo(),
                    ProfileId::new("selected").unwrap(),
                ),
                ActiveProfileReferenceWriteAuthorization::Unowned,
            )
            .await
            .unwrap();
        let process = Arc::new(CoreCaptureProcess::new(engine, "backup-fixture-owner"));
        let core = CoreApplication::new(
            process.clone(),
            process.clone(),
            tokio_application_runtime().unwrap(),
        );
        let capabilities = CoreCapabilityApplication::new(Arc::new(TestCapabilities));
        core.install_core_capability_application(capabilities.clone())
            .unwrap();
        core.install_command_handler(Arc::new(
            CommandApplication::new()
                .with_core_capabilities(capabilities)
                .with_profile(ProfileApplication::new(store)),
        ));
        let scope = core.snapshot().scope().unwrap();
        Self {
            _home: home,
            manager,
            core,
            process,
            scope,
        }
    }

    async fn execute(&self, intent: CommandIntent) -> CommandResult {
        let terminal = self
            .core
            .execute_scoped(CoreCommandRequest {
                scope: self.scope.clone(),
                intent,
            })
            .await;
        assert_eq!(terminal.scope.as_ref(), Some(&self.scope));
        terminal.result
    }

    fn assert_bytes(&self, profile: &str, current: &str, backup: Option<&str>) {
        let root = self.manager.config_dir();
        assert_eq!(
            std::fs::read(root.join(format!("{profile}.yaml"))).unwrap(),
            current.as_bytes()
        );
        let bak = root.join(format!("{profile}.yaml.bak"));
        match backup {
            Some(content) => assert_eq!(std::fs::read(bak).unwrap(), content.as_bytes()),
            None => assert_eq!(
                std::fs::metadata(bak).unwrap_err().kind(),
                std::io::ErrorKind::NotFound
            ),
        }
    }
}

#[tokio::test]
async fn real_storage_retains_backup_bytes_and_distinguishes_missing_and_active_rows() {
    let f = Fixture::new().await;
    let store = f.manager.engine_profile_store();
    f.assert_bytes("retained", EDITED, Some(ORIGINAL));
    assert!(
        store
            .restore_inactive_profile_backup("retained")
            .await
            .unwrap()
    );
    f.assert_bytes("retained", ORIGINAL, Some(ORIGINAL));
    // A separate explicit operation still finds the retained bytes. This is
    // storage behavior, not a recommendation to replay an unconfirmed command.
    assert!(
        store
            .restore_inactive_profile_backup("retained")
            .await
            .unwrap()
    );
    f.assert_bytes("retained", ORIGINAL, Some(ORIGINAL));
    assert!(
        !store
            .restore_inactive_profile_backup("missing")
            .await
            .unwrap()
    );
    f.assert_bytes("missing", ORIGINAL, None);
    assert!(
        store
            .restore_inactive_profile_backup("selected")
            .await
            .is_err()
    );
    f.assert_bytes("selected", EDITED, Some(ORIGINAL));
    assert_eq!(f.process.start_count(), 0);
}

#[tokio::test]
async fn legacy_restore_must_not_report_completion_when_the_backup_does_not_exist() {
    let f = Fixture::new().await;
    let command = |id: &str| CommandIntent::RestoreSubscriptionBackup {
        profile_id: id.into(),
    };
    let retained = f.execute(command("retained")).await;
    assert!(
        matches!(retained, CommandResult::Completed { .. }),
        "legacy successful wire shape: {retained:?}"
    );
    f.assert_bytes("retained", ORIGINAL, Some(ORIGINAL));
    let missing = f.execute(command("missing")).await;
    assert!(
        matches!(&missing, CommandResult::Rejected { failure, .. } if failure.code == lurker_core_contract::error::ErrorCode::NotReady && !failure.retryable),
        "backend returned false but command returned {missing:?}"
    );
    f.assert_bytes("missing", ORIGINAL, None);
    assert_eq!(f.process.start_count(), 0);
}

#[tokio::test]
async fn scoped_receipts_report_the_actual_restore_and_no_backup_without_consuming_files() {
    use infiltrator_contract::command_output::{CommandOutput, SubscriptionBackupRestoreOutcome};
    use lurker_core_contract::identity::CoreGeneration;
    let f = Fixture::new().await;
    let intent = |id: &str| CommandIntent::RestoreSubscriptionBackupWithReceipt {
        profile_id: id.into(),
    };
    let alias = f.execute(intent(" retained ")).await;
    assert!(matches!(alias, CommandResult::Rejected { .. }));
    f.assert_bytes("retained", EDITED, Some(ORIGINAL));
    let mut stale = f.scope.clone();
    stale.generation = CoreGeneration::new(stale.generation.value() + 1);
    let wrong_owner = f
        .core
        .execute_scoped(CoreCommandRequest {
            scope: stale,
            intent: intent("retained"),
        })
        .await;
    assert!(matches!(wrong_owner.result, CommandResult::Rejected { .. }));
    f.assert_bytes("retained", EDITED, Some(ORIGINAL));

    let mut requests = Vec::new();
    for (id, expected) in [
        ("retained", SubscriptionBackupRestoreOutcome::Restored),
        ("missing", SubscriptionBackupRestoreOutcome::NoBackup),
    ] {
        let command = intent(id);
        let terminal = f.execute(command.clone()).await;
        let CommandResult::Produced { request_id, output } = terminal else {
            panic!("owner must return a typed receipt: {terminal:?}")
        };
        requests.push(request_id);
        assert_eq!(
            *output,
            CommandOutput::SubscriptionBackupRestore {
                profile_id: id.into(),
                scope: Some(f.scope.clone()),
                outcome: expected
            }
        );
        assert!(output.validate_for(&command).is_ok());
        assert!(output.validate_for(&intent("other")).is_err());
        assert!(CommandOutput::Unit.validate_for(&command).is_err());
        assert!(
            output
                .validate_for(&CommandIntent::RestoreSubscriptionBackup {
                    profile_id: id.into()
                })
                .is_err()
        );
        assert_eq!(
            serde_json::from_value::<CommandOutput>(serde_json::to_value(&*output).unwrap())
                .unwrap(),
            *output
        );
    }
    assert_ne!(requests[0], requests[1]);
    f.assert_bytes("retained", ORIGINAL, Some(ORIGINAL));
    f.assert_bytes("missing", ORIGINAL, None);
    let active = f.execute(intent("selected")).await;
    assert!(matches!(active, CommandResult::Rejected { .. }));
    f.assert_bytes("selected", EDITED, Some(ORIGINAL));
    assert_eq!(f.process.start_count(), 0);
}

#[test]
fn legacy_wire_shapes_remain_unchanged_and_receipt_opt_in_is_a_distinct_command() {
    use infiltrator_contract::command::RequestId;
    let legacy = serde_json::json!({"RestoreSubscriptionBackup":{"profile_id":"retained"}});
    let typed =
        serde_json::json!({"RestoreSubscriptionBackupWithReceipt":{"profile_id":"retained"}});
    let success = serde_json::json!({"Completed":{"request_id":7}});
    for (wire, expected) in [
        (
            legacy,
            CommandIntent::RestoreSubscriptionBackup {
                profile_id: "retained".into(),
            },
        ),
        (
            typed,
            CommandIntent::RestoreSubscriptionBackupWithReceipt {
                profile_id: "retained".into(),
            },
        ),
    ] {
        assert_eq!(
            serde_json::from_value::<CommandIntent>(wire.clone()).unwrap(),
            expected
        );
        assert_eq!(serde_json::to_value(expected).unwrap(), wire);
    }
    assert_eq!(
        serde_json::from_value::<CommandResult>(success.clone()).unwrap(),
        CommandResult::Completed {
            request_id: RequestId(7)
        }
    );
    assert_eq!(
        serde_json::to_value(CommandResult::Completed {
            request_id: RequestId(7)
        })
        .unwrap(),
        success
    );
}

#[tokio::test]
async fn a_current_scope_for_a_different_engine_cannot_restore_this_store() {
    let f = Fixture::new_with_core("sing-box").await;
    assert_ne!(f.scope.identity.engine, f.manager.engine_id());
    let terminal = f
        .execute(CommandIntent::RestoreSubscriptionBackupWithReceipt {
            profile_id: "retained".into(),
        })
        .await;
    assert!(
        matches!(terminal, CommandResult::Rejected { failure, .. } if failure.code == lurker_core_contract::error::ErrorCode::NotReady)
    );
    f.assert_bytes("retained", EDITED, Some(ORIGINAL));
    assert_eq!(f.process.start_count(), 0);
}
