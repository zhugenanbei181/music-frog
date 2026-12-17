use infiltrator_application::connection_application::ConnectionApplication;
use infiltrator_application::core_application::CoreApplication;
use infiltrator_application::core_capability_application::CoreCapabilityApplication;
use infiltrator_application::doctor_application::DoctorApplication;
use infiltrator_application::outbound_application::OutboundApplication;
use infiltrator_application::profile_application::ProfileApplication;
use infiltrator_application::resource_application::ResourceApplication;
use infiltrator_application::runtime_query_application::RuntimeQueryApplication;
use infiltrator_application::settings_application::SettingsApplication;
use infiltrator_application::sync_application::SyncApplication;
use infiltrator_application::version_application::VersionApplication;
use infiltrator_composition::concord;
use infiltrator_composition::concord::binary::ConcordBinary;
use infiltrator_contract::core_capabilities::{CoreOperation, OutboundOperation};
use infiltrator_contract::surface::HostKind;
use infiltrator_core::doctor_port::MihomoDoctor;
use infiltrator_core::engine_version_backend_factory::MihomoEngineVersionBackendFactory;
use infiltrator_core::settings_store::FileSettingsStore;
use infiltrator_core::subscription_io::HttpSubscriptionSource;
use infiltrator_core::sync_port::FileWebDavSync;
use infiltrator_core::version_port::MihomoVersionPort;
use infiltrator_domain::settings::AppSettings;
use infiltrator_platform::defaults::DefaultCredentialStore;
use infiltrator_platform::paths::get_home_dir;
use infiltrator_ports::endpoint::EndpointSource as _;
use infiltrator_ports::subscription_source::SubscriptionSource;
use lurker_core_contract::identity::CoreScope;
use lurker_core_ports::core_scope::CoreScopeSource;
use lurker_core_ports::outbound::OutboundPort;
use mihomo_api::connection_port::MihomoConnectionPort;
use mihomo_api::core_capability_provider::MihomoCoreCapabilityProvider;
use mihomo_api::resource_port::MihomoRuntimeResourcePort;
use mihomo_api::runtime_configuration::{RuntimeScopeResolver, scope_resolver_from_owner};
use mihomo_api::runtime_stream::MihomoRuntimeStreamPort;
use mihomo_config::endpoint::ProfileEndpointSource;
use mihomo_config::manager::ConfigManager;
use mihomo_config::manager::paths::resolve_configs_dir_in;
use mihomo_driver::api::client::MihomoClient;
use mihomo_driver::driver::ControllerReadiness;
use mihomo_driver::driver::ProcessCoreController;
use mihomo_driver::error;
use mihomo_driver::outbound::MihomoOutboundAdapter;
use mihomo_version::manager::VersionManager;
use std::path::PathBuf;
use std::sync::Arc;

mod concord_doctor;
mod profile_read;

struct RuntimeControllerContext {
    scope_source: Arc<dyn CoreScopeSource>,
    client: MihomoClient,
    scope_resolver: RuntimeScopeResolver,
}

/// Per-invocation runtime context: the resolved home directory plus the
/// loaded [`AppSettings`]. Every handler builds its managers through this
/// type so the configs-directory resolution chain (env > settings > default)
/// stays identical across the whole CLI.
pub struct Runtime {
    home: PathBuf,
    pub settings: AppSettings,
}

impl Runtime {
    /// Context for the real installation.
    pub async fn detect() -> anyhow::Result<Self> {
        let home = get_home_dir()?;
        Self::with_home(home).await
    }

    /// Context rooted at an explicit home (tests inject a temp dir).
    pub async fn with_home(home: PathBuf) -> anyhow::Result<Self> {
        let settings =
            SettingsApplication::new(Arc::new(FileSettingsStore::for_home(home.clone())))
                .load()
                .await
                .map_err(|failure| anyhow::anyhow!(failure.message))?;
        let runtime = Self { home, settings };
        runtime
            .config_manager()?
            .initialize_profile_namespace()
            .await?;
        Ok(runtime)
    }

    #[cfg(test)]
    pub fn settings_file(&self) -> anyhow::Result<PathBuf> {
        Ok(self.home.join("settings.toml"))
    }

    pub fn settings_application(&self) -> SettingsApplication {
        SettingsApplication::new(Arc::new(FileSettingsStore::for_home(self.home.clone())))
    }

    /// ConfigManager following the full configs-directory resolution chain:
    /// `INFILTRATOR_CONFIGS_DIR` env > `settings.configs_dir` >
    /// `<home>/configs`.
    pub fn config_manager(&self) -> error::Result<ConfigManager<DefaultCredentialStore>> {
        ConfigManager::with_home_configs_dir_and_store(
            self.home.clone(),
            self.settings.configs_dir.as_deref(),
            DefaultCredentialStore::default(),
        )
    }

    pub fn version_manager(&self) -> error::Result<VersionManager> {
        VersionManager::for_engine(self.home.clone(), MihomoVersionPort::engine_identifier())
    }

    /// Process controller for the active profile and installed Mihomo binary.
    /// CLI lifecycle and outbound composition use the same resolved paths.
    pub async fn process_core_controller(&self) -> anyhow::Result<ProcessCoreController> {
        let binary = self.version_manager()?.get_binary_path(None).await?;
        let config = self.config_manager()?.get_current_path().await?;
        Ok(ProcessCoreController::with_home(
            binary,
            config,
            self.home.clone(),
        ))
    }

    pub fn version_application(&self) -> anyhow::Result<VersionApplication> {
        let factory = MihomoEngineVersionBackendFactory::with_home(self.home.clone());
        Ok(VersionApplication::from_factory(
            MihomoVersionPort::engine_identifier(),
            &factory,
        )?)
    }

    /// Resolved configs directory (same chain as [`Self::config_manager`]).
    /// Uses the home-bound resolution so an injected test home works exactly
    /// like the detected one.
    pub fn configs_dir(&self) -> anyhow::Result<PathBuf> {
        Ok(resolve_configs_dir_in(
            self.settings.configs_dir.as_deref(),
            &self.home,
        )?)
    }

    pub fn profile_application(&self) -> error::Result<ProfileApplication> {
        Ok(ProfileApplication::new(
            self.config_manager()?.shared_engine_profile_store(),
        ))
    }

    pub fn concord_profiles(&self) -> anyhow::Result<ProfileApplication> {
        Ok(ProfileApplication::new(concord::profile_store(
            self.configs_dir()?,
            DefaultCredentialStore::default(),
        )?))
    }

    pub fn concord_binary(&self) -> ConcordBinary {
        ConcordBinary::new(self.home.clone())
    }

    async fn concord_selected(&self) -> anyhow::Result<bool> {
        use lurker_core_contract::active_profile_reference::ActiveProfileReferenceState;
        use lurker_core_contract::identity::EngineId;
        Ok(matches!(
            self.profile_application()?.active_profile_reference().await?,
            ActiveProfileReferenceState::Selected(reference) if reference.engine_id == EngineId::concord()
        ))
    }

    pub async fn require_standalone_service(&self) -> anyhow::Result<()> {
        if self.concord_selected().await? {
            anyhow::bail!(
                "Concord is managed by the NSH or Slint desktop owner, not the standalone Mihomo service"
            );
        }
        Ok(())
    }

    pub async fn active_profiles(&self) -> anyhow::Result<ProfileApplication> {
        if self.concord_selected().await? {
            self.concord_profiles()
        } else {
            Ok(self.profile_application()?)
        }
    }

    pub fn subscription_source(&self) -> impl SubscriptionSource {
        HttpSubscriptionSource::with_default_clients()
    }

    pub fn doctor_application(&self) -> DoctorApplication {
        DoctorApplication::new(Arc::new(MihomoDoctor::with_home(self.home.clone())))
    }

    /// Inspect an uninitialized or damaged installation without first loading
    /// or migrating its settings or initializing its profile namespace.
    pub fn read_only_doctor_application() -> anyhow::Result<DoctorApplication> {
        let home = get_home_dir()?;
        let binary = ConcordBinary::new(home.clone());
        Ok(DoctorApplication::new(Arc::new(
            MihomoDoctor::with_home(home)
                .with_selected_binary_probe(concord_doctor::ConcordBinaryProbe(binary)),
        )))
    }

    pub fn sync_application(&self) -> anyhow::Result<SyncApplication> {
        let sync = FileWebDavSync::new(self.home.clone(), DefaultCredentialStore::default());
        Ok(SyncApplication::new(Arc::new(sync)))
    }

    /// Compose the typed CLI outbound path around a per-invocation Core owner.
    /// The owner adopts the existing process only after ProcessCoreController
    /// and ControllerReadiness confirm its live identity and version; the
    /// outbound adapter then publishes revisions from its own inventory reads.
    pub async fn outbound_context(&self) -> anyhow::Result<OutboundContext> {
        self.require_standalone_service().await?;
        let endpoint_source = ProfileEndpointSource::new(Arc::new(self.config_manager()?));
        let endpoint = endpoint_source.resolve().await?;
        let client = Arc::new(MihomoClient::new(&endpoint.url, endpoint.secret.clone())?);
        let owner = CoreApplication::new(
            Arc::new(self.process_core_controller().await?),
            Arc::new(ControllerReadiness::new(endpoint.url, endpoint.secret)),
            infiltrator_composition::tokio_application_runtime().map_err(anyhow::Error::msg)?,
        );
        if !owner
            .adopt_if_running()
            .await
            .map_err(|failure| anyhow::anyhow!(failure.message))?
        {
            anyhow::bail!("outbound operations require a ready, running core");
        }
        let scope = owner
            .snapshot()
            .scope()
            .ok_or_else(|| anyhow::anyhow!("the active core did not publish a scope"))?;
        let scope_source: Arc<dyn CoreScopeSource> = Arc::new(owner);
        let outbound_port: Arc<dyn OutboundPort> =
            Arc::new(MihomoOutboundAdapter::new(client, scope_source));
        let capabilities =
            CoreCapabilityApplication::new(Arc::new(MihomoCoreCapabilityProvider::new(
                HostKind::Desktop,
                [
                    CoreOperation::Outbound(OutboundOperation::List),
                    CoreOperation::Outbound(OutboundOperation::Select),
                    CoreOperation::Outbound(OutboundOperation::Probe),
                ],
            )));
        Ok(OutboundContext {
            application: OutboundApplication::new(outbound_port),
            scope,
            capabilities,
        })
    }

    async fn runtime_controller_context(&self) -> anyhow::Result<RuntimeControllerContext> {
        self.require_standalone_service().await?;
        let endpoint_source = ProfileEndpointSource::new(Arc::new(self.config_manager()?));
        let endpoint = endpoint_source.resolve().await?;
        let owner = CoreApplication::new(
            Arc::new(self.process_core_controller().await?),
            Arc::new(ControllerReadiness::new(
                endpoint.url.clone(),
                endpoint.secret.clone(),
            )),
            infiltrator_composition::tokio_application_runtime().map_err(anyhow::Error::msg)?,
        );
        if !owner
            .adopt_if_running()
            .await
            .map_err(|failure| anyhow::anyhow!(failure.message))?
        {
            anyhow::bail!("runtime observations require a ready, running core");
        }
        let scope_source: Arc<dyn CoreScopeSource> = Arc::new(owner);
        let scope_resolver = scope_resolver_from_owner(scope_source.clone());
        let client = MihomoClient::new(&endpoint.url, endpoint.secret)?;
        Ok(RuntimeControllerContext {
            scope_source,
            client,
            scope_resolver,
        })
    }

    pub async fn resource_application(&self) -> anyhow::Result<ResourceApplication> {
        let context = self.runtime_controller_context().await?;
        Ok(ResourceApplication::new(
            context.scope_source,
            Arc::new(MihomoRuntimeResourcePort::new(
                context.client,
                Some(context.scope_resolver),
            )),
        ))
    }

    pub async fn connection_application(&self) -> anyhow::Result<ConnectionApplication> {
        let context = self.runtime_controller_context().await?;
        Ok(ConnectionApplication::new(
            context.scope_source,
            Arc::new(MihomoConnectionPort::new(
                context.client,
                Some(context.scope_resolver),
            )),
        ))
    }

    pub async fn runtime_query_application(&self) -> anyhow::Result<RuntimeQueryApplication> {
        let context = self.runtime_controller_context().await?;
        Ok(RuntimeQueryApplication::new(
            context.scope_source,
            Arc::new(MihomoRuntimeStreamPort::new(
                context.client,
                Some(context.scope_resolver),
            )),
        ))
    }

    /// Apply `update` to the in-memory settings and persist them to the
    /// settings file. The caller's [`Runtime`] keeps its stale snapshot; the
    /// CLI is single-shot so that never matters.
    pub async fn update_settings<F>(&self, update: F) -> anyhow::Result<()>
    where
        F: FnOnce(&mut AppSettings),
    {
        self.settings_application()
            .update(update)
            .await
            .map_err(|failure| anyhow::anyhow!(failure.message))
    }
}

pub struct OutboundContext {
    pub application: OutboundApplication,
    pub scope: CoreScope,
    pub capabilities: CoreCapabilityApplication,
}

#[cfg(test)]
mod tests {
    use super::Runtime;

    #[tokio::test]
    async fn default_settings_resolve_configs_under_home() {
        let temp = tempfile::tempdir().unwrap();
        let runtime = Runtime::with_home(temp.path().to_path_buf()).await.unwrap();
        assert_eq!(runtime.configs_dir().unwrap(), temp.path().join("configs"));
        assert_eq!(
            runtime.settings_file().unwrap(),
            temp.path().join("settings.toml")
        );
        assert!(runtime.settings.configs_dir.is_none());
    }

    #[tokio::test]
    async fn settings_configs_dir_redirects_the_configs_directory() {
        let temp = tempfile::tempdir().unwrap();
        let runtime = Runtime::with_home(temp.path().to_path_buf()).await.unwrap();
        runtime
            .update_settings(|settings| settings.configs_dir = Some("cloud/profiles".to_string()))
            .await
            .unwrap();

        let reloaded = Runtime::with_home(temp.path().to_path_buf()).await.unwrap();
        assert_eq!(
            reloaded.settings.configs_dir.as_deref(),
            Some("cloud/profiles")
        );
        assert_eq!(
            reloaded.configs_dir().unwrap(),
            temp.path().join("cloud/profiles")
        );
    }
}
