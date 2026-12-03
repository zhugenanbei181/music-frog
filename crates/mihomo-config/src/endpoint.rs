//! Profile-backed controller endpoint adapter.

use crate::manager::ConfigManager;
use crate::profile_workspace_store;
use crate::yaml;
use async_trait::async_trait;
use infiltrator_contract::controller::ControllerAuthStatus;
use infiltrator_contract::controller_policy::{
    ControllerBinding, ControllerEndpointIntent, ControllerEndpointState, ControllerPolicy,
    ControllerSecretIntent, ControllerSecretPolicy,
};
use infiltrator_ports::endpoint::{
    ControllerEndpoint, ControllerEndpointSource, ControllerEndpointWriter, EndpointSource,
};
use infiltrator_ports::profile_store::ProfileStore;
use infiltrator_ports::secure_store::SecureStore;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::profile_document_identity::ProfileId;
use lurker_core_ports::error::PortError;
use mihomo_driver::error::MihomoError;
use ring::rand::{SecureRandom, SystemRandom};
use std::net::IpAddr;
use std::str::FromStr;
use std::sync::Arc;
use yaml_rust2::{Yaml, YamlLoader};

/// Resolves the active profile's controller URL and secret on demand.
///
/// Keeping this adapter in `mihomo-config` makes profile parsing a config
/// concern; the application and lifecycle layers only see the neutral port.
pub struct ProfileEndpointSource<S: SecureStore> {
    config: Arc<ConfigManager<S>>,
}

impl<S: SecureStore> ProfileEndpointSource<S> {
    pub fn new(config: Arc<ConfigManager<S>>) -> Self {
        Self { config }
    }

    async fn active_profile(&self) -> Result<ProfileId, PortError> {
        let profile = ProfileStore::get_current(self.config.engine_profile_store()).await?;
        ProfileId::new(profile).map_err(|error| {
            PortError::Rejected(Failure::new(
                ErrorCode::InvalidInput,
                error.to_string(),
                false,
            ))
        })
    }

    async fn read_document(&self, profile: &ProfileId) -> Result<Yaml, PortError> {
        let content = self
            .config
            .load(profile.as_str())
            .await
            .map_err(|error| PortError::Io(error.to_string()))?;
        let mut documents = YamlLoader::load_from_str(&content)
            .map_err(|error| PortError::Io(format!("invalid profile YAML: {error}")))?;
        documents
            .drain(..)
            .next()
            .ok_or_else(|| PortError::Io("profile document is empty".to_owned()))
    }

    fn endpoint_from_document(document: &Yaml) -> (String, Option<String>) {
        let controller = document["external-controller"]
            .as_str()
            .unwrap_or("127.0.0.1:9090");
        let url = if controller.starts_with(':') {
            format!("http://127.0.0.1{controller}")
        } else if controller.starts_with("http://") || controller.starts_with("https://") {
            controller.to_owned()
        } else {
            format!("http://{controller}")
        };
        let secret = document["secret"]
            .as_str()
            .filter(|secret| !secret.trim().is_empty())
            .map(str::to_owned);
        (url, secret)
    }

    pub async fn resolve_profile(
        &self,
        profile: &ProfileId,
    ) -> Result<ControllerEndpoint, PortError> {
        let document = self.read_document(profile).await?;
        let (url, secret) = Self::endpoint_from_document(&document);
        Ok(ControllerEndpoint { url, secret })
    }

    pub async fn observe_profile(
        &self,
        profile: &ProfileId,
    ) -> Result<ControllerEndpointState, PortError> {
        let document = self.read_document(profile).await?;
        let (url, secret) = Self::endpoint_from_document(&document);
        let auth = if secret.is_some() {
            ControllerAuthStatus::Secured
        } else {
            ControllerAuthStatus::Missing
        };
        let Some(port) = loopback_port(&url) else {
            return Ok(ControllerEndpointState::Unsupported {
                reason: "Mihomo controller must be an HTTP loopback IP endpoint".to_owned(),
            });
        };
        Ok(ControllerEndpointState::Observed {
            policy: ControllerPolicy {
                binding: ControllerBinding::HttpLoopback { port },
                secret: ControllerSecretPolicy::Managed,
            },
            auth,
        })
    }

    async fn write_profile(
        &self,
        profile: &ProfileId,
        intent: &ControllerEndpointIntent,
    ) -> Result<ControllerEndpointState, PortError> {
        intent.validate().map_err(PortError::Rejected)?;
        let workspace = self.config.read_workspace(profile).await?;
        let content = String::from_utf8(workspace.document.raw_bytes.clone())
            .map_err(|error| PortError::Io(format!("profile YAML is not UTF-8: {error}")))?;
        let mut document =
            yaml::load_yaml(&content).map_err(profile_workspace_store::config_error)?;
        let ControllerBinding::HttpLoopback { port } = &intent.binding;
        yaml::set_str(
            &mut document,
            "external-controller",
            &format!("127.0.0.1:{port}"),
        )
        .map_err(profile_workspace_store::config_error)?;
        match intent.secret {
            ControllerSecretIntent::Preserve => {}
            ControllerSecretIntent::Managed => {
                ensure_controller_secret(&mut document)
                    .map_err(profile_workspace_store::config_error)?;
            }
            ControllerSecretIntent::Clear => remove_controller_secret(&mut document),
        }
        let updated = yaml::to_string(&document).map_err(profile_workspace_store::config_error)?;
        self.config
            .persist_derived_workspace_content(&workspace, &updated)
            .await
            .map_err(profile_workspace_store::config_error)?;
        self.observe_profile(profile).await
    }
}

#[async_trait]
impl<S: SecureStore> EndpointSource for ProfileEndpointSource<S> {
    async fn resolve(&self) -> Result<ControllerEndpoint, PortError> {
        self.resolve_profile(&self.active_profile().await?).await
    }
}

#[async_trait]
impl<S: SecureStore> ControllerEndpointSource for ProfileEndpointSource<S> {
    async fn observe(&self) -> Result<ControllerEndpointState, PortError> {
        self.observe_profile(&self.active_profile().await?).await
    }
}

#[async_trait]
impl<S: SecureStore> ControllerEndpointWriter for ProfileEndpointSource<S> {
    async fn write(
        &self,
        intent: &ControllerEndpointIntent,
    ) -> Result<ControllerEndpointState, PortError> {
        self.write_profile(&self.active_profile().await?, intent)
            .await
    }
}

/// Extract the port of an explicit HTTP loopback controller URL.
///
/// This intentionally mirrors the transport's security boundary: only an IP
/// literal in the loopback range is accepted. Domain names, HTTPS, userinfo,
/// paths, queries, fragments and port zero are unsupported.
fn loopback_port(raw: &str) -> Option<u16> {
    let raw = raw.trim();
    let address = raw.strip_prefix("http://")?;
    if address.contains(['/', '?', '#', '@']) {
        return None;
    }
    let (host, port) = if let Some(rest) = address.strip_prefix('[') {
        let (host, rest) = rest.split_once(']')?;
        let port = rest.strip_prefix(':')?;
        (host, port)
    } else {
        address.rsplit_once(':')?
    };
    let host = IpAddr::from_str(host).ok()?;
    if !host.is_loopback() {
        return None;
    }
    let port = port.parse::<u16>().ok()?;
    (port != 0).then_some(port)
}

fn ensure_controller_secret(document: &mut Yaml) -> Result<(), MihomoError> {
    if yaml::get_str(document, "secret").is_some_and(|secret| !secret.trim().is_empty()) {
        return Ok(());
    }
    let mut bytes = [0_u8; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| MihomoError::Config("unable to generate controller secret".to_owned()))?;
    let mut secret = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(secret, "{byte:02x}");
    }
    yaml::set_str(document, "secret", &secret)
}

fn remove_controller_secret(document: &mut Yaml) {
    if let Yaml::Hash(hash) = document {
        hash.remove(&Yaml::String("secret".to_owned()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manager::ConfigManager;
    use tempfile::tempdir;

    struct TestStore;

    #[async_trait]
    impl SecureStore for TestStore {
        async fn get(&self, _namespace: &str, _key: &str) -> Result<Option<String>, PortError> {
            Ok(None)
        }

        async fn set(&self, _namespace: &str, _key: &str, _value: &str) -> Result<(), PortError> {
            Ok(())
        }

        async fn delete(&self, _namespace: &str, _key: &str) -> Result<(), PortError> {
            Ok(())
        }
    }

    fn manager() -> Arc<ConfigManager<TestStore>> {
        let home = tempdir().unwrap().keep();
        Arc::new(ConfigManager::with_home_and_store(home, TestStore).unwrap())
    }

    #[test]
    fn loopback_policy_accepts_explicit_ipv4_and_ipv6() {
        assert_eq!(loopback_port("http://127.0.0.1:9090"), Some(9090));
        assert_eq!(loopback_port("http://127.12.0.1:9091"), Some(9091));
        assert_eq!(loopback_port("http://[::1]:9092"), Some(9092));
    }

    #[test]
    fn loopback_policy_rejects_domains_https_paths_and_zero() {
        assert_eq!(loopback_port("https://127.0.0.1:9090"), None);
        assert_eq!(loopback_port("http://localhost:9090"), None);
        assert_eq!(loopback_port("http://127.0.0.1:9090/path"), None);
        assert_eq!(loopback_port("http://127.0.0.1:0"), None);
    }

    #[test]
    fn endpoint_document_reads_url_and_secret_together() {
        let document =
            YamlLoader::load_from_str("external-controller: 127.0.0.1:9090\nsecret: token\n")
                .unwrap()
                .remove(0);
        assert_eq!(
            ProfileEndpointSource::<TestStore>::endpoint_from_document(&document),
            ("http://127.0.0.1:9090".to_owned(), Some("token".to_owned()))
        );
    }

    #[tokio::test]
    async fn observe_reports_unsupported_for_non_loopback() {
        let manager = manager();
        let source = ProfileEndpointSource::new(manager.clone());
        let profile = ProfileId::new("main".to_owned()).unwrap();
        manager
            .save_inactive_profile("main", "external-controller: example.com:9090\n")
            .await
            .unwrap();
        let state = source.observe_profile(&profile).await.unwrap();
        assert!(matches!(state, ControllerEndpointState::Unsupported { .. }));
    }

    #[tokio::test]
    async fn writer_updates_port_and_secret_policy_then_reads_back() {
        let manager = manager();
        let source = ProfileEndpointSource::new(manager.clone());
        let profile = ProfileId::new("main".to_owned()).unwrap();
        manager
            .save_inactive_profile(
                "main",
                "mode: rule\nexternal-controller: 127.0.0.1:9090\nsecret: old-token\n",
            )
            .await
            .unwrap();

        let secured = source
            .write_profile(
                &profile,
                &ControllerEndpointIntent {
                    expected_revision: 0,
                    binding: ControllerBinding::HttpLoopback { port: 9091 },
                    secret: ControllerSecretIntent::Managed,
                },
            )
            .await
            .unwrap();
        assert!(matches!(
            secured,
            ControllerEndpointState::Observed {
                policy: ControllerPolicy {
                    binding: ControllerBinding::HttpLoopback { port: 9091 },
                    ..
                },
                auth: ControllerAuthStatus::Secured,
            }
        ));
        let document = yaml::load_yaml(&manager.load("main").await.unwrap()).unwrap();
        assert_eq!(
            yaml::get_str(&document, "external-controller").as_deref(),
            Some("127.0.0.1:9091")
        );
        assert_eq!(
            yaml::get_str(&document, "secret").as_deref(),
            Some("old-token")
        );

        let cleared = source
            .write_profile(
                &profile,
                &ControllerEndpointIntent {
                    expected_revision: 0,
                    binding: ControllerBinding::HttpLoopback { port: 9092 },
                    secret: ControllerSecretIntent::Clear,
                },
            )
            .await
            .unwrap();
        assert!(matches!(
            cleared,
            ControllerEndpointState::Observed {
                auth: ControllerAuthStatus::Missing,
                ..
            }
        ));
        assert!(!manager.load("main").await.unwrap().contains("secret:"));
    }

    #[tokio::test]
    async fn writer_managed_secret_generates_one_when_missing() {
        let manager = manager();
        let source = ProfileEndpointSource::new(manager.clone());
        let profile = ProfileId::new("main".to_owned()).unwrap();
        manager
            .save_inactive_profile("main", "external-controller: 127.0.0.1:9090\n")
            .await
            .unwrap();

        let state = source
            .write_profile(
                &profile,
                &ControllerEndpointIntent {
                    expected_revision: 0,
                    binding: ControllerBinding::HttpLoopback { port: 9090 },
                    secret: ControllerSecretIntent::Managed,
                },
            )
            .await
            .unwrap();
        assert!(matches!(
            state,
            ControllerEndpointState::Observed {
                auth: ControllerAuthStatus::Secured,
                ..
            }
        ));
        let document = yaml::load_yaml(&manager.load("main").await.unwrap()).unwrap();
        let secret = yaml::get_str(&document, "secret").unwrap();
        assert_eq!(secret.len(), 64);
        assert!(secret.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }
}
