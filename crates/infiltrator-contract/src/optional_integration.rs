//! Typed product-scope decisions for optional third-party integrations.
//!
//! An integration that is deliberately outside a product release is a
//! *decision*, not a missing implementation. Recording it here keeps the
//! decision machine-readable: a surface cannot quietly add a half-entry for
//! an integration whose only announced state is `Unsupported`.
//!
//! Adding an integration later requires a typed intent, an owner port, a
//! capability entry and real evidence; changing this decision alone is not a
//! licence to wire UI.

/// Optional integrations whose product scope is decided explicitly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OptionalIntegration {
    /// Sub-Store subscription source and converter integration.
    SubStore,
    /// Model Context Protocol server configuration.
    Mcp,
}

/// The only state a deliberately excluded integration may publish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionalIntegrationDecision {
    /// Not part of this product release; no port or UI entry is authorised.
    Unsupported {
        /// Product release the decision applies to.
        release: &'static str,
        /// Why the integration is excluded.
        reason: &'static str,
    },
}

impl OptionalIntegration {
    /// Every variant this contract knows about, in stable order.
    pub const ALL: [Self; 2] = [Self::SubStore, Self::Mcp];

    /// Product name shown by every surface.
    ///
    /// These are proper names, not localized prose; surrounding status copy
    /// still comes from the shared localization catalog.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::SubStore => "Sub-Store",
            Self::Mcp => "MCP",
        }
    }

    /// The product release this decision applies to.
    pub const PRODUCT_RELEASE: &'static str = "0.70";

    /// The announced decision for this integration.
    pub const fn decision(self) -> OptionalIntegrationDecision {
        match self {
            Self::SubStore => OptionalIntegrationDecision::Unsupported {
                release: Self::PRODUCT_RELEASE,
                reason: "Sub-Store has no typed subscription-source contract, \
                         owner port or credential model in this release",
            },
            Self::Mcp => OptionalIntegrationDecision::Unsupported {
                release: Self::PRODUCT_RELEASE,
                reason: "MCP has no typed tool/resource contract and is not a \
                         proxy-core capability in this release",
            },
        }
    }

    /// Stable wire identifier for diagnostics.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SubStore => "sub_store",
            Self::Mcp => "mcp",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_optional_integration_is_explicitly_unsupported_for_0_70() {
        for integration in OptionalIntegration::ALL {
            match integration.decision() {
                OptionalIntegrationDecision::Unsupported { release, reason } => {
                    assert_eq!(release, "0.70", "{}", integration.as_str());
                    assert!(!reason.trim().is_empty(), "{}", integration.as_str());
                }
            }
        }
    }

    #[test]
    fn the_stable_wire_names_do_not_drift() {
        assert_eq!(OptionalIntegration::SubStore.as_str(), "sub_store");
        assert_eq!(OptionalIntegration::Mcp.as_str(), "mcp");
    }

    #[test]
    fn every_integration_publishes_its_product_name() {
        assert_eq!(OptionalIntegration::SubStore.display_name(), "Sub-Store");
        assert_eq!(OptionalIntegration::Mcp.display_name(), "MCP");
    }
}
