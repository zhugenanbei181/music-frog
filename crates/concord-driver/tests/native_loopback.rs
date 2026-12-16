//! test-intent: behavior
//! True end-to-end check for a pinned standalone Concord binary. No DNS,
//! external nodes, system proxy settings or VPN privileges are involved.

use concord_driver::{ConcordProcess, ConcordProfileDocumentCodec, VERSION};
use lurker_core_contract::core_process::CoreProcessStartContext;
use lurker_core_contract::error::ErrorCode;
use lurker_core_contract::identity::{
    CoreGeneration, CoreInstanceId, CoreScope, CoreVersion, EngineId,
};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::outbound::identity::OutboundId;
use lurker_core_contract::outbound::inventory::{OutboundInventoryState, OutboundSelectionState};
use lurker_core_contract::routing_intent::RoutingIntent;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::core_process::{CoreProcess, CoreProcessStartAdmission, CoreReadiness};
use lurker_core_ports::core_scope::{CoreScopeObservation, CoreScopeSource};
use lurker_core_ports::engine_backend::EngineBackendPorts;
use reqwest::{Client, StatusCode};
use std::env;
use std::fs;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::tempdir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{sleep, timeout};

struct Owner(Mutex<CoreScope>);

impl CoreScopeSource for Owner {
    fn scope_observation(&self) -> CoreScopeObservation {
        CoreScopeObservation::Observed(self.0.lock().unwrap().clone())
    }
}

async fn assert_local_traffic(proxy_port: u16) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let fixture = tokio::spawn(async move {
        let (mut socket, peer) = listener.accept().await.unwrap();
        assert!(peer.ip().is_loopback());
        let mut message = [0; 10];
        socket.read_exact(&mut message).await.unwrap();
        assert_eq!(&message, b"local-only");
        socket.write_all(b"delivered").await.unwrap();
    });
    let mut client = TcpStream::connect((Ipv4Addr::LOCALHOST, proxy_port))
        .await
        .unwrap();
    client.write_all(&[5, 1, 0]).await.unwrap();
    let mut auth = [0; 2];
    client.read_exact(&mut auth).await.unwrap();
    assert_eq!(auth, [5, 0]);
    let mut connect = vec![5, 1, 0, 1, 127, 0, 0, 1];
    connect.extend(port.to_be_bytes());
    client.write_all(&connect).await.unwrap();
    let mut reply = [0; 4];
    client.read_exact(&mut reply).await.unwrap();
    assert_eq!(&reply[..3], &[5, 0, 0]);
    let length = match reply[3] {
        1 => 4,
        4 => 16,
        3 => usize::from(client.read_u8().await.unwrap()),
        other => panic!("invalid SOCKS address type: {other}"),
    };
    client.read_exact(&mut vec![0; length + 2]).await.unwrap();
    client.write_all(b"local-only").await.unwrap();
    let mut response = [0; 9];
    client.read_exact(&mut response).await.unwrap();
    assert_eq!(&response, b"delivered");
    fixture.await.unwrap();
}

#[tokio::test]
#[ignore = "supply an absolute CONCORD_REAL_BINARY path to the locked native asset"]
async fn native_loopback() {
    let binary =
        PathBuf::from(env::var_os("CONCORD_REAL_BINARY").expect("missing CONCORD_REAL_BINARY"));
    let directory = tempdir().unwrap();
    let work = directory.path().join("runtime");
    let reservation = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let proxy_port = reservation.local_addr().unwrap().port();
    let profile = format!(
        r#"
log-level: silent
mixed-port: {proxy_port}
mode: rule
proxy-groups:
  - name: Test group
    type: select
    proxies: [DIRECT, REJECT]
rules:
  - MATCH,Test group
"#
    );
    let process = Arc::new(
        ConcordProcess::new(
            binary,
            work.clone(),
            profile.into_bytes(),
            CoreInstanceId::new("native-loopback").unwrap(),
        )
        .unwrap(),
    );
    process.validate_profile().await.unwrap();
    assert_eq!(fs::read_dir(&work).unwrap().count(), 0);
    assert!(process.controller_endpoint().is_none());
    let bundle = EngineBackendPorts::new(
        EngineId::concord(),
        process.clone(),
        process.clone(),
        Arc::new(ConcordProfileDocumentCodec),
        process.operations(),
    )
    .unwrap();
    let mut identity = process.core_identity().unwrap();
    let generation = CoreGeneration::new(3);
    let token = SessionToken::new(9);
    let context = CoreProcessStartContext::managed(identity.clone(), generation, token);
    assert_eq!(
        process.prepare_start(&context).await.unwrap(),
        CoreProcessStartAdmission::LaunchNewProcess
    );
    drop(reservation);
    process.start(context.clone()).await.unwrap();
    assert!(process.pid().await.is_some());
    assert_eq!(
        process.prepare_start(&context).await.unwrap(),
        CoreProcessStartAdmission::ReuseExactOwnedProcess
    );
    let foreign =
        CoreProcessStartContext::managed(identity.clone(), generation, SessionToken::new(10));
    assert!(process.prepare_start(&foreign).await.is_err());
    let endpoint = timeout(Duration::from_secs(10), async {
        loop {
            assert_eq!(process.status().await.unwrap(), CoreLifecycle::Running);
            if let Ok(endpoint) = process.probe().await {
                break endpoint;
            }
            sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("waiting for the authenticated loopback controller");
    assert_eq!(process.controller_endpoint(), Some(endpoint.clone()));
    let anonymous = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap()
        .get(format!("{endpoint}/version"))
        .send()
        .await
        .unwrap();
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
    identity.version = process.active_core_version().await.unwrap();
    assert_eq!(identity.version.as_ref().unwrap().raw(), VERSION);
    let scope = CoreScope {
        identity,
        generation,
        session_token: Some(token),
    };
    let outbound = bundle.operations().outbound().unwrap();
    let routing = bundle.operations().routing_intent().unwrap();
    assert!(outbound.inventory(scope.clone()).await.is_err());
    let owner = Arc::new(Owner(Mutex::new(scope.clone())));
    bundle.bind_owner_core_scope(owner.clone()).unwrap();

    // The scope source can be out of date even when its exact activation
    // matches. Exercise the live version gate, not a simulated stale owner.
    let mut wrong_version = scope.clone();
    wrong_version.identity.version = Some(CoreVersion::new("v0.1.0+3").unwrap());
    *owner.0.lock().unwrap() = wrong_version.clone();
    let error = routing
        .apply(&wrong_version, RoutingIntent::BypassProxy)
        .await
        .unwrap_err();
    assert_eq!(error.error_code(), ErrorCode::InvalidState);
    assert_eq!(error.to_string(), "stale Concord version scope");
    *owner.0.lock().unwrap() = scope.clone();
    let before = outbound.observation(scope.clone()).await.unwrap();
    let old_revision = before.inventory().revision();
    assert_eq!(
        routing.observe(&scope).await.unwrap(),
        RoutingIntent::FollowRules
    );
    timeout(Duration::from_secs(6), assert_local_traffic(proxy_port))
        .await
        .expect("local traffic");
    let group = OutboundId::new(EngineId::concord(), "Test group").unwrap();
    let reject = OutboundId::new(EngineId::concord(), "REJECT").unwrap();
    let selected = outbound
        .select(scope.clone(), old_revision, group.clone(), reject.clone())
        .await
        .unwrap();
    assert_ne!(old_revision, selected.revision());
    let OutboundInventoryState::Ready { collections, .. } = selected.inventory() else {
        panic!("expected a real inventory");
    };
    let observed = collections.iter().find(|set| set.id == group).unwrap();
    assert_eq!(
        observed.selection,
        OutboundSelectionState::Ready { selected: reject }
    );
    let direct = OutboundId::new(EngineId::concord(), "DIRECT").unwrap();
    assert!(
        outbound
            .select(scope.clone(), old_revision, group, direct)
            .await
            .is_err()
    );
    for mode in [
        RoutingIntent::RouteAllThroughProxy,
        RoutingIntent::BypassProxy,
        RoutingIntent::FollowRules,
    ] {
        assert_eq!(routing.apply(&scope, mode.clone()).await.unwrap(), mode);
    }
    let mut stale = scope.clone();
    stale.generation = CoreGeneration::new(4);
    assert!(
        routing
            .apply(&stale, RoutingIntent::BypassProxy)
            .await
            .is_err()
    );
    assert_eq!(
        routing.observe(&scope).await.unwrap(),
        RoutingIntent::FollowRules
    );
    process.stop().await.unwrap();
    assert_eq!(process.status().await.unwrap(), CoreLifecycle::Stopped);
    assert!(process.pid().await.is_none());
    assert!(process.controller_endpoint().is_none());
    assert!(outbound.inventory(scope).await.is_err());
    assert_eq!(fs::read_dir(&work).unwrap().count(), 0);
    // A discarded handle does not prove that its sockets were closed. Check
    // both listening ports from outside the driver after confirmed exit.
    let controller: SocketAddr = endpoint.strip_prefix("http://").unwrap().parse().unwrap();
    assert_eq!(controller.ip(), Ipv4Addr::LOCALHOST);
    for address in [
        controller,
        SocketAddr::from((Ipv4Addr::LOCALHOST, proxy_port)),
    ] {
        let error = timeout(Duration::from_secs(2), TcpStream::connect(address))
            .await
            .expect("checking closed Concord listener")
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::ConnectionRefused);
    }
    process.stop().await.unwrap();
}
