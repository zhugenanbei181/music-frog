//! test-intent: real_process

use infiltrator_ports::connection::{
    ConnectionControlRequest, ConnectionControlTarget, ConnectionObservationSnapshot,
    ConnectionPort,
};
use lurker_core_contract::core_process::CoreProcessStartContext;
use lurker_core_contract::identity::{
    CoreGeneration, CoreIdentity, CoreInstanceId, CoreScope, CoreVersion, EngineId,
};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::outbound::identity::OutboundId;
use lurker_core_contract::outbound::inventory::{
    OutboundInventoryState, OutboundSelectionState, SelectionAvailability,
};
use lurker_core_contract::profile_document::DocumentValidation;
use lurker_core_contract::routing_intent::{
    EngineDefinedRoutingIntent, RoutingIntent, RoutingIntentExtensionId,
};
use lurker_core_ports::core_process::{CoreProcess, CoreReadiness};
use lurker_core_ports::core_scope::{CoreScopeObservation, CoreScopeSource};
use lurker_core_ports::error::PortError;
use lurker_core_ports::outbound::OutboundPort;
use lurker_core_ports::profile_document_codec::ProfileDocumentCodecPort;
use lurker_core_ports::routing_intent::RoutingIntentPort;
use singbox_api::connection::SingBoxConnectionPort;
use singbox_driver::api::clash_api::SingBoxClashApiClient;
use singbox_driver::api::controller_configuration::SingBoxControllerConfiguration;
use singbox_driver::codec::config::SingBoxProfileConfigurationAdapter;
use singbox_driver::codec::profile_document_codec::SingBoxProfileDocumentCodec;
use singbox_driver::driver::SingBoxProcess;
use singbox_driver::outbound::SingBoxOutboundAdapter;
use singbox_driver::readiness::SingBoxControllerReadiness;
use singbox_driver::routing_intent::SingBoxRoutingIntentAdapter;
use std::env;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::process::Command;
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

fn required_environment(name: &str) -> String {
    env::var(name).unwrap_or_else(|_| panic!("{name} must be set by the explicit sing-box smoke"))
}

struct FixedScope(CoreScope);

impl CoreScopeSource for FixedScope {
    fn scope_observation(&self) -> CoreScopeObservation {
        CoreScopeObservation::Observed(self.0.clone())
    }
}

async fn hold_open_fixture() -> (u16, JoinHandle<()>) {
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind the loopback traffic fixture");
    let port = listener
        .local_addr()
        .expect("read the loopback traffic fixture port")
        .port();
    let task = tokio::spawn(async move {
        let Ok((mut socket, _)) = listener.accept().await else {
            return;
        };
        let mut request = [0u8; 2048];
        let _ = timeout(Duration::from_secs(10), socket.read(&mut request)).await;
        sleep(Duration::from_secs(10)).await;
        let _ = socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .await;
    });
    (port, task)
}

fn open_socks_flow(socks_port: u16, fixture_port: u16) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut socket = TcpStream::connect(("127.0.0.1", socks_port))
            .await
            .expect("connect to the engine-owned SOCKS listener");
        socket
            .write_all(&[5, 1, 0])
            .await
            .expect("write SOCKS greeting");
        let mut greeting = [0u8; 2];
        socket
            .read_exact(&mut greeting)
            .await
            .expect("read SOCKS greeting");
        assert_eq!(greeting, [5, 0], "engine must accept unauthenticated SOCKS");

        let port = fixture_port.to_be_bytes();
        socket
            .write_all(&[5, 1, 0, 1, 127, 0, 0, 1, port[0], port[1]])
            .await
            .expect("write SOCKS connect request");
        let mut reply = [0u8; 4];
        socket
            .read_exact(&mut reply)
            .await
            .expect("read SOCKS connect reply");
        assert_eq!(reply[0], 5, "SOCKS reply version");
        assert_eq!(reply[1], 0, "SOCKS connect must succeed");
        match reply[3] {
            1 => {
                let mut address = [0u8; 6];
                socket.read_exact(&mut address).await.unwrap();
            }
            3 => {
                let mut length = [0u8; 1];
                socket.read_exact(&mut length).await.unwrap();
                let mut address = vec![0u8; usize::from(length[0]) + 2];
                socket.read_exact(&mut address).await.unwrap();
            }
            4 => {
                let mut address = [0u8; 18];
                socket.read_exact(&mut address).await.unwrap();
            }
            other => panic!("unexpected SOCKS address type {other}"),
        }

        socket
            .write_all(
                format!(
                    "GET /connection-smoke HTTP/1.1\r\nHost: 127.0.0.1:{fixture_port}\r\nConnection: keep-alive\r\n\r\n"
                )
                .as_bytes(),
            )
            .await
            .expect("write HTTP request through the engine");
        let mut response = [0u8; 64];
        let _ = socket.read(&mut response).await;
    })
}

async fn wait_for_connection(
    connections: &SingBoxConnectionPort,
    scope: &CoreScope,
    fixture_port: u16,
) -> ConnectionObservationSnapshot {
    timeout(Duration::from_secs(10), async {
        loop {
            let observed = connections
                .observe(scope.clone())
                .await
                .expect("observe the real sing-box connection list");
            if observed.snapshot().connections.iter().any(|connection| {
                connection.metadata.destination_port == fixture_port.to_string()
                    && connection.upload > 0
            }) {
                return observed;
            }
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the engine-owned SOCKS flow must appear in /connections")
}

#[tokio::test]
#[ignore = "requires the explicit SHA-locked sing-box real-process smoke"]
async fn locked_sing_box_binary_checks_applies_starts_and_answers_loopback_readiness() {
    let binary_path = PathBuf::from(required_environment("SINGBOX_REAL_BINARY"));
    let expected_version = required_environment("SINGBOX_REAL_VERSION");
    let version = Command::new(&binary_path)
        .arg("version")
        .output()
        .await
        .expect("run the locked sing-box binary version command");
    assert!(version.status.success(), "sing-box version must run");
    let version_output = String::from_utf8_lossy(&version.stdout);
    assert!(
        version_output
            .lines()
            .next()
            .is_some_and(|line| { line == format!("sing-box version {expected_version}") }),
        "real binary must match the locked version"
    );

    let home = TempDir::new().expect("temporary sing-box smoke home");
    let config_path = home.path().join("config.json");
    let controller = TcpListener::bind("127.0.0.1:0").expect("reserve a loopback port");
    let controller_address = controller.local_addr().expect("read reserved port");
    drop(controller);
    let socks = TcpListener::bind("127.0.0.1:0").expect("reserve a loopback SOCKS port");
    let socks_address = socks.local_addr().expect("read reserved SOCKS port");
    drop(socks);
    let raw_config = serde_json::to_vec(&serde_json::json!({
        "log": {"level": "error"},
        "inbounds": [{
            "type": "socks",
            "tag": "socks-in",
            "listen": "127.0.0.1",
            "listen_port": socks_address.port()
        }],
        "outbounds": [
            {"type": "direct", "tag": "direct-a"},
            {"type": "direct", "tag": "direct-b"},
            {
                "type": "selector",
                "tag": "selector",
                "outbounds": ["direct-a", "direct-b"],
                "default": "direct-a"
            }
        ],
        "experimental": {
            "clash_api": {
                "external_controller": controller_address.to_string()
            }
        }
    }))
    .expect("serialize the smoke configuration");

    let codec = SingBoxProfileDocumentCodec;
    assert_eq!(
        codec.inspect(&raw_config).unwrap(),
        DocumentValidation::Valid
    );
    let configuration =
        SingBoxProfileConfigurationAdapter::with_tokio(binary_path.clone(), config_path.clone());
    configuration
        .apply_and_readback(&raw_config)
        .await
        .expect("native check and exact config file readback");
    assert_eq!(
        configuration.readback().await.unwrap().as_slice(),
        raw_config.as_slice()
    );

    let controller_configuration = SingBoxControllerConfiguration::from_profile_json(&raw_config)
        .expect("the profile has a fixed loopback Clash API");
    let process = SingBoxProcess::with_tokio(
        binary_path,
        config_path,
        CoreInstanceId::new("sing-box-real-process-smoke").expect("valid smoke identity"),
        controller_configuration.address(),
    )
    .expect("construct loopback-only process adapter");
    let readiness = SingBoxControllerReadiness::with_reqwest(controller_configuration.clone())
        .expect("construct loopback readiness adapter");

    process
        .start(CoreProcessStartContext::standalone(
            process
                .core_identity()
                .expect("sing-box process has a stable identity"),
        ))
        .await
        .expect("start the locked real binary");
    let ready = timeout(
        Duration::from_secs(10),
        readiness.wait_until_ready(Duration::from_secs(9)),
    )
    .await
    .expect("readiness must finish within its bound");
    ready.expect("the live Clash API /version endpoint must respond");
    assert_eq!(
        process.status().await.unwrap(),
        CoreLifecycle::Running,
        "process adapter must observe the live child"
    );

    let observed_version = readiness
        .active_core_version()
        .await
        .expect("live API version request")
        .expect("sing-box reports its active version");
    let expected_core_version = CoreVersion::new(format!("v{}", expected_version))
        .expect("locked release version is valid");
    assert_eq!(observed_version, expected_core_version);
    let scope = CoreScope {
        identity: CoreIdentity::new(
            EngineId::new("sing-box").expect("valid engine ID"),
            CoreInstanceId::new("sing-box-real-process-smoke").expect("valid instance ID"),
            Some(observed_version),
        ),
        generation: CoreGeneration::new(1),
        session_token: None,
    };
    let api = SingBoxClashApiClient::with_reqwest(controller_configuration)
        .expect("construct the loopback Clash API client");
    let scope_source = Arc::new(FixedScope(scope.clone()));
    let outbounds = SingBoxOutboundAdapter::new(api.clone(), scope_source.clone());
    let inventory = outbounds
        .inventory(scope.clone())
        .await
        .expect("observe the real sing-box outbound inventory");
    let selector_id = OutboundId::new(
        EngineId::new("sing-box").expect("valid engine ID"),
        "selector",
    )
    .expect("valid selector ID");
    let direct_a_id = OutboundId::new(
        EngineId::new("sing-box").expect("valid engine ID"),
        "direct-a",
    )
    .expect("valid outbound ID");
    let direct_b_id = OutboundId::new(
        EngineId::new("sing-box").expect("valid engine ID"),
        "direct-b",
    )
    .expect("valid outbound ID");
    let OutboundInventoryState::Ready { collections, .. } = inventory.inventory() else {
        panic!("real sing-box selector config should produce a non-empty inventory");
    };
    let selector = collections
        .iter()
        .find(|collection| collection.id == selector_id)
        .expect("real selector group appears in the inventory");
    assert_eq!(selector.availability, SelectionAvailability::Selectable);
    assert_eq!(
        selector.selection,
        OutboundSelectionState::Ready {
            selected: direct_a_id.clone()
        }
    );
    let switched = outbounds
        .select(
            scope.clone(),
            inventory.revision(),
            selector_id.clone(),
            direct_b_id.clone(),
        )
        .await
        .expect("real selector PUT must be confirmed by /proxies readback");
    let OutboundInventoryState::Ready {
        collections: switched_collections,
        ..
    } = switched.inventory()
    else {
        panic!("selector write should leave a ready outbound inventory");
    };
    assert_eq!(
        switched_collections
            .iter()
            .find(|collection| collection.id == selector_id)
            .expect("selector remains observed")
            .selection,
        OutboundSelectionState::Ready {
            selected: direct_b_id.clone()
        }
    );
    let restored = outbounds
        .select(
            scope.clone(),
            switched.revision(),
            selector_id.clone(),
            direct_a_id.clone(),
        )
        .await
        .expect("real selector original choice must read back after restoration");
    let OutboundInventoryState::Ready {
        collections: restored_collections,
        ..
    } = restored.inventory()
    else {
        panic!("selector restore should leave a ready outbound inventory");
    };
    assert_eq!(
        restored_collections
            .iter()
            .find(|collection| collection.id == selector_id)
            .expect("selector remains observed")
            .selection,
        OutboundSelectionState::Ready {
            selected: direct_a_id
        }
    );

    let connections = SingBoxConnectionPort::new(api.clone(), scope_source.clone());
    let (fixture_port, fixture_task) = hold_open_fixture().await;
    let flow_task = open_socks_flow(socks_address.port(), fixture_port);
    let observed = wait_for_connection(&connections, &scope, fixture_port).await;
    let row_index = observed
        .snapshot()
        .connections
        .iter()
        .position(|connection| connection.metadata.destination_port == fixture_port.to_string())
        .expect("matching connection row");
    let observed_row = &observed.snapshot().connections[row_index];
    assert!(
        observed_row.upload > 0,
        "engine must publish real upload bytes"
    );
    assert_eq!(observed_row.metadata.network, "tcp");
    assert_eq!(observed_row.metadata.connection_type, "socks/socks-in");
    assert_eq!(observed_row.metadata.destination_ip, "127.0.0.1");
    assert_eq!(observed_row.rule_payload, "");
    let first_id = observed.connection_ids()[row_index].clone();
    let receipt = connections
        .close(
            ConnectionControlRequest::new(
                scope.clone(),
                observed.revision(),
                ConnectionControlTarget::One(first_id.clone()),
            )
            .expect("scoped close request"),
        )
        .await
        .expect("close one real connection and read the list back");
    assert_eq!(receipt.closed(), &[first_id]);
    flow_task.abort();
    fixture_task.abort();

    let (fixture_port, fixture_task) = hold_open_fixture().await;
    let flow_task = open_socks_flow(socks_address.port(), fixture_port);
    let observed = wait_for_connection(&connections, &scope, fixture_port).await;
    let expected_closed = observed.connection_ids().to_vec();
    let receipt = connections
        .close(
            ConnectionControlRequest::new(
                scope.clone(),
                observed.revision(),
                ConnectionControlTarget::All,
            )
            .expect("scoped close-all request"),
        )
        .await
        .expect("close all real connections and read the list back");
    assert_eq!(receipt.closed(), expected_closed);
    flow_task.abort();
    fixture_task.abort();

    let routing = SingBoxRoutingIntentAdapter::new(api, scope_source);
    assert_eq!(
        routing
            .observe(&scope)
            .await
            .expect("observe engine-defined Clash mode"),
        RoutingIntent::EngineDefined(EngineDefinedRoutingIntent::new(
            EngineId::new("sing-box").expect("valid engine ID"),
            RoutingIntentExtensionId::new("mode.rule").expect("valid extension ID"),
        ))
    );
    assert!(matches!(
        routing.apply(&scope, RoutingIntent::FollowRules).await,
        Err(PortError::Unsupported { .. })
    ));

    process.stop().await.expect("stop the locked real binary");
    assert_eq!(
        process.status().await.unwrap(),
        CoreLifecycle::Stopped,
        "process adapter must finish the child before reporting stopped"
    );
}
