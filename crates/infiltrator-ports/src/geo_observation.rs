//! Core-scoped geographic observation port.
//!
//! The port is the single seam between the application owner and whatever
//! produces geo observations (a GeoIP database lookup, an endpoint-reported
//! coordinate, or an operator-configured point). It returns a scope-bound
//! [`GeoObservationSnapshot`]; an adapter that cannot observe geo at all
//! returns a typed rejection rather than an empty or fabricated snapshot.

use async_trait::async_trait;
use infiltrator_contract::geo_observation::GeoObservationSnapshot;
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::CoreScope;
use lurker_core_ports::error::PortError;

#[async_trait]
pub trait GeoObservationPort: Send + Sync {
    async fn observe(&self, scope: &CoreScope) -> Result<GeoObservationSnapshot, PortError>;
}

/// An adapter that honestly reports it cannot observe geo. Used by hosts that
/// have no GeoIP database, endpoint coordinate or configured point wired in.
pub struct UnsupportedGeoObservationPort {
    reason: String,
}

impl UnsupportedGeoObservationPort {
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
        }
    }
}

#[async_trait]
impl GeoObservationPort for UnsupportedGeoObservationPort {
    async fn observe(&self, _scope: &CoreScope) -> Result<GeoObservationSnapshot, PortError> {
        Err(PortError::Rejected(Failure::unsupported(
            self.reason.clone(),
        )))
    }
}
