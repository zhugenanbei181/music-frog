//! Typed accessors for `CommandOutput` receipts.
//!
//! Kept in a child module so neither the enum nor this impl block crosses the
//! repository's per-file line budget.

use super::{
    CommandOutput, ControllerEndpointWriteReceipt, CoreVersionOperation, OverviewCardKind,
    OverviewLayoutSnapshot, ProfileDocumentSaved, ProfileDocumentSnapshot, ProfileOptionsSnapshot,
    ProfileWorkspaceReceipt, SnapshotPruneReport, SubscriptionFilterApplied,
    SyncConflictResolutionReceipt, same_document_namespace,
};
use crate::command::CommandIntent;
use crate::core_settings::{FieldMergeApplied, WebDavCredentialsApplied};
use crate::log_export::{LogExportReceipt, LogExportSummary};
use crate::rule_statistics::RuleStatisticsResetReceipt;
use crate::snapshot_history::{SNAPSHOT_DEFAULT_KEEP, SnapshotHistorySnapshot};
use crate::speedtest::SpeedtestCancelOutcome;
use crate::sync::SyncConflictResolution;
use crate::version::{InstalledCoreVersion, ReleaseChannelId};
use crate::yaml_ast_diff::YamlAstDiffSnapshot;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::outbound::inventory::OutboundProbeState;

impl CommandOutput {
    pub fn validate_for(&self, intent: &CommandIntent) -> Result<(), Failure> {
        let matches = match (intent, self) {
            (
                CommandIntent::RestoreSubscriptionBackupWithReceipt { profile_id },
                Self::SubscriptionBackupRestore {
                    profile_id: observed,
                    ..
                },
            ) => {
                !profile_id.is_empty() && profile_id.trim() == profile_id && profile_id == observed
            }
            (
                CommandIntent::SetRoutingIntent { intent },
                Self::RoutingIntentApplied { observed },
            ) => intent == observed,
            (CommandIntent::GetRoutingIntent, Self::RoutingIntentObserved { .. }) => true,
            (CommandIntent::ReadOutboundInventory, Self::OutboundInventory(_)) => true,
            (CommandIntent::SelectOutbound { request }, Self::OutboundInventory(snapshot)) => {
                request.is_confirmed_by(snapshot)
            }
            (CommandIntent::ProbeOutbound { request }, Self::OutboundProbe(snapshot)) => {
                request.is_confirmed_by(snapshot)
                    && !matches!(
                        snapshot.state(),
                        OutboundProbeState::Unknown | OutboundProbeState::Probing
                    )
            }
            (CommandIntent::ProbeOutboundBatch { request }, Self::OutboundProbeBatch(snapshot)) => {
                snapshot.is_confirmed_by(request)
            }
            (
                CommandIntent::ApplyOutboundUiPreference { request },
                Self::OutboundUiPreferencesApplied(snapshot),
            ) => request.is_confirmed_by(snapshot),
            (
                CommandIntent::ApplyControllerEndpoint { intent },
                Self::ControllerEndpointApplied(receipt),
            ) => receipt.validate_for(intent).is_ok(),
            (CommandIntent::StartSpeedtest { .. }, Self::SpeedtestStarted(_)) => true,
            (CommandIntent::CancelSpeedtestRun { run_id }, Self::SpeedtestCancelled(outcome)) => {
                match outcome {
                    SpeedtestCancelOutcome::Requested { run_id: observed }
                    | SpeedtestCancelOutcome::AlreadyRequested { run_id: observed }
                    | SpeedtestCancelOutcome::RunAlreadyFinished { run_id: observed } => {
                        run_id == observed
                    }
                    SpeedtestCancelOutcome::StaleRun {
                        requested_run_id, ..
                    } => run_id == requested_run_id,
                }
            }
            (
                CommandIntent::PrepareSnapshotRestore { target },
                Self::SnapshotRestorePrepared(review),
            ) => review.target == *target && review.validate().is_ok(),
            (
                CommandIntent::ConfirmSnapshotRestore { identity },
                Self::SnapshotRestored(receipt),
            ) => receipt.validate(identity).is_ok(),
            (
                CommandIntent::CancelSnapshotRestore { identity },
                Self::SnapshotRestoreCancelled(receipt),
            ) => receipt.identity == *identity,
            (CommandIntent::CreateBackupSnapshot { profile }, Self::SnapshotCreated(receipt)) => {
                profile
                    .as_ref()
                    .is_none_or(|profile| profile == &receipt.profile)
                    && !receipt.profile.is_empty()
                    && !receipt.id.is_empty()
                    && receipt.sha256.len() == 64
                    && receipt.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
            }
            (
                CommandIntent::LoadSnapshotHistory { profile, keep },
                Self::SnapshotHistoryLoaded(history),
            ) => {
                profile
                    .as_ref()
                    .is_none_or(|profile| profile == &history.profile)
                    && history.keep_limit == SnapshotHistorySnapshot::clamp_keep(*keep)
            }
            (
                CommandIntent::LoadSnapshotDiff {
                    profile,
                    snapshot_id,
                },
                Self::SnapshotDiffLoaded(diff),
            ) => {
                (diff.is_some() || snapshot_id.is_none())
                    && diff.as_ref().is_none_or(|diff| {
                        profile
                            .as_ref()
                            .is_none_or(|profile| profile == &diff.target_id)
                            && snapshot_id
                                .as_ref()
                                .is_none_or(|id| diff.source_path.as_ref() == Some(id))
                    })
            }
            (CommandIntent::PruneSnapshots { profile, keep }, Self::SnapshotsPruned(receipt)) => {
                profile
                    .as_ref()
                    .is_none_or(|profile| profile == &receipt.profile)
                    && receipt.report.keep_limit
                        == keep
                            .map(SnapshotHistorySnapshot::clamp_keep)
                            .unwrap_or(SNAPSHOT_DEFAULT_KEEP)
            }
            (CommandIntent::RunScriptSandbox { request }, Self::ScriptSandboxRun(result)) => {
                result.validate(request).is_ok()
            }
            (
                CommandIntent::ClearScriptSandbox { operation },
                Self::ScriptSandboxCleared(receipt),
            ) => receipt.operation == *operation && receipt.revision > 0,
            (CommandIntent::PrepareScriptExport { draft }, Self::ScriptExportPrepared(review)) => {
                review.validate().is_ok() && review.draft == *draft
            }
            (CommandIntent::SaveScriptExport { identity }, Self::ScriptExportSaved(saved)) => {
                saved.validate(identity).is_ok()
            }
            (
                CommandIntent::ResetRuleHitCounters { expected_source },
                Self::RuleStatisticsReset(receipt),
            ) => receipt.validate(expected_source).is_ok(),
            (CommandIntent::PrepareLogExport, Self::LogExportPrepared(summary)) => {
                summary.validate().is_ok()
            }
            (CommandIntent::SaveLogExport { identity }, Self::LogExportSaved(receipt)) => {
                receipt.summary.identity == *identity && receipt.validate(&receipt.summary).is_ok()
            }
            (
                CommandIntent::SaveSubscriptionFilter {
                    workspace_identity, ..
                },
                Self::SubscriptionFilterApplied(applied),
            ) => same_document_namespace(workspace_identity, &applied.workspace_identity),
            (
                CommandIntent::LoadProfileDocument { profile },
                Self::ProfileDocumentLoaded(document),
            ) => {
                profile.as_ref().is_none_or(|name| {
                    *name == document.workspace_identity.document.profile_id.as_str()
                }) && document.line_count == document.content.lines().count()
            }
            (
                CommandIntent::SaveProfileDocument {
                    workspace_identity,
                    content,
                    ..
                },
                Self::ProfileDocumentSaved(saved),
            ) => {
                saved.previous == *workspace_identity
                    && saved.document.content == *content
                    && same_document_namespace(
                        workspace_identity,
                        &saved.document.workspace_identity,
                    )
                    && saved.document.workspace_identity.sidecar_revision
                        == workspace_identity.sidecar_revision
            }
            (
                CommandIntent::SaveMixinOverlay {
                    workspace_identity,
                    mixin_yaml,
                },
                Self::ProfileMixinSaved(saved),
            ) => {
                saved.previous == *workspace_identity
                    && saved.submitted_mixin_yaml == *mixin_yaml
                    && saved.document.workspace_identity == saved.options.workspace_identity
                    && same_document_namespace(
                        workspace_identity,
                        &saved.document.workspace_identity,
                    )
            }
            (
                CommandIntent::LoadProfileOptions { profile },
                Self::ProfileOptionsLoaded(options),
            ) => profile.as_ref().is_none_or(|profile| {
                *profile == options.workspace_identity.document.profile_id.as_str()
            }),
            (
                CommandIntent::ReorderOverviewCards { order },
                Self::OverviewLayoutApplied(snapshot),
            ) => snapshot.order == *order,
            (
                CommandIntent::MoveOverviewCard { kind, .. },
                Self::OverviewLayoutApplied(snapshot),
            ) => snapshot.order.contains(kind),
            (CommandIntent::ResetOverviewCardOrder, Self::OverviewLayoutApplied(snapshot)) => {
                snapshot.order == OverviewCardKind::DEFAULT_ORDER.to_vec()
            }
            (
                CommandIntent::SetOverviewLayoutLock { locked },
                Self::OverviewLayoutApplied(snapshot),
            ) => snapshot.locked == *locked,
            (
                CommandIntent::SetAutostart { enabled },
                Self::AutostartApplied { enabled: observed },
            ) => enabled == observed,
            (
                CommandIntent::SetCoreChannel { request },
                Self::CoreChannelApplied { channel_id },
            ) => &request.channel_id == channel_id,
            (
                CommandIntent::SetWebDavCredentials { request },
                Self::WebDavCredentialsApplied(receipt),
            ) => {
                request.enabled == receipt.enabled
                    && request.url == receipt.url
                    && request.username == receipt.username
                    && request.sync_interval_mins == receipt.sync_interval_mins
                    && request.sync_on_startup == receipt.sync_on_startup
                    && (request.password.is_none() || receipt.password_present)
            }
            (CommandIntent::ApplyFieldMerge { request }, Self::FieldMergeApplied(receipt)) => {
                request.decisions == receipt.decisions
            }
            (
                CommandIntent::InstallCoreVersion { version },
                Self::CoreVersionApplied {
                    operation: CoreVersionOperation::Install,
                    version: observed,
                    installed,
                },
            ) => version == observed && installed.iter().any(|item| &item.version == version),
            (
                CommandIntent::ActivateCoreVersion { version },
                Self::CoreVersionApplied {
                    operation: CoreVersionOperation::Activate,
                    version: observed,
                    installed,
                },
            ) => version == observed && installed.iter().any(|item| item.is_default),
            (
                CommandIntent::UninstallCoreVersion { version },
                Self::CoreVersionApplied {
                    operation: CoreVersionOperation::Uninstall,
                    version: observed,
                    installed,
                },
            ) => version == observed && !installed.iter().any(|item| &item.version == version),
            (CommandIntent::ResolveConflictKeepLocal, Self::SyncConflictResolved(receipt)) => {
                receipt.resolution == SyncConflictResolution::KeepLocal
            }
            (CommandIntent::ResolveConflictTakeRemote, Self::SyncConflictResolved(receipt)) => {
                receipt.resolution == SyncConflictResolution::TakeRemote
            }
            (
                CommandIntent::UpdatePalettePreferenceDraft { .. }
                | CommandIntent::SavePalettePreference { .. }
                | CommandIntent::CancelPalettePreferenceDraft,
                Self::PalettePreferenceMutated(_),
            ) => true,
            (
                CommandIntent::PrepareSnapshotRestore { .. }
                | CommandIntent::ConfirmSnapshotRestore { .. }
                | CommandIntent::CancelSnapshotRestore { .. }
                | CommandIntent::CreateBackupSnapshot { .. }
                | CommandIntent::LoadSnapshotHistory { .. }
                | CommandIntent::LoadSnapshotDiff { .. }
                | CommandIntent::PruneSnapshots { .. }
                | CommandIntent::SaveSubscriptionFilter { .. }
                | CommandIntent::RunScriptSandbox { .. }
                | CommandIntent::ClearScriptSandbox { .. }
                | CommandIntent::PrepareScriptExport { .. }
                | CommandIntent::SaveScriptExport { .. }
                | CommandIntent::LoadProfileOptions { .. }
                | CommandIntent::LoadProfileDocument { .. }
                | CommandIntent::SaveProfileDocument { .. }
                | CommandIntent::SaveMixinOverlay { .. }
                | CommandIntent::RestoreSubscriptionBackupWithReceipt { .. }
                | CommandIntent::SetRoutingIntent { .. }
                | CommandIntent::GetRoutingIntent
                | CommandIntent::PrepareLogExport
                | CommandIntent::SaveLogExport { .. }
                | CommandIntent::ResetRuleHitCounters { .. }
                | CommandIntent::ReadOutboundInventory
                | CommandIntent::SelectOutbound { .. }
                | CommandIntent::ProbeOutbound { .. }
                | CommandIntent::ProbeOutboundBatch { .. }
                | CommandIntent::ApplyOutboundUiPreference { .. }
                | CommandIntent::ApplyControllerEndpoint { .. }
                | CommandIntent::StartSpeedtest { .. }
                | CommandIntent::CancelSpeedtestRun { .. }
                | CommandIntent::ReorderOverviewCards { .. }
                | CommandIntent::MoveOverviewCard { .. }
                | CommandIntent::ResetOverviewCardOrder
                | CommandIntent::SetOverviewLayoutLock { .. }
                | CommandIntent::ResolveConflictKeepLocal
                | CommandIntent::ResolveConflictTakeRemote
                | CommandIntent::UpdatePalettePreferenceDraft { .. }
                | CommandIntent::SavePalettePreference { .. }
                | CommandIntent::CancelPalettePreferenceDraft,
                _,
            ) => false,
            (_, Self::Unit) => true,
            _ => false,
        };
        if matches {
            Ok(())
        } else {
            Err(Failure::new(
                ErrorCode::InvalidState,
                "Command returned no matching typed output",
                false,
            ))
        }
    }

    pub fn into_statistics_reset(self) -> Result<RuleStatisticsResetReceipt, Failure> {
        match self {
            Self::RuleStatisticsReset(receipt) => Ok(receipt),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Statistics command returned no reset receipt",
                false,
            )),
        }
    }

    pub fn into_log_export_summary(self) -> Result<LogExportSummary, Failure> {
        match self {
            Self::LogExportPrepared(summary) => Ok(summary),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Log command returned no prepared export",
                false,
            )),
        }
    }
    pub fn into_log_export_receipt(self) -> Result<LogExportReceipt, Failure> {
        match self {
            Self::LogExportSaved(receipt) => Ok(receipt),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Log command returned no saved export receipt",
                false,
            )),
        }
    }

    pub fn into_snapshot_history(self) -> Result<SnapshotHistorySnapshot, Failure> {
        match self {
            Self::SnapshotHistoryLoaded(history) => Ok(history),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Expected snapshot history receipt",
                false,
            )),
        }
    }
    pub fn into_snapshot_diff(self) -> Result<Option<YamlAstDiffSnapshot>, Failure> {
        match self {
            Self::SnapshotDiffLoaded(diff) => Ok(diff.map(|diff| *diff)),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Expected snapshot difference receipt",
                false,
            )),
        }
    }
    pub fn into_snapshots_pruned(self) -> Result<SnapshotPruneReport, Failure> {
        match self {
            Self::SnapshotsPruned(receipt) => Ok(receipt.report),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Expected snapshot pruning receipt",
                false,
            )),
        }
    }
    pub fn into_profile_document(self) -> Result<ProfileDocumentSnapshot, Failure> {
        match self {
            Self::ProfileDocumentLoaded(document) => Ok(*document),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Expected a source-bound profile document",
                false,
            )),
        }
    }
    pub fn into_profile_document_saved(self) -> Result<ProfileDocumentSaved, Failure> {
        match self {
            Self::ProfileDocumentSaved(saved) => Ok(*saved),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Expected an actual document save receipt",
                false,
            )),
        }
    }
    pub fn into_profile_mixin_saved(self) -> Result<ProfileWorkspaceReceipt, Failure> {
        match self {
            Self::ProfileMixinSaved(saved) => Ok(*saved),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Expected an actual Mixin workspace receipt",
                false,
            )),
        }
    }

    pub fn into_profile_options(self) -> Result<ProfileOptionsSnapshot, Failure> {
        match self {
            Self::ProfileOptionsLoaded(options) => Ok(options),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Options command returned no source-bound options",
                false,
            )),
        }
    }

    pub fn into_subscription_filter(self) -> Result<SubscriptionFilterApplied, Failure> {
        match self {
            Self::SubscriptionFilterApplied(applied) => Ok(applied),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Filter command returned no applied source or report",
                false,
            )),
        }
    }

    /// The Overview layout the owner holds after the mutation.
    pub fn into_overview_layout(self) -> Result<OverviewLayoutSnapshot, Failure> {
        match self {
            Self::OverviewLayoutApplied(snapshot) => Ok(snapshot),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Expected the Overview layout readback",
                false,
            )),
        }
    }

    /// The Core channel the settings owner confirmed (CORE-099).
    pub fn into_core_channel(self) -> Result<ReleaseChannelId, Failure> {
        match self {
            Self::CoreChannelApplied { channel_id } => Ok(channel_id),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Expected a Core channel readback",
                false,
            )),
        }
    }

    /// The WebDAV fields the owner confirmed (CORE-099).
    pub fn into_webdav_credentials(self) -> Result<WebDavCredentialsApplied, Failure> {
        match self {
            Self::WebDavCredentialsApplied(receipt) => Ok(receipt),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Expected a WebDAV credentials readback",
                false,
            )),
        }
    }

    /// The field-level merge the owner confirmed (CORE-099).
    pub fn into_field_merge(self) -> Result<FieldMergeApplied, Failure> {
        match self {
            Self::FieldMergeApplied(receipt) => Ok(receipt),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Expected a field-level merge readback",
                false,
            )),
        }
    }

    /// The version state the owner confirmed (CORE-099).
    pub fn into_core_version(
        self,
    ) -> Result<(CoreVersionOperation, String, Vec<InstalledCoreVersion>), Failure> {
        match self {
            Self::CoreVersionApplied {
                operation,
                version,
                installed,
            } => Ok((operation, version, installed)),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Expected a Core version readback",
                false,
            )),
        }
    }

    /// The conflict resolution the sync owner applied.
    pub fn into_sync_conflict_resolution(self) -> Result<SyncConflictResolutionReceipt, Failure> {
        match self {
            Self::SyncConflictResolved(receipt) => Ok(receipt),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Expected a synchronization conflict resolution receipt",
                false,
            )),
        }
    }

    /// The controller policy readback the owner published after the write.
    pub fn into_controller_endpoint_applied(
        self,
    ) -> Result<ControllerEndpointWriteReceipt, Failure> {
        match self {
            Self::ControllerEndpointApplied(receipt) => Ok(receipt),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Expected a controller policy readback",
                false,
            )),
        }
    }

    pub fn into_unit(self) -> Result<(), Failure> {
        match self {
            Self::Unit => Ok(()),
            _ => Err(Failure::new(
                ErrorCode::InvalidState,
                "Command returned an unexpected result type",
                false,
            )),
        }
    }
}
