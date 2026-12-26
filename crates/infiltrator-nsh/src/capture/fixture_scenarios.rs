//! The per-business owner readbacks the capture fixture publishes.
//!
//! Each capture scenario exercises one owner branch rather than merely
//! rendering the healthy demo baseline. This module publishes exactly the
//! facts the real owner would have published before the gesture, so the
//! mounted product widget reads the same evidence the live owner publishes.

use crate::capture::CaptureSettings;
use crate::route::Route;
use infiltrator_composition::capture_fixtures::demo;
use infiltrator_composition::capture_fixtures::demo_pages::logs_page;
use infiltrator_contract::aggregator::AggregationDraft;
use infiltrator_contract::android_control::{
    VpnOwnerCoreReadback, VpnOwnerLifecycle, VpnOwnerReadiness, VpnOwnerResourceFact,
    VpnOwnerResourceKind, VpnOwnerResourceState, VpnOwnerSnapshot,
};
use infiltrator_contract::capability::{Availability, CapabilityStatus};
use infiltrator_contract::dns_leak::{DnsLeakOperation, DnsLeakReport, DnsLeakStatus};
use infiltrator_contract::lan::LanSecuritySnapshot;
use infiltrator_contract::overview_layout::{OverviewCardKind, OverviewLayoutSnapshot};
use infiltrator_contract::port_conflict::{PortBinding, PortConflict, PortConflictSnapshot};
use infiltrator_contract::privileged_network::{PrivilegedNetworkSnapshot, PrivilegedNetworkState};
use infiltrator_contract::profile_document::{DocumentInspection, ProfileDocumentSnapshot};
use infiltrator_contract::profile_editor_read::{ProfileEditorReadSnapshot, ProfileReadStatus};
use infiltrator_contract::reconnect_mask::{ReconnectMaskSnapshot, ReconnectMaskStatus};
use infiltrator_contract::rule_provider_runtime::{RuleProviderId, RuleProviderRevision};
use infiltrator_contract::rule_provider_snapshot::{
    RuleProviderControllerReference, RuleProviderSnapshot,
};
use infiltrator_contract::snapshot::CoreWatchdogState;
use infiltrator_contract::speedtest::{
    SpeedtestProgress, SpeedtestRounds, SpeedtestRunId, SpeedtestRunState, SpeedtestTarget,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::version::CoreRollbackSnapshot;
use infiltrator_contract::vpn::{VpnGeneration, VpnSurfaceObservation};
use infiltrator_domain::profile_source::hash_document_bytes;
use lurker_core_contract::capability::Capability;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::EngineId;
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::outbound::identity::OutboundId;
use lurker_core_contract::outbound::probe::OutboundProbeBatchScope;
use lurker_core_contract::page::PageData;
use lurker_core_contract::profile_document::{DocumentDiagnosticSnapshot, DocumentValidation};
use lurker_core_contract::profile_document_identity::{
    ProfileDocumentIdentity, ProfileDocumentRevision, ProfileDocumentSourceIdentity,
    ProfileDocumentSourceKind, ProfileFormatId, ProfileId, ProfileSchemaVersion,
    ProfileSidecarRevision, ProfileSourceId, ProfileWorkspaceIdentity,
};
use lurker_core_contract::profile_protection::ProfileWriteProtection;
use lurker_core_contract::session::SessionToken;

/// Publishes the owner readback the named scenario's gesture depends on.
pub(super) fn apply(snapshot: &mut SurfaceSnapshot, settings: &CaptureSettings) {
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
        Some("profiles-diff-viewer") | Some("profiles-snapshot-restore-confirm") => {
            // Both editor gestures open a stored history entry, so the editor
            // must publish the owner's verified history.
            snapshot.profile_editor.snapshot_history = Some(demo::snapshot_history());
            if settings.scenario.name() == Some("profiles-snapshot-restore-confirm") {
                publish_reviewed_workspace(snapshot);
            }
        }
        Some("profiles-aggregator-preview") | Some("profiles-aggregator-wizard") => {
            // Publish an owner preview whose draft matches the wizard's
            // default target so the preview line changes on the real gesture.
            if let Some(page) = snapshot.pages.profiles.data.as_mut() {
                let draft = AggregationDraft {
                    source_profiles: vec!["profile-1".to_owned(), "profile-2".to_owned()],
                    target_name: "Capture Merge".to_owned(),
                    deduplicate: true,
                    deduplicate_names: true,
                    geo_cluster: true,
                    generate_groups: true,
                    availability_precheck: true,
                    ..Default::default()
                };
                let mut report = demo::aggregation_report();
                report.draft = draft;
                page.aggregation = Some(report);
            }
        }
        Some("editor-large-document-window") => {
            publish_large_document(snapshot);
        }
        Some("proxies-group-expanded") => {
            // The business is a group becoming expanded, so the owner has to
            // publish that group collapsed first: the gesture expands it and
            // its members appear.
            collapse_group(snapshot, "AUTO");
        }
        Some("settings-lan-security") => {
            // The LAN security row is only actionable when the owner
            // published the policy it would change, so publish that policy.
            if let Some(page) = snapshot.pages.settings.data.as_mut() {
                page.lan_security = Some(LanSecuritySnapshot::new(
                    1,
                    vec!["192.168.0.0/16".to_owned()],
                    Vec::new(),
                    vec!["127.0.0.1/32".to_owned()],
                    false,
                    0,
                    None,
                ));
            }
        }
        Some("lifecycle-recovery-panel") => {
            // The lifecycle recovery panel is the doctor's bootstrap action
            // offered while the Core is down: the owner publishes the failed
            // lifecycle and the failed watchdog the panel reads, so the
            // bootstrap control is the reachable action.
            publish_failed_lifecycle(snapshot);
        }
        Some("core-version-rollback-confirm") => {
            // The rollback confirm is the version row's own two-step review:
            // the owner publishes the journal it holds, so the rollback
            // control is armed and the confirm names the exact pair.
            publish_rollback_journal(snapshot);
        }
        Some("settings-permission-panel") => {
            // The privileged-network panel offers its run command while the
            // owner publishes the idle transaction, so the panel's action is
            // reachable and its terminal is the owner's readback.
            snapshot.privileged_network = PrivilegedNetworkSnapshot::unsupported(
                1,
                "the host has no privileged network owner",
            );
            snapshot.privileged_network.state = PrivilegedNetworkState::Idle;
        }
        Some("overview-card-reorder") => {
            // The card band is only reorderable while the owner published
            // its order, so publish the owner's own card order.
            snapshot.overview_layout =
                OverviewLayoutSnapshot::new(OverviewCardKind::DEFAULT_ORDER.to_vec());
        }
        Some("overview-reconnect-mask") => {
            // The reconnect mask is the owner's own view of a Core that is
            // restarting: the panel is only drawn while the owner publishes
            // the reconnecting mask and the matching watchdog attempt. The
            // surface's core control is offered while the host publishes the
            // lifecycle capability, so that readback is published too.
            snapshot.capabilities.entries.push(CapabilityStatus {
                capability: Capability::CoreLifecycle,
                availability: Availability::Supported,
            });
            publish_reconnecting_watchdog(snapshot);
        }
        Some("proxies-node-detail-drawer") => {
            // The member detail is a per-member disclosure: the owner
            // publishes the member's own facts (the shared fixture already
            // does), so the toggle discloses those facts and the rows grow.
        }
        Some("rules-tracer-drawer") | Some("rules-override-editor") => {
            // The tracer panel is empty until the owner evaluates the query:
            // the run itself publishes the decision chain and the source it
            // belongs to, and that publication is the change the receipt
            // anchors. Nothing is pre-published here.
        }
        Some("rules-provider-refresh-error") => {
            // The provider refresh is only offered while the owner published
            // a provider inventory, so publish the providers it holds.
            publish_providers(snapshot);
        }
        Some("runtime-telemetry-observation") => {
            // The telemetry row reads the channels the update check
            // observes, so nothing is published yet: the check itself is
            // the publication the receipt anchors.
        }
        Some("speedtest-progress-cancel") => {
            // The speedtest band offers its cancel command only while the
            // owner published a running run, so publish that run.
            publish_running_speedtest(snapshot);
        }
        Some("dns-leak-alert") => {
            // The leak probe is offered only when the owner published a
            // configured source, and no observation exists before the probe
            // runs: the sources are configured, the verdict is not yet drawn.
            let report = demo::dns_leak_report();
            snapshot.dns_leak = DnsLeakReport {
                operation: DnsLeakOperation::Idle,
                status: DnsLeakStatus::Ready,
                sources: report.sources,
                observations: Vec::new(),
            };
        }
        Some("sync-restore-confirm") => {
            // The Sync page's restore review binds to the history the owner
            // published there, so publish the reviewed workspace the editor
            // owns as well.
            publish_reviewed_workspace(snapshot);
        }
        _ => {}
    }

    if settings.route == Route::Dns && settings.scenario.name().is_none() {
        // A route-only frame is the pre-gesture owner state. The shared demo
        // snapshot normally shows the completed DNS report for visual pages,
        // but using that post-probe report as the DNS baseline would make the
        // leak gesture compare equal to its own route-only frame.
        let report = demo::dns_leak_report();
        snapshot.dns_leak = DnsLeakReport {
            operation: DnsLeakOperation::Idle,
            status: DnsLeakStatus::Ready,
            sources: report.sources,
            observations: Vec::new(),
        };
    }
}

/// Publishes the named group as collapsed in the owner's own preferences.
fn collapse_group(snapshot: &mut SurfaceSnapshot, group: &str) {
    let Some(page) = snapshot.outbound_ui_preferences.data.as_mut() else {
        return;
    };
    let Some(engine) = snapshot.core.identity.as_ref().map(|id| id.engine.clone()) else {
        return;
    };
    let Ok(id) = OutboundId::new(engine, group) else {
        return;
    };
    page.collapsed_group_ids = vec![id];
}

/// Publishes the editor workspace the restore review binds to.
///
/// The real owner's CAS revision is the hash of the published document
/// bytes, so the fixture publishes that same coherent pair: the reviewed
/// bytes and the identity whose revision is their hash. A review built from
/// any other revision is rejected by the workbench as bytes that do not
/// match their identities.
fn publish_reviewed_workspace(snapshot: &mut SurfaceSnapshot) {
    let before = "mixed-port: 7890\n";
    let workspace = ProfileWorkspaceIdentity::new(
        ProfileDocumentIdentity::new(
            ProfileId::new("profile-1").expect("valid profile id"),
            EngineId::new("mihomo").expect("valid engine id"),
            ProfileDocumentSourceIdentity::new(
                ProfileDocumentSourceKind::Local,
                ProfileSourceId::new("capture-restore").expect("valid source id"),
            ),
            ProfileDocumentRevision::new(hash_document_bytes(before))
                .expect("hex digest is a valid revision"),
            ProfileFormatId::new("mihomo-yaml").expect("valid format id"),
            ProfileSchemaVersion::new(1).expect("valid schema version"),
        ),
        ProfileSidecarRevision::Absent,
    );
    snapshot.profile_editor.document = Some(ProfileDocumentSnapshot::new(
        workspace.clone(),
        before,
        ProfileWriteProtection::Editable,
    ));
    snapshot.profile_editor.read = ProfileEditorReadSnapshot {
        profile: Some("profile-1".to_owned()),
        observed_workspace_identity: Some(workspace.clone()),
        verified_workspace_identity: Some(workspace),
        document: ProfileReadStatus::Ready,
        ..Default::default()
    };
}

/// Publishes a long document whose first and last lines carry the markers
/// the capture's diagnostic jump proves.
fn publish_large_document(snapshot: &mut SurfaceSnapshot) {
    let mut lines: Vec<String> = (0..2000)
        .map(|index| format!("item-{index}: largewindow"))
        .collect();
    lines[0] = "first: alphamarkerstart".to_owned();
    lines[1999] = "last: omegamarkerend".to_owned();
    let workspace = demo::profile_workspace_identity(ProfileDocumentSourceKind::Local);
    let document = ProfileDocumentSnapshot::new(
        workspace.clone(),
        lines.join("\n"),
        ProfileWriteProtection::Editable,
    )
    .with_inspection(DocumentInspection::Inspected(DocumentValidation::Invalid {
        diagnostics: vec![DocumentDiagnosticSnapshot {
            line: Some(1998),
            column: Some(0),
            message: "unexpected mapping value".to_owned(),
        }],
    }));
    snapshot.profile_editor.document = Some(document);
    snapshot.profile_editor.read = ProfileEditorReadSnapshot {
        profile: Some("profile-1".to_owned()),
        observed_workspace_identity: Some(workspace.clone()),
        verified_workspace_identity: Some(workspace),
        document: ProfileReadStatus::Ready,
        ..Default::default()
    };
}

/// Publishes the Core as failed with the watchdog that observed the
/// failure, so the doctor's bootstrap action is the reachable recovery.
fn publish_failed_lifecycle(snapshot: &mut SurfaceSnapshot) {
    snapshot.core.lifecycle = CoreLifecycle::Failed;
    snapshot.core.failure = Some(Failure::new(
        ErrorCode::Internal,
        "the Core process exited before the watchdog could recover it",
        true,
    ));
    snapshot.core.watchdog.state = CoreWatchdogState::Tripped { attempts: 3 };
    snapshot.core.watchdog.consecutive_failures = 3;
    snapshot.core.watchdog.session_token = snapshot.core.session_token;
}

/// Publishes the rollback journal the version row reviews: the version the
/// Core runs and the exact version a rollback would install.
fn publish_rollback_journal(snapshot: &mut SurfaceSnapshot) {
    let engine = snapshot
        .core
        .identity
        .as_ref()
        .map(|identity| identity.engine.clone())
        .or_else(|| Some(EngineId::new("mihomo").expect("valid engine id")));
    let Some(engine) = engine else {
        return;
    };
    snapshot.versions.engine_id = engine.clone();
    snapshot.versions.rollback = CoreRollbackSnapshot {
        engine_id: engine,
        current: Some("v1.19.18".to_owned()),
        target: Some("v1.19.17".to_owned()),
        history: vec!["v1.19.17".to_owned()],
    };
}

/// Publishes the reconnecting mask and the watchdog attempt it names, so the
/// Overview draws the mask the owner published.
fn publish_reconnecting_watchdog(snapshot: &mut SurfaceSnapshot) {
    // The mask belongs to one Core session: the watchdog reports the session
    // it is restarting, so the owner publishes a valid session token and the
    // watchdog that names it.
    let session = snapshot
        .core
        .session_token
        .filter(|session| session.is_valid())
        .unwrap_or_else(|| SessionToken::new(1));
    snapshot.core.session_token = Some(session);
    snapshot.core.lifecycle = CoreLifecycle::Failed;
    snapshot.core.watchdog.state = CoreWatchdogState::Restarting { attempt: 2 };
    snapshot.core.watchdog.session_token = Some(session);
    snapshot.reconnect_mask = ReconnectMaskSnapshot {
        status: ReconnectMaskStatus::Reconnecting,
        reloading: true,
        message: Some("the Core is restarting".to_owned()),
        preserves_last_frame: true,
        attempt: Some(2),
        retry_in_ms: Some(0),
    };
}

/// Publishes the provider inventory the refresh action reviews.
fn publish_providers(snapshot: &mut SurfaceSnapshot) {
    let Some(page) = snapshot.pages.rules.data.as_mut() else {
        return;
    };
    let Some(engine) = snapshot.core.identity.as_ref().map(|id| id.engine.clone()) else {
        return;
    };
    let Ok(id) = RuleProviderId::new(engine, "geosite-cn") else {
        return;
    };
    page.providers = vec![RuleProviderSnapshot {
        name: "geosite-cn".to_owned(),
        provider_type: "http".to_owned(),
        rule_count: 42,
        behavior: "domain".to_owned(),
        vehicle_type: "yaml".to_owned(),
        updated_at: "2026-12-20 08:00:00".to_owned(),
        controller: Some(RuleProviderControllerReference {
            id,
            inventory_revision: RuleProviderRevision::initial(),
        }),
        source_url: Some("https://example.com/geosite-cn.yaml".to_owned()),
        refresh_interval_secs: Some(3600),
        cache_fingerprint: None,
    }];
}

/// Publishes the running speedtest run the cancel command reviews.
fn publish_running_speedtest(snapshot: &mut SurfaceSnapshot) {
    let Some(scope) = snapshot.core.scope() else {
        return;
    };
    let Some(inventory) = snapshot.outbound_inventory.data.as_ref() else {
        return;
    };
    let Ok(target) = SpeedtestTarget::new(
        scope,
        inventory.revision(),
        OutboundProbeBatchScope::All,
        SpeedtestRounds::DEFAULT,
    ) else {
        return;
    };
    let Ok(run_id) = SpeedtestRunId::new(1) else {
        return;
    };
    snapshot.speedtest.state = SpeedtestRunState::Probing {
        run_id,
        target,
        progress: SpeedtestProgress {
            completed_targets: 1,
            total_targets: 5,
        },
    };
    snapshot.speedtest.revision = 1;
}
