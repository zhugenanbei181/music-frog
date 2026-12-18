//! Compose the immutable Concord document under the shared desktop owner.
//! Both first startup and a fenced owner switch converge on the same binding.

use crate::composition::DesktopProductBackend;
use crate::core_owner_runtime::{
    ControllerAddress, DesktopCoreOwnerRuntime, DesktopCoreOwnerRuntimeInputs,
};
use crate::host::DesktopHostCapabilities;
use infiltrator_application::command_application::CommandApplication;
use infiltrator_application::core_application::CoreApplication;
use infiltrator_application::core_capability_application::CoreCapabilityApplication;
use infiltrator_application::outbound_application::OutboundApplication;
use infiltrator_application::profile_application::ProfileApplication;
use infiltrator_composition::active_profile_backend::{
    ActiveProfileBackendSelector, ActiveProfileSelectionPreflight, PreviousCoreOwner,
    SelectedActiveProfileBackend,
};
use infiltrator_composition::concord::ConcordEngineBackendProvider;
use infiltrator_composition::concord::binary::ConcordBinary;
use infiltrator_contract::surface::SurfaceKind;
use infiltrator_ports::active_profile_reference_store::ActiveProfileReferenceStore;
use infiltrator_ports::core_binary_selection::CoreBinarySelection;
use infiltrator_ports::engine_backend::ProductEngineBackendPorts;
use infiltrator_ports::profile_store::ProfileStore;
use lurker_core_contract::identity::EngineId;
use lurker_core_ports::core_scope::{CoreScopeObservation, CoreScopeSource};
use lurker_core_ports::engine_backend::{EngineBackendProvider, EngineOperationPorts};
use lurker_core_ports::error::PortError;
use lurker_core_ports::routing_intent::RoutingIntentPort;
use lurker_engine_runtime::registry::EngineBackendProviderRegistry;
use std::sync::{Arc, Weak};
use std::time::Duration;

pub(crate) struct ConcordRuntime;

impl ConcordRuntime {
    pub(crate) async fn prepare(
        selection: CoreBinarySelection,
        reference_store: Arc<dyn ActiveProfileReferenceStore>,
        profile_store: Arc<dyn ProfileStore>,
        preflight: ActiveProfileSelectionPreflight,
        surface: SurfaceKind,
    ) -> anyhow::Result<DesktopProductBackend> {
        let capabilities = preflight.capability_provider();
        DesktopCoreOwnerRuntime::validate_engine_start_capability(
            &capabilities,
            &selection,
            &EngineId::concord(),
        )?;
        let provider: Arc<dyn EngineBackendProvider<ProductEngineBackendPorts>> = Arc::new(
            ConcordEngineBackendProvider::prepare(
                &selection,
                profile_store.as_ref(),
                &preflight.document,
            )
            .await?,
        );
        let selector = ActiveProfileBackendSelector::new(
            reference_store,
            [profile_store.clone()],
            Arc::new(EngineBackendProviderRegistry::new([provider])?),
            capabilities,
        );
        let selected = selector
            .select_backend_from_preflight(preflight, &PreviousCoreOwner::Unowned)
            .await?;
        Self::compose_selected(selection, profile_store, selected, surface).await
    }

    pub(crate) async fn compose_selected(
        selection: CoreBinarySelection,
        profile_store: Arc<dyn ProfileStore>,
        selected: SelectedActiveProfileBackend,
        surface: SurfaceKind,
    ) -> anyhow::Result<DesktopProductBackend> {
        let backend = selected.backend.clone();
        let build = || -> anyhow::Result<Arc<CoreApplication>> {
            ConcordBinary::validate_selection(&selection)?;
            let engine = EngineId::concord();
            if profile_store.engine_id() != engine
                || selected.reference.engine_id != engine
                || selected.document.identity.engine_id != engine
                || backend.engine_id() != &engine
            {
                anyhow::bail!("Concord owner, profile and registry must share an engine");
            }
            DesktopCoreOwnerRuntime::validate_engine_start_capability(
                &selected.capability_provider(),
                &selection,
                &engine,
            )?;
            Ok(Arc::new(CoreApplication::new(
                backend.process(),
                backend.readiness(),
                infiltrator_composition::tokio_application_runtime().map_err(anyhow::Error::msg)?,
            )))
        };
        let application = match build() {
            Ok(application) => application,
            Err(error) => {
                selected.abort_before_core_application().await?;
                return Err(error);
            }
        };
        let routing_intent_port = match bind_operations(&selected, &application) {
            Ok(routing) => routing,
            Err(error) => {
                selected
                    .discard_application_candidate(application.as_ref())
                    .await?;
                return Err(error.into());
            }
        };
        selected
            .install_owner_binding_for_application(application.as_ref())
            .await?;
        let profiles =
            ProfileApplication::new(profile_store).with_document_codec(backend.configuration());
        let runtime = Arc::new(DesktopCoreOwnerRuntime::from_bound_application(
            DesktopCoreOwnerRuntimeInputs {
                application: application.clone(),
                binary_path: selection.binary_path,
                controller_url: ControllerAddress::Process(backend.process()),
                profiles: profiles.clone(),
                configuration_transaction: backend.configuration_transaction(),
                routing_intent_write_supported: routing_intent_port.is_some(),
                routing_intent_port,
                connection_port: None,
                controller_endpoint: None,
            },
        ));
        let surface_pump = match runtime
            .surface_pump(surface, Duration::from_millis(700))
            .await
        {
            Ok(pump) => pump,
            Err(error) => {
                if let Err(failure) = application.close().await {
                    anyhow::bail!(
                        "{error}; closing the unstarted Concord owner failed: {}",
                        failure.message
                    );
                }
                return Err(error);
            }
        };
        Ok(DesktopProductBackend {
            application,
            profiles,
            host_runtime: runtime,
            surface_pump,
        })
    }
}

// The Core owns the outbound port. A strong back-reference from the port
// would permanently retain the old application on every profile switch.
struct OwnerScope(Weak<CoreApplication>);

impl CoreScopeSource for OwnerScope {
    fn scope_observation(&self) -> CoreScopeObservation {
        self.0
            .upgrade()
            .map_or(CoreScopeObservation::Unavailable, |owner| {
                owner.scope_observation()
            })
    }
}

fn bind_operations(
    selected: &SelectedActiveProfileBackend,
    application: &Arc<CoreApplication>,
) -> Result<Option<Arc<dyn RoutingIntentPort>>, PortError> {
    selected
        .install_core_capabilities(application)
        .map_err(PortError::Rejected)?;
    selected
        .backend
        .bind_owner_core_scope(Arc::new(OwnerScope(Arc::downgrade(application))))?;
    let mut commands = CommandApplication::new()
        .with_core_capabilities(CoreCapabilityApplication::new(
            selected.capability_provider(),
        ))
        .with_host_capabilities(Arc::new(DesktopHostCapabilities));
    let routing = match selected.backend.core_operations() {
        EngineOperationPorts::Unsupported { .. } => None,
        EngineOperationPorts::Available {
            outbound,
            routing_intent,
            ..
        } => {
            application
                .install_outbound_port(outbound.clone())
                .map_err(PortError::Rejected)?;
            commands = commands
                .with_outbound(OutboundApplication::new(outbound))
                .with_outbound_ui_preferences(application.outbound_ui_preferences_application())
                .with_overview_layout(application.overview_layout_application())
                .with_routing_intent_port(routing_intent.clone());
            Some(routing_intent)
        }
    };
    application.install_command_handler(Arc::new(commands));
    Ok(routing)
}
