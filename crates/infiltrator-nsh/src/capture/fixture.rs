//! Deterministic fixture owner and shared parity snapshot for NSH capture.

use super::CaptureSettings;
use crate::store::{NshHost, ProfileSnippetRequest};
use infiltrator_composition::capture_fixtures::{self, demo_pages::logs_page, demo_snapshot};
use infiltrator_contract::android_control::{
    VpnOwnerCoreReadback, VpnOwnerLifecycle, VpnOwnerReadiness, VpnOwnerResourceFact,
    VpnOwnerResourceKind, VpnOwnerResourceState, VpnOwnerSnapshot,
};
use infiltrator_contract::app_routing::AppRoutingMode;
use infiltrator_contract::capability::{Availability, CapabilityStatus};
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::dns::DnsSettingsPatch;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::port_conflict::{PortBinding, PortConflict, PortConflictSnapshot};
use infiltrator_contract::public_ip::PublicIpProbeSnapshot;
use infiltrator_contract::runtime_settings::{RuntimeProbeSettings, RuntimeProbeSettingsState};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::vpn::{VpnGeneration, VpnSurfaceObservation};
use lurker_core_contract::capability::Capability;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::outbound::identity::SnapshotRevision;
use lurker_core_contract::outbound::preferences::OutboundUiPreferenceRequest;
use lurker_core_contract::outbound::preferences::{
    OutboundUiPreferenceIntent, OutboundUiPreferencesSnapshot, OutboundUiPreferencesValues,
};
use lurker_core_contract::page::{PageData, PageStatus, SurfaceOrigin};
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use lurker_core_ports::profile_document_codec::ProfileDocumentSnippetOutcome;
use std::sync::{Arc, Mutex};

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
}

fn rejected(message: impl Into<String>) -> PortError {
    PortError::Rejected(Failure::new(ErrorCode::InvalidState, message, false))
}

fn unsupported() -> PortError {
    PortError::Rejected(Failure::unsupported(
        "NSH native capture fixture only answers SetSearchQuery preferences, SetAppRoutingMode policy edits, SetRuntimeProbeSettings writes and the settings-channel readbacks exercised by the language-choice, port-conflict-repair and tun-permission captures",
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
        let query = match request.intent() {
            OutboundUiPreferenceIntent::SetSearchQuery(query) => query.clone(),
            _ => return Err(unsupported()),
        };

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
        let applied = OutboundUiPreferencesSnapshot::new(
            core_scope.clone(),
            SnapshotRevision::new(revision),
            OutboundUiPreferencesValues {
                search_query: query,
                favorite_outbound_ids: current.favorite_outbound_ids.clone(),
                group_order: current.group_order.clone(),
                collapsed_group_ids: current.collapsed_group_ids.clone(),
                sort_order: current.sort_order,
                health_filter: current.health_filter,
                layout: current.layout,
            },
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

    /// The capture owner answers the hosts save: it publishes the applied
    /// entries back into the hosts profile so the editor's readback and
    /// feedback move from pending to saved.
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

pub fn host(snapshot: SurfaceSnapshot) -> Arc<dyn NshHost> {
    Arc::new(CaptureHost {
        snapshot: Mutex::new(snapshot),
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

    // These two captures exercise owner-readback branches rather than merely
    // rendering the healthy demo baseline. Publish the facts the real owner
    // would publish before the gesture: a failed doctor observation and a
    // running, scoped log stream with records available for export.
    match settings.scenario.name() {
        Some("doctor-failure-recovery") => {
            snapshot.pages.doctor = PageData::failed(Failure::new(
                ErrorCode::Permission,
                "Allow diagnostic access, then retry this check.",
                true,
            ));
        }
        Some("logs-redacted-export") => {
            snapshot.core.lifecycle = CoreLifecycle::Running;
            snapshot.core.session_token = Some(SessionToken::new(1));
            snapshot.pages.logs = PageData::ready(logs_page());
        }
        Some("settings-port-conflict-repair") => {
            // Publish a real occupied binding so the repair section shows a
            // conflict line and the repair button is a meaningful action.
            snapshot.port_conflicts = PortConflictSnapshot {
                revision: 1,
                conflicts: vec![PortConflict {
                    binding: PortBinding::MixedProxy,
                    port: 7890,
                    available: false,
                    owner_pid: Some(1234),
                    owner_name: Some("some-process".to_owned()),
                    can_release: true,
                }],
            };
        }
        Some("settings-tun-permission") => {
            // The tun-permission business is an Android-owner flow: the panel
            // only offers consent checks on an Android host with a VpnService
            // capability and a valid owner binding (the same readback the
            // headless scenario anchor mounts). Publish that owner readback
            // so the real panel exercises Review -> confirm -> terminal.
            let core = snapshot.core.lifecycle_snapshot();
            snapshot.capabilities.host = HostKind::Android;
            snapshot.capabilities.entries.push(CapabilityStatus {
                capability: Capability::VpnService,
                availability: Availability::Supported,
            });
            snapshot.vpn = VpnSurfaceObservation::from_android_owner(VpnOwnerSnapshot {
                owner_session_id: "android-vpn-capture".into(),
                revision: 4,
                vpn_generation: VpnGeneration::new(8),
                vpn_state: VpnOwnerLifecycle::PermissionRequired,
                readiness: VpnOwnerReadiness::PermissionRequired,
                resources: [
                    VpnOwnerResourceKind::PreparedConfiguration,
                    VpnOwnerResourceKind::Worker,
                    VpnOwnerResourceKind::TunnelDescriptor,
                    VpnOwnerResourceKind::RoutingLease,
                ]
                .into_iter()
                .map(|kind| VpnOwnerResourceFact {
                    kind,
                    state: VpnOwnerResourceState::Absent,
                })
                .collect(),
                foreground: false,
                mtu: None,
                route_count: 0,
                dns_servers: Vec::new(),
                ipv6: false,
                core: VpnOwnerCoreReadback::Available(core),
            });
        }
        _ => {}
    }
    snapshot
}
