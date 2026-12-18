//! Headless tests for the typed `SetAutostart` owner command (CORE-098).
//!
//! The registration lives in the operating system, so the typed command asks
//! the host owner to write it and answers with the state the host confirmed.

use crate::autostart_application::AutostartApplication;
use crate::command_application::CommandApplication;
use async_trait::async_trait;
use infiltrator_contract::capability::{Availability, CapabilitySnapshot, CapabilityStatus};
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::surface::HostKind;
use infiltrator_ports::autostart::AutostartPort;
use infiltrator_ports::capability_provider::CapabilityProvider;
use lurker_core_contract::capability::Capability;
use lurker_core_ports::error::PortError;
use std::sync::{Arc, Mutex};

struct SupportedCapabilities;

impl CapabilityProvider for SupportedCapabilities {
    fn host_kind(&self) -> HostKind {
        HostKind::Desktop
    }

    fn capabilities(&self) -> CapabilitySnapshot {
        CapabilitySnapshot::new(
            HostKind::Desktop,
            1,
            vec![CapabilityStatus {
                capability: Capability::Autostart,
                availability: Availability::Supported,
            }],
        )
    }
}

/// The host's registration state, with the writes it received.
#[derive(Default)]
struct RecordingPort {
    state: Mutex<bool>,
    writes: Mutex<Vec<bool>>,
}

#[async_trait]
impl AutostartPort for RecordingPort {
    async fn enabled(&self) -> Result<bool, PortError> {
        Ok(*self.state.lock().expect("state lock"))
    }

    async fn set_enabled(&self, enabled: bool) -> Result<(), PortError> {
        self.writes.lock().expect("write lock").push(enabled);
        *self.state.lock().expect("state lock") = enabled;
        Ok(())
    }
}

#[tokio::test]
async fn the_typed_write_reaches_the_host_and_answers_with_its_state() {
    let port = Arc::new(RecordingPort::default());
    let commands = CommandApplication::new()
        .with_autostart(AutostartApplication::new(port.clone()))
        .with_host_capabilities(Arc::new(SupportedCapabilities));

    let output = commands
        .execute_output(CommandIntent::SetAutostart { enabled: true })
        .await
        .expect("the host owner answers the write");
    assert_eq!(output, CommandOutput::AutostartApplied { enabled: true });
    assert_eq!(port.writes.lock().expect("write lock").clone(), vec![true]);
    output
        .validate_for(&CommandIntent::SetAutostart { enabled: true })
        .expect("the receipt matches the intent");
}

#[tokio::test]
async fn a_host_without_the_capability_refuses_the_write() {
    struct NoCapabilities;

    impl CapabilityProvider for NoCapabilities {
        fn host_kind(&self) -> HostKind {
            HostKind::Desktop
        }

        fn capabilities(&self) -> CapabilitySnapshot {
            CapabilitySnapshot::new(HostKind::Desktop, 1, Vec::new())
        }
    }

    let port = Arc::new(RecordingPort::default());
    let commands = CommandApplication::new()
        .with_autostart(AutostartApplication::new(port.clone()))
        .with_host_capabilities(Arc::new(NoCapabilities));

    let failure = commands
        .execute_output(CommandIntent::SetAutostart { enabled: true })
        .await
        .expect_err("an unregistered capability refuses the write");
    assert_eq!(
        failure.code,
        lurker_core_contract::error::ErrorCode::Unsupported
    );
    assert!(port.writes.lock().expect("write lock").is_empty());
}

#[tokio::test]
async fn a_host_without_the_owner_refuses_the_write() {
    let commands =
        CommandApplication::new().with_host_capabilities(Arc::new(SupportedCapabilities));

    let failure = commands
        .execute_output(CommandIntent::SetAutostart { enabled: true })
        .await
        .expect_err("a host without the owner refuses the write");
    assert_eq!(
        failure.code,
        lurker_core_contract::error::ErrorCode::Unsupported
    );
}
