use async_trait::async_trait;
use infiltrator_contract::controller_policy::{ControllerEndpointIntent, ControllerEndpointState};
use lurker_core_ports::error::PortError;
use std::fmt::{self, Debug, Formatter};

/// Controller URL plus its authentication material. Secrets are carried only
/// between host adapters, private transport clients and private application
/// redaction; they never enter a UI projection or process handle.
#[derive(Clone, PartialEq, Eq)]
pub struct ControllerEndpoint {
    pub url: String,
    pub secret: Option<String>,
}

impl Debug for ControllerEndpoint {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ControllerEndpoint")
            .field("url", &self.url)
            .field("secret", &self.secret.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

/// Resolves the active controller without coupling callers to profile files or
/// a concrete HTTP client.
#[async_trait]
pub trait EndpointSource: Send + Sync {
    async fn resolve(&self) -> Result<ControllerEndpoint, PortError>;
}

/// Observes the controller policy without exposing the secret to the
/// application or surface layers.
#[async_trait]
pub trait ControllerEndpointSource: Send + Sync {
    async fn observe(&self) -> Result<ControllerEndpointState, PortError>;
}

/// Writes one typed controller policy and returns the profile readback.
///
/// The adapter owns profile decoding, secret generation/removal and the
/// workspace compare-and-save. It must never put secret material in the
/// returned state.
#[async_trait]
pub trait ControllerEndpointWriter: Send + Sync {
    async fn write(
        &self,
        intent: &ControllerEndpointIntent,
    ) -> Result<ControllerEndpointState, PortError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_redacts_the_controller_secret() {
        let endpoint = ControllerEndpoint {
            url: "http://127.0.0.1:9090".to_owned(),
            secret: Some("do-not-print".to_owned()),
        };
        let rendered = format!("{endpoint:?}");
        assert!(!rendered.contains("do-not-print"));
        assert!(rendered.contains("<redacted>"));
    }
}
