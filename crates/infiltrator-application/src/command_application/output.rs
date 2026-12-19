//! Typed output routing validates actual results rather than unit acknowledgements.
use super::{
    CommandApplication, CommandFuture, CommandHandler, CommandOutputFuture,
    CoreLifecycleChildPermit, ValidatedCoreCommandScope,
};
use crate::command_capability::{CommandCapabilityRoute, classify_command};
use crate::core_capability_application::CoreCapabilityGateFailure;
use crate::routing_intent_application::RoutingIntentApplication;
use crate::settings_application::SettingsApplication;
use crate::traffic_audit_application::TrafficAuditApplication;
use crate::version_application::QuietVersionProgress;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::command_output::{
    CommandOutput, CoreVersionOperation, SubscriptionBackupRestoreOutcome,
};
use infiltrator_contract::palette_preference::PalettePreferenceMutationReceipt;
use infiltrator_contract::profile_document::DocumentInspection;
use infiltrator_contract::profile_document::ProfileDocumentSaved;
use infiltrator_contract::profile_mixin_studio::{
    ProfileMixinStudioObservation, ProfileMixinToggleId,
};
use infiltrator_contract::rule_trace_run::{
    RuleTraceOutboundFacts, RuleTraceOwnerBinding, ScopedRuleTraceRequest,
};
use infiltrator_contract::script_export::ScriptExportKind;
use infiltrator_contract::sync::SyncConflictResolution;
use infiltrator_ports::profile_document_codec::{
    ProfileDocumentFormatReport, ProfileDocumentFormatRequest,
};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::profile_document_identity::ProfileDocumentIdentity;
use lurker_core_ports::profile_document_codec::ProfileDocumentSnippetOutcome;
use std::sync::Arc;

impl CommandApplication {
    pub async fn execute_output(&self, intent: CommandIntent) -> Result<CommandOutput, Failure> {
        self.execute_output_with_scope(None, intent).await
    }

    async fn execute_output_with_scope(
        &self,
        scope: Option<&CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandOutput, Failure> {
        match classify_command(&intent) {
            CommandCapabilityRoute::CoreBackend(requirement) => {
                self.core_capabilities
                    .authorize(scope, requirement)
                    .map_err(CoreCapabilityGateFailure::into_failure)?;
            }
            CommandCapabilityRoute::LocalOnly => {}
            CommandCapabilityRoute::HostOnly(capability) => {
                self.authorize_host_capability(capability)?;
            }
            CommandCapabilityRoute::LifecycleOwned(_) | CommandCapabilityRoute::LifecycleChild => {
                return Err(Failure::unsupported(
                    "lifecycle command must be routed through CoreApplication",
                ));
            }
        }
        self.execute_output_dispatch(scope, intent).await
    }

    async fn execute_lifecycle_child_output(
        &self,
        intent: CommandIntent,
    ) -> Result<CommandOutput, Failure> {
        if classify_command(&intent) != CommandCapabilityRoute::LifecycleChild {
            return Err(Failure::unsupported(
                "only a CoreApplication lifecycle child can use this command route",
            ));
        }
        self.execute_output_dispatch(None, intent).await
    }

    pub(super) async fn subscription_backup_outcome(
        &self,
        profile_id: &str,
    ) -> Result<SubscriptionBackupRestoreOutcome, Failure> {
        self.profile()?
            .restore_inactive_profile_backup(profile_id)
            .await
            .map(|restored| {
                if restored {
                    SubscriptionBackupRestoreOutcome::Restored
                } else {
                    SubscriptionBackupRestoreOutcome::NoBackup
                }
            })
    }

    async fn execute_output_dispatch(
        &self,
        scope: Option<&CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandOutput, Failure> {
        match intent {
            CommandIntent::RestoreSubscriptionBackupWithReceipt { profile_id } => {
                // The historic convenience API trims names. A receipt must not
                // echo one spelling while mutating another catalog row.
                if profile_id.trim() != profile_id {
                    return Err(Failure::new(
                        ErrorCode::InvalidInput,
                        "backup receipt requires the exact catalog profile ID",
                        false,
                    ));
                }
                let engine = self.profile()?.engine_id();
                if scope.is_some_and(|scope| scope.identity.engine != engine) {
                    return Err(Failure::new(
                        ErrorCode::NotReady,
                        "the restore profile store is not owned by the requested Core",
                        false,
                    ));
                }
                let outcome = self.subscription_backup_outcome(&profile_id).await?;
                Ok(CommandOutput::SubscriptionBackupRestore {
                    profile_id,
                    scope: scope.cloned(),
                    outcome,
                })
            }
            CommandIntent::SetRoutingIntent { intent } => {
                let scope = required_routing_scope(scope)?;
                let port = self.routing_intent_port.as_ref().ok_or_else(|| {
                    Failure::unsupported("routing intent adapter is not composed")
                })?;
                RoutingIntentApplication::new(port.clone(), self.core_capabilities.clone())
                    .apply(Some(scope), intent)
                    .await
                    .map(|observed| CommandOutput::RoutingIntentApplied { observed })
            }
            CommandIntent::GetRoutingIntent => {
                let scope = required_routing_scope(scope)?;
                let port = self.routing_intent_port.as_ref().ok_or_else(|| {
                    Failure::unsupported("routing intent adapter is not composed")
                })?;
                let snapshot =
                    RoutingIntentApplication::new(port.clone(), self.core_capabilities.clone())
                        .observe(Some(scope))
                        .await;
                Ok(CommandOutput::RoutingIntentObserved { snapshot })
            }
            CommandIntent::ReadOutboundInventory => {
                let scope = required_core_scope(scope)?;
                self.outbound()?
                    .inventory(scope.clone())
                    .await
                    .map(CommandOutput::OutboundInventory)
            }
            CommandIntent::SelectOutbound { request } => {
                let scope = required_core_scope(scope)?;
                self.outbound()?
                    .select_request(scope, &request)
                    .await
                    .map(CommandOutput::OutboundInventory)
            }
            CommandIntent::ProbeOutbound { request } => {
                let scope = required_core_scope(scope)?;
                self.outbound()?
                    .probe_request(scope, &request)
                    .await
                    .map(CommandOutput::OutboundProbe)
            }
            CommandIntent::ProbeOutboundBatch { request } => {
                let scope = required_core_scope(scope)?;
                self.outbound()?
                    .probe_batch_request(scope, &request)
                    .await
                    .map(CommandOutput::OutboundProbeBatch)
            }
            CommandIntent::ApplyOutboundUiPreference { request } => {
                let scope = required_core_scope(scope)?;
                let observation = self.outbound()?.observation(scope.clone()).await?;
                self.outbound_ui_preferences()?
                    .apply(scope, &request, &observation)
                    .map(CommandOutput::OutboundUiPreferencesApplied)
            }
            CommandIntent::ApplyControllerEndpoint { intent } => self
                .controller_endpoint()?
                .apply(intent)
                .await
                .map(CommandOutput::ControllerEndpointApplied),
            CommandIntent::SimulateRuleTrace { operation, request } => {
                let scope = required_core_scope(scope)?;
                let profile_workspace = self.profile()?.load_active_workspace().await?;
                let workspace_identity = profile_workspace.identity();
                if workspace_identity.document.engine_id != scope.identity.engine {
                    return Err(Failure::unsupported(
                        "active profile workspace belongs to another engine",
                    ));
                }
                let owner = RuleTraceOwnerBinding::new(scope.clone(), workspace_identity.clone())?;
                let scoped_request = ScopedRuleTraceRequest::new(owner, request)?;
                let outbound_facts = match scope.session_token.as_ref() {
                    Some(_) => RuleTraceOutboundFacts::observed(
                        self.outbound()?.observation(scope.clone()).await?,
                    ),
                    None => RuleTraceOutboundFacts::Unavailable(Failure::new(
                        ErrorCode::NotReady,
                        "Core session is unavailable; this simulation uses only local profile AST facts",
                        true,
                    )),
                };
                self.rule_tracer()?
                    .simulate_scoped(
                        &scope,
                        &workspace_identity,
                        operation,
                        scoped_request,
                        &outbound_facts,
                    )
                    .await
                    .map(|_| CommandOutput::Unit)
            }
            CommandIntent::ClearDnsCache { operation } => {
                let scope = required_core_scope(scope)?;
                let report = self
                    .dns_cache
                    .as_ref()
                    .ok_or_else(|| Failure::unsupported("DNS cache application is unavailable"))?
                    .flush_with_id(scope.clone(), operation)
                    .await?;
                if report.fake_ip.is_flushed() || report.os_cache.is_flushed() {
                    Ok(CommandOutput::Unit)
                } else {
                    Err(Failure::unsupported(
                        "neither DNS cache target has a drivable adapter",
                    ))
                }
            }
            intent @ (CommandIntent::CreateBackupSnapshot { .. }
            | CommandIntent::LoadSnapshotHistory { .. }
            | CommandIntent::LoadSnapshotDiff { .. }
            | CommandIntent::PruneSnapshots { .. }
            | CommandIntent::PrepareSnapshotRestore { .. }
            | CommandIntent::ConfirmSnapshotRestore { .. }
            | CommandIntent::CancelSnapshotRestore { .. }) => {
                self.execute_snapshot_output(intent).await
            }
            CommandIntent::RunScriptSandbox { request } => self
                .scripts
                .as_ref()
                .ok_or_else(|| Failure::unsupported("Script sandbox is not composed"))?
                .run_request(&request)
                .map(|result| CommandOutput::ScriptSandboxRun(Box::new(result))),
            CommandIntent::ClearScriptSandbox { operation } => self
                .scripts
                .as_ref()
                .ok_or_else(|| Failure::unsupported("Script sandbox is not composed"))?
                .clear(operation)
                .map(CommandOutput::ScriptSandboxCleared),
            CommandIntent::PrepareScriptExport { draft } => self
                .script_exports
                .as_ref()
                .ok_or_else(|| Failure::unsupported("Script export is not composed"))
                .and_then(|exports| match draft.kind {
                    ScriptExportKind::MixinOverlayYaml => {
                        let options = self.profile_options()?;
                        exports.prepare_mixin_overlay(&draft, &options)
                    }
                    ScriptExportKind::DirectiveDslScript
                    | ScriptExportKind::ExtensionPackageJson => exports.prepare(&draft),
                })
                .map(|review| CommandOutput::ScriptExportPrepared(Box::new(review))),
            CommandIntent::SaveScriptExport { identity } => self
                .script_exports
                .as_ref()
                .ok_or_else(|| Failure::unsupported("Script export is not composed"))?
                .confirm(&identity)
                .map(|saved| CommandOutput::ScriptExportSaved(Box::new(saved))),
            CommandIntent::CancelScriptExport { identity } => self
                .script_exports
                .as_ref()
                .ok_or_else(|| Failure::unsupported("Script export is not composed"))?
                .cancel(&identity)
                .map(|()| CommandOutput::Unit),
            CommandIntent::ResetRuleHitCounters { expected_source } => self
                .rule_tracer()?
                .clear_hits(&expected_source)
                .await
                .map(CommandOutput::RuleStatisticsReset),
            CommandIntent::PrepareLogExport => self
                .log_export
                .as_ref()
                .ok_or_else(|| Failure::unsupported("Log export is not composed"))?
                .prepare()
                .await
                .map(CommandOutput::LogExportPrepared),
            CommandIntent::SaveLogExport { identity } => self
                .log_export
                .as_ref()
                .ok_or_else(|| Failure::unsupported("Log export is not composed"))?
                .save(&identity)
                .await
                .map(CommandOutput::LogExportSaved),
            CommandIntent::CancelLogExport { identity } => self
                .log_export
                .as_ref()
                .ok_or_else(|| Failure::unsupported("Log export is not composed"))?
                .cancel(&identity)
                .map(|()| CommandOutput::Unit),
            CommandIntent::SaveSubscriptionFilter {
                workspace_identity,
                filter,
            } => self
                .profile_options()?
                .save_filter(self.profile_access(), &workspace_identity, &filter)
                .await
                .map(CommandOutput::SubscriptionFilterApplied),
            CommandIntent::LoadProfileDocument { profile } => self
                .profile_document()?
                .load(profile.as_deref())
                .await
                .map(|document| CommandOutput::ProfileDocumentLoaded(Box::new(document))),
            CommandIntent::SaveProfileDocument {
                workspace_identity,
                content,
                authorization,
            } => {
                let document = self
                    .profile_document()?
                    .save(
                        self.profile_access(),
                        &workspace_identity,
                        &content,
                        authorization,
                    )
                    .await?;
                Ok(CommandOutput::ProfileDocumentSaved(Box::new(
                    ProfileDocumentSaved {
                        previous: workspace_identity,
                        document,
                    },
                )))
            }
            CommandIntent::SaveMixinOverlay {
                workspace_identity,
                mixin_yaml,
            } => self
                .profile_options()?
                .save_mixin(self.profile_access(), &workspace_identity, &mixin_yaml)
                .await
                .map(|saved| CommandOutput::ProfileMixinSaved(Box::new(saved))),
            CommandIntent::LoadProfileOptions { profile } => self
                .profile_options()?
                .load(profile.as_deref())
                .await
                .map(CommandOutput::ProfileOptionsLoaded),
            CommandIntent::ReorderOverviewCards { order } => self
                .overview_layout()?
                .reorder(order)
                .map(|mutation| CommandOutput::OverviewLayoutApplied(mutation.snapshot().clone())),
            CommandIntent::MoveOverviewCard { kind, direction } => {
                let mutation = self.overview_layout()?.move_card(kind, direction);
                Ok(CommandOutput::OverviewLayoutApplied(
                    mutation.snapshot().clone(),
                ))
            }
            CommandIntent::ResetOverviewCardOrder => {
                let mutation = self.overview_layout()?.reset();
                Ok(CommandOutput::OverviewLayoutApplied(
                    mutation.snapshot().clone(),
                ))
            }
            CommandIntent::SetOverviewLayoutLock { locked } => {
                let mutation = self.overview_layout()?.set_locked(locked);
                Ok(CommandOutput::OverviewLayoutApplied(
                    mutation.snapshot().clone(),
                ))
            }
            CommandIntent::SetCoreChannel { request } => self
                .core_settings()?
                .set_channel(&request)
                .await
                .map(|channel_id| CommandOutput::CoreChannelApplied { channel_id }),
            CommandIntent::SetWebDavCredentials { request } => self
                .core_settings()?
                .set_webdav(&request)
                .await
                .map(CommandOutput::WebDavCredentialsApplied),
            CommandIntent::ApplyFieldMerge { request } => self
                .field_merge()?
                .apply(&request)
                .map(CommandOutput::FieldMergeApplied),
            CommandIntent::InstallCoreVersion { version } => {
                let versions = self.versions()?;
                versions
                    .install(version.clone(), Arc::new(QuietVersionProgress))
                    .await?;
                let installed = versions.list_installed().await?;
                Ok(CommandOutput::CoreVersionApplied {
                    operation: CoreVersionOperation::Install,
                    version,
                    installed,
                })
            }
            CommandIntent::ActivateCoreVersion { version } => {
                let versions = self.versions()?;
                versions.activate(&version).await?;
                let installed = versions.list_installed().await?;
                Ok(CommandOutput::CoreVersionApplied {
                    operation: CoreVersionOperation::Activate,
                    version,
                    installed,
                })
            }
            CommandIntent::UninstallCoreVersion { version } => {
                let versions = self.versions()?;
                versions.uninstall(&version).await?;
                let installed = versions.list_installed().await?;
                Ok(CommandOutput::CoreVersionApplied {
                    operation: CoreVersionOperation::Uninstall,
                    version,
                    installed,
                })
            }
            CommandIntent::SetAutostart { enabled } => {
                let app = self.autostart()?;
                app.set_enabled(enabled)
                    .await
                    .map(|observed| CommandOutput::AutostartApplied { enabled: observed })
            }
            CommandIntent::ResolveConflictKeepLocal => self
                .resolve_sync_conflict(SyncConflictResolution::KeepLocal)
                .await
                .map(CommandOutput::SyncConflictResolved),
            CommandIntent::ResolveConflictTakeRemote => self
                .resolve_sync_conflict(SyncConflictResolution::TakeRemote)
                .await
                .map(CommandOutput::SyncConflictResolved),
            CommandIntent::UpdatePalettePreferenceDraft { command } => {
                let app = self.palette_preference.as_ref().ok_or_else(|| {
                    Failure::unsupported("palette preference application is not composed")
                })?;
                let receipt = app.update_draft(command);
                Ok(CommandOutput::PalettePreferenceMutated(receipt))
            }
            CommandIntent::SavePalettePreference { command } => {
                let app = self.palette_preference.as_ref().ok_or_else(|| {
                    Failure::unsupported("palette preference application is not composed")
                })?;
                let receipt = app.save(command);
                if matches!(receipt, PalettePreferenceMutationReceipt::Applied { .. }) {
                    let _ = app.persist().await;
                }
                Ok(CommandOutput::PalettePreferenceMutated(receipt))
            }
            CommandIntent::CancelPalettePreferenceDraft => {
                let app = self.palette_preference.as_ref().ok_or_else(|| {
                    Failure::unsupported("palette preference application is not composed")
                })?;
                let receipt = app.cancel_draft();
                Ok(CommandOutput::PalettePreferenceMutated(receipt))
            }
            intent => self
                .execute_dispatch(scope, intent)
                .await
                .map(|()| CommandOutput::Unit),
        }
    }
}

fn required_core_scope(scope: Option<&CoreScope>) -> Result<&CoreScope, Failure> {
    scope.ok_or_else(|| {
        Failure::new(
            ErrorCode::NotReady,
            "Core command has no validated Core scope",
            true,
        )
    })
}

fn required_routing_scope(scope: Option<&CoreScope>) -> Result<&CoreScope, Failure> {
    scope.ok_or_else(|| {
        Failure::new(
            ErrorCode::NotReady,
            "routing intent command has no validated Core scope",
            false,
        )
    })
}

impl CommandHandler for CommandApplication {
    fn settings_application(&self) -> Result<SettingsApplication, Failure> {
        CommandApplication::settings_application(self)
    }

    fn traffic_audit_application(&self) -> Result<TrafficAuditApplication, Failure> {
        Ok(CommandApplication::traffic_audit_application(self))
    }

    fn inspect_profile_buffer(
        &self,
        identity: &ProfileDocumentIdentity,
        content: &str,
    ) -> Result<DocumentInspection, Failure> {
        Ok(self.profile_document()?.inspect_buffer(identity, content))
    }

    fn format_profile_buffer(
        &self,
        identity: &ProfileDocumentIdentity,
        content: &str,
        request: ProfileDocumentFormatRequest,
    ) -> Result<ProfileDocumentFormatReport, Failure> {
        self.profile_document()?
            .format_buffer(identity, content, request)
    }

    fn insert_profile_snippet(
        &self,
        identity: &ProfileDocumentIdentity,
        content: &str,
        snippet_id: &str,
        line: usize,
        column: usize,
    ) -> Result<ProfileDocumentSnippetOutcome, Failure> {
        self.profile_document()?
            .insert_snippet_for_buffer(identity, content, snippet_id, line, column)
    }

    fn inspect_mixin_draft(
        &self,
        identity: &ProfileDocumentIdentity,
        document_content: &str,
        mixin_yaml: &str,
    ) -> Result<(), Failure> {
        self.profile_options()?
            .inspect_mixin_draft(identity, document_content, mixin_yaml)
    }

    fn inspect_mixin_toggle(
        &self,
        identity: &ProfileDocumentIdentity,
        mixin_yaml: &str,
        toggle_id: ProfileMixinToggleId,
    ) -> Result<bool, Failure> {
        self.profile_options()?
            .inspect_mixin_toggle(identity, mixin_yaml, toggle_id)
    }

    fn set_mixin_toggle(
        &self,
        identity: &ProfileDocumentIdentity,
        mixin_yaml: &str,
        toggle_id: ProfileMixinToggleId,
        enabled: bool,
    ) -> Result<String, Failure> {
        self.profile_options()?
            .set_mixin_toggle(identity, mixin_yaml, toggle_id, enabled)
    }

    fn inspect_mixin_studio(
        &self,
        identity: &ProfileDocumentIdentity,
        document_content: &str,
        mixin_yaml: &str,
    ) -> Result<ProfileMixinStudioObservation, Failure> {
        self.profile_options()?
            .inspect_mixin_studio(identity, document_content, mixin_yaml)
    }

    fn handle(&self, intent: CommandIntent) -> CommandFuture {
        let application = self.clone();
        Box::pin(async move { application.execute(intent).await })
    }
    fn handle_output(&self, intent: CommandIntent) -> CommandOutputFuture {
        let application = self.clone();
        Box::pin(async move { application.execute_output(intent).await })
    }

    fn handle_scoped(
        &self,
        scope: ValidatedCoreCommandScope,
        intent: CommandIntent,
    ) -> CommandFuture {
        let application = self.clone();
        Box::pin(async move {
            application
                .execute_output_with_scope(scope.as_ref(), intent)
                .await
                .map(|_| ())
        })
    }

    fn handle_output_scoped(
        &self,
        scope: ValidatedCoreCommandScope,
        intent: CommandIntent,
    ) -> CommandOutputFuture {
        let application = self.clone();
        Box::pin(async move {
            application
                .execute_output_with_scope(scope.as_ref(), intent)
                .await
        })
    }

    fn handle_lifecycle_child_output(
        &self,
        _permit: CoreLifecycleChildPermit,
        _scope: ValidatedCoreCommandScope,
        intent: CommandIntent,
    ) -> CommandOutputFuture {
        let application = self.clone();
        Box::pin(async move { application.execute_lifecycle_child_output(intent).await })
    }
}
