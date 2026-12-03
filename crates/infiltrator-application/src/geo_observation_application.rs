//! Core-scoped geographic observation use-case.
//!
//! [`GeoObservationApplication`] is the single revision-bound owner of the
//! "what coordinates have been observed" fact for one core scope. It reads
//! through the [`GeoObservationPort`] and normalizes the result into the typed
//! [`GeoObservationReadback`]: a scope-bound observed snapshot, an unobserved
//! owner, or an honest unsupported host. It never invents a coordinate and
//! never keeps a second copy of the observation.

use infiltrator_contract::geo_observation::{GeoObservationReadback, GeoObservationUnknown};
use infiltrator_ports::geo_observation::GeoObservationPort;
use lurker_core_contract::identity::CoreScope;
use std::sync::Arc;

#[derive(Clone)]
pub struct GeoObservationApplication {
    port: Arc<dyn GeoObservationPort>,
}

impl GeoObservationApplication {
    pub fn new(port: Arc<dyn GeoObservationPort>) -> Self {
        Self { port }
    }

    /// Read the geo observation for one core scope.
    ///
    /// The observed snapshot is scope-bound: a snapshot carrying another
    /// scope is treated as not observed rather than rendered, so a stale or
    /// foreign observation can never leak into the page. A port rejection is
    /// reported as typed [`GeoObservationReadback::Unsupported`].
    pub async fn observe(&self, scope: &CoreScope) -> GeoObservationReadback {
        match self.port.observe(scope).await {
            Ok(snapshot) => {
                if snapshot.scope == *scope {
                    GeoObservationReadback::Observed { snapshot }
                } else {
                    GeoObservationReadback::Unobserved {
                        reason: GeoObservationUnknown::NotObserved,
                    }
                }
            }
            Err(error) => GeoObservationReadback::Unsupported {
                reason: error.to_string(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::GeoObservationApplication;
    use infiltrator_contract::geo_observation::{
        GeoObservationLocation, GeoObservationNode, GeoObservationNodeKind, GeoObservationPoint,
        GeoObservationPrecision, GeoObservationReadback, GeoObservationSnapshot,
        GeoObservationSource,
    };
    use infiltrator_ports::geo_observation::GeoObservationPort;
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::identity::{
        CoreGeneration, CoreIdentity, CoreInstanceId, CoreScope, CoreVersion, EngineId,
    };
    use lurker_core_ports::error::PortError;
    use std::sync::Arc;

    fn scope() -> CoreScope {
        CoreScope {
            identity: CoreIdentity::new(
                EngineId::mihomo(),
                CoreInstanceId::new("desktop-main").expect("instance id"),
                Some(CoreVersion::new("1.19.12").expect("version")),
            ),
            generation: CoreGeneration::new(1),
            session_token: None,
        }
    }

    fn snapshot_for(scope: CoreScope) -> GeoObservationSnapshot {
        GeoObservationSnapshot {
            scope,
            revision: 3,
            nodes: vec![GeoObservationNode {
                id: "london".to_owned(),
                label: "London".to_owned(),
                kind: GeoObservationNodeKind::Home,
                location: GeoObservationLocation::Known {
                    point: GeoObservationPoint::new(
                        51.5,
                        -0.1,
                        GeoObservationSource::GeoIpDatabase,
                        GeoObservationPrecision::City,
                    )
                    .expect("city point"),
                },
            }],
            links: Vec::new(),
        }
    }

    enum FakeBehavior {
        ScopeBound,
        ForeignScope,
        Rejected,
    }

    struct FakePort {
        behavior: FakeBehavior,
    }

    #[async_trait::async_trait]
    impl GeoObservationPort for FakePort {
        async fn observe(&self, scope: &CoreScope) -> Result<GeoObservationSnapshot, PortError> {
            match self.behavior {
                FakeBehavior::ScopeBound => Ok(snapshot_for(scope.clone())),
                FakeBehavior::ForeignScope => {
                    let foreign = CoreScope {
                        identity: CoreIdentity::new(
                            EngineId::mihomo(),
                            CoreInstanceId::new("other").expect("instance id"),
                            None,
                        ),
                        generation: CoreGeneration::new(9),
                        session_token: None,
                    };
                    Ok(snapshot_for(foreign))
                }
                FakeBehavior::Rejected => {
                    Err(PortError::Rejected(Failure::unsupported("no geo source")))
                }
            }
        }
    }

    #[tokio::test]
    async fn scope_bound_snapshot_is_observed() {
        let scope = scope();
        let app = GeoObservationApplication::new(Arc::new(FakePort {
            behavior: FakeBehavior::ScopeBound,
        }));
        let readback = app.observe(&scope).await;
        let GeoObservationReadback::Observed { snapshot } = readback else {
            panic!("expected observed readback");
        };
        assert_eq!(snapshot.scope, scope);
        assert_eq!(snapshot.revision, 3);
        assert!(snapshot.has_plottable());
    }

    #[tokio::test]
    async fn foreign_scope_snapshot_is_treated_as_unobserved() {
        let scope = scope();
        let app = GeoObservationApplication::new(Arc::new(FakePort {
            behavior: FakeBehavior::ForeignScope,
        }));
        let readback = app.observe(&scope).await;
        assert!(matches!(
            readback,
            GeoObservationReadback::Unobserved { .. }
        ));
    }

    #[tokio::test]
    async fn port_rejection_is_reported_as_typed_unsupported() {
        let scope = scope();
        let app = GeoObservationApplication::new(Arc::new(FakePort {
            behavior: FakeBehavior::Rejected,
        }));
        let readback = app.observe(&scope).await;
        let GeoObservationReadback::Unsupported { reason } = readback else {
            panic!("expected unsupported readback");
        };
        assert!(!reason.is_empty());
    }
}
