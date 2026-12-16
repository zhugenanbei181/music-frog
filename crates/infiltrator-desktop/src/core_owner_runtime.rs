//! Engine-neutral Desktop Core owner runtime used by the sing-box/Concord startup paths and engine-switch handoff.

use crate::surface::core_surface_pump;
use async_trait::async_trait;
use infiltrator_application::controller_endpoint_application::ControllerEndpointApplication;
use infiltrator_application::core_application::CoreApplication;
use infiltrator_application::core_capability_application::CoreCapabilityApplication;
use infiltrator_application::profile_application::ProfileApplication;
use infiltrator_application::surface_application::SurfacePump;
use infiltrator_composition::spawn_core_watchdog;
use infiltrator_contract::adapter_operation_declaration::AdapterOperationOwner;
use infiltrator_contract::capability::{Availability, CapabilitySnapshot, CapabilityStatus};
use infiltrator_contract::core_capabilities::{
    CapabilityAccess, ConnectionOperation, CoreCapabilityKey, CoreCapabilityStatus,
    CoreLifecycleOperation, CoreOperation, EngineCapabilityDecision,
};
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_ports::active_profile_reference_applier::ActiveProfileReferenceApplier;
use infiltrator_ports::connection::{ConnectionPort, UnsupportedConnectionPort};
use infiltrator_ports::core_binary_selection::CoreBinarySelection;
use infiltrator_ports::core_capability_provider::CoreCapabilityProvider;
use infiltrator_ports::core_lifecycle::CoreLifecyclePort;
use infiltrator_ports::host_runtime::{HostRuntime, TunServiceStatus};
use infiltrator_ports::profile_configuration_transaction::ProfileConfigurationTransactionPort;
use infiltrator_ports::resources::{CoreResourcePort, UnsupportedCoreResourcePort};
use infiltrator_ports::runtime_configuration::RuntimeConfigurationPorts;
use infiltrator_ports::runtime_http_proxy_endpoint::{
    RuntimeHttpProxyEndpoint, RuntimeHttpProxyEndpointPort,
};
use infiltrator_ports::runtime_stream::{RuntimeStreamPort, UnsupportedRuntimeStreamPort};
use lurker_core_contract::active_profile_reference::ActiveProfileReferenceWriteAuthorization;
use lurker_core_contract::capability::Capability;
use lurker_core_contract::identity::EngineId;
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_ports::core_process::CoreProcess;
use lurker_core_ports::core_scope::CoreScopeSource;
use lurker_core_ports::error::PortError;
use lurker_core_ports::routing_intent::RoutingIntentPort;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Address materialization belongs to the selected process. An engine that
/// allocates a private controller at start cannot publish a guessed endpoint.
pub(crate) enum ControllerAddress {
    Configured(String),
    Process(Arc<dyn CoreProcess>),
}

pub(crate) struct DesktopCoreOwnerRuntime {
    application: Arc<CoreApplication>,
    binary_path: PathBuf,
    controller_url: ControllerAddress,
    routing_intent_port: Option<Arc<dyn RoutingIntentPort>>,
    routing_intent_write_supported: bool,
    connection_port: Option<Arc<dyn ConnectionPort>>,
    controller_endpoint: Option<ControllerEndpointApplication>,
    profiles: ProfileApplication,
    _configuration_transaction: Arc<dyn ProfileConfigurationTransactionPort>,
    _watchdog: infiltrator_composition::CoreWatchdogHandle,
}

pub(crate) struct DesktopCoreOwnerRuntimeInputs {
    pub(crate) application: Arc<CoreApplication>,
    pub(crate) binary_path: PathBuf,
    pub(crate) controller_url: ControllerAddress,
    pub(crate) profiles: ProfileApplication,
    pub(crate) configuration_transaction: Arc<dyn ProfileConfigurationTransactionPort>,
    pub(crate) routing_intent_port: Option<Arc<dyn RoutingIntentPort>>,
    pub(crate) routing_intent_write_supported: bool,
    pub(crate) connection_port: Option<Arc<dyn ConnectionPort>>,
    pub(crate) controller_endpoint: Option<ControllerEndpointApplication>,
}

impl DesktopCoreOwnerRuntime {
    pub(crate) fn validate_engine_start_capability(
        provider: &Arc<dyn CoreCapabilityProvider>,
        selection: &CoreBinarySelection,
        engine_id: &EngineId,
    ) -> Result<(), PortError> {
        let matrix = CoreCapabilityApplication::new(Arc::clone(provider))
            .matrix_for(engine_id, Some(&selection.version))
            .map_err(PortError::Rejected)?;
        let resolution = matrix.resolve(CoreCapabilityKey::new(
            matrix.scope.clone(),
            CoreOperation::Lifecycle(CoreLifecycleOperation::Start),
        ));
        let lifecycle_owner_is_application = matches!(
            &resolution.engine,
            Some(EngineCapabilityDecision::OwnerManaged {
                owner: AdapterOperationOwner::CoreLifecycle,
            })
        );
        match (resolution.status, lifecycle_owner_is_application) {
            (
                CoreCapabilityStatus::Available {
                    access: CapabilityAccess::Supported,
                    ..
                },
                true,
            ) => Ok(()),
            (status, _) => Err(PortError::unsupported(
                Capability::CoreLifecycle,
                format!(
                    "Core start is not evidenced for selected version {} on this target: {status:?}",
                    selection.version.raw()
                ),
            )),
        }
    }

    pub(crate) fn supports_connections(
        provider: &Arc<dyn CoreCapabilityProvider>,
        selection: &CoreBinarySelection,
        engine_id: &EngineId,
    ) -> Result<bool, PortError> {
        let matrix = CoreCapabilityApplication::new(Arc::clone(provider))
            .matrix_for(engine_id, Some(&selection.version))
            .map_err(PortError::Rejected)?;
        Ok([
            CoreOperation::Connection(ConnectionOperation::List),
            CoreOperation::Connection(ConnectionOperation::Close),
        ]
        .into_iter()
        .all(|operation| {
            matches!(
                matrix
                    .resolve(CoreCapabilityKey::new(matrix.scope.clone(), operation))
                    .status,
                CoreCapabilityStatus::Available {
                    access: CapabilityAccess::Supported,
                    ..
                }
            )
        }))
    }

    pub(crate) fn from_bound_application(inputs: DesktopCoreOwnerRuntimeInputs) -> Self {
        let watchdog = spawn_core_watchdog(Arc::clone(&inputs.application));
        Self {
            application: inputs.application,
            binary_path: inputs.binary_path,
            controller_url: inputs.controller_url,
            routing_intent_port: inputs.routing_intent_port,
            routing_intent_write_supported: inputs.routing_intent_write_supported,
            connection_port: inputs.connection_port,
            controller_endpoint: inputs.controller_endpoint,
            profiles: inputs.profiles,
            _configuration_transaction: inputs.configuration_transaction,
            _watchdog: watchdog,
        }
    }

    pub(crate) fn application(&self) -> Arc<CoreApplication> {
        Arc::clone(&self.application)
    }

    pub(crate) fn profiles(&self) -> ProfileApplication {
        self.profiles.clone()
    }

    #[cfg(test)]
    pub(crate) fn routing_intent_port(&self) -> Option<Arc<dyn RoutingIntentPort>> {
        self.routing_intent_port.clone()
    }

    pub(crate) async fn surface_pump(
        &self,
        surface: SurfaceKind,
        sample_interval: Duration,
    ) -> anyhow::Result<SurfacePump> {
        core_surface_pump(
            Arc::clone(&self.application),
            surface,
            desktop_core_lifecycle_capabilities(
                self.connection_port.is_some(),
                self.routing_intent_port.is_some() && self.routing_intent_write_supported,
            ),
            sample_interval,
            self.routing_intent_port.clone(),
            self.connection_port.clone(),
            self.controller_endpoint.clone(),
        )
        .await
    }
}

pub(crate) fn desktop_core_lifecycle_capabilities(
    connections_supported: bool,
    routing_intent_write_supported: bool,
) -> CapabilitySnapshot {
    let entries = [
        Capability::CoreLifecycle,
        Capability::Profiles,
        Capability::RoutingIntent,
        Capability::Connections,
        Capability::Logs,
        Capability::Dns,
        Capability::Tun,
        Capability::SystemProxy,
        Capability::LanAccessControl,
        Capability::Ipv6Routing,
        Capability::UwpLoopback,
        Capability::PacService,
        Capability::NetworkRoaming,
        Capability::VpnService,
        Capability::Autostart,
        Capability::CoreVersionInstall,
        Capability::WebDavSync,
        Capability::AppRouting,
        Capability::Speedtest,
    ]
    .into_iter()
    .map(|capability| CapabilityStatus {
        capability,
        availability: match capability {
            Capability::CoreLifecycle => Availability::Supported,
            Capability::Connections if connections_supported => Availability::Supported,
            Capability::RoutingIntent if routing_intent_write_supported => Availability::Supported,
            _ => Availability::Unsupported {
                reason: "desktop Core-only handoff has not connected this operation".to_owned(),
            },
        },
    })
    .collect();
    CapabilitySnapshot::new(HostKind::Desktop, 0, entries)
}

fn unsupported<T>(capability: Capability, operation: &'static str) -> Result<T, PortError> {
    Err(PortError::unsupported(capability, operation))
}

#[async_trait]
impl ActiveProfileReferenceApplier for DesktopCoreOwnerRuntime {
    fn engine_id(&self) -> Option<EngineId> {
        CoreLifecyclePort::core_identity(self.application.as_ref()).map(|identity| identity.engine)
    }

    fn core_lifecycle(&self) -> CoreLifecycle {
        CoreLifecyclePort::lifecycle(self.application.as_ref())
    }

    fn write_authorization(&self) -> Result<ActiveProfileReferenceWriteAuthorization, PortError> {
        self.application
            .active_profile_reference_write_authorization()
            .map_err(PortError::Rejected)
    }
}

#[async_trait]
impl RuntimeHttpProxyEndpointPort for DesktopCoreOwnerRuntime {
    async fn observe_http_proxy_endpoint(&self) -> Result<RuntimeHttpProxyEndpoint, PortError> {
        unsupported(
            Capability::SystemProxy,
            "desktop Core-only handoff does not expose proxy endpoints",
        )
    }
}

impl HostRuntime for DesktopCoreOwnerRuntime {
    fn controller_url(&self) -> String {
        match &self.controller_url {
            ControllerAddress::Configured(url) => url.clone(),
            ControllerAddress::Process(process) => {
                process.controller_endpoint().unwrap_or_default()
            }
        }
    }

    fn core_binary_path(&self) -> PathBuf {
        self.binary_path.clone()
    }

    fn tun_service_status(&self) -> TunServiceStatus {
        TunServiceStatus::Unsupported
    }

    fn lifecycle_port(&self) -> Arc<dyn CoreLifecyclePort> {
        Arc::new(self.application.as_ref().clone())
    }

    fn runtime_configuration_ports(&self) -> RuntimeConfigurationPorts {
        RuntimeConfigurationPorts::unsupported()
    }

    fn connection_port(&self) -> Arc<dyn ConnectionPort> {
        self.connection_port
            .clone()
            .unwrap_or_else(|| Arc::new(UnsupportedConnectionPort))
    }

    fn runtime_stream_port(&self) -> Arc<dyn RuntimeStreamPort> {
        Arc::new(UnsupportedRuntimeStreamPort)
    }

    fn resource_port(&self) -> Arc<dyn CoreResourcePort> {
        Arc::new(UnsupportedCoreResourcePort)
    }

    fn core_scope_source(&self) -> Arc<dyn CoreScopeSource> {
        Arc::new(self.application.as_ref().clone())
    }
}
