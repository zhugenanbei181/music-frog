//! Settings use-cases over the runtime-neutral settings store port.

use infiltrator_contract::runtime_settings::RuntimeProbeSettings;
use infiltrator_contract::startup_policy::{StartupPolicyIntent, StartupPolicyReadback};
use infiltrator_domain::settings::AppSettings;
use infiltrator_ports::settings_store::SettingsStore;
use lurker_core_contract::error::{ErrorCode, Failure};
use std::sync::Arc;

#[derive(Clone)]
pub struct SettingsApplication {
    store: Arc<dyn SettingsStore>,
}

impl SettingsApplication {
    pub fn new(store: Arc<dyn SettingsStore>) -> Self {
        Self { store }
    }

    pub async fn load(&self) -> Result<AppSettings, Failure> {
        self.store.load().await.map_err(Failure::from)
    }

    pub async fn load_hydrated(&self) -> Result<AppSettings, Failure> {
        self.store.load_hydrated().await.map_err(Failure::from)
    }

    /// Read the one persisted owner for runtime outbound probe parameters.
    /// Store failures remain explicit; callers must not replace them with a
    /// surface-local default target or timeout.
    pub async fn runtime_probe_settings(&self) -> Result<RuntimeProbeSettings, Failure> {
        Ok(self.load().await?.runtime_panel.probe_settings)
    }

    pub async fn save(&self, settings: &AppSettings) -> Result<(), Failure> {
        self.store.save(settings).await.map_err(Failure::from)
    }

    pub async fn update<F>(&self, update: F) -> Result<(), Failure>
    where
        F: FnOnce(&mut AppSettings),
    {
        let mut settings = self.load().await?;
        update(&mut settings);
        self.save(&settings).await
    }

    /// Reads the persisted startup path and exit semantics.
    pub async fn startup_policy(&self) -> Result<StartupPolicyReadback, Failure> {
        Ok(StartupPolicyReadback {
            policy: self.load().await?.startup,
        })
    }

    /// Validates and persists one typed startup policy, then publishes the
    /// exact value the store accepted.
    pub async fn apply_startup_policy(
        &self,
        intent: StartupPolicyIntent,
    ) -> Result<StartupPolicyReadback, Failure> {
        let policy = intent.policy.validate().map_err(|error| {
            Failure::new(
                ErrorCode::InvalidInput,
                format!("invalid startup policy: {error:?}"),
                false,
            )
        })?;
        let mut settings = self.load().await?;
        settings.startup = policy;
        self.save(&settings).await?;
        Ok(StartupPolicyReadback {
            policy: settings.startup,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use infiltrator_contract::startup_policy::{
        ExitSemantics, StartupCoreBehavior, StartupPathPolicy, StartupPolicy, StartupPresentation,
    };
    use infiltrator_ports::settings_store::SettingsStore;
    use lurker_core_ports::error::PortError;
    use std::sync::Mutex;

    struct MemorySettingsStore {
        settings: Mutex<AppSettings>,
    }

    #[async_trait]
    impl SettingsStore for MemorySettingsStore {
        async fn load(&self) -> Result<AppSettings, PortError> {
            Ok(self.settings.lock().unwrap().clone())
        }

        async fn load_hydrated(&self) -> Result<AppSettings, PortError> {
            self.load().await
        }

        async fn save(&self, settings: &AppSettings) -> Result<(), PortError> {
            *self.settings.lock().unwrap() = settings.clone();
            Ok(())
        }
    }

    fn application() -> SettingsApplication {
        SettingsApplication::new(Arc::new(MemorySettingsStore {
            settings: Mutex::new(AppSettings::default()),
        }))
    }

    #[tokio::test]
    async fn startup_policy_round_trips_and_rejects_hidden_wait() {
        let application = application();
        let silent = StartupPolicy {
            path: StartupPathPolicy::new(
                StartupPresentation::HideWindow,
                StartupCoreBehavior::ConnectActiveProfile,
            )
            .unwrap(),
            exit: ExitSemantics::ExitWithCore,
        };
        let readback = application
            .apply_startup_policy(StartupPolicyIntent { policy: silent })
            .await
            .expect("persisted silent policy");
        assert_eq!(readback.policy, silent);
        assert_eq!(application.startup_policy().await.unwrap().policy, silent);

        let illegal = StartupPolicy {
            path: StartupPathPolicy {
                presentation: StartupPresentation::HideWindow,
                core: StartupCoreBehavior::WaitForUser,
            },
            exit: ExitSemantics::StayResident,
        };
        let failure = application
            .apply_startup_policy(StartupPolicyIntent { policy: illegal })
            .await
            .expect_err("hidden wait must be rejected");
        assert_eq!(failure.code, ErrorCode::InvalidInput);
        assert_eq!(application.startup_policy().await.unwrap().policy, silent);
    }
}
