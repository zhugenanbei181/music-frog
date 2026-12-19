//! Behavior test for the CORE-099 typed Core-channel and WebDAV readbacks.
//!
//! The settings page publishes what the typed owner observed. A channel the
//! owner never published stays unobserved; a WebDAV readback carries only
//! public fields, never the password.

use super::*;
use async_trait::async_trait;
use infiltrator_application::core_application::CoreApplication;
use infiltrator_application::core_settings_application::CoreSettingsApplication;
use infiltrator_application::settings_application::SettingsApplication;
use infiltrator_contract::version::ReleaseChannelId;
use infiltrator_domain::settings::{AppSettings, WebDavConfig};
use infiltrator_ports::application_runtime::{
    ApplicationFuture, ApplicationRuntime, ApplicationSleep,
};
use infiltrator_ports::secure_store::SecureStore;
use infiltrator_ports::settings_store::SettingsStore;
use lurker_core_contract::core_process::CoreProcessStartContext;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_ports::core_process::{CoreProcess, CoreReadiness};
use lurker_core_ports::error::PortError;
use std::collections::HashMap;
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
            CoreInstanceId::new("core-settings-readback").expect("test instance ID"),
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

struct TestSettings {
    settings: Mutex<AppSettings>,
}

#[async_trait]
impl SettingsStore for TestSettings {
    async fn load(&self) -> Result<AppSettings, PortError> {
        Ok(self.settings.lock().expect("settings").clone())
    }

    async fn load_hydrated(&self) -> Result<AppSettings, PortError> {
        self.load().await
    }

    async fn save(&self, settings: &AppSettings) -> Result<(), PortError> {
        *self.settings.lock().expect("settings") = settings.clone();
        Ok(())
    }
}

#[derive(Default)]
struct TestSecrets {
    values: Mutex<HashMap<String, String>>,
}

#[async_trait]
impl SecureStore for TestSecrets {
    async fn get(&self, _namespace: &str, key: &str) -> Result<Option<String>, PortError> {
        Ok(self.values.lock().expect("secrets").get(key).cloned())
    }

    async fn set(&self, _namespace: &str, key: &str, value: &str) -> Result<(), PortError> {
        self.values
            .lock()
            .expect("secrets")
            .insert(key.to_owned(), value.to_owned());
        Ok(())
    }

    async fn delete(&self, _namespace: &str, key: &str) -> Result<(), PortError> {
        self.values.lock().expect("secrets").remove(key);
        Ok(())
    }
}

fn reader(settings: Arc<TestSettings>, secrets: Arc<TestSecrets>) -> ProductSurfaceReader {
    let core = Arc::new(CoreApplication::new(
        Arc::new(TestProcess),
        Arc::new(TestReadiness),
        Arc::new(TestRuntime),
    ));
    ProductSurfaceReader::new(core, SurfaceKind::BevyDesktop, HostKind::Desktop)
        .with_settings(SettingsApplication::new(settings.clone()))
        .with_core_settings(CoreSettingsApplication::new(settings, secrets))
}

#[tokio::test]
async fn the_settings_page_publishes_the_typed_channel_and_public_webdav_fields() {
    let settings = Arc::new(TestSettings {
        settings: Mutex::new({
            AppSettings {
                core_channel: "alpha".to_owned(),
                webdav: WebDavConfig {
                    enabled: true,
                    url: "https://dav.example.com".to_owned(),
                    username: "user".to_owned(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }),
    });
    let secrets = Arc::new(TestSecrets::default());
    secrets
        .values
        .lock()
        .expect("secrets")
        .insert("webdav:password".to_owned(), "s3cret".to_owned());
    let snapshot = reader(settings, secrets)
        .read()
        .await
        .expect("surface read");
    let page = snapshot
        .pages
        .settings
        .data
        .as_ref()
        .expect("settings page");
    assert_eq!(page.core_channel_selection, Some(ReleaseChannelId::alpha()));
    let webdav = page
        .webdav_credentials
        .as_ref()
        .expect("typed WebDAV readback");
    assert_eq!(webdav.url, "https://dav.example.com");
    assert_eq!(webdav.password_present, Some(true));
    let serialized = serde_json::to_string(&page).expect("serialize page");
    assert!(!serialized.contains("s3cret"), "the password must not leak");
}
