//! Desktop composition root helpers.
//!
//! This module is the only place in the desktop host that assembles a
//! Tokio-backed application service with a concrete process and controller
//! adapter. UI crates receive the resulting `CoreApplication` handle.

pub(crate) mod mihomo_backend;

use crate::certificate_authority::DesktopCertificateAuthority;
use crate::host::DesktopHostCapabilities;
use crate::log_export::DesktopLogExportPort;
use crate::mtu::DesktopMtuProbe;
use crate::network_roaming::DesktopNetworkRoamingPort;
use crate::pac_service::DesktopPacServicePort;
use crate::rule_provider_cache::DesktopRuleProviderCache;
use crate::runtime::MihomoRuntime;
use crate::service::ServiceManager;
use crate::service_mode::DesktopServiceMode;
use crate::singbox_runtime::SingBoxRuntime;
use crate::storage::{
    DesktopEngineProfileStores, engine_profile_stores, home_dir, port_conflict, public_ip_probe,
    version_factory,
};
use crate::subscription_import_port::DesktopSubscriptionImportPort;
use crate::subscription_notification_port::DesktopSubscriptionNotificationPort;
use crate::surface::SurfaceEngines;
use crate::system_proxy::DesktopSystemProxy;
use crate::uwp_loopback_port::DesktopUwpLoopbackPort;
use infiltrator_application::closed_connections_application::ClosedConnectionsApplication;
use infiltrator_application::command_application::CommandApplication;
use infiltrator_application::configuration_application::ConfigurationApplication;
use infiltrator_application::core_application::CoreApplication;
use infiltrator_application::core_capability_application::CoreCapabilityApplication;
use infiltrator_application::geo_database_application::GeoDatabaseApplication;
use infiltrator_application::log_export_application::LogExportApplication;
use infiltrator_application::mtu_application::MtuApplication;
use infiltrator_application::network_roaming_application::NetworkRoamingApplication;
use infiltrator_application::outbound_application::OutboundApplication;
use infiltrator_application::pac_application::PacApplication;
use infiltrator_application::port_conflict_application::PortConflictApplication;
use infiltrator_application::profile_application::ProfileApplication;
use infiltrator_application::public_ip_probe_application::PublicIpProbeApplication;
use infiltrator_application::rule_provider_runtime_application::RuleProviderRuntimeApplication;
use infiltrator_application::runtime_query_application::RuntimeQueryApplication;
use infiltrator_application::service_mode_application::ServiceModeApplication;
use infiltrator_application::speedtest_application::SpeedtestApplication;
use infiltrator_application::surface_application::SurfacePump;
use infiltrator_application::system_proxy_application::SystemProxyApplication;
use infiltrator_application::traffic_history_application::TrafficHistoryApplication;
use infiltrator_application::traffic_waveform_application::TrafficWaveformApplication;
use infiltrator_application::uwp_loopback_application::UwpLoopbackApplication;
use infiltrator_application::version_application::VersionApplication;
use infiltrator_composition::active_profile_backend::{
    ActiveProfileBackendSelector, ActiveProfileSelectionPreflight, PreviousCoreOwner,
    authorize_lifecycle_start, preflight_active_profile_reference,
};
use infiltrator_composition::engine_capability_provider_registry::EngineCoreCapabilityProviderRegistry;
use infiltrator_contract::core_capabilities::{
    ConnectionOperation, CoreGarbageCollectionOperation, CoreLifecycleOperation, CoreOperation,
    DnsOperation, EngineBinaryTarget, FakeIpCacheOperation, GeoOperation, LogsOperation,
    OutboundOperation, ProfileOperation, ProviderOperation, ProxyControlOperation, RulesOperation,
    SubscriptionOperation, TunOperation, VersionOperation,
};
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_core::apply::EndpointConfigReloader;
use infiltrator_core::profile_configuration_transaction::{
    MihomoBinaryConfigurationCandidateValidator, MihomoProfileConfigurationTransactionAdapter,
};
use infiltrator_core::settings_io::app_config_manager;
use infiltrator_core::version_port::MihomoVersionPort;
use infiltrator_platform::defaults::DefaultCredentialStore;
use infiltrator_ports::active_profile_reference_store::ActiveProfileReferenceStore;
use infiltrator_ports::core_binary_selection::{
    BundledBinarySource, CoreBinarySelection, CoreBinarySelectionPolicy, CoreBinarySelectionRequest,
};
use infiltrator_ports::core_capability_provider::CoreCapabilityProvider;
use infiltrator_ports::core_log_level::CoreLogLevelPort;
use infiltrator_ports::endpoint::EndpointSource;
use infiltrator_ports::engine_backend::ProductEngineBackendPorts;
use infiltrator_ports::engine_version_backend_factory::EngineVersionBackendFactory;
use infiltrator_ports::host_runtime::HostRuntime;
use infiltrator_ports::profile_configuration_transaction::ProfileConfigurationTransactionScope;
use infiltrator_ports::profile_store::ProfileStore;
use infiltrator_ports::public_ip_probe::RoutedPublicIpProbePort;
use infiltrator_ports::subscription_source::SubscriptionSource;
use lurker_core_contract::active_profile_reference::ActiveProfileReferenceState;
use lurker_core_contract::capability::Capability;
use lurker_core_contract::identity::EngineId;
use lurker_core_ports::core_scope::CoreScopeSource;
use lurker_core_ports::engine_backend::{
    EngineBackendOwnerScopeBindingResult, EngineBackendProvider,
};
use lurker_core_ports::error::PortError;
use lurker_engine_runtime::registry::EngineBackendProviderRegistry;
use mihomo_api::core_capability_provider::MihomoCoreCapabilityProvider;
use mihomo_api::core_log_level_port::MihomoCoreLogLevelAdapter;
use mihomo_api::overview::ControllerOverviewReader;
use mihomo_api::runtime_configuration::{
    MihomoRuntimeConfigurationAdapter, scope_resolver_from_owner,
};
use mihomo_api::runtime_stream::MihomoRuntimeStreamPort;
use mihomo_config::manager::ConfigManager;
use mihomo_driver::api::client::MihomoClient;
use mihomo_version::bundled_kernel::packaged_candidates;
use singbox_api::capability_provider::SingBoxCoreCapabilityProvider;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;

use self::mihomo_backend::DesktopMihomoBackend;

/// Engine-neutral handles returned to the owning desktop session. The
/// registered Mihomo provider remains the only concrete runtime owner here.
pub(crate) struct DesktopProductBackend {
    pub application: Arc<CoreApplication>,
    pub profiles: ProfileApplication,
    pub host_runtime: Arc<dyn HostRuntime>,
    pub surface_pump: SurfacePump,
}

pub(crate) async fn open_default_product_backend(
    surface: SurfaceKind,
) -> anyhow::Result<DesktopProductBackend> {
    let config_manager = Arc::new(app_config_manager().await?);
    let capability_provider =
        desktop_core_capability_provider(DesktopLogStreamAdapter::CoreOwnerScopeBound)?;
    let profile_store = config_manager.engine_profile_store();
    let initial_reference = ActiveProfileReferenceStore::read(profile_store).await?;
    let migration_engine = match initial_reference {
        ActiveProfileReferenceState::Selected(reference) => reference.engine_id,
        ActiveProfileReferenceState::Unselected { .. } => MihomoVersionPort::engine_identifier(),
    };
    desktop_runtime_factory()?.provider(&migration_engine)?;
    authorize_lifecycle_start(&capability_provider, &migration_engine)?;
    // Do not create a new-install profile or publish a migrated reference
    // until this host/target is evidenced to own Core lifecycle.
    config_manager.migrate_legacy_mihomo_selection().await?;
    let home = home_dir()?;
    let profile_stores = engine_profile_stores(config_manager.clone())?;
    let references: Arc<dyn ActiveProfileReferenceStore> =
        config_manager.shared_engine_profile_store();
    let preflight = preflight_active_profile_reference(
        references,
        profile_stores.all(),
        Arc::clone(&capability_provider),
    )
    .await?;
    let engine_id = preflight.reference.engine_id.clone();
    // Revalidate the exact selected engine under the reference lease before
    // binary selection can copy or stage any candidate.
    desktop_runtime_factory()?.provider(&engine_id)?;
    authorize_lifecycle_start(&capability_provider, &engine_id)?;
    let version_factory = version_factory()?;
    open_product_backend_with_source(
        preflight,
        config_manager,
        profile_stores,
        surface,
        &version_factory,
        BundledBinarySource {
            candidates: packaged_candidates()?,
            data_directory: home,
        },
    )
    .await
}

async fn open_product_backend_with_source(
    preflight: ActiveProfileSelectionPreflight,
    config_manager: Arc<ConfigManager<DefaultCredentialStore>>,
    profile_stores: DesktopEngineProfileStores,
    surface: SurfaceKind,
    version_factory: &dyn EngineVersionBackendFactory,
    bundled_source: BundledBinarySource,
) -> anyhow::Result<DesktopProductBackend> {
    let engine_id = preflight.reference.engine_id.clone();
    let provider = desktop_runtime_factory()?.provider(&engine_id)?;
    let policy = provider.binary_selection_policy(bundled_source);
    let selection = select_product_binary(version_factory, &engine_id, policy).await?;
    let request = match engine_id.as_str() {
        "mihomo" => DesktopRuntimeRequest::MihomoProduct {
            surface,
            config_manager,
            preflight,
        },
        "sing-box" => {
            let config_path = profile_stores
                .sing_box_manager
                .existing_profile_document_path(preflight.reference.profile_id.as_str())
                .await?;
            let reference_store: Arc<dyn ActiveProfileReferenceStore> =
                config_manager.shared_engine_profile_store();
            DesktopRuntimeRequest::SingBoxProduct {
                surface,
                reference_store,
                profile_store: profile_stores.for_engine(&engine_id)?,
                config_path,
                preflight,
            }
        }
        _ => {
            return Err(anyhow::Error::new(PortError::unsupported(
                Capability::CoreLifecycle,
                format!(
                    "no desktop product composition exists for {}",
                    engine_id.as_str()
                ),
            )));
        }
    };
    match provider.create(selection, request).await? {
        DesktopRuntimeOutcome::Product(backend) => Ok(backend),
    }
}

/// Product-level runtime construction has a wider host type than the common
/// process/config/runtime bundle. Keep that host-specific boundary here while
/// resolving it with the same engine identity and provider semantics.
#[async_trait::async_trait]
pub(crate) trait DesktopEngineRuntimeProvider: Send + Sync {
    fn engine_id(&self) -> EngineId;

    fn binary_selection_policy(
        &self,
        bundled_source: BundledBinarySource,
    ) -> CoreBinarySelectionPolicy;

    async fn create(
        &self,
        selection: CoreBinarySelection,
        request: DesktopRuntimeRequest,
    ) -> anyhow::Result<DesktopRuntimeOutcome>;
}

pub(crate) enum DesktopRuntimeRequest {
    MihomoProduct {
        surface: SurfaceKind,
        config_manager: Arc<ConfigManager<DefaultCredentialStore>>,
        preflight: ActiveProfileSelectionPreflight,
    },
    SingBoxProduct {
        surface: SurfaceKind,
        reference_store: Arc<dyn ActiveProfileReferenceStore>,
        profile_store: Arc<dyn ProfileStore>,
        config_path: PathBuf,
        preflight: ActiveProfileSelectionPreflight,
    },
}

pub(crate) enum DesktopRuntimeOutcome {
    Product(DesktopProductBackend),
}

pub(crate) struct DesktopEngineRuntimeFactory {
    providers: HashMap<EngineId, Arc<dyn DesktopEngineRuntimeProvider>>,
}

impl DesktopEngineRuntimeFactory {
    fn new(
        providers: impl IntoIterator<Item = Arc<dyn DesktopEngineRuntimeProvider>>,
    ) -> Result<Self, PortError> {
        let mut by_engine = HashMap::new();
        for provider in providers {
            let engine_id = provider.engine_id();
            if by_engine.insert(engine_id.clone(), provider).is_some() {
                return Err(PortError::Failed(format!(
                    "duplicate desktop runtime provider for engine {}",
                    engine_id.as_str()
                )));
            }
        }
        Ok(Self {
            providers: by_engine,
        })
    }

    pub(crate) fn provider(
        &self,
        engine_id: &EngineId,
    ) -> Result<Arc<dyn DesktopEngineRuntimeProvider>, PortError> {
        self.providers.get(engine_id).cloned().ok_or_else(|| {
            PortError::unsupported(
                Capability::CoreLifecycle,
                format!(
                    "no desktop Core runtime provider is registered for {}",
                    engine_id.as_str()
                ),
            )
        })
    }
}

pub(crate) fn desktop_runtime_factory() -> Result<DesktopEngineRuntimeFactory, PortError> {
    let mihomo: Arc<dyn DesktopEngineRuntimeProvider> = Arc::new(DesktopMihomoRuntimeProvider);
    let sing_box: Arc<dyn DesktopEngineRuntimeProvider> = Arc::new(DesktopSingBoxRuntimeProvider);
    DesktopEngineRuntimeFactory::new([mihomo, sing_box])
}

struct DesktopMihomoRuntimeProvider;

#[async_trait::async_trait]
impl DesktopEngineRuntimeProvider for DesktopMihomoRuntimeProvider {
    fn engine_id(&self) -> EngineId {
        MihomoVersionPort::engine_identifier()
    }

    fn binary_selection_policy(
        &self,
        bundled_source: BundledBinarySource,
    ) -> CoreBinarySelectionPolicy {
        CoreBinarySelectionPolicy::PreferBundled(bundled_source)
    }

    async fn create(
        &self,
        selection: CoreBinarySelection,
        request: DesktopRuntimeRequest,
    ) -> anyhow::Result<DesktopRuntimeOutcome> {
        if selection.engine_id != self.engine_id() {
            return Err(anyhow::Error::new(PortError::unsupported(
                Capability::CoreLifecycle,
                format!(
                    "Mihomo desktop provider cannot own selected engine {}",
                    selection.engine_id.as_str()
                ),
            )));
        }

        match request {
            DesktopRuntimeRequest::MihomoProduct {
                surface,
                config_manager,
                preflight,
            } => {
                let runtime = Arc::new(
                    MihomoRuntime::prepare_offline(selection, config_manager, preflight).await?,
                );
                let product_setup = async {
                    runtime.install_product_commands().await?;
                    runtime
                        .surface_pump(surface, Duration::from_millis(700))
                        .await
                }
                .await;
                let surface_pump = match product_setup {
                    Ok(pump) => pump,
                    Err(error) => {
                        let _ = runtime.application().close().await;
                        return Err(error);
                    }
                };
                let application = runtime.application();
                let profiles = runtime.profiles();
                let host_runtime: Arc<dyn HostRuntime> = runtime;
                Ok(DesktopRuntimeOutcome::Product(DesktopProductBackend {
                    application,
                    profiles,
                    host_runtime,
                    surface_pump,
                }))
            }
            DesktopRuntimeRequest::SingBoxProduct { .. } => {
                Err(anyhow::Error::new(PortError::Failed(
                    "Mihomo runtime provider received a sing-box product request".to_owned(),
                )))
            }
        }
    }
}

struct DesktopSingBoxRuntimeProvider;

#[async_trait::async_trait]
impl DesktopEngineRuntimeProvider for DesktopSingBoxRuntimeProvider {
    fn engine_id(&self) -> EngineId {
        singbox_api::engine_id()
    }

    fn binary_selection_policy(
        &self,
        _bundled_source: BundledBinarySource,
    ) -> CoreBinarySelectionPolicy {
        CoreBinarySelectionPolicy::ManagedOnly
    }

    async fn create(
        &self,
        selection: CoreBinarySelection,
        request: DesktopRuntimeRequest,
    ) -> anyhow::Result<DesktopRuntimeOutcome> {
        match request {
            DesktopRuntimeRequest::SingBoxProduct {
                surface,
                reference_store,
                profile_store,
                config_path,
                preflight,
            } => {
                let runtime = Arc::new(
                    SingBoxRuntime::prepare(
                        selection,
                        reference_store,
                        profile_store,
                        config_path,
                        preflight,
                    )
                    .await?,
                );
                let application = runtime.application();
                let profiles = runtime.profiles();
                let product_setup = runtime
                    .surface_pump(surface, Duration::from_millis(700))
                    .await;
                let surface_pump = match product_setup {
                    Ok(pump) => pump,
                    Err(error) => {
                        let _ = application.close().await;
                        return Err(error);
                    }
                };
                let host_runtime: Arc<dyn HostRuntime> = runtime;
                Ok(DesktopRuntimeOutcome::Product(DesktopProductBackend {
                    application,
                    profiles,
                    host_runtime,
                    surface_pump,
                }))
            }
            DesktopRuntimeRequest::MihomoProduct { .. } => {
                Err(anyhow::Error::new(PortError::Failed(
                    "sing-box runtime provider received a Mihomo product request".to_owned(),
                )))
            }
        }
    }
}

pub(crate) async fn select_product_binary(
    factory: &dyn EngineVersionBackendFactory,
    engine_id: &EngineId,
    policy: CoreBinarySelectionPolicy,
) -> Result<CoreBinarySelection, PortError> {
    let selector = factory.binary_selection_port(engine_id)?;
    if selector.engine_id() != *engine_id {
        return Err(PortError::Failed(format!(
            "binary selector registered for {} returned adapter for {}",
            engine_id.as_str(),
            selector.engine_id().as_str()
        )));
    }
    let selection = selector
        .select(CoreBinarySelectionRequest {
            engine_id: engine_id.clone(),
            policy,
        })
        .await?;
    selection.validate_for(engine_id, EngineBinaryTarget::current())?;
    Ok(selection)
}

/// Inputs for composing the desktop-owned lifecycle application.
pub(crate) struct CoreApplicationInputs<'a> {
    pub(crate) service: &'a ServiceManager,
    pub(crate) backend: DesktopMihomoBackend,
    pub(crate) secret: Option<String>,
    pub(crate) engines: SurfaceEngines,
    pub(crate) speedtest: SpeedtestApplication,
    pub(crate) profile_store: Arc<dyn ProfileStore>,
    pub(crate) subscription_source: Arc<dyn SubscriptionSource>,
    pub(crate) config_manager: Arc<ConfigManager<DefaultCredentialStore>>,
    pub(crate) endpoints: Arc<dyn EndpointSource>,
    pub(crate) apply_guard: Arc<Mutex<()>>,
}

/// Build the 0.30 lifecycle application over the desktop process host and
/// Mihomo controller readiness adapter.
///
/// The speedtest owner and surfaces use the same engine-scoped outbound port
/// and accepted inventory revision as selection and one-shot probes.
pub(crate) async fn core_application(
    inputs: CoreApplicationInputs<'_>,
) -> anyhow::Result<CoreApplication> {
    let CoreApplicationInputs {
        service,
        backend,
        secret,
        engines,
        speedtest,
        profile_store,
        subscription_source,
        config_manager,
        endpoints,
        apply_guard,
    } = inputs;
    let DesktopMihomoBackend {
        ports,
        client,
        capability_provider,
        selection,
    } = backend;
    let exports = Arc::new(DesktopLogExportPort::new(profile_store.config_dir()));
    let export_secrets = secret.iter().cloned().collect();
    let client = client.clone();
    let runtime = match infiltrator_composition::tokio_application_runtime() {
        Ok(runtime) => runtime,
        Err(error) => {
            let primary = anyhow::anyhow!(error);
            return match selection.abort_before_core_application().await {
                Ok(_) => Err(primary),
                Err(cleanup) => Err(anyhow::Error::new(PortError::Failed(format!(
                    "{primary}; aborting the unconstructed Desktop Core candidate failed: {cleanup}"
                )))),
            };
        }
    };
    let application = CoreApplication::new_with_overview(
        ports.process(),
        ports.readiness(),
        Arc::new(ControllerOverviewReader::new(client.clone())),
        runtime.clone(),
    );
    let setup: anyhow::Result<()> = async {
        let public_ip_probe = PublicIpProbeApplication::new(Some(Arc::new(
            RoutedPublicIpProbePort::new(Arc::new(public_ip_probe()), None),
        )));
        application
            .install_public_ip_probe_application(public_ip_probe.clone())
            .map_err(|failure| anyhow::anyhow!(failure.message))?;
        let traffic_history = TrafficHistoryApplication::new();
        application
            .install_traffic_history_application(traffic_history.clone())
            .map_err(|failure| anyhow::anyhow!(failure.message))?;
        // The operator-declared geo source is the one production producer for
        // the globe. A host without the file publishes typed `Unsupported`;
        // no coordinate is fabricated.
        let geo_observation = infiltrator_composition::build_geo_observation_application(Arc::new(
            infiltrator_core::geo_io::ConfiguredGeoObservationPort::new(
                home_dir()?.join("geo-observations.json"),
            ),
        ));
        application
            .install_geo_observation_application(geo_observation)
            .map_err(|failure| anyhow::anyhow!(failure.message))?;
        match ports.bind_owner_core_scope(Arc::new(application.clone()))? {
            EngineBackendOwnerScopeBindingResult::NotRequired => {}
            EngineBackendOwnerScopeBindingResult::Bound => {}
        }
        let transaction_binding = ports.configuration_transaction_binding();
        let document_codec = ports.configuration();
        let transaction_scope = ProfileConfigurationTransactionScope::new(document_codec.scope());
        let stopped_validator = Arc::new(MihomoBinaryConfigurationCandidateValidator::new(
            transaction_scope,
            service.binary_path().to_path_buf(),
            config_manager.config_dir().to_path_buf(),
        )?);
        let transaction = Arc::new(MihomoProfileConfigurationTransactionAdapter::new(
            document_codec,
            stopped_validator,
            Arc::new(application.clone()),
            config_manager,
            Arc::new(EndpointConfigReloader::new(endpoints)),
            apply_guard,
        )?);
        transaction_binding.bind(transaction)?;
        let scope_source: Arc<dyn CoreScopeSource> = Arc::new(application.clone());
        let scope_resolver = scope_resolver_from_owner(scope_source.clone());
        let runtime_stream_port = Arc::new(MihomoRuntimeStreamPort::new(
            client.clone(),
            Some(scope_resolver.clone()),
        ));
        application
            .install_log_stream_port(runtime_stream_port)
            .map_err(|failure| anyhow::anyhow!(failure.message))?;
        let outbound_port = ports.core_operations().outbound()?;
        application
            .install_outbound_port(outbound_port.clone())
            .map_err(|failure| anyhow::anyhow!(failure.message))?;
        application
            .install_rule_provider_port(ports.operations().rule_provider())
            .map_err(|failure| anyhow::anyhow!(failure.message))?;
        application
            .install_geo_database_port(ports.operations().geo_database())
            .map_err(|failure| anyhow::anyhow!(failure.message))?;
        let outbound_application = OutboundApplication::new(outbound_port);
        speedtest
            .install_outbound_application(outbound_application.clone())
            .map_err(|failure| anyhow::anyhow!(failure.message))?;
        application
            .install_speedtest_application(speedtest)
            .map_err(|failure| anyhow::anyhow!(failure.message))?;
        let commands = desktop_command_application(DesktopCommandServices {
            binary_path: service.binary_path().to_path_buf(),
            client: client.clone(),
            backend_ports: ports,
            core_capability_provider: Arc::clone(&capability_provider),
            engines,
            profile_store,
            subscription_source,
            core_scope_source: Arc::new(application.clone()),
            traffic_waveform: application.traffic_waveform_application(),
            closed_connections: application.closed_connections_application(),
            public_ip_probe: Some(public_ip_probe.clone()),
            traffic_history: Some(traffic_history.clone()),
        })?;
        application
            .install_core_capability_application(commands.core_capability_application())
            .map_err(|failure| anyhow::anyhow!(failure.message))?;
        application.install_command_handler(Arc::new(
            commands
                .with_logs(application.log_application())
                .with_outbound(outbound_application)
                .with_outbound_ui_preferences(application.outbound_ui_preferences_application())
                .with_log_export(LogExportApplication::new(
                    application.log_application(),
                    Some(exports),
                    export_secrets,
                )),
        ));
        Ok(())
    }
    .await;
    if let Err(primary) = setup {
        return match selection.discard_application_candidate(&application).await {
            Ok(()) => Err(primary),
            Err(cleanup) => Err(anyhow::Error::new(PortError::Failed(format!(
                "{primary}; discarding the unstarted Desktop Core candidate failed: {cleanup}"
            )))),
        };
    }
    selection
        .install_owner_binding_for_application(&application)
        .await?;
    Ok(application)
}

/// Ports and engines used by either desktop peer's command service.
pub struct DesktopCommandServices {
    pub binary_path: PathBuf,
    pub client: MihomoClient,
    pub backend_ports: ProductEngineBackendPorts,
    pub core_capability_provider: Arc<dyn CoreCapabilityProvider>,
    pub engines: SurfaceEngines,
    pub profile_store: Arc<dyn ProfileStore>,
    pub subscription_source: Arc<dyn SubscriptionSource>,
    pub core_scope_source: Arc<dyn CoreScopeSource>,
    /// The Core owner's live traffic history. The surface reader records
    /// into the same instance, so `ClearTrafficHistory` clears real data.
    pub traffic_waveform: TrafficWaveformApplication,
    /// The Core owner's shared closed-connection history.
    pub closed_connections: ClosedConnectionsApplication,
    /// The Core owner's shared public-IP observation application.
    pub public_ip_probe: Option<PublicIpProbeApplication>,
    /// The Core owner's shared rolling traffic-history application.
    pub traffic_history: Option<TrafficHistoryApplication>,
}

/// Typed declaration of log-stream ownership at the command composition
/// boundary. A controller client alone cannot provide the required scope
/// proof, so only the Core owner composition may enable this operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopLogStreamAdapter {
    Unavailable,
    CoreOwnerScopeBound,
}

pub fn desktop_command_application(
    services: DesktopCommandServices,
) -> anyhow::Result<CommandApplication> {
    let DesktopCommandServices {
        binary_path,
        client,
        backend_ports,
        core_capability_provider,
        engines,
        profile_store,
        subscription_source,
        core_scope_source,
        traffic_waveform,
        closed_connections,
        public_ip_probe,
        traffic_history,
    } = services;
    let SurfaceEngines {
        profiles,
        controller_endpoint,
        configuration: _,
        snapshots,
        scripts,
        script_exports,
        doctor,
        rule_tracer,
        rule_list,
        dns_cache,
        dns_query,
        dns_latency,
        dns_leak,
        stun_probe,
        palette_preference,
        backup_restore,
        ip_quality,
    } = engines;
    let profiles = profiles.with_document_codec(backend_ports.configuration());
    let configuration = ConfigurationApplication::from_profile_application(profiles.clone());
    let runtime = infiltrator_composition::tokio_application_runtime()
        .map_err(|error| anyhow::anyhow!(error))?;
    // Keep the Bevy command seam live in the desktop composition: version
    // rollback is an application use-case, not a UI-local file operation.
    let version_factory = version_factory()?;
    let versions =
        VersionApplication::from_factory(MihomoVersionPort::engine_identifier(), &version_factory)?;
    let service_mode =
        ServiceModeApplication::new(Arc::new(DesktopServiceMode::new(binary_path.clone())));
    let port_conflicts = PortConflictApplication::new(Arc::new(port_conflict()?));
    let scope_resolver = scope_resolver_from_owner(core_scope_source.clone());
    let runtime_configuration_ports =
        MihomoRuntimeConfigurationAdapter::ports(client.clone(), Some(scope_resolver.clone()));
    let pac = PacApplication::new(
        core_scope_source.clone(),
        runtime_configuration_ports.clone(),
        Arc::new(DesktopPacServicePort::shared()),
    );
    let network_roaming =
        NetworkRoamingApplication::new(Arc::new(DesktopNetworkRoamingPort::shared()))
            .with_core_configuration(
                core_scope_source.clone(),
                runtime_configuration_ports.clone(),
            )
            .with_dns_cache(dns_cache.clone());
    // DUAL-11-06/07: the kernel's provider cache lives next to the profiles
    // (`-d <config dir>`), so the command handler purges exactly that folder.
    let rule_provider_cache = Arc::new(DesktopRuleProviderCache::new(profile_store.config_dir()));
    let core_capabilities = CoreCapabilityApplication::new(core_capability_provider);
    let rule_provider_runtime = RuleProviderRuntimeApplication::new(
        backend_ports.operations().rule_provider(),
        core_capabilities.clone(),
    );
    let geo_database = GeoDatabaseApplication::new(
        backend_ports.operations().geo_database(),
        core_capabilities.clone(),
    );
    let core_log_level_port: Arc<dyn CoreLogLevelPort> =
        Arc::new(MihomoCoreLogLevelAdapter::new(client.clone()));
    let runtime_queries = RuntimeQueryApplication::new(
        core_scope_source,
        Arc::new(MihomoRuntimeStreamPort::new(
            client.clone(),
            Some(scope_resolver),
        )),
    )
    .with_core_log_level_port(core_log_level_port);
    let mut command = CommandApplication::new()
        .with_core_capabilities(core_capabilities)
        .with_traffic_waveform(traffic_waveform)
        .with_rule_provider_runtime(rule_provider_runtime)
        .with_geo_database(geo_database)
        .with_routing_intent_port(backend_ports.core_operations().routing_intent()?)
        .with_closed_connections(closed_connections)
        .with_runtime_queries(runtime_queries)
        .with_host_capabilities(Arc::new(DesktopHostCapabilities))
        .with_scripts(scripts, script_exports)
        .with_doctor(doctor)
        .with_palette_preference(palette_preference)
        .with_ip_quality(ip_quality)
        .with_runtime_configuration_ports(runtime_configuration_ports)
        .with_application_runtime(runtime)
        .with_profile(profiles)
        .with_controller_endpoint(controller_endpoint)
        .with_configuration(configuration)
        .with_subscription_source(subscription_source)
        .with_import_source(Arc::new(DesktopSubscriptionImportPort))
        .with_subscription_notifier(Arc::new(DesktopSubscriptionNotificationPort))
        .with_certificate_authority(Arc::new(DesktopCertificateAuthority::new()))
        .with_mtu(MtuApplication::new(Arc::new(DesktopMtuProbe::new())))
        .with_system_proxy(SystemProxyApplication::new(Arc::new(
            DesktopSystemProxy::new(),
        )))
        .with_uwp_loopback(UwpLoopbackApplication::new(Arc::new(
            DesktopUwpLoopbackPort,
        )))
        .with_pac(pac)
        .with_network_roaming(network_roaming)
        .with_versions(versions)
        .with_service_mode(service_mode)
        .with_port_conflicts(port_conflicts)
        .with_snapshots(snapshots)
        .with_rule_tracer(rule_tracer)
        .with_rule_list(rule_list)
        .with_dns_query(dns_query)
        .with_dns_cache(dns_cache)
        .with_dns_latency(dns_latency)
        .with_dns_leak(dns_leak)
        .with_stun_probe(stun_probe)
        .with_backup_restore(backup_restore)
        .with_rule_provider_cache(rule_provider_cache);
    if let Some(public_ip_probe) = public_ip_probe {
        command = command.with_public_ip_probe(public_ip_probe);
    }
    if let Some(traffic_history) = traffic_history {
        command = command.with_traffic_history(traffic_history);
    }
    Ok(command)
}

pub(crate) fn desktop_core_capability_provider(
    log_stream: DesktopLogStreamAdapter,
) -> Result<Arc<dyn CoreCapabilityProvider>, PortError> {
    let mut adapter_operations = vec![
        CoreOperation::Profile(ProfileOperation::ApplyFeature),
        CoreOperation::Dns(DnsOperation::ApplyConfiguration),
        CoreOperation::Dns(DnsOperation::Query),
        CoreOperation::Rules(RulesOperation::Trace),
        CoreOperation::Rules(RulesOperation::Apply),
        CoreOperation::Subscription(SubscriptionOperation::Refresh),
        CoreOperation::Subscription(SubscriptionOperation::Import),
        CoreOperation::Subscription(SubscriptionOperation::Update),
        CoreOperation::Provider(ProviderOperation::ListRule),
        CoreOperation::Provider(ProviderOperation::UpdateRule),
        CoreOperation::Outbound(OutboundOperation::Select),
        CoreOperation::Outbound(OutboundOperation::Probe),
        CoreOperation::Outbound(OutboundOperation::List),
        CoreOperation::Connection(ConnectionOperation::Close),
        CoreOperation::Logs(LogsOperation::SetLevel),
        CoreOperation::Geo(GeoOperation::UpdateDatabases),
        CoreOperation::FakeIpCache(FakeIpCacheOperation::Flush),
        CoreOperation::Tun(TunOperation::Configure),
        CoreOperation::CoreGarbageCollection(CoreGarbageCollectionOperation::Trigger),
        CoreOperation::Version(VersionOperation::Inspect),
        CoreOperation::Version(VersionOperation::Rollback),
        CoreOperation::Lifecycle(CoreLifecycleOperation::Start),
        CoreOperation::Lifecycle(CoreLifecycleOperation::Stop),
        CoreOperation::Lifecycle(CoreLifecycleOperation::Restart),
        CoreOperation::ProxyControl(ProxyControlOperation::SetRoutingIntent),
        CoreOperation::ProxyControl(ProxyControlOperation::GetRoutingIntent),
    ];
    match log_stream {
        DesktopLogStreamAdapter::Unavailable => {}
        DesktopLogStreamAdapter::CoreOwnerScopeBound => {
            adapter_operations.push(CoreOperation::Logs(LogsOperation::Stream));
        }
    }
    let mihomo_engine_id = MihomoVersionPort::engine_identifier();
    let mihomo: Arc<dyn CoreCapabilityProvider> = Arc::new(MihomoCoreCapabilityProvider::new(
        HostKind::Desktop,
        adapter_operations,
    ));
    let sing_box_engine_id = singbox_api::engine_id();
    let sing_box: Arc<dyn CoreCapabilityProvider> = Arc::new(SingBoxCoreCapabilityProvider::new(
        HostKind::Desktop,
        [
            CoreOperation::Lifecycle(CoreLifecycleOperation::Start),
            CoreOperation::Lifecycle(CoreLifecycleOperation::Stop),
            CoreOperation::Outbound(OutboundOperation::List),
            CoreOperation::Outbound(OutboundOperation::Select),
            CoreOperation::Outbound(OutboundOperation::Probe),
            CoreOperation::Connection(ConnectionOperation::List),
            CoreOperation::Connection(ConnectionOperation::Close),
            CoreOperation::ProxyControl(ProxyControlOperation::GetRoutingIntent),
        ],
    ));
    let registry = EngineCoreCapabilityProviderRegistry::new([
        (mihomo_engine_id, mihomo),
        (sing_box_engine_id, sing_box),
    ])?;
    Ok(Arc::new(registry))
}

pub(crate) async fn desktop_product_backend(
    service: &ServiceManager,
    controller_url: &str,
    secret: Option<String>,
    config_manager: Arc<ConfigManager<DefaultCredentialStore>>,
    preflight: ActiveProfileSelectionPreflight,
) -> Result<DesktopMihomoBackend, PortError> {
    let capability_provider = preflight.capability_provider();
    let (provider, client) =
        mihomo_backend::desktop_mihomo_engine_provider(service, controller_url, secret)?;
    let registry_provider: Arc<dyn EngineBackendProvider<ProductEngineBackendPorts>> = provider;
    let registry = Arc::new(EngineBackendProviderRegistry::new([registry_provider])?);
    let references: Arc<dyn ActiveProfileReferenceStore> =
        config_manager.shared_engine_profile_store();
    let profiles: Arc<dyn ProfileStore> = config_manager.shared_engine_profile_store();
    let selector = ActiveProfileBackendSelector::new(
        references,
        [profiles],
        registry,
        Arc::clone(&capability_provider),
    );
    let selected = selector
        .select_backend_from_preflight(preflight, &PreviousCoreOwner::Unowned)
        .await?;
    mihomo_backend::desktop_mihomo_backend_from_selected(client, selected).await
}

#[cfg(test)]
#[path = "composition_tests.rs"]
mod tests;
