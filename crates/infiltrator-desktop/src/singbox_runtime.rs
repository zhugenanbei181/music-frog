//! Desktop-owned sing-box lifecycle composition.

use crate::core_owner_runtime::ControllerAddress;
use crate::core_owner_runtime::{DesktopCoreOwnerRuntime, DesktopCoreOwnerRuntimeInputs};
use crate::host::DesktopHostCapabilities;
use infiltrator_application::command_application::CommandApplication;
use infiltrator_application::connection_application::ConnectionApplication;
use infiltrator_application::controller_endpoint_application::ControllerEndpointApplication;
use infiltrator_application::core_application::CoreApplication;
use infiltrator_application::core_capability_application::CoreCapabilityApplication;
use infiltrator_application::outbound_application::OutboundApplication;
use infiltrator_application::outbound_application::preferences::OutboundUiPreferencesApplication;
use infiltrator_application::overview_layout_application::OverviewLayoutApplication;
use infiltrator_application::profile_application::ProfileApplication;
use infiltrator_composition::active_profile_backend::{
    ActiveProfileBackendSelector, ActiveProfileSelectionPreflight, PreviousCoreOwner,
    SelectedActiveProfileBackend,
};
use infiltrator_composition::singbox_engine_backend_provider::SingBoxEngineBackendProvider;
use infiltrator_contract::controller_policy::ControllerEndpointState;
use infiltrator_contract::core_capabilities::EngineBinaryTarget;
use infiltrator_contract::version::CoreArtifactVerification;
use infiltrator_ports::active_profile_reference_store::ActiveProfileReferenceStore;
use infiltrator_ports::connection::ConnectionPort;
use infiltrator_ports::core_binary_selection::{CoreBinarySelection, CoreBinarySelectionSource};
use infiltrator_ports::core_lifecycle::CoreLifecyclePort;
use infiltrator_ports::engine_backend::ProductEngineBackendPorts;
use infiltrator_ports::profile_store::ProfileStore;
use lurker_core_contract::capability::Capability;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreInstanceId, EngineId};
use lurker_core_ports::core_scope::CoreScopeSource;
use lurker_core_ports::engine_backend::EngineBackendProvider;
use lurker_core_ports::error::PortError;
use lurker_core_ports::outbound::OutboundPort;
use lurker_core_ports::routing_intent::RoutingIntentPort;
use lurker_engine_runtime::registry::EngineBackendProviderRegistry;
use singbox_api::connection::SingBoxConnectionPort;
use singbox_api::controller_endpoint::{SingBoxControllerEndpointSource, SingBoxControllerPolicy};
use singbox_api::engine_id;
use singbox_driver::api::clash_api::SingBoxClashApiClient;
use singbox_driver::api::controller_configuration::SingBoxControllerConfiguration;
use singbox_driver::api::http::{ReqwestSingBoxClashHttpPort, SingBoxClashHttpPort};
use singbox_driver::process::command::{SingBoxCommandPort, TokioSingBoxCommandPort};
use std::path::PathBuf;
use std::process;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) struct SingBoxRuntime;

/// Build the minimal Desktop command owner for a core that has no product
/// services yet. Only the shared Core capability gate, the outbound adapter,
/// routing-intent observer and connection owner are attached; every other
/// command stays typed `Unsupported` because no owner is present.
pub(crate) fn desktop_core_command_application(
    core_capabilities: CoreCapabilityApplication,
    outbound_port: Arc<dyn OutboundPort>,
    outbound_ui_preferences: OutboundUiPreferencesApplication,
    overview_layout: OverviewLayoutApplication,
    routing_intent_port: Arc<dyn RoutingIntentPort>,
    connections: Option<ConnectionApplication>,
    controller_endpoint: Option<ControllerEndpointApplication>,
) -> CommandApplication {
    let command = CommandApplication::new()
        .with_core_capabilities(core_capabilities)
        .with_outbound(OutboundApplication::new(outbound_port))
        .with_outbound_ui_preferences(outbound_ui_preferences)
        .with_overview_layout(overview_layout)
        .with_routing_intent_port(routing_intent_port)
        .with_host_capabilities(Arc::new(DesktopHostCapabilities));
    let command = match connections {
        Some(connections) => command.with_connections(connections),
        None => command,
    };
    match controller_endpoint {
        Some(controller) => command.with_controller_endpoint(controller),
        None => command,
    }
}

impl SingBoxRuntime {
    pub(crate) async fn prepare(
        selection: CoreBinarySelection,
        reference_store: Arc<dyn ActiveProfileReferenceStore>,
        profile_store: Arc<dyn ProfileStore>,
        config_path: PathBuf,
        preflight: ActiveProfileSelectionPreflight,
    ) -> anyhow::Result<DesktopCoreOwnerRuntime> {
        let command: Arc<dyn SingBoxCommandPort> = Arc::new(TokioSingBoxCommandPort);
        let http: Arc<dyn SingBoxClashHttpPort> = Arc::new(ReqwestSingBoxClashHttpPort);
        Self::prepare_with_ports(
            selection,
            reference_store,
            profile_store,
            config_path,
            preflight,
            command,
            http,
        )
        .await
    }

    async fn prepare_with_ports(
        selection: CoreBinarySelection,
        reference_store: Arc<dyn ActiveProfileReferenceStore>,
        profile_store: Arc<dyn ProfileStore>,
        config_path: PathBuf,
        preflight: ActiveProfileSelectionPreflight,
        command: Arc<dyn SingBoxCommandPort>,
        http: Arc<dyn SingBoxClashHttpPort>,
    ) -> anyhow::Result<DesktopCoreOwnerRuntime> {
        let engine_id = engine_id();
        validate_selection(&selection, &engine_id)?;
        if preflight.reference.engine_id != engine_id || profile_store.engine_id() != engine_id {
            return Err(anyhow::Error::new(PortError::unsupported(
                Capability::CoreLifecycle,
                "sing-box runtime inputs do not share the selected engine identity",
            )));
        }

        let workspace = profile_store
            .load_workspace(&preflight.reference.profile_id)
            .await?;
        if workspace.document != preflight.document {
            return Err(anyhow::Error::new(PortError::Rejected(Failure::new(
                ErrorCode::NotReady,
                "sing-box profile changed after product preflight",
                true,
            ))));
        }
        let controller_policy =
            SingBoxControllerPolicy::from_profile_json(&workspace.document.raw_bytes)
                .map_err(|state| anyhow::Error::new(unsupported_controller_error(state)))?;
        let controller = controller_policy.configuration().clone();
        let capability_provider = preflight.capability_provider();
        DesktopCoreOwnerRuntime::validate_engine_start_capability(
            &capability_provider,
            &selection,
            &engine_id,
        )?;
        let provider = Arc::new(SingBoxEngineBackendProvider::new(
            selection.binary_path.clone(),
            config_path,
            desktop_singbox_instance_id()?,
            controller.clone(),
            command,
            Arc::clone(&http),
        )?);
        let registry_provider: Arc<dyn EngineBackendProvider<ProductEngineBackendPorts>> =
            provider.clone();
        let registry = Arc::new(EngineBackendProviderRegistry::new([registry_provider])?);
        let selected = ActiveProfileBackendSelector::new(
            reference_store,
            [Arc::clone(&profile_store)],
            registry,
            capability_provider,
        )
        .select_backend_from_preflight(preflight, &PreviousCoreOwner::Unowned)
        .await?;
        Self::compose_selected_with_http(
            selection,
            profile_store,
            controller,
            provider,
            selected,
            http,
        )
        .await
    }

    pub(crate) async fn compose_selected(
        selection: CoreBinarySelection,
        profile_store: Arc<dyn ProfileStore>,
        controller: SingBoxControllerConfiguration,
        provider: Arc<SingBoxEngineBackendProvider>,
        selected: SelectedActiveProfileBackend,
    ) -> anyhow::Result<DesktopCoreOwnerRuntime> {
        Self::compose_selected_with_http(
            selection,
            profile_store,
            controller,
            provider,
            selected,
            Arc::new(ReqwestSingBoxClashHttpPort),
        )
        .await
    }

    async fn compose_selected_with_http(
        selection: CoreBinarySelection,
        profile_store: Arc<dyn ProfileStore>,
        controller: SingBoxControllerConfiguration,
        provider: Arc<SingBoxEngineBackendProvider>,
        selected: SelectedActiveProfileBackend,
        http: Arc<dyn SingBoxClashHttpPort>,
    ) -> anyhow::Result<DesktopCoreOwnerRuntime> {
        if let Err(error) = validate_selection(&selection, &engine_id()) {
            let abort_error = selected.abort_before_core_application().await.err();
            return Err(close_candidate_error(error, abort_error));
        }
        if profile_store.engine_id() != engine_id()
            || selected.reference.engine_id != engine_id()
            || selected.document.identity.engine_id != engine_id()
        {
            let error = PortError::unsupported(
                Capability::CoreLifecycle,
                "selected sing-box runtime inputs do not share one engine identity",
            );
            let abort_error = selected.abort_before_core_application().await.err();
            return Err(close_candidate_error(error, abort_error));
        }
        let capability_provider = selected.capability_provider();
        if let Err(error) = DesktopCoreOwnerRuntime::validate_engine_start_capability(
            &capability_provider,
            &selection,
            &engine_id(),
        ) {
            let abort_error = selected.abort_before_core_application().await.err();
            return Err(close_candidate_error(error, abort_error));
        }
        let connections_supported = match DesktopCoreOwnerRuntime::supports_connections(
            &capability_provider,
            &selection,
            &engine_id(),
        ) {
            Ok(supported) => supported,
            Err(error) => {
                let abort_error = selected.abort_before_core_application().await.err();
                return Err(close_candidate_error(error, abort_error));
            }
        };
        let backend = selected.backend.clone();
        let application_runtime = match infiltrator_composition::tokio_application_runtime() {
            Ok(runtime) => runtime,
            Err(error) => {
                selected
                    .abort_before_core_application()
                    .await
                    .map_err(anyhow::Error::new)?;
                return Err(anyhow::Error::msg(error));
            }
        };
        let application = Arc::new(CoreApplication::new(
            backend.process(),
            backend.readiness(),
            application_runtime,
        ));

        if let Err(failure) = selected.install_core_capabilities(application.as_ref()) {
            let error = PortError::Rejected(failure);
            let discard_error = selected
                .discard_application_candidate(application.as_ref())
                .await
                .err();
            return Err(close_candidate_error(error, discard_error));
        }
        let profiles = ProfileApplication::new(Arc::clone(&profile_store))
            .with_document_codec(backend.configuration());
        let binding = bind_core(
            application.as_ref(),
            &provider,
            &backend,
            Arc::clone(&profile_store),
        );
        if let Err(error) = binding {
            let discard_error = selected
                .discard_application_candidate(application.as_ref())
                .await
                .err();
            return Err(close_candidate_error(error, discard_error));
        }
        let outbound_port = match backend.core_operations().outbound() {
            Ok(port) => port,
            Err(error) => {
                let discard_error = selected
                    .discard_application_candidate(application.as_ref())
                    .await
                    .err();
                return Err(close_candidate_error(error, discard_error));
            }
        };
        let routing_intent_port: Arc<dyn RoutingIntentPort> =
            match backend.core_operations().routing_intent() {
                Ok(port) => port,
                Err(error) => {
                    let discard_error = selected
                        .discard_application_candidate(application.as_ref())
                        .await
                        .err();
                    return Err(close_candidate_error(error, discard_error));
                }
            };
        if let Err(failure) = application.install_outbound_port(Arc::clone(&outbound_port)) {
            let discard_error = selected
                .discard_application_candidate(application.as_ref())
                .await
                .err();
            return Err(close_candidate_error(
                PortError::Rejected(failure),
                discard_error,
            ));
        }
        let connection_scope_source: Arc<dyn CoreScopeSource> =
            Arc::new(application.as_ref().clone());
        let connection_api = match SingBoxClashApiClient::new(controller.clone(), http) {
            Ok(api) => api,
            Err(error) => {
                let discard_error = selected
                    .discard_application_candidate(application.as_ref())
                    .await
                    .err();
                return Err(close_candidate_error(error, discard_error));
            }
        };
        let connection_port: Option<Arc<dyn ConnectionPort>> = connections_supported.then(|| {
            Arc::new(SingBoxConnectionPort::new(
                connection_api,
                Arc::clone(&connection_scope_source),
            )) as Arc<dyn ConnectionPort>
        });
        let connections = connection_port.as_ref().map(|port| {
            ConnectionApplication::new(Arc::clone(&connection_scope_source), Arc::clone(port))
        });
        let controller_source = Arc::new(SingBoxControllerEndpointSource::new(Arc::clone(
            &profile_store,
        )));
        let controller_endpoint = ControllerEndpointApplication::new(controller_source.clone())
            .with_writer(controller_source);
        if let Err(error) = selected
            .install_owner_binding_for_application(application.as_ref())
            .await
        {
            return Err(anyhow::Error::new(error));
        }
        let commands = desktop_core_command_application(
            CoreCapabilityApplication::new(Arc::clone(&capability_provider)),
            outbound_port,
            application.outbound_ui_preferences_application(),
            application.overview_layout_application(),
            Arc::clone(&routing_intent_port),
            connections,
            Some(controller_endpoint.clone()),
        );
        application.install_command_handler(Arc::new(commands));

        let configuration_transaction = backend.configuration_transaction();
        Ok(DesktopCoreOwnerRuntime::from_bound_application(
            DesktopCoreOwnerRuntimeInputs {
                application,
                binary_path: selection.binary_path,
                controller_url: ControllerAddress::Configured(controller.endpoint()),
                profiles,
                configuration_transaction,
                routing_intent_port: Some(routing_intent_port),
                routing_intent_write_supported: false,
                connection_port,
                controller_endpoint: Some(controller_endpoint),
            },
        ))
    }
}

fn bind_core(
    application: &CoreApplication,
    provider: &SingBoxEngineBackendProvider,
    backend: &ProductEngineBackendPorts,
    profile_store: Arc<dyn ProfileStore>,
) -> Result<(), PortError> {
    let owner_scope: Arc<dyn CoreScopeSource> = Arc::new(application.clone());
    provider.bind_core_owner_scope(backend, owner_scope)?;
    let lifecycle: Arc<dyn CoreLifecyclePort> = Arc::new(application.clone());
    provider.bind_profile_configuration_transaction(backend, profile_store, lifecycle)
}

fn close_candidate_error(error: PortError, discard_error: Option<PortError>) -> anyhow::Error {
    match discard_error {
        None => anyhow::Error::new(error),
        Some(discard_error) => anyhow::Error::new(PortError::Rejected(Failure::new(
            ErrorCode::InvalidState,
            format!("{error}; discarding the unstarted sing-box candidate failed: {discard_error}"),
            true,
        ))),
    }
}

fn unsupported_controller_error(state: ControllerEndpointState) -> PortError {
    match state {
        ControllerEndpointState::Unsupported { reason } => {
            PortError::unsupported(Capability::CoreLifecycle, reason)
        }
        other => PortError::Rejected(Failure::new(
            ErrorCode::InvalidState,
            format!("unexpected sing-box controller state: {other:?}"),
            true,
        )),
    }
}

pub(crate) fn validate_selection(
    selection: &CoreBinarySelection,
    engine_id: &EngineId,
) -> Result<(), PortError> {
    selection.validate_for(engine_id, EngineBinaryTarget::current())?;
    if !matches!(selection.source, CoreBinarySelectionSource::ManagedVersion) {
        return Err(PortError::unsupported(
            Capability::CoreLifecycle,
            "sing-box desktop runtime requires an explicitly managed binary",
        ));
    }
    match &selection.verification {
        CoreArtifactVerification::Verified {
            engine_id: verified_engine,
            version,
        } if verified_engine == engine_id && version == selection.version.raw() => Ok(()),
        _ => Err(PortError::unsupported(
            Capability::CoreLifecycle,
            "sing-box binary selection lacks matching managed artifact verification",
        )),
    }
}

pub(crate) fn desktop_singbox_instance_id() -> Result<CoreInstanceId, PortError> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| PortError::Failed("system clock predates the Unix epoch".to_owned()))?
        .as_nanos();
    CoreInstanceId::new(format!("desktop-sing-box-{}-{timestamp}", process::id()))
        .map_err(|error| PortError::Failed(error.to_string()))
}

#[cfg(test)]
#[path = "singbox_runtime_tests.rs"]
mod tests;
