//! Behavior test for the host-owned launch-at-login readback (CORE-098).
//!
//! The settings page publishes what the host confirmed: a registered
//! application reads as on, and a host that cannot answer reads as
//! unobserved — never as "off".

use super::*;
use async_trait::async_trait;
use infiltrator_application::autostart_application::AutostartApplication;
use infiltrator_application::core_application::CoreApplication;
use infiltrator_application::settings_application::SettingsApplication;
use infiltrator_domain::settings::AppSettings;
use infiltrator_ports::application_runtime::{
    ApplicationFuture, ApplicationRuntime, ApplicationSleep,
};
use infiltrator_ports::autostart::AutostartPort;
use infiltrator_ports::settings_store::SettingsStore;
use lurker_core_contract::core_process::CoreProcessStartContext;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_ports::core_process::{CoreProcess, CoreReadiness};
use lurker_core_ports::error::PortError;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::runtime::Builder;
use tokio::time::sleep;

struct TestRuntime;

impl ApplicationRuntime for TestRuntime {
    fn block_on(&self, future: ApplicationFuture) {
        Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(future);
    }

    fn sleep(&self, duration: Duration) -> ApplicationSleep<'_> {
        Box::pin(sleep(duration))
    }
}

struct TestProcess;

#[async_trait]
impl CoreProcess for TestProcess {
    fn core_identity(&self) -> Option<CoreIdentity> {
        Some(CoreIdentity::new(
            EngineId::new("concord").expect("test engine ID"),
            CoreInstanceId::new("autostart-readback").expect("test instance ID"),
            None,
        ))
    }

    async fn start(&self, _context: CoreProcessStartContext) -> Result<(), PortError> {
        Ok(())
    }

    async fn stop(&self) -> Result<(), PortError> {
        Ok(())
    }

    async fn status(&self) -> Result<CoreLifecycle, PortError> {
        Ok(CoreLifecycle::Ready)
    }

    fn controller_endpoint(&self) -> Option<String> {
        None
    }
}

struct TestReadiness;

#[async_trait]
impl CoreReadiness for TestReadiness {
    async fn probe(&self) -> Result<String, PortError> {
        Ok("ready".to_owned())
    }
}

/// The host's registration state; `None` means the host cannot answer.
struct TestAutostart {
    state: Mutex<Option<bool>>,
}

impl TestAutostart {
    fn registered(enabled: bool) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(Some(enabled)),
        })
    }

    fn silent() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(None),
        })
    }
}

#[async_trait]
impl AutostartPort for TestAutostart {
    async fn enabled(&self) -> Result<bool, PortError> {
        self.state
            .lock()
            .expect("autostart state")
            .ok_or_else(|| PortError::Failed("the host did not answer".to_owned()))
    }

    async fn set_enabled(&self, enabled: bool) -> Result<(), PortError> {
        *self.state.lock().expect("autostart state") = Some(enabled);
        Ok(())
    }
}

struct TestSettingsStore;

#[async_trait]
impl SettingsStore for TestSettingsStore {
    async fn load(&self) -> Result<AppSettings, PortError> {
        Ok(AppSettings::default())
    }

    async fn load_hydrated(&self) -> Result<AppSettings, PortError> {
        Ok(AppSettings::default())
    }

    async fn save(&self, _settings: &AppSettings) -> Result<(), PortError> {
        Ok(())
    }
}

fn reader(autostart: Arc<TestAutostart>) -> ProductSurfaceReader {
    let core = Arc::new(CoreApplication::new(
        Arc::new(TestProcess),
        Arc::new(TestReadiness),
        Arc::new(TestRuntime),
    ));
    ProductSurfaceReader::new(core, SurfaceKind::BevyDesktop, HostKind::Desktop)
        .with_settings(SettingsApplication::new(Arc::new(TestSettingsStore)))
        .with_autostart(AutostartApplication::new(autostart))
}

#[tokio::test]
async fn the_settings_page_publishes_the_registration_the_host_confirmed() {
    let reader = reader(TestAutostart::registered(true));
    let snapshot = reader.read().await.expect("surface read");
    let settings = snapshot
        .pages
        .settings
        .data
        .as_ref()
        .expect("the settings page carries the readback");
    assert_eq!(settings.autostart, Some(true));
}

#[tokio::test]
async fn a_host_that_cannot_answer_reads_as_unobserved() {
    let reader = reader(TestAutostart::silent());
    let snapshot = reader.read().await.expect("surface read");
    let settings = snapshot
        .pages
        .settings
        .data
        .as_ref()
        .expect("the settings page carries the readback");
    assert_eq!(settings.autostart, None);
}
