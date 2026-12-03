//! Typed network policy for fetching a subscription during profile import.
//!
//! Import never invents a transport choice. Every caller names either an
//! explicit direct fetch or an explicit loopback HTTP proxy observed from the
//! active runtime. The application validates the endpoint before a request is
//! made, so a malformed or non-loopback proxy fails closed instead of silently
//! falling back to a direct connection.

use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::net::IpAddr;
use url::{Host, Url};

/// The transport a subscription import is allowed to use.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProfileImportNetworkPolicy {
    /// Fetch directly, with no proxy.
    Direct,
    /// Fetch through an explicit loopback HTTP proxy.
    RuntimeProxy {
        /// The runtime-owned proxy endpoint.
        endpoint: String,
    },
}

impl ProfileImportNetworkPolicy {
    /// Build and validate a runtime-proxy policy.
    pub fn runtime_proxy(
        endpoint: impl Into<String>,
    ) -> Result<Self, ProfileImportNetworkPolicyError> {
        let policy = Self::RuntimeProxy {
            endpoint: endpoint.into(),
        };
        policy.validate()?;
        Ok(policy)
    }

    /// Validate the policy before any network request is attempted.
    pub fn validate(&self) -> Result<(), ProfileImportNetworkPolicyError> {
        match self {
            Self::Direct => Ok(()),
            Self::RuntimeProxy { endpoint } => validate_loopback_http_proxy(endpoint),
        }
    }
}

/// Why a profile-import network policy is not usable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileImportNetworkPolicyError {
    /// The endpoint is not a syntactically valid URL.
    InvalidUrl,
    /// Only plain HTTP proxy endpoints are supported by the shared client.
    UnsupportedScheme,
    /// The proxy must be an IP loopback address.
    NonLoopbackHost,
    /// A loopback proxy needs an explicit non-zero port.
    MissingPort,
    /// Credentials, paths, queries and fragments are not accepted.
    UnsupportedComponents,
}

impl Display for ProfileImportNetworkPolicyError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidUrl => "profile import proxy endpoint is not a valid URL",
            Self::UnsupportedScheme => "profile import proxy must use plain HTTP",
            Self::NonLoopbackHost => "profile import proxy must be a loopback IP literal",
            Self::MissingPort => "profile import proxy must use a non-zero port",
            Self::UnsupportedComponents => {
                "profile import proxy cannot carry credentials, a path, query or fragment"
            }
        };
        formatter.write_str(message)
    }
}

impl Error for ProfileImportNetworkPolicyError {}

fn validate_loopback_http_proxy(endpoint: &str) -> Result<(), ProfileImportNetworkPolicyError> {
    let url = Url::parse(endpoint).map_err(|_| ProfileImportNetworkPolicyError::InvalidUrl)?;
    if url.scheme() != "http" {
        return Err(ProfileImportNetworkPolicyError::UnsupportedScheme);
    }
    if !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(ProfileImportNetworkPolicyError::UnsupportedComponents);
    }
    let host = match url.host() {
        Some(Host::Ipv4(host)) => IpAddr::V4(host),
        Some(Host::Ipv6(host)) => IpAddr::V6(host),
        Some(Host::Domain(_)) | None => {
            return Err(ProfileImportNetworkPolicyError::NonLoopbackHost);
        }
    };
    if !host.is_loopback() {
        return Err(ProfileImportNetworkPolicyError::NonLoopbackHost);
    }
    if url.port().is_none_or(|port| port == 0) {
        return Err(ProfileImportNetworkPolicyError::MissingPort);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_and_loopback_http_proxies_are_the_only_legal_policies() {
        assert_eq!(ProfileImportNetworkPolicy::Direct.validate(), Ok(()));
        assert!(ProfileImportNetworkPolicy::runtime_proxy("http://127.0.0.1:7890").is_ok());
        assert!(ProfileImportNetworkPolicy::runtime_proxy("http://[::1]:7891").is_ok());
    }

    #[test]
    fn a_non_loopback_or_malformed_proxy_fails_closed() {
        for endpoint in [
            "http://example.com:7890",
            "https://127.0.0.1:7890",
            "http://127.0.0.1",
            "http://127.0.0.1:0",
            "http://user:pass@127.0.0.1:7890",
            "http://127.0.0.1:7890/path",
        ] {
            assert!(
                ProfileImportNetworkPolicy::runtime_proxy(endpoint).is_err(),
                "{endpoint} must be rejected"
            );
        }
    }
}
