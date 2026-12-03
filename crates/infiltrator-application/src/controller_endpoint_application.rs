//! Application owner for the typed controller endpoint observation.

use futures_util::lock;
use infiltrator_contract::controller_policy::{
    ControllerEndpointIntent, ControllerEndpointObservation, ControllerEndpointState,
    ControllerEndpointWriteReceipt,
};
use infiltrator_ports::endpoint::{ControllerEndpointSource, ControllerEndpointWriter};
use lurker_core_contract::error::{ErrorCode, Failure};
use std::sync::{Arc, Mutex};

/// Publishes revisioned controller observations without knowing the engine.
#[derive(Clone)]
pub struct ControllerEndpointApplication {
    source: Arc<dyn ControllerEndpointSource>,
    writer: Option<Arc<dyn ControllerEndpointWriter>>,
    observation: Arc<Mutex<ControllerEndpointObservation>>,
    operation: Arc<lock::Mutex<()>>,
}

impl ControllerEndpointApplication {
    /// Construct an owner over one controller source.
    pub fn new(source: Arc<dyn ControllerEndpointSource>) -> Self {
        Self {
            source,
            writer: None,
            observation: Arc::new(Mutex::new(ControllerEndpointObservation::default())),
            operation: Arc::new(lock::Mutex::new(())),
        }
    }

    /// Install the adapter that can persist controller policy changes.
    pub fn with_writer(mut self, writer: Arc<dyn ControllerEndpointWriter>) -> Self {
        self.writer = Some(writer);
        self
    }

    /// Re-read the controller and publish the new state.
    pub async fn refresh(&self) -> ControllerEndpointObservation {
        let _operation = self.operation.lock().await;
        let state = match self.source.observe().await {
            Ok(state) => state,
            Err(error) => ControllerEndpointState::Unavailable {
                failure: error.into(),
            },
        };
        self.publish(state)
    }

    /// Persist one revision-fenced controller policy and publish its readback.
    pub async fn apply(
        &self,
        intent: ControllerEndpointIntent,
    ) -> Result<ControllerEndpointWriteReceipt, Failure> {
        intent.validate()?;
        let _operation = self.operation.lock().await;
        let current = self.snapshot();
        if current.revision != intent.expected_revision {
            return Err(Failure::new(
                ErrorCode::NotReady,
                format!(
                    "controller revision moved to {} while revision {} was observed",
                    current.revision, intent.expected_revision
                ),
                true,
            ));
        }
        let writer = self.writer.as_ref().ok_or_else(|| {
            Failure::unsupported("controller policy writes are not composed for this host")
        })?;
        let state = writer.write(&intent).await.map_err(Failure::from)?;
        let observation = self.publish(state);
        let receipt = ControllerEndpointWriteReceipt {
            intent,
            observation,
        };
        receipt.validate_for(&receipt.intent)?;
        Ok(receipt)
    }

    /// The last authoritative observation.
    pub fn snapshot(&self) -> ControllerEndpointObservation {
        self.observation
            .lock()
            .map(|observation| observation.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
    }

    fn publish(&self, state: ControllerEndpointState) -> ControllerEndpointObservation {
        let mut observation = self
            .observation
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if observation.state != state {
            observation.revision = observation.revision.saturating_add(1);
        }
        observation.state = state;
        observation.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use infiltrator_contract::controller::ControllerAuthStatus;
    use infiltrator_contract::controller_policy::{
        ControllerBinding, ControllerPolicy, ControllerSecretIntent, ControllerSecretPolicy,
    };
    use lurker_core_contract::capability::Capability;
    use lurker_core_ports::error::PortError;
    use std::sync::Arc;

    struct FakeSource {
        state: Mutex<Result<ControllerEndpointState, PortError>>,
    }

    #[async_trait]
    impl ControllerEndpointSource for FakeSource {
        async fn observe(&self) -> Result<ControllerEndpointState, PortError> {
            self.state.lock().unwrap().clone()
        }
    }

    struct FakeWriter {
        result: Mutex<Result<ControllerEndpointState, PortError>>,
        writes: Mutex<Vec<ControllerEndpointIntent>>,
    }

    #[async_trait]
    impl ControllerEndpointWriter for FakeWriter {
        async fn write(
            &self,
            intent: &ControllerEndpointIntent,
        ) -> Result<ControllerEndpointState, PortError> {
            self.writes.lock().unwrap().push(intent.clone());
            self.result.lock().unwrap().clone()
        }
    }

    fn observed(port: u16, auth: ControllerAuthStatus) -> ControllerEndpointState {
        ControllerEndpointState::Observed {
            policy: ControllerPolicy {
                binding: ControllerBinding::HttpLoopback { port },
                secret: ControllerSecretPolicy::Managed,
            },
            auth,
        }
    }

    #[tokio::test]
    async fn refresh_publishes_monotonic_observations() {
        let source = Arc::new(FakeSource {
            state: Mutex::new(Ok(observed(9090, ControllerAuthStatus::Secured))),
        });
        let application = ControllerEndpointApplication::new(source.clone());
        assert_eq!(application.snapshot().revision, 0);

        let first = application.refresh().await;
        assert_eq!(first.revision, 1);
        assert_eq!(first.port(), Some(9090));
        assert_eq!(first.auth(), Some(ControllerAuthStatus::Secured));

        *source.state.lock().unwrap() = Ok(observed(9091, ControllerAuthStatus::Missing));
        let second = application.refresh().await;
        assert_eq!(second.revision, 2);
        assert_eq!(second.port(), Some(9091));
        assert_eq!(second.auth(), Some(ControllerAuthStatus::Missing));

        let unchanged = application.refresh().await;
        assert_eq!(unchanged.revision, 2);
    }

    #[tokio::test]
    async fn source_failure_is_an_unavailable_state() {
        let source = Arc::new(FakeSource {
            state: Mutex::new(Err(PortError::Network("controller refused".into()))),
        });
        let application = ControllerEndpointApplication::new(source);
        let observation = application.refresh().await;
        assert_eq!(observation.revision, 1);
        assert!(matches!(
            observation.state,
            ControllerEndpointState::Unavailable { .. }
        ));
    }

    #[tokio::test]
    async fn unsupported_state_is_preserved() {
        let source = Arc::new(FakeSource {
            state: Mutex::new(Ok(ControllerEndpointState::Unsupported {
                reason: "no native controller".into(),
            })),
        });
        let application = ControllerEndpointApplication::new(source);
        let observation = application.refresh().await;
        assert!(matches!(
            observation.state,
            ControllerEndpointState::Unsupported { .. }
        ));
        assert_eq!(observation.port(), None);
    }

    #[test]
    fn failure_maps_to_typed_capability_unavailable() {
        let error = PortError::unsupported(Capability::RoutingIntent, "no controller");
        let failure: Failure = error.into();
        assert_eq!(failure.code, ErrorCode::Unsupported);
    }

    #[tokio::test]
    async fn apply_rejects_a_stale_observation_before_calling_the_writer() {
        let source = Arc::new(FakeSource {
            state: Mutex::new(Ok(observed(9090, ControllerAuthStatus::Secured))),
        });
        let writer = Arc::new(FakeWriter {
            result: Mutex::new(Ok(observed(9091, ControllerAuthStatus::Secured))),
            writes: Mutex::new(Vec::new()),
        });
        let application = ControllerEndpointApplication::new(source).with_writer(writer.clone());
        application.refresh().await;

        let error = application
            .apply(ControllerEndpointIntent {
                expected_revision: 0,
                binding: ControllerBinding::HttpLoopback { port: 9091 },
                secret: ControllerSecretIntent::Preserve,
            })
            .await
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::NotReady);
        assert!(writer.writes.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn apply_publishes_the_adapter_readback_and_receipt() {
        let source = Arc::new(FakeSource {
            state: Mutex::new(Ok(observed(9090, ControllerAuthStatus::Secured))),
        });
        let writer = Arc::new(FakeWriter {
            result: Mutex::new(Ok(observed(9091, ControllerAuthStatus::Secured))),
            writes: Mutex::new(Vec::new()),
        });
        let application = ControllerEndpointApplication::new(source).with_writer(writer.clone());
        let initial = application.refresh().await;
        let intent = ControllerEndpointIntent {
            expected_revision: initial.revision,
            binding: ControllerBinding::HttpLoopback { port: 9091 },
            secret: ControllerSecretIntent::Preserve,
        };

        let receipt = application.apply(intent.clone()).await.unwrap();

        assert_eq!(receipt.intent, intent);
        assert_eq!(receipt.observation.port(), Some(9091));
        assert_eq!(receipt.observation.revision, initial.revision + 1);
        assert_eq!(application.snapshot(), receipt.observation);
        assert_eq!(writer.writes.lock().unwrap().as_slice(), &[intent]);
    }

    #[tokio::test]
    async fn apply_rejects_a_readback_that_does_not_match_the_intent() {
        let source = Arc::new(FakeSource {
            state: Mutex::new(Ok(observed(9090, ControllerAuthStatus::Secured))),
        });
        let writer = Arc::new(FakeWriter {
            result: Mutex::new(Ok(observed(9099, ControllerAuthStatus::Secured))),
            writes: Mutex::new(Vec::new()),
        });
        let application = ControllerEndpointApplication::new(source).with_writer(writer);
        let initial = application.refresh().await;

        let error = application
            .apply(ControllerEndpointIntent {
                expected_revision: initial.revision,
                binding: ControllerBinding::HttpLoopback { port: 9091 },
                secret: ControllerSecretIntent::Preserve,
            })
            .await
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidState);
    }

    #[tokio::test]
    async fn apply_without_a_writer_is_typed_unsupported() {
        let source = Arc::new(FakeSource {
            state: Mutex::new(Ok(observed(9090, ControllerAuthStatus::Secured))),
        });
        let application = ControllerEndpointApplication::new(source);
        let initial = application.refresh().await;

        let error = application
            .apply(ControllerEndpointIntent {
                expected_revision: initial.revision,
                binding: ControllerBinding::HttpLoopback { port: 9091 },
                secret: ControllerSecretIntent::Preserve,
            })
            .await
            .unwrap_err();

        assert_eq!(error.code, ErrorCode::Unsupported);
    }
}
