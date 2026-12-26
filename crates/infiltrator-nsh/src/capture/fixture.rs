//! Deterministic fixture owner and shared parity snapshot for NSH capture.

use super::CaptureSettings;
use crate::store::{NshHost, ProfileSnippetRequest};
use infiltrator_composition::capture_fixtures::{self, demo, demo_snapshot};
use infiltrator_contract::aggregator::AggregationDraft;
use infiltrator_contract::app_routing::AppRoutingMode;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::dns::DnsSettingsPatch;
use infiltrator_contract::lan::LanSecuritySnapshot;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::public_ip::PublicIpProbeSnapshot;
use infiltrator_contract::runtime_settings::{RuntimeProbeSettings, RuntimeProbeSettingsState};
use infiltrator_contract::script_export::{ScriptExportOutcome, ScriptExportSnapshot};
use infiltrator_contract::script_export_review::{
    ScriptExportDraft, ScriptExportIdentity, ScriptExportReview,
};
use infiltrator_contract::script_run::{ScriptRunRequest, ScriptRunResult};
use infiltrator_contract::script_sandbox::ScriptSandboxStatus;
use infiltrator_contract::snapshot_restore::{
    SnapshotRestoreIdentity, SnapshotRestoreReceipt, SnapshotRestoreReview, SnapshotRestoreTarget,
};
use infiltrator_contract::subscription_filter_result::{FilterReport, SubscriptionFilterApplied};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::yaml_ast_diff::YamlAstDiffSnapshot;
use infiltrator_domain::profile_source::hash_document_bytes;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::outbound::identity::SnapshotRevision;
use lurker_core_contract::outbound::preferences::OutboundUiPreferenceRequest;
use lurker_core_contract::outbound::preferences::{
    OutboundGroupExpansion, OutboundUiPreferenceIntent, OutboundUiPreferencesSnapshot,
    OutboundUiPreferencesValues,
};
use lurker_core_contract::page::{PageData, PageStatus, SurfaceOrigin};
use lurker_core_contract::profile_document_identity::ProfileDocumentRevision;
use lurker_core_ports::error::PortError;
use lurker_core_ports::profile_document_codec::ProfileDocumentSnippetOutcome;
use std::sync::{Arc, Mutex};

#[path = "fixture_businesses.rs"]
mod fixture_businesses;
#[path = "fixture_scenarios.rs"]
mod fixture_scenarios;

/// The capture owner answers reads with the deterministic fixture snapshot.
/// It only answers the typed `SetSearchQuery` preference readback needed by
/// the local search capture, the typed `SetAppRoutingMode` readback needed by
/// the app-routing policy capture, the typed `SetRuntimeProbeSettings`
/// readback needed by the Proxies probe-settings capture, and the
/// settings-channel readbacks exercised by the language-choice,
/// port-conflict-repair and tun-permission captures; it refuses every other
/// product write with `Unsupported`; no Core or user configuration is ever
/// touched.
pub struct CaptureHost {
    snapshot: Mutex<SurfaceSnapshot>,
    scenario: Option<String>,
}

fn rejected(message: impl Into<String>) -> PortError {
    PortError::Rejected(Failure::new(ErrorCode::InvalidState, message, false))
}

fn unsupported() -> PortError {
    PortError::Rejected(Failure::unsupported(
        "NSH native capture fixture answers only the owner readbacks its own capture businesses exercise: the outbound search and group preferences, the app-routing and runtime-probe policy edits, the DNS and LAN security writes, the settings-channel readbacks and the parity businesses' own owner answers",
    ))
}

fn rendered_scope(
    snapshot: &SurfaceSnapshot,
    scope: Option<&CoreScope>,
    operation: &str,
) -> Result<CoreScope, PortError> {
    let Some(core_scope) = snapshot.core.scope() else {
        return Err(rejected(format!(
            "NSH native capture fixture has no observed Core scope for {operation}"
        )));
    };
    if scope != Some(&core_scope) {
        return Err(rejected(format!(
            "NSH native capture fixture rendered scope does not match the owner scope for {operation}"
        )));
    }
    Ok(core_scope)
}

impl CaptureHost {
    fn apply_outbound_preference(
        &self,
        scope: Option<CoreScope>,
        request: OutboundUiPreferenceRequest,
    ) -> Result<CommandResult, PortError> {
        let intent = request.intent().clone();

        let mut snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let core_scope = rendered_scope(&snapshot, scope.as_ref(), "outbound preferences")?;
        let current = {
            let page = &snapshot.outbound_ui_preferences;
            if !matches!(&page.status, PageStatus::Ready) {
                return Err(rejected(
                    "NSH native capture fixture outbound preferences are not ready",
                ));
            }
            let Some(preferences) = page.data.as_ref() else {
                return Err(rejected(
                    "NSH native capture fixture outbound preferences are absent",
                ));
            };
            if preferences.scope() != &core_scope {
                return Err(rejected(
                    "NSH native capture fixture outbound preferences belong to another scope",
                ));
            }
            if preferences.revision() != request.expected_revision() {
                return Err(rejected(
                    "NSH native capture fixture outbound preference request is stale",
                ));
            }
            preferences.clone()
        };

        let Some(revision) = current.revision().value().checked_add(1) else {
            return Err(rejected(
                "NSH native capture fixture outbound preference revision exhausted",
            ));
        };
        // The owner applies the requested change to its own published values;
        // the surface never derives the new preference itself.
        let mut values = OutboundUiPreferencesValues {
            search_query: current.search_query.clone(),
            favorite_outbound_ids: current.favorite_outbound_ids.clone(),
            group_order: current.group_order.clone(),
            collapsed_group_ids: current.collapsed_group_ids.clone(),
            sort_order: current.sort_order,
            health_filter: current.health_filter,
            layout: current.layout,
        };
        match &intent {
            OutboundUiPreferenceIntent::SetSearchQuery(query) => {
                values.search_query = query.clone();
            }
            OutboundUiPreferenceIntent::SetGroupExpansion {
                group_id,
                expansion,
            } => {
                values.collapsed_group_ids.retain(|id| id != group_id);
                if *expansion == OutboundGroupExpansion::Collapsed {
                    values.collapsed_group_ids.push(group_id.clone());
                }
            }
            _ => return Err(unsupported()),
        }
        let applied = OutboundUiPreferencesSnapshot::new(
            core_scope.clone(),
            SnapshotRevision::new(revision),
            values,
        )
        .map_err(|error| {
            rejected(format!(
                "NSH native capture fixture outbound preferences are invalid: {error}"
            ))
        })?
        .with_show_hidden_groups(current.show_hidden_groups);
        if !request.is_confirmed_by(&applied) {
            return Err(rejected(
                "NSH native capture fixture outbound preference readback did not confirm the request",
            ));
        }

        snapshot.outbound_ui_preferences = PageData::ready(applied.clone());
        snapshot.revision += 1;
        let request_id = RequestId(snapshot.revision);
        Ok(CommandResult::Produced {
            request_id,
            output: Box::new(CommandOutput::OutboundUiPreferencesApplied(applied)),
        })
    }

    fn set_app_routing_mode(
        &self,
        scope: Option<CoreScope>,
        mode: AppRoutingMode,
    ) -> Result<CommandResult, PortError> {
        let mut snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = rendered_scope(&snapshot, scope.as_ref(), "application routing policy")?;
        let page = &mut snapshot.pages.app_routing;
        if !matches!(page.status, PageStatus::Ready | PageStatus::Empty) {
            return Err(rejected(
                "NSH native capture fixture application routing policy is not ready",
            ));
        }
        let Some(data) = page.data.as_mut() else {
            return Err(rejected(
                "NSH native capture fixture application routing policy is absent",
            ));
        };
        data.mode = mode;
        snapshot.revision += 1;
        let request_id = RequestId(snapshot.revision);
        Ok(CommandResult::Completed { request_id })
    }

    fn set_runtime_probe_settings(
        &self,
        scope: Option<CoreScope>,
        settings: RuntimeProbeSettings,
    ) -> Result<CommandResult, PortError> {
        let mut snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = rendered_scope(&snapshot, scope.as_ref(), "runtime probe settings")?;
        if !matches!(
            snapshot.probe_settings,
            RuntimeProbeSettingsState::Available { .. }
        ) {
            return Err(rejected(
                "NSH native capture fixture runtime probe settings are not available",
            ));
        }
        snapshot.probe_settings = RuntimeProbeSettingsState::Available { settings };
        snapshot.revision += 1;
        let request_id = RequestId(snapshot.revision);
        Ok(CommandResult::Produced {
            request_id,
            output: Box::new(CommandOutput::Unit),
        })
    }

    /// The capture owner answers the language preference write: it publishes
    /// the chosen preference as the owner readback so the switcher's
    /// selection moves (the fixture never touches user configuration).
    fn set_language(&self, preference: LanguagePreference) -> Result<CommandResult, PortError> {
        let mut snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if snapshot.core.scope().is_none() {
            return Err(rejected(
                "NSH native capture fixture has no observed Core scope for language settings",
            ));
        }
        snapshot.language_settings.preference = Some(preference);
        snapshot.language_settings.can_persist = true;
        snapshot.revision += 1;
        let request_id = RequestId(snapshot.revision);
        Ok(CommandResult::Completed { request_id })
    }

    /// The capture owner answers the LAN security write: it publishes the
    /// policy the surface asked for, so the row's own switch reflects the
    /// owner's readback instead of the surface's guess.
    fn set_lan_security(
        &self,
        scope: Option<CoreScope>,
        allowed_ips: Vec<String>,
        disallowed_ips: Vec<String>,
        skip_auth_prefixes: Vec<String>,
        authentication_enabled: bool,
    ) -> Result<CommandResult, PortError> {
        let mut snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = rendered_scope(&snapshot, scope.as_ref(), "LAN security")?;
        let page = snapshot
            .pages
            .settings
            .data
            .as_mut()
            .ok_or_else(|| rejected("NSH native capture fixture has no settings page"))?;
        let Some(current) = page.lan_security.as_ref() else {
            return Err(rejected(
                "NSH native capture fixture has no observed LAN security policy",
            ));
        };
        let revision = current.revision + 1;
        page.lan_security = Some(LanSecuritySnapshot::new(
            revision,
            allowed_ips,
            disallowed_ips,
            skip_auth_prefixes,
            authentication_enabled,
            current.authentication_user_count,
            current.authentication_username.clone(),
        ));
        snapshot.revision += 1;
        Ok(CommandResult::Completed {
            request_id: RequestId(snapshot.revision),
        })
    }

    /// The capture owner answers the hosts save: it publishes the applied
    /// entries back into the hosts profile so the editor's readback and    /// feedback move from pending to saved.
    fn apply_dns_settings(
        &self,
        scope: Option<CoreScope>,
        patch: DnsSettingsPatch,
    ) -> Result<CommandResult, PortError> {
        let mut snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = rendered_scope(&snapshot, scope.as_ref(), "DNS settings")?;
        let Some(entries) = patch.hosts.or_else(|| patch.clear_hosts.then(Vec::new)) else {
            return Err(rejected(
                "NSH native capture fixture hosts save carries no hosts patch",
            ));
        };
        let Some(profile) = snapshot.dns_hosts.data.as_mut() else {
            return Err(rejected(
                "NSH native capture fixture hosts profile is not ready",
            ));
        };
        profile.entries = entries;
        if patch.remove_legacy_hosts {
            profile.legacy_entries.clear();
        }
        snapshot.revision += 1;
        let request_id = RequestId(snapshot.revision);
        Ok(CommandResult::Completed { request_id })
    }

    /// The capture owner answers the port-conflict repair: it publishes the
    /// repaired readback (the occupied binding becomes available) so the
    /// section's conflict lines change after the gesture.
    fn repair_port_conflicts(&self) -> Result<CommandResult, PortError> {
        let mut snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if snapshot.core.scope().is_none() {
            return Err(rejected(
                "NSH native capture fixture has no observed Core scope for port-conflict repair",
            ));
        }
        for conflict in &mut snapshot.port_conflicts.conflicts {
            if conflict.can_release {
                conflict.available = true;
            }
        }
        snapshot.port_conflicts.revision = snapshot.port_conflicts.revision.saturating_add(1);
        snapshot.revision += 1;
        let request_id = RequestId(snapshot.revision);
        Ok(CommandResult::Completed { request_id })
    }

    /// The capture owner answers the VPN-authorization check: the Android
    /// owner has granted consent, so the panel reaches its granted terminal.
    fn check_vpn_authorization(
        &self,
        scope: Option<CoreScope>,
    ) -> Result<CommandResult, PortError> {
        let mut snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = rendered_scope(&snapshot, scope.as_ref(), "VPN authorization")?;
        snapshot.revision += 1;
        let request_id = RequestId(snapshot.revision);
        Ok(CommandResult::Completed { request_id })
    }

    /// The capture owner publishes the real subscription-refresh refusal so
    /// the row's retry affordance and error text come from the owner.
    fn reject_subscription_update(
        &self,
        scope: Option<CoreScope>,
    ) -> Result<CommandResult, PortError> {
        let snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = rendered_scope(&snapshot, scope.as_ref(), "subscription update")?;
        Err(PortError::Rejected(Failure::new(
            ErrorCode::Network,
            "Subscription host refused the refresh.",
            true,
        )))
    }

    /// The capture owner removes exactly the reviewed profile row and
    /// publishes the shorter catalog the surface must read back.
    fn delete_profile(
        &self,
        scope: Option<CoreScope>,
        profile_id: String,
    ) -> Result<CommandResult, PortError> {
        let mut snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = rendered_scope(&snapshot, scope.as_ref(), "profile deletion")?;
        let page = snapshot
            .pages
            .profiles
            .data
            .as_mut()
            .ok_or_else(|| rejected("NSH native capture fixture has no profile catalog"))?;
        let before = page.profiles.len();
        page.profiles.retain(|profile| profile.id != profile_id);
        if page.profiles.len() == before {
            return Err(rejected(
                "NSH native capture fixture profile deletion target is absent",
            ));
        }
        snapshot.revision += 1;
        Ok(CommandResult::Completed {
            request_id: RequestId(snapshot.revision),
        })
    }

    /// The capture owner publishes the actual filter write readback.
    fn save_subscription_filter(
        &self,
        scope: Option<CoreScope>,
    ) -> Result<CommandResult, PortError> {
        let mut snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let core_scope = rendered_scope(&snapshot, scope.as_ref(), "subscription filter")?;
        let profile = snapshot
            .pages
            .profiles
            .data
            .as_mut()
            .and_then(|page| page.profiles.iter_mut().find(|p| p.id == "profile-1"))
            .ok_or_else(|| rejected("NSH native capture fixture has no profile-1 row"))?;
        if profile.filter_source.is_err() {
            return Err(rejected(
                "NSH native capture fixture profile-1 has no observed filter source",
            ));
        }
        profile.filter.include = "example.com".to_owned();
        let workspace = profile
            .filter_source
            .clone()
            .map_err(|error| rejected(format!("invalid filter source: {error}")))?;
        let _ = core_scope;
        snapshot.revision += 1;
        Ok(CommandResult::Produced {
            request_id: RequestId(snapshot.revision),
            output: Box::new(CommandOutput::SubscriptionFilterApplied(
                SubscriptionFilterApplied {
                    workspace_identity: workspace,
                    report: FilterReport {
                        total_input: 24,
                        passed: 21,
                        ..Default::default()
                    },
                },
            )),
        })
    }

    /// The capture owner returns the shared aggregation preview report for
    /// the exact draft the wizard rendered.
    fn preview_aggregation(
        &self,
        scope: Option<CoreScope>,
        draft: AggregationDraft,
    ) -> Result<CommandResult, PortError> {
        let mut snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = rendered_scope(&snapshot, scope.as_ref(), "aggregation preview")?;
        let page = snapshot
            .pages
            .profiles
            .data
            .as_mut()
            .ok_or_else(|| rejected("NSH native capture fixture has no profile catalog"))?;
        let mut report = demo::aggregation_report();
        report.draft = draft;
        page.aggregation = Some(report);
        snapshot.revision += 1;
        Ok(CommandResult::Completed {
            request_id: RequestId(snapshot.revision),
        })
    }

    /// The capture owner returns the correlated directive-DSL sandbox result.
    fn run_script_sandbox(
        &self,
        scope: Option<CoreScope>,
        request: ScriptRunRequest,
    ) -> Result<CommandResult, PortError> {
        let mut snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = rendered_scope(&snapshot, scope.as_ref(), "script sandbox")?;
        let mut result = ScriptRunResult {
            operation: request.operation,
            revision: snapshot.revision + 1,
            snapshot: demo::script_sandbox(),
        };
        result.snapshot.script_code = request.script_code;
        result.snapshot.input_yaml = request.input_yaml;
        result.snapshot.selected_preset = request.preset;
        result.snapshot.status = ScriptSandboxStatus::Success;
        result.snapshot.error_detail = None;
        snapshot.script_sandbox = Some(result.snapshot.clone());
        snapshot.revision += 1;
        Ok(CommandResult::Produced {
            request_id: RequestId(snapshot.revision),
            output: Box::new(CommandOutput::ScriptSandboxRun(Box::new(result))),
        })
    }

    /// The capture owner publishes the frozen export review the workbench
    /// requires before any save is offered. The review echoes the exact
    /// draft the workbench rendered, so the owner's readback confirms it.
    fn prepare_script_export(
        &self,
        scope: Option<CoreScope>,
        draft: ScriptExportDraft,
    ) -> Result<CommandResult, PortError> {
        let snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = rendered_scope(&snapshot, scope.as_ref(), "script export")?;
        let review = ScriptExportReview {
            identity: ScriptExportIdentity {
                owner: 21,
                sequence: 1,
                sha256: "c".repeat(64),
            },
            draft: draft.clone(),
            snapshot: ScriptExportSnapshot {
                kind: draft.kind,
                profile: draft.profile.clone(),
                file_name: "profile-script.js".to_owned(),
                media_type: "text/javascript".to_owned(),
                content: format!("{}\n", draft.script_code),
                checksum: None,
                honest_note: "the artifact was composed and is ready for the review".to_owned(),
                outcome: ScriptExportOutcome::Prepared,
            },
        };
        Ok(CommandResult::Produced {
            request_id: RequestId(snapshot.revision + 1),
            output: Box::new(CommandOutput::ScriptExportPrepared(Box::new(review))),
        })
    }

    /// The capture owner publishes the exact AST diff of the reviewed
    /// snapshot so the diff panel shows real changed blocks.
    fn load_snapshot_diff(
        &self,
        scope: Option<CoreScope>,
        profile: Option<String>,
        snapshot_id: Option<String>,
    ) -> Result<CommandResult, PortError> {
        let snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = rendered_scope(&snapshot, scope.as_ref(), "snapshot diff")?;
        let expected = snapshot
            .profile_editor
            .verified_snapshot_history()
            .and_then(|history| {
                history
                    .entries
                    .iter()
                    .find(|entry| snapshot_id.as_deref().is_none_or(|id| entry.id == id))
                    .map(|entry| (history.profile.clone(), entry.id.clone()))
            })
            .ok_or_else(|| rejected("NSH native capture fixture has no matching snapshot"))?;
        if profile.is_some_and(|profile| profile != expected.0)
            || snapshot_id.is_some_and(|id| id != expected.1)
        {
            return Err(rejected(
                "NSH native capture fixture diff target does not match the rendered history",
            ));
        }
        let mut diff = YamlAstDiffSnapshot::demo_fixture().with_source_path(expected.1);
        diff.target_id = expected.0;
        Ok(CommandResult::Produced {
            request_id: RequestId(snapshot.revision + 1),
            output: Box::new(CommandOutput::SnapshotDiffLoaded(Some(Box::new(diff)))),
        })
    }

    /// The capture owner publishes the frozen restore review bound to the
    /// exact history entry the user opened.
    fn prepare_snapshot_restore(
        &self,
        scope: Option<CoreScope>,
        target: SnapshotRestoreTarget,
    ) -> Result<CommandResult, PortError> {
        let snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let core_scope = rendered_scope(&snapshot, scope.as_ref(), "snapshot restore")?;
        let workspace = snapshot
            .profile_editor
            .read
            .verified_workspace()
            .ok_or_else(|| rejected("NSH native capture fixture has no verified workspace"))?;
        if workspace.document.profile_id.as_str() != target.profile {
            return Err(rejected(
                "NSH native capture fixture restore target belongs to another workspace",
            ));
        }
        // The real owner freezes the reviewed document bytes and their
        // content-hash revision into the review identity, so the workbench
        // can prove the review still matches what the user reviewed. The
        // capture fixture does the same: the before bytes are the editor's
        // published document, and the workspace identity is that document's
        // own identity (whose revision is the content hash).
        let before_yaml = snapshot
            .profile_editor
            .document
            .as_ref()
            .map(|doc| doc.content.clone())
            .unwrap_or_else(|| "mixed-port: 7890\n".to_owned());
        let identity_workspace = snapshot
            .profile_editor
            .document
            .as_ref()
            .map(|doc| doc.workspace_identity.clone())
            .unwrap_or_else(|| workspace.clone());
        if identity_workspace.document.revision.as_str() != hash_document_bytes(&before_yaml) {
            return Err(rejected(
                "NSH native capture fixture editor revision does not match its document bytes",
            ));
        }
        if identity_workspace != *workspace {
            return Err(rejected(
                "NSH native capture fixture reviewed document belongs to another workspace",
            ));
        }
        let restored_yaml = "mixed-port: 7891\n".to_owned();
        let mut difference =
            YamlAstDiffSnapshot::demo_fixture().with_source_path(&target.snapshot_id);
        difference.target_id = target.profile.clone();
        let review = SnapshotRestoreReview {
            identity: SnapshotRestoreIdentity {
                owner: 21,
                sequence: 1,
                snapshot_hash: hash_document_bytes(&restored_yaml),
                workspace_identity: identity_workspace,
            },
            target,
            before_yaml,
            restored_yaml: restored_yaml.clone(),
            difference,
        };
        let _ = core_scope;
        Ok(CommandResult::Produced {
            request_id: RequestId(snapshot.revision + 1),
            output: Box::new(CommandOutput::SnapshotRestorePrepared(Box::new(review))),
        })
    }

    /// The capture owner commits the reviewed restore and publishes its
    /// new document revision so the restore terminal is real readback.
    fn confirm_snapshot_restore(
        &self,
        scope: Option<CoreScope>,
        identity: SnapshotRestoreIdentity,
    ) -> Result<CommandResult, PortError> {
        let mut snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = rendered_scope(&snapshot, scope.as_ref(), "snapshot restore confirm")?;
        let mut committed = identity.workspace_identity.clone();
        committed.document.revision = ProfileDocumentRevision::new(&identity.snapshot_hash)
            .map_err(|error| rejected(format!("invalid committed revision: {error}")))?;
        if let Some(document) = snapshot.profile_editor.document.as_mut() {
            document.content = "mixed-port: 7891\n".to_owned();
            document.workspace_identity = committed.clone();
        }
        snapshot.profile_editor.read.verified_workspace_identity = Some(committed.clone());
        snapshot.profile_editor.read.observed_workspace_identity = Some(committed.clone());
        snapshot.revision += 1;
        Ok(CommandResult::Produced {
            request_id: RequestId(snapshot.revision),
            output: Box::new(CommandOutput::SnapshotRestored(SnapshotRestoreReceipt {
                identity,
                committed,
            })),
        })
    }
}

#[async_trait::async_trait]
impl NshHost for CaptureHost {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone())
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        let scope = self.read_snapshot().await?.core.scope();
        self.submit_rendered(scope, intent).await
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        match intent {
            CommandIntent::ApplyOutboundUiPreference { request } => {
                self.apply_outbound_preference(scope, request)
            }
            CommandIntent::SetAppRoutingMode { mode } => self.set_app_routing_mode(scope, mode),
            CommandIntent::SetRuntimeProbeSettings { settings } => {
                self.set_runtime_probe_settings(scope, settings)
            }
            CommandIntent::SetLanguage { preference } => self.set_language(preference),
            CommandIntent::ApplyDnsSettings { patch } => self.apply_dns_settings(scope, patch),
            CommandIntent::RepairPortConflicts => self.repair_port_conflicts(),
            CommandIntent::CheckVpnAuthorization => self.check_vpn_authorization(scope),
            CommandIntent::UpdateProfile { .. } => self.reject_subscription_update(scope),
            CommandIntent::DeleteProfile { profile_id } => self.delete_profile(scope, profile_id),
            CommandIntent::SaveSubscriptionFilter { .. } => self.save_subscription_filter(scope),
            CommandIntent::PreviewProfileAggregation { draft } => {
                self.preview_aggregation(scope, draft)
            }
            CommandIntent::RunScriptSandbox { request } => self.run_script_sandbox(scope, request),
            CommandIntent::PrepareScriptExport { draft } => {
                self.prepare_script_export(scope, draft)
            }
            CommandIntent::LoadSnapshotDiff {
                profile,
                snapshot_id,
            } => self.load_snapshot_diff(scope, profile, snapshot_id),
            CommandIntent::PrepareSnapshotRestore { target } => {
                self.prepare_snapshot_restore(scope, target)
            }
            CommandIntent::ConfirmSnapshotRestore { identity } => {
                self.confirm_snapshot_restore(scope, identity)
            }
            CommandIntent::SetLanSecurity {
                allowed_ips,
                disallowed_ips,
                skip_auth_prefixes,
                authentication_enabled,
                ..
            } => self.set_lan_security(
                scope,
                allowed_ips,
                disallowed_ips,
                skip_auth_prefixes,
                authentication_enabled,
            ),
            CommandIntent::ApplyConnectionViewPreference { .. }
            | CommandIntent::MoveOverviewCard { .. }
            | CommandIntent::StartCore
            | CommandIntent::RestartCore
            | CommandIntent::BootstrapDoctor
            | CommandIntent::RollbackCore
            | CommandIntent::CheckUpdates
            | CommandIntent::RunPrivilegedNetworkRegression
            | CommandIntent::SetRoutingIntent { .. }
            | CommandIntent::GetRoutingIntent
            | CommandIntent::StartSpeedtest { .. }
            | CommandIntent::CancelSpeedtestRun { .. }
            | CommandIntent::TestDnsLeak
            | CommandIntent::RefreshRuleProviders
            | CommandIntent::SimulateRuleTrace { .. }
            | CommandIntent::ApplyTracerRuleOverride { .. } => {
                let mut snapshot = self
                    .snapshot
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                fixture_businesses::answer(&mut snapshot, scope, self.scenario.as_deref(), intent)
            }
            _ => Err(unsupported()),
        }
    }

    async fn insert_profile_snippet(
        &self,
        request: ProfileSnippetRequest,
    ) -> Result<ProfileDocumentSnippetOutcome, PortError> {
        let snapshot = self
            .snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let current = snapshot
            .profile_editor
            .document
            .as_ref()
            .map(|document| document.workspace_identity.document.clone());
        if current.as_ref() != Some(&request.identity) {
            return Err(rejected(
                "NSH native capture fixture snippet belongs to another document identity",
            ));
        }
        drop(snapshot);
        capture_fixtures::insert_profile_snippet(
            &request.content,
            &request.snippet_id,
            request.line,
            request.column,
        )
    }
}

/// The capture host for one scenario.
///
/// The scenario name travels with the host because two businesses can share
/// one typed intent and still have different owner answers: the owner that
/// publishes each answer is the owner of that business, not of the intent.
pub fn host(snapshot: SurfaceSnapshot, scenario: Option<&str>) -> Arc<dyn NshHost> {
    Arc::new(CaptureHost {
        snapshot: Mutex::new(snapshot),
        scenario: scenario.map(str::to_owned),
    })
}

pub fn snapshot(settings: &CaptureSettings) -> SurfaceSnapshot {
    let mut snapshot = demo_snapshot(
        crate::SURFACE,
        settings.skin_setting,
        settings.sidebar,
        settings.language,
        PublicIpProbeSnapshot::demo_fixture(),
    );
    // CaptureHost is the deterministic live fixture owner for this isolated
    // capture process: it answers the typed search readback instead of the
    // Slint demo's explicit demo origin. This does not alter the Slint demo.
    snapshot.origin = SurfaceOrigin::Live;
    snapshot.revision = 1;

    // The language owner publishes that it can persist the choice, so the
    // language switcher is actionable (a preference alone is only a display
    // value; the owner has to confirm persistence before any intent is built).
    snapshot.language_settings.can_persist = true;

    // Each capture exercises one owner-readback branch rather than merely
    // rendering the healthy demo baseline. The per-business facts the real
    // owner publishes before the gesture live in their own module.
    fixture_scenarios::apply(&mut snapshot, settings);
    snapshot
}
