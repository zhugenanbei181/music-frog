//! Desktop engine runtime providers.
//!
//! Each provider owns one engine's product runtime construction: binary
//! selection policy, runtime preparation, and the application handle the host
//! receives. The factory maps engine identity to its provider so composition
//! never branches on engine names.

use super::DesktopProductBackend;
use crate::concord_runtime::ConcordRuntime;
use crate::runtime::MihomoRuntime;
use crate::singbox_runtime::SingBoxRuntime;
use infiltrator_composition::active_profile_backend::ActiveProfileSelectionPreflight;
use infiltrator_contract::surface::SurfaceKind;
use infiltrator_core::version_port::MihomoVersionPort;
use infiltrator_platform::defaults::DefaultCredentialStore;
use infiltrator_ports::active_profile_reference_store::ActiveProfileReferenceStore;
use infiltrator_ports::core_binary_selection::{
    BundledBinarySource, CoreBinarySelection, CoreBinarySelectionPolicy,
};
use infiltrator_ports::host_runtime::HostRuntime;
use infiltrator_ports::profile_store::ProfileStore;
use lurker_core_contract::capability::Capability;
use lurker_core_contract::identity::EngineId;
use lurker_core_ports::error::PortError;
use mihomo_config::manager::ConfigManager;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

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
    ConcordProduct {
        surface: SurfaceKind,
        reference_store: Arc<dyn ActiveProfileReferenceStore>,
        profile_store: Arc<dyn ProfileStore>,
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
    pub(crate) fn new(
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
    let concord: Arc<dyn DesktopEngineRuntimeProvider> = Arc::new(DesktopConcordRuntimeProvider);
    DesktopEngineRuntimeFactory::new([mihomo, sing_box, concord])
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
            DesktopRuntimeRequest::ConcordProduct { .. }
            | DesktopRuntimeRequest::SingBoxProduct { .. } => {
                Err(anyhow::Error::new(PortError::Failed(
                    "Mihomo runtime provider received another engine’s product request".to_owned(),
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
            DesktopRuntimeRequest::ConcordProduct { .. }
            | DesktopRuntimeRequest::MihomoProduct { .. } => {
                Err(anyhow::Error::new(PortError::Failed(
                    "sing-box runtime provider received another engine’s product request"
                        .to_owned(),
                )))
            }
        }
    }
}

struct DesktopConcordRuntimeProvider;

#[async_trait::async_trait]
impl DesktopEngineRuntimeProvider for DesktopConcordRuntimeProvider {
    fn engine_id(&self) -> EngineId {
        EngineId::concord()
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
        let DesktopRuntimeRequest::ConcordProduct {
            surface,
            reference_store,
            profile_store,
            preflight,
        } = request
        else {
            return Err(anyhow::Error::new(PortError::Failed(
                "Concord received another engine's product request".to_owned(),
            )));
        };
        let backend = ConcordRuntime::prepare(
            selection,
            reference_store,
            profile_store,
            preflight,
            surface,
        )
        .await?;
        Ok(DesktopRuntimeOutcome::Product(backend))
    }
}
