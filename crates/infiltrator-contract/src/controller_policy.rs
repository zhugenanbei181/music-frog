//! Authoritative controller policy and observation vocabulary.
//!
//! The controller secret is deliberately absent from this module. Hosts keep
//! the secret in their private transport adapter; surfaces receive only the
//! policy, the authentication status, and a monotonically increasing revision.

use crate::controller::ControllerAuthStatus;
use lurker_core_contract::error::{ErrorCode, Failure};
use serde::{Deserialize, Serialize};

/// The only controller binding currently supported by the product.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ControllerBinding {
    /// An explicit HTTP endpoint on a loopback IP literal.
    HttpLoopback { port: u16 },
}

impl ControllerBinding {
    /// Construct a loopback binding, rejecting the ephemeral port zero.
    pub fn http_loopback(port: u16) -> Result<Self, String> {
        if port == 0 {
            return Err("controller port must be non-zero".to_owned());
        }
        Ok(Self::HttpLoopback { port })
    }
}

/// Policy for the controller secret.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControllerSecretPolicy {
    /// The controller can run without authentication.
    Optional,
    /// The controller requires a non-empty secret.
    Required,
    /// The host owns generation and persistence of the secret when absent.
    Managed,
}

/// Typed policy shared by every controller adapter and surface.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControllerPolicy {
    /// The validated controller binding.
    pub binding: ControllerBinding,
    /// The secret requirement.
    pub secret: ControllerSecretPolicy,
}

/// What a controller write should do with the persisted secret.
///
/// The secret value itself is deliberately not expressible here. The host
/// adapter owns generation and persistence; a surface can only choose whether
/// the existing secret is preserved, ensured, or removed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControllerSecretIntent {
    /// Keep the profile's current secret unchanged.
    #[default]
    Preserve,
    /// Keep a non-empty secret, generating one when the profile has none.
    Managed,
    /// Remove the secret and leave the controller unauthenticated.
    Clear,
}

/// One revision-fenced controller policy write.
///
/// `expected_revision` is the owner observation the surface rendered. The
/// application refuses the write if another observation or write already
/// advanced the owner, and the adapter performs its own profile-workspace
/// compare-and-save before touching bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControllerEndpointIntent {
    /// The controller observation revision the caller rendered.
    pub expected_revision: u64,
    /// The loopback binding to persist.
    pub binding: ControllerBinding,
    /// The secret policy handle; never secret material.
    pub secret: ControllerSecretIntent,
}

impl ControllerEndpointIntent {
    /// Reject an intent that cannot become a valid controller policy.
    pub fn validate(&self) -> Result<(), Failure> {
        if let ControllerBinding::HttpLoopback { port } = self.binding
            && port == 0
        {
            return Err(Failure::new(
                ErrorCode::InvalidInput,
                "controller port must be non-zero",
                false,
            ));
        }
        Ok(())
    }
}

/// The observed controller state without any secret material.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ControllerEndpointState {
    /// No observation has been attempted yet.
    #[default]
    Unobserved,
    /// A valid controller policy was observed.
    Observed {
        /// The policy observed from the active profile.
        policy: ControllerPolicy,
        /// Whether authentication material was present.
        auth: ControllerAuthStatus,
    },
    /// The engine/profile cannot expose this controller contract.
    Unsupported {
        /// Product-owned reason.
        reason: String,
    },
    /// The host could not read the controller.
    Unavailable {
        /// Typed application failure.
        failure: Failure,
    },
}

/// A revisioned controller observation.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControllerEndpointObservation {
    /// Monotonic observation revision.
    pub revision: u64,
    /// The observed state.
    pub state: ControllerEndpointState,
}

impl ControllerEndpointObservation {
    /// The observed policy when the state carries one.
    pub const fn policy(&self) -> Option<&ControllerPolicy> {
        match &self.state {
            ControllerEndpointState::Observed { policy, .. } => Some(policy),
            ControllerEndpointState::Unobserved
            | ControllerEndpointState::Unsupported { .. }
            | ControllerEndpointState::Unavailable { .. } => None,
        }
    }

    /// The controller port when the state is observed.
    pub const fn port(&self) -> Option<u16> {
        match &self.state {
            ControllerEndpointState::Observed {
                policy:
                    ControllerPolicy {
                        binding: ControllerBinding::HttpLoopback { port },
                        ..
                    },
                ..
            } => Some(*port),
            ControllerEndpointState::Unobserved
            | ControllerEndpointState::Unsupported { .. }
            | ControllerEndpointState::Unavailable { .. } => None,
        }
    }

    /// The authentication status when the state is observed.
    pub const fn auth(&self) -> Option<ControllerAuthStatus> {
        match &self.state {
            ControllerEndpointState::Observed { auth, .. } => Some(*auth),
            ControllerEndpointState::Unobserved
            | ControllerEndpointState::Unsupported { .. }
            | ControllerEndpointState::Unavailable { .. } => None,
        }
    }
}

/// The owner's authoritative response to one controller policy write.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControllerEndpointWriteReceipt {
    /// The exact intent the owner accepted.
    pub intent: ControllerEndpointIntent,
    /// The readback published after the adapter wrote and re-read the profile.
    pub observation: ControllerEndpointObservation,
}

impl ControllerEndpointWriteReceipt {
    /// Validate that this receipt is the readback of exactly this intent.
    pub fn validate_for(&self, intent: &ControllerEndpointIntent) -> Result<(), Failure> {
        intent.validate()?;
        if self.intent != *intent {
            return Err(invalid_readback(
                "controller receipt belongs to another intent",
            ));
        }
        if self.observation.revision < intent.expected_revision {
            return Err(invalid_readback(
                "controller readback revision moved behind the observed revision",
            ));
        }
        let Some(policy) = self.observation.policy() else {
            return Err(invalid_readback(
                "controller write returned no observed policy",
            ));
        };
        if policy.binding != intent.binding {
            return Err(invalid_readback(
                "controller readback binding differs from the requested binding",
            ));
        }
        let auth = self.observation.auth();
        match intent.secret {
            ControllerSecretIntent::Preserve => {}
            ControllerSecretIntent::Managed if auth != Some(ControllerAuthStatus::Secured) => {
                return Err(invalid_readback(
                    "managed controller secret was not read back as secured",
                ));
            }
            ControllerSecretIntent::Clear if auth != Some(ControllerAuthStatus::Missing) => {
                return Err(invalid_readback(
                    "cleared controller secret was not read back as missing",
                ));
            }
            ControllerSecretIntent::Managed | ControllerSecretIntent::Clear => {}
        }
        Ok(())
    }
}

fn invalid_readback(message: &str) -> Failure {
    Failure::new(ErrorCode::InvalidState, message, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lurker_core_contract::error::{ErrorCode, Failure};

    #[test]
    fn loopback_binding_rejects_ephemeral_port() {
        assert!(ControllerBinding::http_loopback(0).is_err());
        assert_eq!(
            ControllerBinding::http_loopback(9090).unwrap(),
            ControllerBinding::HttpLoopback { port: 9090 }
        );
    }

    #[test]
    fn observation_projects_port_and_auth_without_secret() {
        let observation = ControllerEndpointObservation {
            revision: 7,
            state: ControllerEndpointState::Observed {
                policy: ControllerPolicy {
                    binding: ControllerBinding::HttpLoopback { port: 9090 },
                    secret: ControllerSecretPolicy::Managed,
                },
                auth: ControllerAuthStatus::Secured,
            },
        };
        assert_eq!(observation.port(), Some(9090));
        assert_eq!(observation.auth(), Some(ControllerAuthStatus::Secured));
        let json = serde_json::to_string(&observation).unwrap();
        assert!(!json.contains("secret-value"));
        assert!(json.contains("managed"));
    }

    #[test]
    fn unsupported_and_unavailable_are_typed_states() {
        let unsupported = ControllerEndpointState::Unsupported {
            reason: "controller is not a loopback HTTP endpoint".into(),
        };
        let unavailable = ControllerEndpointState::Unavailable {
            failure: Failure::new(ErrorCode::Storage, "profile unreadable", true),
        };
        assert!(matches!(
            unsupported,
            ControllerEndpointState::Unsupported { .. }
        ));
        assert!(matches!(
            unavailable,
            ControllerEndpointState::Unavailable { .. }
        ));
    }

    #[test]
    fn write_intent_rejects_the_ephemeral_port() {
        let intent = ControllerEndpointIntent {
            expected_revision: 0,
            binding: ControllerBinding::HttpLoopback { port: 0 },
            secret: ControllerSecretIntent::Managed,
        };
        assert_eq!(intent.validate().unwrap_err().code, ErrorCode::InvalidInput);
    }

    #[test]
    fn write_receipt_binds_revision_binding_and_auth_without_secret() {
        let intent = ControllerEndpointIntent {
            expected_revision: 4,
            binding: ControllerBinding::HttpLoopback { port: 9091 },
            secret: ControllerSecretIntent::Managed,
        };
        let receipt = ControllerEndpointWriteReceipt {
            intent: intent.clone(),
            observation: ControllerEndpointObservation {
                revision: 5,
                state: ControllerEndpointState::Observed {
                    policy: ControllerPolicy {
                        binding: ControllerBinding::HttpLoopback { port: 9091 },
                        secret: ControllerSecretPolicy::Managed,
                    },
                    auth: ControllerAuthStatus::Secured,
                },
            },
        };
        assert!(receipt.validate_for(&intent).is_ok());
        let json = serde_json::to_string(&receipt).unwrap();
        assert!(!json.contains("secret-value"));

        let stale = ControllerEndpointWriteReceipt {
            observation: ControllerEndpointObservation {
                revision: 3,
                ..receipt.observation.clone()
            },
            ..receipt
        };
        assert!(stale.validate_for(&intent).is_err());
    }

    #[test]
    fn clear_requires_a_missing_auth_readback() {
        let intent = ControllerEndpointIntent {
            expected_revision: 0,
            binding: ControllerBinding::HttpLoopback { port: 9090 },
            secret: ControllerSecretIntent::Clear,
        };
        let receipt = ControllerEndpointWriteReceipt {
            intent: intent.clone(),
            observation: ControllerEndpointObservation {
                revision: 1,
                state: ControllerEndpointState::Observed {
                    policy: ControllerPolicy {
                        binding: ControllerBinding::HttpLoopback { port: 9090 },
                        secret: ControllerSecretPolicy::Managed,
                    },
                    auth: ControllerAuthStatus::Secured,
                },
            },
        };
        assert!(receipt.validate_for(&intent).is_err());
    }
}
