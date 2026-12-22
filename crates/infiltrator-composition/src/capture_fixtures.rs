//! Application-specific deterministic capture assembly.
pub mod demo;
pub mod demo_baseline;
pub mod demo_pages;
pub mod outbound;

use infiltrator_application::connection_rate_application::connections_page_snapshot;
use infiltrator_application::core_application::CoreApplication;
use infiltrator_application::log_application::{
    LogBindingIntent, LogBindingOutcome, LogIngestOutcome,
};
use infiltrator_application::rule_list_application::document_snapshot;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::core_identity::CoreCommandRequest;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::logs::LogSession;
use infiltrator_contract::public_ip::PublicIpProbeSnapshot;
use infiltrator_contract::rule_document::RuleDefinition;
use infiltrator_contract::rule_document::RuleDocumentSnapshot;
use infiltrator_contract::shell_sidebar_preference::SidebarExpansionPreference;
use infiltrator_contract::surface::SurfaceKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_ports::runtime_stream::RuntimeStreamEvent;
use infiltrator_presentation::shell_readout_fold::ShellReadoutProjection;
use infiltrator_test_support::connection_grouping_fixtures::grouping_snapshot;
use infiltrator_test_support::log_capture_fixtures::LOG_RECORDS;
use infiltrator_test_support::profile_document_codec_fixtures::ProfileDocumentCodecCapture;
use infiltrator_test_support::rule_list_fixtures::list_workspace;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::outbound::preferences::OutboundLayout;
use lurker_core_contract::page::{PageData, SurfaceOrigin};
use lurker_core_ports::error::PortError;
use lurker_core_ports::profile_document_codec::{
    ProfileDocumentCaret, ProfileDocumentCodecPort, ProfileDocumentSnippetOutcome,
};
use std::env::{VarError, var};

/// Splice one shared snippet through the real Mihomo YAML codec for the
/// deterministic capture owner. Pure: the capture host never touches a
/// profile store or a running Core.
pub fn insert_profile_snippet(
    content: &str,
    snippet_id: &str,
    line: usize,
    column: usize,
) -> Result<ProfileDocumentSnippetOutcome, PortError> {
    ProfileDocumentCodecCapture::with_snippets().insert_snippet(
        content,
        snippet_id,
        ProfileDocumentCaret { line, column },
    )
}

/// Apply a capture-only owner preference. Absence preserves the surface's
/// original demo layout; an invalid request must not produce a mislabeled frame.
pub fn outbound_layout(default: OutboundLayout) -> OutboundLayout {
    match var("INFILTRATOR_CAPTURE_OUTBOUND_LAYOUT").as_deref() {
        Err(VarError::NotPresent) => default,
        Ok("grid") => OutboundLayout::Grid,
        Ok("compact-list") => OutboundLayout::CompactList,
        _ => panic!("INFILTRATOR_CAPTURE_OUTBOUND_LAYOUT must be grid or compact-list"),
    }
}

pub fn grouping_surface(mut surface: SurfaceSnapshot) -> SurfaceSnapshot {
    let connections = grouping_snapshot();
    let page = connections_page_snapshot(&connections, &Default::default());
    surface.origin = SurfaceOrigin::Demo;
    surface.failure = None;
    surface.core.failure = None;
    surface.core.lifecycle = CoreLifecycle::Running;
    surface.revision += 1;
    surface.core.revision += 1;
    surface.core.active_connections = page.total_connections as u32;
    if let Some(overview) = surface.pages.overview.data.as_mut() {
        overview.active_connections = surface.core.active_connections;
    }
    surface.pages.connections = PageData::ready(page);
    surface.shell_readout = ShellReadoutProjection::default().project(&surface);
    surface
}

pub fn list_document(rules: Vec<RuleDefinition>) -> RuleDocumentSnapshot {
    let workspace = list_workspace(rules);
    document_snapshot(&workspace)
}

pub async fn populate_logs(core: &CoreApplication) -> Result<(), Failure> {
    let scope = core.snapshot().scope().ok_or_else(|| {
        Failure::new(
            ErrorCode::InvalidState,
            "isolated log controller has no owner scope",
            false,
        )
    })?;
    core.execute_scoped(CoreCommandRequest {
        scope,
        intent: CommandIntent::StartCore,
    })
    .await
    .result
    .into_unit()?;
    let snapshot = core.snapshot();
    let scope = snapshot
        .scope()
        .and_then(LogSession::from_core_scope)
        .ok_or_else(|| {
            Failure::new(
                ErrorCode::InvalidState,
                "isolated log controller has no identity-bound session",
                false,
            )
        })?;
    let logs = core.log_application();
    if logs.bind(LogBindingIntent::Bind(scope.clone())) == LogBindingOutcome::RejectedByCoreOwner {
        return Err(Failure::new(
            ErrorCode::InvalidState,
            "isolated log owner rejected fixture binding",
            false,
        ));
    }
    if logs.ingest(scope.clone(), RuntimeStreamEvent::Connected)
        == LogIngestOutcome::RejectedForeignSession
    {
        return Err(Failure::new(
            ErrorCode::InvalidState,
            "isolated log owner rejected fixture observation",
            false,
        ));
    }
    for record in LOG_RECORDS {
        if logs.ingest(scope.clone(), RuntimeStreamEvent::Item(record.into()))
            == LogIngestOutcome::RejectedForeignSession
        {
            return Err(Failure::new(
                ErrorCode::InvalidState,
                "isolated log session changed",
                false,
            ));
        }
    }
    Ok(())
}

pub fn append_follow_records(core: &CoreApplication) -> Result<(), Failure> {
    let snapshot = core.snapshot();
    let scope = LogSession::from_core_scope(
        snapshot
            .scope()
            .ok_or_else(|| Failure::new(ErrorCode::NotReady, "no isolated log session", false))?,
    )
    .ok_or_else(|| Failure::new(ErrorCode::NotReady, "no isolated log session", false))?;
    for index in 4..=35 {
        if core.log_application().ingest(
            scope.clone(),
            RuntimeStreamEvent::Item(format!(
                "INFO[12:01:{index:02}] continued controller record {index}"
            )),
        ) == LogIngestOutcome::RejectedForeignSession
        {
            return Err(Failure::new(
                ErrorCode::InvalidState,
                "isolated log session changed",
                false,
            ));
        }
    }
    Ok(())
}

/// Build the deterministic parity snapshot shared by the Slint demo host and
/// the NSH native capture host. The surface kind remains the caller's product
/// identity; every business fact is identical across surfaces.
pub fn demo_snapshot(
    surface: SurfaceKind,
    skin: &str,
    sidebar_expansion: SidebarExpansionPreference,
    language: LanguagePreference,
    public_ip: PublicIpProbeSnapshot,
) -> SurfaceSnapshot {
    use infiltrator_contract::surface::HostKind;
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::page::PageData;

    let mut snapshot = SurfaceSnapshot::unavailable(
        surface,
        HostKind::Desktop,
        Failure::unsupported("demo snapshot provides explicit fixtures"),
    );
    demo_baseline::apply_runtime_baseline(&mut snapshot);

    let theme_str = demo_baseline::demo_theme_str(skin);
    demo_baseline::apply_theme_readback(&mut snapshot, theme_str);

    snapshot.pages.settings = PageData::ready(demo_pages::settings_page(
        theme_str,
        sidebar_expansion,
        language,
    ));
    snapshot.language_settings.preference = Some(language);
    snapshot.pages.profiles = PageData::ready(demo_pages::profiles_page());
    demo_baseline::apply_workbench_read_models(&mut snapshot, public_ip);
    snapshot.pages.connections = PageData::ready(demo_pages::connections_page());
    snapshot.pages.rules = PageData::ready(demo_pages::rules_page());
    snapshot.pages.logs = PageData::ready(demo_pages::logs_page());
    snapshot.pages.overview = PageData::ready(demo_pages::overview_page());

    snapshot
}

#[cfg(test)]
mod tests {
    use super::demo_snapshot;
    use super::outbound::demo_core_scope;
    use infiltrator_contract::core_capabilities::{
        CapabilityAccess, ConnectionOperation, CoreCapabilityStatus, CoreOperation,
        OutboundOperation,
    };
    use infiltrator_contract::language::LanguagePreference;
    use infiltrator_contract::public_ip::PublicIpProbeSnapshot;
    use infiltrator_contract::shell_sidebar_preference::SidebarExpansionPreference;
    use infiltrator_contract::surface::SurfaceKind;
    use lurker_core_contract::page::PageStatus;

    #[test]
    fn demo_snapshot_publishes_valid_capability_readback_for_business_controls() {
        let snapshot = demo_snapshot(
            SurfaceKind::NshDesktop,
            "forest",
            SidebarExpansionPreference::Expanded,
            LanguagePreference::English,
            PublicIpProbeSnapshot::demo_fixture(),
        );
        snapshot
            .validate_core_capability_scope_binding()
            .expect("demo capability evidence belongs to the demo Core scope");
        let matrix = snapshot
            .core_capability_snapshot
            .data
            .as_ref()
            .expect("demo snapshot publishes a capability matrix");
        assert_eq!(
            matrix.scope.engine_id,
            snapshot.core.identity.as_ref().unwrap().engine
        );
        assert_eq!(
            matrix.scope.core_version,
            snapshot.core.identity.as_ref().unwrap().version
        );
        for operation in [
            CoreOperation::Connection(ConnectionOperation::Close),
            CoreOperation::Outbound(OutboundOperation::Probe),
        ] {
            let resolution = matrix
                .resolution(operation)
                .expect("operation is registered");
            assert!(
                matches!(
                    resolution.status,
                    CoreCapabilityStatus::Available {
                        access: CapabilityAccess::Supported,
                        ..
                    }
                ),
                "{operation:?} should be available in the demo fixture"
            );
        }
    }

    #[test]
    fn demo_snapshot_keeps_core_and_outbound_scopes_generation_consistent() {
        let snapshot = demo_snapshot(
            SurfaceKind::NshDesktop,
            "forest",
            SidebarExpansionPreference::Expanded,
            LanguagePreference::English,
            PublicIpProbeSnapshot::demo_fixture(),
        );
        let expected_scope = demo_core_scope();
        let scope = snapshot
            .core
            .scope()
            .expect("demo snapshot publishes Core scope");
        assert_eq!(scope, expected_scope);
        assert_eq!(scope.generation, expected_scope.generation);

        let inventory = snapshot
            .outbound_inventory
            .data
            .as_ref()
            .expect("demo snapshot publishes outbound inventory");
        assert_eq!(inventory.scope(), &scope);
        assert_eq!(inventory.scope().generation, scope.generation);

        let details = snapshot
            .outbound_details
            .data
            .as_ref()
            .expect("demo snapshot publishes outbound details");
        assert_eq!(details.scope(), &scope);
        assert_eq!(details.scope().generation, scope.generation);

        let preferences = snapshot
            .outbound_ui_preferences
            .data
            .as_ref()
            .expect("demo snapshot publishes outbound preferences");
        assert_eq!(preferences.scope(), &scope);
        assert_eq!(preferences.scope().generation, scope.generation);
    }

    #[test]
    fn demo_snapshot_publishes_available_probe_settings_for_probe_controls() {
        use infiltrator_contract::runtime_settings::{
            RuntimeProbeSettings, RuntimeProbeSettingsState,
        };

        let snapshot = demo_snapshot(
            SurfaceKind::NshDesktop,
            "forest",
            SidebarExpansionPreference::Expanded,
            LanguagePreference::English,
            PublicIpProbeSnapshot::demo_fixture(),
        );
        assert!(matches!(
            snapshot.probe_settings,
            RuntimeProbeSettingsState::Available { ref settings }
                if settings == &RuntimeProbeSettings::default()
        ));
    }

    #[test]
    fn demo_snapshot_publishes_ready_protocol_studio_for_protocol_dialogs() {
        let snapshot = demo_snapshot(
            SurfaceKind::NshDesktop,
            "forest",
            SidebarExpansionPreference::Expanded,
            LanguagePreference::English,
            PublicIpProbeSnapshot::demo_fixture(),
        );
        assert!(matches!(snapshot.protocol_studio.status, PageStatus::Ready));
        assert!(snapshot.protocol_studio.data.is_some());
    }

    #[test]
    fn demo_connections_publish_endpoints_as_the_product_projection_does() {
        use infiltrator_domain::connection_view::display_endpoint;

        let snapshot = demo_snapshot(
            SurfaceKind::NshDesktop,
            "forest",
            SidebarExpansionPreference::Expanded,
            LanguagePreference::English,
            PublicIpProbeSnapshot::demo_fixture(),
        );
        let connections = snapshot
            .pages
            .connections
            .data
            .as_ref()
            .expect("demo snapshot publishes connections")
            .connections
            .as_slice();
        assert!(!connections.is_empty());
        for connection in connections {
            assert_eq!(
                connection.host,
                display_endpoint(&connection.destination_host, &connection.destination_port),
                "the displayed host must include the published port"
            );
        }
    }
}
