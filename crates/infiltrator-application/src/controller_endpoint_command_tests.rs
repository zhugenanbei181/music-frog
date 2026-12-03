use crate::command_application::CommandApplication;
use crate::controller_endpoint_application::ControllerEndpointApplication;
use async_trait::async_trait;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::controller::ControllerAuthStatus;
use infiltrator_contract::controller_policy::{
    ControllerBinding, ControllerEndpointIntent, ControllerEndpointState, ControllerPolicy,
    ControllerSecretIntent, ControllerSecretPolicy,
};
use infiltrator_ports::endpoint::{ControllerEndpointSource, ControllerEndpointWriter};
use lurker_core_contract::error::ErrorCode;
use lurker_core_ports::error::PortError;
use std::sync::{Arc, Mutex};

struct FakeSource {
    state: Mutex<ControllerEndpointState>,
}

#[async_trait]
impl ControllerEndpointSource for FakeSource {
    async fn observe(&self) -> Result<ControllerEndpointState, PortError> {
        Ok(self.state.lock().unwrap().clone())
    }
}

struct FakeWriter {
    state: Mutex<ControllerEndpointState>,
    writes: Arc<Mutex<Vec<ControllerEndpointIntent>>>,
}

#[async_trait]
impl ControllerEndpointWriter for FakeWriter {
    async fn write(
        &self,
        intent: &ControllerEndpointIntent,
    ) -> Result<ControllerEndpointState, PortError> {
        self.writes.lock().unwrap().push(intent.clone());
        Ok(self.state.lock().unwrap().clone())
    }
}

fn observed(port: u16) -> ControllerEndpointState {
    ControllerEndpointState::Observed {
        policy: ControllerPolicy {
            binding: ControllerBinding::HttpLoopback { port },
            secret: ControllerSecretPolicy::Managed,
        },
        auth: ControllerAuthStatus::Secured,
    }
}

#[tokio::test]
async fn command_dispatches_to_the_controller_owner_and_validates_the_readback() {
    let source = Arc::new(FakeSource {
        state: Mutex::new(observed(9090)),
    });
    let writes = Arc::new(Mutex::new(Vec::new()));
    let writer = Arc::new(FakeWriter {
        state: Mutex::new(observed(9091)),
        writes: writes.clone(),
    });
    let controller = ControllerEndpointApplication::new(source).with_writer(writer);
    let revision = controller.refresh().await.revision;
    let commands = CommandApplication::new().with_controller_endpoint(controller);
    let intent = ControllerEndpointIntent {
        expected_revision: revision,
        binding: ControllerBinding::HttpLoopback { port: 9091 },
        secret: ControllerSecretIntent::Preserve,
    };

    let output = commands
        .execute_output(CommandIntent::ApplyControllerEndpoint {
            intent: intent.clone(),
        })
        .await
        .unwrap();

    output
        .validate_for(&CommandIntent::ApplyControllerEndpoint { intent })
        .unwrap();
    assert_eq!(writes.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn command_rejects_a_stale_revision_without_reaching_the_writer() {
    let source = Arc::new(FakeSource {
        state: Mutex::new(observed(9090)),
    });
    let writes = Arc::new(Mutex::new(Vec::new()));
    let writer = Arc::new(FakeWriter {
        state: Mutex::new(observed(9091)),
        writes: writes.clone(),
    });
    let controller = ControllerEndpointApplication::new(source).with_writer(writer);
    controller.refresh().await;
    let commands = CommandApplication::new().with_controller_endpoint(controller);

    let failure = commands
        .execute_output(CommandIntent::ApplyControllerEndpoint {
            intent: ControllerEndpointIntent {
                expected_revision: 0,
                binding: ControllerBinding::HttpLoopback { port: 9091 },
                secret: ControllerSecretIntent::Preserve,
            },
        })
        .await
        .unwrap_err();

    assert_eq!(failure.code, ErrorCode::NotReady);
    assert!(writes.lock().unwrap().is_empty());
}
