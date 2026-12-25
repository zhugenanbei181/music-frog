//! The per-business owner readbacks the capture fixture publishes.
//!
//! Each capture scenario exercises one owner branch rather than merely
//! rendering the healthy demo baseline. This module publishes exactly the
//! facts the real owner would have published before the gesture, so the
//! mounted product widget reads the same evidence the live owner publishes.

use crate::capture::CaptureSettings;
use infiltrator_composition::capture_fixtures::demo;
use infiltrator_composition::capture_fixtures::demo_pages::logs_page;
use infiltrator_contract::aggregator::AggregationDraft;
use infiltrator_contract::android_control::{
    VpnOwnerCoreReadback, VpnOwnerLifecycle, VpnOwnerReadiness, VpnOwnerResourceFact,
    VpnOwnerResourceKind, VpnOwnerResourceState, VpnOwnerSnapshot,
};
use infiltrator_contract::capability::{Availability, CapabilityStatus};
use infiltrator_contract::port_conflict::{PortBinding, PortConflict, PortConflictSnapshot};
use infiltrator_contract::profile_document::{DocumentInspection, ProfileDocumentSnapshot};
use infiltrator_contract::profile_editor_read::{ProfileEditorReadSnapshot, ProfileReadStatus};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::vpn::{VpnGeneration, VpnSurfaceObservation};
use infiltrator_domain::profile_source::hash_document_bytes;
use lurker_core_contract::capability::Capability;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::EngineId;
use lurker_core_contract::lifecycle::CoreLifecycle;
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
        _ => {}
    }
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
