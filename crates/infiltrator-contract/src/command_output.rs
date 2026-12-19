//! Typed command output independent of runtime and toolkit implementations.
use crate::controller_policy::ControllerEndpointWriteReceipt;
use crate::core_settings::{FieldMergeApplied, WebDavCredentialsApplied};
use crate::log_export::{LogExportReceipt, LogExportSummary};
use crate::overview_layout::{OverviewCardKind, OverviewLayoutSnapshot};
use crate::palette_preference::PalettePreferenceMutationReceipt;
use crate::profile_document::{
    ProfileDocumentSaved, ProfileDocumentSnapshot, ProfileWorkspaceReceipt,
};
use crate::profile_options::ProfileOptionsSnapshot;
use crate::rule_statistics::RuleStatisticsResetReceipt;
use crate::script_export_review::{ScriptExportReview, ScriptExportSaved};
use crate::script_run::{ScriptClearReceipt, ScriptRunResult};
use crate::snapshot_history::{
    SnapshotCreatedReceipt, SnapshotHistorySnapshot, SnapshotPruneReport, SnapshotPrunedReceipt,
};
use crate::snapshot_restore::{
    SnapshotRestoreCancelled, SnapshotRestoreReceipt, SnapshotRestoreReview,
};
use crate::speedtest::{SpeedtestCancelOutcome, SpeedtestStartReceipt};
use crate::subscription_filter_result::SubscriptionFilterApplied;
use crate::sync::SyncConflictResolutionReceipt;
use crate::version::{InstalledCoreVersion, ReleaseChannelId};
use crate::yaml_ast_diff::YamlAstDiffSnapshot;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::outbound::inventory::{OutboundInventorySnapshot, OutboundProbeSnapshot};
use lurker_core_contract::outbound::preferences::OutboundUiPreferencesSnapshot;
use lurker_core_contract::outbound::probe::OutboundProbeBatchSnapshot;
use lurker_core_contract::profile_document_identity::ProfileWorkspaceIdentity;
use lurker_core_contract::routing_intent::{RoutingIntent, RoutingIntentSnapshot};
use serde::{Deserialize, Serialize};

/// A restore reports whether backup bytes were found and written; success does
/// not consume the backup. Neither outcome contains paths or document contents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubscriptionBackupRestoreOutcome {
    Restored,
    NoBackup,
}

/// Which version operation a typed receipt confirms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoreVersionOperation {
    Install,
    Activate,
    Uninstall,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandOutput {
    ScriptSandboxRun(Box<ScriptRunResult>),
    ScriptSandboxCleared(ScriptClearReceipt),
    ScriptExportPrepared(Box<ScriptExportReview>),
    ScriptExportSaved(Box<ScriptExportSaved>),
    Unit,
    RoutingIntentApplied {
        observed: RoutingIntent,
    },
    RoutingIntentObserved {
        snapshot: RoutingIntentSnapshot,
    },
    OutboundInventory(OutboundInventorySnapshot),
    OutboundProbe(OutboundProbeSnapshot),
    OutboundProbeBatch(OutboundProbeBatchSnapshot),
    OutboundUiPreferencesApplied(OutboundUiPreferencesSnapshot),
    /// The controller owner answered with the policy it read back from the
    /// active profile. The payload never contains the secret value.
    ControllerEndpointApplied(ControllerEndpointWriteReceipt),
    SpeedtestStarted(SpeedtestStartReceipt),
    SpeedtestCancelled(SpeedtestCancelOutcome),
    RuleStatisticsReset(RuleStatisticsResetReceipt),
    LogExportPrepared(LogExportSummary),
    LogExportSaved(LogExportReceipt),
    SubscriptionFilterApplied(SubscriptionFilterApplied),
    ProfileOptionsLoaded(ProfileOptionsSnapshot),
    ProfileDocumentLoaded(Box<ProfileDocumentSnapshot>),
    ProfileDocumentSaved(Box<ProfileDocumentSaved>),
    ProfileMixinSaved(Box<ProfileWorkspaceReceipt>),
    SnapshotRestorePrepared(Box<SnapshotRestoreReview>),
    SnapshotRestored(SnapshotRestoreReceipt),
    SnapshotRestoreCancelled(SnapshotRestoreCancelled),
    SnapshotCreated(SnapshotCreatedReceipt),
    SnapshotHistoryLoaded(SnapshotHistorySnapshot),
    SnapshotDiffLoaded(Option<Box<YamlAstDiffSnapshot>>),
    SnapshotsPruned(SnapshotPrunedReceipt),
    /// The Overview layout owner answered with the card order it now holds.
    OverviewLayoutApplied(OverviewLayoutSnapshot),
    /// The host answered with the launch-at-login registration it confirmed
    /// after the write (CORE-098).
    AutostartApplied {
        /// The state the host confirmed, read back after the write.
        enabled: bool,
    },
    /// The sync owner answered with the conflict resolution it applied.
    SyncConflictResolved(SyncConflictResolutionReceipt),
    /// The settings owner answered with the Core channel it validated and
    /// persisted (CORE-099).
    CoreChannelApplied {
        channel_id: ReleaseChannelId,
    },
    /// The WebDAV owner answered with the public fields it accepted
    /// (CORE-099). The receipt never carries the password.
    WebDavCredentialsApplied(WebDavCredentialsApplied),
    /// The owner answered with the field-level choices it applied
    /// (CORE-099).
    FieldMergeApplied(FieldMergeApplied),
    /// The version owner answered with the state it confirmed after the
    /// install / activate / uninstall (CORE-099).
    CoreVersionApplied {
        operation: CoreVersionOperation,
        version: String,
        installed: Vec<InstalledCoreVersion>,
    },
    /// The user-owned palette preference mutation receipt.
    PalettePreferenceMutated(PalettePreferenceMutationReceipt),
    SubscriptionBackupRestore {
        profile_id: String,
        scope: Option<CoreScope>,
        outcome: SubscriptionBackupRestoreOutcome,
    },
}

#[path = "command_output/accessors.rs"]
mod accessors;

fn same_document_namespace(
    previous: &ProfileWorkspaceIdentity,
    current: &ProfileWorkspaceIdentity,
) -> bool {
    previous.document.profile_id == current.document.profile_id
        && previous.document.engine_id == current.document.engine_id
        && previous.document.source == current.document.source
        && previous.document.format_id == current.document.format_id
        && previous.document.schema_version == current.document.schema_version
}

#[cfg(test)]
mod tests {
    use super::CommandOutput;
    use crate::command::{CommandIntent, CommandResult, RequestId};
    use crate::profile_options::ProfileOptionsSnapshot;
    use crate::subscription_filter_result::{FilterReport, SubscriptionFilterApplied};
    use lurker_core_contract::error::{ErrorCode, Failure};
    use lurker_core_contract::identity::EngineId;
    use lurker_core_contract::profile_document_identity::{
        ProfileDocumentIdentity, ProfileDocumentRevision, ProfileDocumentSourceIdentity,
        ProfileDocumentSourceKind, ProfileId, ProfileSidecarRevision, ProfileSourceId,
        ProfileWorkspaceIdentity,
    };
    use lurker_core_contract::profile_document_identity::{ProfileFormatId, ProfileSchemaVersion};
    use lurker_core_contract::routing_intent::RoutingIntent;

    #[test]
    fn routing_intent_command_requires_matching_typed_readback() {
        let request = CommandIntent::SetRoutingIntent {
            intent: RoutingIntent::RouteAllThroughProxy,
        };
        let matching = CommandOutput::RoutingIntentApplied {
            observed: RoutingIntent::RouteAllThroughProxy,
        };
        let mismatched = CommandOutput::RoutingIntentApplied {
            observed: RoutingIntent::BypassProxy,
        };

        assert!(matching.validate_for(&request).is_ok());
        assert_eq!(
            mismatched.validate_for(&request).unwrap_err().code,
            ErrorCode::InvalidState
        );
        assert_eq!(
            CommandOutput::Unit.validate_for(&request).unwrap_err().code,
            ErrorCode::InvalidState
        );
    }

    #[test]
    fn command_result_preserves_actual_filter_output_and_rejects_incomplete_receipts() {
        let request_id = RequestId::new(19);
        let applied = SubscriptionFilterApplied {
            workspace_identity: workspace_identity(
                "alpha",
                "applied-document",
                ProfileSidecarRevision::Present(
                    ProfileDocumentRevision::new("applied-options").expect("valid revision"),
                ),
            ),
            report: FilterReport {
                total_input: 3,
                passed: 1,
                ..Default::default()
            },
        };
        let output = CommandResult::Produced {
            request_id,
            output: Box::new(CommandOutput::SubscriptionFilterApplied(applied.clone())),
        };
        assert_eq!(
            output
                .clone()
                .into_output()
                .unwrap()
                .into_subscription_filter(),
            Ok(applied)
        );
        assert_eq!(
            output.into_unit().unwrap_err().code,
            ErrorCode::InvalidState
        );
        assert_eq!(
            CommandResult::Completed { request_id }
                .into_output()
                .unwrap()
                .into_subscription_filter()
                .unwrap_err()
                .code,
            ErrorCode::InvalidState
        );
        assert_eq!(
            CommandResult::Accepted { request_id }
                .into_output()
                .unwrap_err()
                .code,
            ErrorCode::NotReady
        );
        let failure = Failure::new(ErrorCode::Permission, "source denied", false);
        assert_eq!(
            CommandResult::Rejected {
                request_id,
                failure: failure.clone()
            }
            .into_output(),
            Err(failure)
        );
    }

    #[test]
    fn typed_profile_options_are_bound_to_the_requested_profile_and_command_kind() {
        let options = ProfileOptionsSnapshot::new(
            workspace_identity("alpha", "observed-document", ProfileSidecarRevision::Absent),
            "{}\n",
            Default::default(),
        );
        let output = CommandOutput::ProfileOptionsLoaded(options.clone());
        let matching = CommandIntent::LoadProfileOptions {
            profile: Some("alpha".into()),
        };
        assert!(output.validate_for(&matching).is_ok());
        assert_eq!(output.clone().into_profile_options(), Ok(options));
        for wrong in [
            CommandIntent::LoadProfileOptions {
                profile: Some("beta".into()),
            },
            CommandIntent::CheckUpdates,
        ] {
            assert_eq!(
                output.validate_for(&wrong).unwrap_err().code,
                ErrorCode::InvalidState
            );
        }
        assert_eq!(
            CommandOutput::Unit
                .validate_for(&matching)
                .unwrap_err()
                .code,
            ErrorCode::InvalidState
        );
        assert_eq!(
            output.clone().into_subscription_filter().unwrap_err().code,
            ErrorCode::InvalidState
        );
        assert_eq!(
            output.into_unit().unwrap_err().code,
            ErrorCode::InvalidState
        );
    }

    fn workspace_identity(
        profile: &str,
        revision: &str,
        sidecar_revision: ProfileSidecarRevision,
    ) -> ProfileWorkspaceIdentity {
        let document = ProfileDocumentIdentity::new(
            ProfileId::new(profile).expect("valid profile"),
            EngineId::new("mihomo").expect("valid engine"),
            ProfileDocumentSourceIdentity::new(
                ProfileDocumentSourceKind::Local,
                ProfileSourceId::new(format!("local-{profile}")).expect("valid source"),
            ),
            ProfileDocumentRevision::new(revision).expect("valid revision"),
            ProfileFormatId::new("mihomo-yaml").expect("valid format"),
            ProfileSchemaVersion::new(1).expect("valid schema"),
        );
        ProfileWorkspaceIdentity::new(document, sidecar_revision)
    }
}

#[cfg(test)]
mod snapshot_receipt_tests {
    use super::*;
    use crate::command::CommandIntent;
    use crate::snapshot_history::{SnapshotPruneReport, SnapshotPruneSource};

    #[test]
    fn snapshot_outputs_reject_unit_wrong_profile_wrong_retention_and_wrong_storage_identity() {
        let history_request = CommandIntent::LoadSnapshotHistory {
            profile: Some("main".into()),
            keep: 5,
        };
        let mut history = SnapshotHistorySnapshot::empty("other");
        history.keep_limit = 5;
        assert!(CommandOutput::Unit.validate_for(&history_request).is_err());
        assert!(
            CommandOutput::SnapshotHistoryLoaded(history.clone())
                .validate_for(&history_request)
                .is_err()
        );
        history.profile = "main".into();
        CommandOutput::SnapshotHistoryLoaded(history.clone())
            .validate_for(&history_request)
            .unwrap();
        history.keep_limit = 20;
        assert!(
            CommandOutput::SnapshotHistoryLoaded(history)
                .validate_for(&history_request)
                .is_err()
        );
        let diff_request = CommandIntent::LoadSnapshotDiff {
            profile: Some("main".into()),
            snapshot_id: Some("/snapshot/one".into()),
        };
        assert!(
            CommandOutput::SnapshotDiffLoaded(None)
                .validate_for(&diff_request)
                .is_err()
        );
        let mut diff = YamlAstDiffSnapshot {
            target_id: "main".into(),
            source_path: Some("/snapshot/two".into()),
            ..Default::default()
        };
        assert!(
            CommandOutput::SnapshotDiffLoaded(Some(Box::new(diff.clone())))
                .validate_for(&diff_request)
                .is_err()
        );
        diff.source_path = Some("/snapshot/one".into());
        CommandOutput::SnapshotDiffLoaded(Some(Box::new(diff)))
            .validate_for(&diff_request)
            .unwrap();
        let prune_request = CommandIntent::PruneSnapshots {
            profile: Some("main".into()),
            keep: Some(5),
        };
        let receipt = SnapshotPrunedReceipt {
            profile: "other".into(),
            report: SnapshotPruneReport {
                removed: 2,
                keep_limit: 5,
                source: SnapshotPruneSource::Manual,
            },
        };
        assert!(
            CommandOutput::SnapshotsPruned(receipt)
                .validate_for(&prune_request)
                .is_err()
        );
        let create_request = CommandIntent::CreateBackupSnapshot {
            profile: Some("main".into()),
        };
        let receipt = SnapshotCreatedReceipt {
            profile: "main".into(),
            id: "/snapshot/one".into(),
            sha256: "not-a-content-hash".into(),
        };
        assert!(
            CommandOutput::SnapshotCreated(receipt)
                .validate_for(&create_request)
                .is_err()
        );
    }
}
