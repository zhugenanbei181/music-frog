//! Launch-at-login use-case over the host-owned autostart port (CORE-098).
//!
//! The registration lives in the operating system, not in the product's
//! settings file: only the host can read it back and only the host can
//! create or remove it. This owner therefore holds the host port and hands
//! the surfaces one typed fact — the state the host confirmed.

use infiltrator_ports::autostart::AutostartPort;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_ports::error::PortError;
use std::sync::Arc;

/// The autostart owner.
#[derive(Clone)]
pub struct AutostartApplication {
    port: Arc<dyn AutostartPort>,
}

impl AutostartApplication {
    pub fn new(port: Arc<dyn AutostartPort>) -> Self {
        Self { port }
    }

    /// The owner's confirmed registration state, or `None` when the host
    /// could not answer. `None` is never rendered as "off".
    pub async fn enabled(&self) -> Option<bool> {
        self.port.enabled().await.ok()
    }

    /// Writes the desired state and answers with the state the host
    /// confirmed after the write.
    pub async fn set_enabled(&self, enabled: bool) -> Result<bool, Failure> {
        self.port.set_enabled(enabled).await.map_err(port_failure)?;
        self.port.enabled().await.map_err(port_failure)
    }
}

/// Map a host port failure onto the neutral failure the surfaces read.
fn port_failure(error: PortError) -> Failure {
    match error {
        PortError::Rejected(failure) => failure,
        PortError::Unsupported { reason, .. } => Failure::unsupported(reason),
        PortError::PermissionDenied(reason) => Failure::new(ErrorCode::Permission, reason, false),
        PortError::NotFound(reason) => Failure::new(ErrorCode::InvalidState, reason, false),
        PortError::Io(reason) => Failure::new(ErrorCode::Storage, reason, true),
        PortError::Network(reason) => Failure::new(ErrorCode::Network, reason, true),
        PortError::Failed(reason) => Failure::new(ErrorCode::Storage, reason, true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use std::sync::Mutex;

    struct FakePort {
        enabled: Mutex<bool>,
        writes: Mutex<Vec<bool>>,
    }

    impl FakePort {
        fn new(enabled: bool) -> Arc<Self> {
            Arc::new(Self {
                enabled: Mutex::new(enabled),
                writes: Mutex::new(Vec::new()),
            })
        }
    }

    #[async_trait]
    impl AutostartPort for FakePort {
        async fn enabled(&self) -> Result<bool, PortError> {
            Ok(*self.enabled.lock().expect("autostart state"))
        }

        async fn set_enabled(&self, enabled: bool) -> Result<(), PortError> {
            self.writes.lock().expect("autostart writes").push(enabled);
            *self.enabled.lock().expect("autostart state") = enabled;
            Ok(())
        }
    }

    #[tokio::test]
    async fn the_owner_answers_the_state_the_host_confirmed() {
        let port = FakePort::new(false);
        let application = AutostartApplication::new(port.clone());
        assert_eq!(application.enabled().await, Some(false));
        assert_eq!(application.set_enabled(true).await.expect("write"), true);
        assert_eq!(*port.writes.lock().expect("autostart writes"), vec![true]);
        assert_eq!(application.enabled().await, Some(true));
    }

    #[tokio::test]
    async fn a_host_that_cannot_answer_reads_as_unobserved() {
        struct SilentPort;

        #[async_trait]
        impl AutostartPort for SilentPort {
            async fn enabled(&self) -> Result<bool, PortError> {
                Err(PortError::Failed("no answer".into()))
            }

            async fn set_enabled(&self, _enabled: bool) -> Result<(), PortError> {
                Err(PortError::Failed("no answer".into()))
            }
        }

        let application = AutostartApplication::new(Arc::new(SilentPort));
        assert_eq!(application.enabled().await, None);
        let failure = application
            .set_enabled(true)
            .await
            .expect_err("a silent host cannot confirm a write");
        assert_eq!(failure.code, ErrorCode::Storage);
    }
}
