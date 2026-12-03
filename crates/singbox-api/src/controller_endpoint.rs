//! Product-owned sing-box controller policy and endpoint source.
//!
//! The neutral `singbox-driver` crate owns the transport preflight: it proves
//! that the profile exposes a loopback socket address and turns the secret
//! into a redacted bearer authorization. This module maps that one preflight
//! into the shared [`ControllerPolicy`] vocabulary so sing-box and Mihomo
//! publish the same port/auth facts to the application and surfaces.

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
use infiltrator_ports::profile_workspace::{ProfileWorkspacePurpose, ProfileWorkspaceUpdate};
use lurker_core_contract::active_profile_reference::ActiveProfileReferenceState;
use lurker_core_contract::capability::Capability;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::profile_document_identity::ProfileId;
use lurker_core_ports::error::PortError;
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::{Map, Value};
use singbox_driver::api::controller_configuration::{
    SingBoxControllerConfiguration, SingBoxControllerConfigurationError,
};
use singbox_driver::api::http::SingBoxControllerAuthorization;
use std::sync::Arc;

/// One sing-box profile's validated controller policy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SingBoxControllerPolicy {
    configuration: SingBoxControllerConfiguration,
    policy: ControllerPolicy,
    auth: ControllerAuthStatus,
}

impl SingBoxControllerPolicy {
    /// Maps the neutral transport preflight into the shared policy.
    ///
    /// A profile without a native Clash API is a typed `Unsupported` state,
    /// not an invented endpoint. Invalid JSON, a public bind address, an
    /// ephemeral port and a non-string secret all keep their existing
    /// transport rejection but are published as the same product state.
    pub fn from_profile_json(raw_bytes: &[u8]) -> Result<Self, ControllerEndpointState> {
        let configuration = SingBoxControllerConfiguration::from_profile_json(raw_bytes)
            .map_err(unsupported_state)?;
        let port = configuration.address().port();
        let auth = match configuration.authorization() {
            SingBoxControllerAuthorization::NoSecret => ControllerAuthStatus::Missing,
            SingBoxControllerAuthorization::BearerToken(_) => ControllerAuthStatus::Secured,
        };
        Ok(Self {
            configuration,
            policy: ControllerPolicy {
                binding: ControllerBinding::HttpLoopback { port },
                secret: ControllerSecretPolicy::Managed,
            },
            auth,
        })
    }

    /// The neutral transport configuration used by the Clash API client.
    pub fn configuration(&self) -> &SingBoxControllerConfiguration {
        &self.configuration
    }

    /// The shared controller policy.
    pub fn policy(&self) -> &ControllerPolicy {
        &self.policy
    }

    /// The authentication status without secret material.
    pub fn auth(&self) -> ControllerAuthStatus {
        self.auth
    }

    /// The endpoint and secret for the private transport client.
    pub fn endpoint(&self) -> ControllerEndpoint {
        let secret = match self.configuration.authorization() {
            SingBoxControllerAuthorization::NoSecret => None,
            SingBoxControllerAuthorization::BearerToken(secret) => Some(secret.clone()),
        };
        ControllerEndpoint {
            url: self.configuration.endpoint(),
            secret,
        }
    }

    /// The shared observation state.
    pub fn observation(&self) -> ControllerEndpointState {
        ControllerEndpointState::Observed {
            policy: self.policy.clone(),
            auth: self.auth,
        }
    }
}

fn unsupported_state(error: SingBoxControllerConfigurationError) -> ControllerEndpointState {
    let reason = match error {
        SingBoxControllerConfigurationError::ClashApiDisabled => {
            "sing-box profile has no experimental.clash_api controller"
        }
        SingBoxControllerConfigurationError::InvalidJson => "sing-box profile is not valid JSON",
        SingBoxControllerConfigurationError::InvalidExternalController => {
            "sing-box external_controller is not a socket address"
        }
        SingBoxControllerConfigurationError::ExternalControllerNotLoopback => {
            "sing-box external_controller must bind to loopback"
        }
        SingBoxControllerConfigurationError::ExternalControllerHasEphemeralPort => {
            "sing-box external_controller must use a fixed non-zero port"
        }
        SingBoxControllerConfigurationError::InvalidSecret => {
            "sing-box Clash API secret must be a string"
        }
    };
    ControllerEndpointState::Unsupported {
        reason: reason.to_owned(),
    }
}

/// Resolves the active sing-box profile through the shared controller source.
///
/// Both `EndpointSource` and `ControllerEndpointSource` read the same profile
/// workspace. The secret crosses only the private transport boundary; the
/// observation carries the policy and auth status.
pub struct SingBoxControllerEndpointSource {
    profiles: Arc<dyn ProfileStore>,
}

impl SingBoxControllerEndpointSource {
    /// Creates the source over the active profile store.
    pub fn new(profiles: Arc<dyn ProfileStore>) -> Self {
        Self { profiles }
    }

    async fn policy(&self) -> Result<SingBoxControllerPolicy, PortError> {
        let profile = self.active_profile().await?;
        let workspace = self.profiles.load_workspace(&profile).await?;
        SingBoxControllerPolicy::from_profile_json(&workspace.document.raw_bytes)
            .map_err(unsupported_port_error)
    }

    async fn active_profile(&self) -> Result<ProfileId, PortError> {
        ProfileId::new(self.profiles.get_current().await?).map_err(|error| {
            PortError::Rejected(Failure::new(
                ErrorCode::InvalidInput,
                error.to_string(),
                false,
            ))
        })
    }

    async fn write_profile(
        &self,
        intent: &ControllerEndpointIntent,
    ) -> Result<ControllerEndpointState, PortError> {
        intent.validate().map_err(PortError::Rejected)?;
        let profile = self.active_profile().await?;
        let workspace = self.profiles.load_workspace(&profile).await?;
        let document_bytes = update_profile_document(&workspace.document.raw_bytes, intent)?;
        let update = ProfileWorkspaceUpdate {
            purpose: ProfileWorkspacePurpose::Derived,
            document_bytes,
            sidecar_bytes: workspace.sidecar_bytes.clone(),
        };
        let reference = self.profiles.read_active_profile_reference().await?;
        let saved = match reference {
            ActiveProfileReferenceState::Selected(reference)
                if reference.engine_id == self.profiles.engine_id()
                    && reference.profile_id == profile =>
            {
                self.profiles
                    .compare_and_save_unowned_active_derived_document(
                        reference,
                        workspace.identity(),
                        &update,
                    )
                    .await?
            }
            _ => {
                self.profiles
                    .compare_and_save_inactive_workspace(&workspace.identity(), &update)
                    .await?
            }
        };
        SingBoxControllerPolicy::from_profile_json(&saved.document.raw_bytes)
            .map(|policy| policy.observation())
            .map_err(unsupported_port_error)
    }
}

fn unsupported_port_error(state: ControllerEndpointState) -> PortError {
    match state {
        ControllerEndpointState::Unsupported { reason } => {
            PortError::unsupported(Capability::CoreLifecycle, reason)
        }
        other => PortError::Rejected(Failure::new(
            ErrorCode::InvalidState,
            format!("unexpected controller state: {other:?}"),
            true,
        )),
    }
}

#[async_trait]
impl EndpointSource for SingBoxControllerEndpointSource {
    async fn resolve(&self) -> Result<ControllerEndpoint, PortError> {
        Ok(self.policy().await?.endpoint())
    }
}

#[async_trait]
impl ControllerEndpointSource for SingBoxControllerEndpointSource {
    async fn observe(&self) -> Result<ControllerEndpointState, PortError> {
        Ok(self.policy().await?.observation())
    }
}

#[async_trait]
impl ControllerEndpointWriter for SingBoxControllerEndpointSource {
    async fn write(
        &self,
        intent: &ControllerEndpointIntent,
    ) -> Result<ControllerEndpointState, PortError> {
        self.write_profile(intent).await
    }
}

fn clash_api_object(document: &mut Value) -> Result<&mut Map<String, Value>, PortError> {
    let root = document.as_object_mut().ok_or_else(|| {
        PortError::unsupported(
            Capability::CoreLifecycle,
            "sing-box profile JSON root must be an object",
        )
    })?;
    let experimental = root
        .entry("experimental".to_owned())
        .or_insert_with(|| Value::Object(Map::new()));
    let experimental = experimental.as_object_mut().ok_or_else(|| {
        PortError::unsupported(
            Capability::CoreLifecycle,
            "sing-box experimental section must be an object",
        )
    })?;
    let clash_api = experimental
        .entry("clash_api".to_owned())
        .or_insert_with(|| Value::Object(Map::new()));
    clash_api.as_object_mut().ok_or_else(|| {
        PortError::unsupported(
            Capability::CoreLifecycle,
            "sing-box clash_api section must be an object",
        )
    })
}

fn update_profile_document(
    raw_bytes: &[u8],
    intent: &ControllerEndpointIntent,
) -> Result<Vec<u8>, PortError> {
    let mut document: Value = serde_json::from_slice(raw_bytes)
        .map_err(|error| PortError::Io(format!("invalid sing-box profile JSON: {error}")))?;
    let clash_api = clash_api_object(&mut document)?;
    let ControllerBinding::HttpLoopback { port } = &intent.binding;
    clash_api.insert(
        "external_controller".to_owned(),
        Value::String(format!("127.0.0.1:{port}")),
    );
    match intent.secret {
        ControllerSecretIntent::Preserve => {}
        ControllerSecretIntent::Managed => {
            if !clash_api
                .get("secret")
                .and_then(Value::as_str)
                .is_some_and(|secret| !secret.trim().is_empty())
            {
                clash_api.insert("secret".to_owned(), Value::String(generate_secret()?));
            }
        }
        ControllerSecretIntent::Clear => {
            clash_api.remove("secret");
        }
    }
    serde_json::to_vec_pretty(&document)
        .map_err(|error| PortError::Io(format!("encode sing-box profile JSON: {error}")))
}

fn generate_secret() -> Result<String, PortError> {
    let mut bytes = [0_u8; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| PortError::Failed("unable to generate controller secret".to_owned()))?;
    let mut secret = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(secret, "{byte:02x}");
    }
    Ok(secret)
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::controller_policy::ControllerEndpointObservation;

    fn profile(raw: &str) -> Vec<u8> {
        raw.as_bytes().to_vec()
    }

    #[test]
    fn loopback_profile_maps_to_shared_policy_and_auth() {
        let policy = SingBoxControllerPolicy::from_profile_json(&profile(
            r#"{"experimental":{"clash_api":{"external_controller":"127.0.0.1:9090","secret":"private-token"}}}"#,
        ))
        .expect("configured loopback controller");

        assert_eq!(
            policy.policy().binding,
            ControllerBinding::HttpLoopback { port: 9090 }
        );
        assert_eq!(policy.policy().secret, ControllerSecretPolicy::Managed);
        assert_eq!(policy.auth(), ControllerAuthStatus::Secured);
        assert_eq!(
            policy.observation(),
            ControllerEndpointState::Observed {
                policy: ControllerPolicy {
                    binding: ControllerBinding::HttpLoopback { port: 9090 },
                    secret: ControllerSecretPolicy::Managed,
                },
                auth: ControllerAuthStatus::Secured,
            }
        );
        let endpoint = policy.endpoint();
        assert_eq!(endpoint.url, "http://127.0.0.1:9090");
        assert_eq!(endpoint.secret.as_deref(), Some("private-token"));
    }

    #[test]
    fn missing_clash_api_is_typed_unsupported() {
        let state = SingBoxControllerPolicy::from_profile_json(br#"{"outbounds":[]}"#)
            .expect_err("no native controller");
        assert!(matches!(state, ControllerEndpointState::Unsupported { .. }));
        let observation = ControllerEndpointObservation { revision: 1, state };
        assert_eq!(observation.port(), None);
    }

    #[test]
    fn public_bind_and_ephemeral_port_are_unsupported() {
        for raw in [
            r#"{"experimental":{"clash_api":{"external_controller":"0.0.0.0:9090"}}}"#,
            r#"{"experimental":{"clash_api":{"external_controller":"127.0.0.1:0"}}}"#,
            r#"{"experimental":{"clash_api":{"external_controller":"https://127.0.0.1:9090"}}}"#,
        ] {
            let state = SingBoxControllerPolicy::from_profile_json(raw.as_bytes())
                .expect_err("rejected controller");
            assert!(matches!(state, ControllerEndpointState::Unsupported { .. }));
        }
    }

    #[test]
    fn no_secret_is_missing_auth_without_inventing_one() {
        let policy = SingBoxControllerPolicy::from_profile_json(
            br#"{"experimental":{"clash_api":{"external_controller":"[::1]:9091"}}}"#,
        )
        .expect("loopback controller without secret");
        assert_eq!(policy.auth(), ControllerAuthStatus::Missing);
        assert_eq!(policy.endpoint().url, "http://[::1]:9091");
        assert_eq!(policy.endpoint().secret, None);
    }

    #[test]
    fn write_updates_port_and_preserves_an_existing_secret() {
        let updated = update_profile_document(
            br#"{"outbounds":[],"experimental":{"clash_api":{"external_controller":"127.0.0.1:9090","secret":"private-token"}}}"#,
            &ControllerEndpointIntent {
                expected_revision: 0,
                binding: ControllerBinding::HttpLoopback { port: 9092 },
                secret: ControllerSecretIntent::Preserve,
            },
        )
        .unwrap();
        let document: Value = serde_json::from_slice(&updated).unwrap();
        assert_eq!(
            document["experimental"]["clash_api"]["external_controller"],
            "127.0.0.1:9092"
        );
        assert_eq!(
            document["experimental"]["clash_api"]["secret"],
            "private-token"
        );
    }

    #[test]
    fn write_managed_secret_generates_only_when_missing() {
        let updated = update_profile_document(
            br#"{"outbounds":[]}"#,
            &ControllerEndpointIntent {
                expected_revision: 0,
                binding: ControllerBinding::HttpLoopback { port: 9093 },
                secret: ControllerSecretIntent::Managed,
            },
        )
        .unwrap();
        let policy = SingBoxControllerPolicy::from_profile_json(&updated).unwrap();
        assert_eq!(policy.auth(), ControllerAuthStatus::Secured);
        assert_eq!(policy.endpoint().secret.as_deref().map(str::len), Some(64));
    }

    #[test]
    fn write_clear_removes_the_secret() {
        let updated = update_profile_document(
            br#"{"experimental":{"clash_api":{"external_controller":"127.0.0.1:9090","secret":"private-token"}}}"#,
            &ControllerEndpointIntent {
                expected_revision: 0,
                binding: ControllerBinding::HttpLoopback { port: 9094 },
                secret: ControllerSecretIntent::Clear,
            },
        )
        .unwrap();
        let policy = SingBoxControllerPolicy::from_profile_json(&updated).unwrap();
        assert_eq!(policy.auth(), ControllerAuthStatus::Missing);
        assert_eq!(policy.endpoint().secret, None);
    }

    #[test]
    fn write_rejects_a_non_object_profile_without_panicking() {
        assert!(
            update_profile_document(
                b"[]",
                &ControllerEndpointIntent {
                    expected_revision: 0,
                    binding: ControllerBinding::HttpLoopback { port: 9090 },
                    secret: ControllerSecretIntent::Preserve,
                },
            )
            .is_err()
        );
    }
}
