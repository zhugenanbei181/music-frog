//! test-intent: behavior

use super::SingBoxConnectionPort;
use async_trait::async_trait;
use infiltrator_ports::connection::{
    ConnectionControlRequest, ConnectionControlTarget, ConnectionPort,
};
use lurker_core_contract::error::ErrorCode;
use lurker_core_contract::identity::{
    CoreGeneration, CoreIdentity, CoreInstanceId, CoreScope, CoreVersion, EngineId,
};
use lurker_core_contract::outbound::identity::SnapshotRevision;
use lurker_core_ports::core_scope::{CoreScopeObservation, CoreScopeSource};
use lurker_core_ports::error::PortError;
use singbox_driver::api::clash_api::SingBoxClashApiClient;
use singbox_driver::api::controller_configuration::SingBoxControllerConfiguration;
use singbox_driver::api::http::{
    SingBoxClashHttpPort, SingBoxClashMethod, SingBoxClashResponse, SingBoxControllerAuthorization,
};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use url::Url;

#[derive(Clone, Debug)]
struct ObservedRequest {
    url: String,
    method: SingBoxClashMethod,
}

#[derive(Default)]
struct ScriptedHttpPort {
    responses: Mutex<VecDeque<SingBoxClashResponse>>,
    requests: Mutex<Vec<ObservedRequest>>,
}

impl ScriptedHttpPort {
    fn push_json(&self, status: u16, body: serde_json::Value) {
        self.responses
            .lock()
            .unwrap()
            .push_back(SingBoxClashResponse {
                status,
                body: serde_json::to_vec(&body).unwrap(),
            });
    }

    fn push_empty(&self, status: u16) {
        self.responses
            .lock()
            .unwrap()
            .push_back(SingBoxClashResponse {
                status,
                body: Vec::new(),
            });
    }

    fn requests(&self) -> Vec<ObservedRequest> {
        self.requests.lock().unwrap().clone()
    }

    fn remaining_responses(&self) -> usize {
        self.responses.lock().unwrap().len()
    }
}

#[async_trait]
impl SingBoxClashHttpPort for ScriptedHttpPort {
    async fn request(
        &self,
        url: &Url,
        method: SingBoxClashMethod,
        _authorization: &SingBoxControllerAuthorization,
        _body: Option<Vec<u8>>,
        _timeout: Duration,
    ) -> Result<SingBoxClashResponse, PortError> {
        self.requests.lock().unwrap().push(ObservedRequest {
            url: url.to_string(),
            method,
        });
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .ok_or_else(|| PortError::Failed("scripted HTTP response is missing".to_owned()))
    }
}

#[derive(Clone)]
struct FixedScope(Arc<Mutex<CoreScopeObservation>>);

impl FixedScope {
    fn new(scope: CoreScope) -> Self {
        Self(Arc::new(Mutex::new(CoreScopeObservation::Observed(scope))))
    }
}

impl CoreScopeSource for FixedScope {
    fn scope_observation(&self) -> CoreScopeObservation {
        self.0.lock().unwrap().clone()
    }
}

fn scope(generation: u64) -> CoreScope {
    CoreScope {
        identity: CoreIdentity::new(
            EngineId::sing_box(),
            CoreInstanceId::new("primary").unwrap(),
            Some(CoreVersion::new("v1.14.7").unwrap()),
        ),
        generation: CoreGeneration::new(generation),
        session_token: None,
    }
}

fn client(http: Arc<ScriptedHttpPort>) -> SingBoxClashApiClient {
    SingBoxClashApiClient::new(
        SingBoxControllerConfiguration::from_profile_json(
            br#"{"experimental":{"clash_api":{"external_controller":"127.0.0.1:9090","secret":"fixture-secret"}}}"#,
        )
        .unwrap(),
        http,
    )
    .unwrap()
}

fn version_response() -> serde_json::Value {
    serde_json::json!({"version":"sing-box 1.14.7","meta":true})
}

fn connection_body(connections: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "downloadTotal": 4_200,
        "uploadTotal": 1_100,
        "memory": 9_000,
        "connections": connections
    })
}

fn connection(id: &str, upload: u64, download: u64) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "metadata": {
            "network": "tcp",
            "type": "mixed/mixed-in",
            "sourceIP": "127.0.0.1",
            "destinationIP": "93.184.216.34",
            "sourcePort": "40123",
            "destinationPort": "443",
            "host": "example.test",
            "dnsMode": "normal",
            "processPath": "/usr/bin/curl"
        },
        "upload": upload,
        "download": download,
        "start": "2026-12-01T10:11:12Z",
        "chains": ["mixed-in", "selector", "proxy-a"],
        "rule": "domain_suffix(example.test) => route",
        "rulePayload": ""
    })
}

fn enqueue_observation(http: &ScriptedHttpPort, connections: serde_json::Value) {
    http.push_json(200, version_response());
    http.push_json(200, connection_body(connections));
    http.push_json(200, version_response());
}

fn port(http: Arc<ScriptedHttpPort>, scope: CoreScope) -> SingBoxConnectionPort {
    SingBoxConnectionPort::new(client(http), Arc::new(FixedScope::new(scope)))
}

#[tokio::test]
async fn observation_maps_sing_box_upload_and_download_without_inventing_facts() {
    let http = Arc::new(ScriptedHttpPort::default());
    let active_scope = scope(1);
    enqueue_observation(&http, serde_json::json!([connection("c1", 11, 29)]));
    let adapter = port(Arc::clone(&http), active_scope.clone());

    let observed = adapter.observe(active_scope).await.unwrap();

    assert_eq!(observed.revision(), SnapshotRevision::new(1));
    let snapshot = observed.snapshot();
    assert_eq!(snapshot.download_total, 4_200);
    assert_eq!(snapshot.upload_total, 1_100);
    assert_eq!(snapshot.connections.len(), 1);
    let row = &snapshot.connections[0];
    assert_eq!(row.id, "c1");
    assert_eq!(row.upload, 11);
    assert_eq!(row.download, 29);
    assert_eq!(row.metadata.network, "tcp");
    assert_eq!(row.metadata.connection_type, "mixed/mixed-in");
    assert_eq!(row.metadata.source_ip, "127.0.0.1");
    assert_eq!(row.metadata.destination_ip, "93.184.216.34");
    assert_eq!(row.metadata.source_port, "40123");
    assert_eq!(row.metadata.destination_port, "443");
    assert_eq!(row.metadata.host, "example.test");
    assert_eq!(row.metadata.dns_mode, "normal");
    assert_eq!(row.metadata.process_path, "/usr/bin/curl");
    assert_eq!(row.metadata.special_proxy, "");
    assert_eq!(row.metadata.destination_geo_ip, None);
    assert_eq!(row.metadata.destination_ip_asn, "");
    assert_eq!(row.start, "2026-12-01T10:11:12Z");
    assert_eq!(row.rule, "domain_suffix(example.test) => route");
    assert_eq!(row.rule_payload, "");
    assert_eq!(row.chains, ["mixed-in", "selector", "proxy-a"]);
    assert_eq!(http.remaining_responses(), 0);
}

#[tokio::test]
async fn revision_advances_on_identity_changes_but_not_counter_ticks() {
    let http = Arc::new(ScriptedHttpPort::default());
    let active_scope = scope(1);
    let adapter = port(Arc::clone(&http), active_scope.clone());

    enqueue_observation(&http, serde_json::json!([connection("c1", 1, 2)]));
    assert_eq!(
        adapter
            .observe(active_scope.clone())
            .await
            .unwrap()
            .revision(),
        SnapshotRevision::new(1)
    );

    enqueue_observation(&http, serde_json::json!([connection("c1", 8, 9)]));
    assert_eq!(
        adapter
            .observe(active_scope.clone())
            .await
            .unwrap()
            .revision(),
        SnapshotRevision::new(1)
    );

    enqueue_observation(
        &http,
        serde_json::json!([connection("c1", 8, 9), connection("c2", 3, 4)]),
    );
    assert_eq!(
        adapter.observe(active_scope).await.unwrap().revision(),
        SnapshotRevision::new(2)
    );
}

#[tokio::test]
async fn observation_rejects_a_stale_scope_before_controller_io() {
    let http = Arc::new(ScriptedHttpPort::default());
    let adapter = port(Arc::clone(&http), scope(2));

    let error = adapter.observe(scope(1)).await.unwrap_err();

    assert_eq!(error.error_code(), ErrorCode::InvalidState);
    assert!(http.requests().is_empty());
}

#[tokio::test]
async fn observation_rejects_a_foreign_engine_before_controller_io() {
    let http = Arc::new(ScriptedHttpPort::default());
    let mut active_scope = scope(1);
    active_scope.identity.engine = EngineId::new("mihomo").unwrap();
    let adapter = port(Arc::clone(&http), scope(1));

    let error = adapter.observe(active_scope).await.unwrap_err();

    assert_eq!(error.error_code(), ErrorCode::InvalidState);
    assert!(http.requests().is_empty());
}

#[tokio::test]
async fn observation_rejects_duplicate_ids_without_advancing_the_revision() {
    let http = Arc::new(ScriptedHttpPort::default());
    let active_scope = scope(1);
    let adapter = port(Arc::clone(&http), active_scope.clone());
    enqueue_observation(
        &http,
        serde_json::json!([connection("duplicate", 1, 2), connection("duplicate", 3, 4)]),
    );

    let error = adapter
        .observe(active_scope.clone())
        .await
        .expect_err("duplicate engine IDs are not a valid observation");
    assert_eq!(error.error_code(), ErrorCode::InvalidState);

    enqueue_observation(&http, serde_json::json!([connection("c1", 1, 2)]));
    assert_eq!(
        adapter.observe(active_scope).await.unwrap().revision(),
        SnapshotRevision::new(1)
    );
}

#[tokio::test]
async fn missing_upload_or_download_is_rejected_instead_of_becoming_zero() {
    let http = Arc::new(ScriptedHttpPort::default());
    let active_scope = scope(1);
    let adapter = port(Arc::clone(&http), active_scope.clone());
    let mut row = connection("c1", 1, 2);
    row.as_object_mut().unwrap().remove("upload");
    http.push_json(200, version_response());
    http.push_json(200, connection_body(serde_json::json!([row])));

    let error = adapter.observe(active_scope).await.unwrap_err();

    assert_eq!(error.error_code(), ErrorCode::Network);
}

#[tokio::test]
async fn close_rejects_a_stale_identity_revision_without_delete() {
    let http = Arc::new(ScriptedHttpPort::default());
    let active_scope = scope(1);
    let adapter = port(Arc::clone(&http), active_scope.clone());
    enqueue_observation(&http, serde_json::json!([connection("c1", 1, 2)]));
    let observed = adapter.observe(active_scope.clone()).await.unwrap();
    let id = observed.connection_ids()[0].clone();
    enqueue_observation(&http, serde_json::json!([connection("c1", 1, 2)]));
    let request = ConnectionControlRequest::new(
        active_scope,
        SnapshotRevision::new(observed.revision().value() + 1),
        ConnectionControlTarget::One(id),
    )
    .unwrap();

    let error = adapter.close(request).await.unwrap_err();

    assert_eq!(error.error_code(), ErrorCode::InvalidState);
    assert!(
        http.requests()
            .iter()
            .all(|request| request.method != SingBoxClashMethod::Delete)
    );
}

#[tokio::test]
async fn close_one_uses_the_typed_id_and_requires_empty_readback() {
    let http = Arc::new(ScriptedHttpPort::default());
    let active_scope = scope(1);
    let adapter = port(Arc::clone(&http), active_scope.clone());
    enqueue_observation(&http, serde_json::json!([connection("uuid-1", 1, 2)]));
    let observed = adapter.observe(active_scope.clone()).await.unwrap();
    let id = observed.connection_ids()[0].clone();
    enqueue_observation(&http, serde_json::json!([connection("uuid-1", 1, 2)]));
    http.push_empty(204);
    enqueue_observation(&http, serde_json::json!([]));
    let request = ConnectionControlRequest::new(
        active_scope.clone(),
        observed.revision(),
        ConnectionControlTarget::One(id.clone()),
    )
    .unwrap();

    let receipt = adapter.close(request).await.unwrap();

    assert_eq!(receipt.scope(), &active_scope);
    assert_eq!(receipt.closed(), &[id]);
    assert_eq!(receipt.observed_revision(), SnapshotRevision::new(2));
    let delete = http
        .requests()
        .into_iter()
        .find(|request| request.method == SingBoxClashMethod::Delete)
        .unwrap();
    assert_eq!(delete.url, "http://127.0.0.1:9090/connections/uuid-1");
}

#[tokio::test]
async fn close_all_deletes_the_observed_set_and_verifies_readback() {
    let http = Arc::new(ScriptedHttpPort::default());
    let active_scope = scope(1);
    let adapter = port(Arc::clone(&http), active_scope.clone());
    let rows = serde_json::json!([connection("uuid-1", 1, 2), connection("uuid-2", 3, 4)]);
    enqueue_observation(&http, rows.clone());
    let observed = adapter.observe(active_scope.clone()).await.unwrap();
    enqueue_observation(&http, rows);
    http.push_empty(204);
    enqueue_observation(&http, serde_json::json!([]));
    let closed = observed.connection_ids().to_vec();
    let request = ConnectionControlRequest::new(
        active_scope.clone(),
        observed.revision(),
        ConnectionControlTarget::All,
    )
    .unwrap();

    let receipt = adapter.close(request).await.unwrap();

    assert_eq!(receipt.closed(), closed);
    let delete = http
        .requests()
        .into_iter()
        .find(|request| request.method == SingBoxClashMethod::Delete)
        .unwrap();
    assert_eq!(delete.url, "http://127.0.0.1:9090/connections");
}

#[tokio::test]
async fn close_all_on_an_empty_observation_does_not_mutate_the_controller() {
    let http = Arc::new(ScriptedHttpPort::default());
    let active_scope = scope(1);
    let adapter = port(Arc::clone(&http), active_scope.clone());
    enqueue_observation(&http, serde_json::json!([]));
    let observed = adapter.observe(active_scope.clone()).await.unwrap();
    enqueue_observation(&http, serde_json::json!([]));
    let request = ConnectionControlRequest::new(
        active_scope,
        observed.revision(),
        ConnectionControlTarget::All,
    )
    .unwrap();

    let receipt = adapter.close(request).await.unwrap();

    assert!(receipt.closed().is_empty());
    assert!(
        http.requests()
            .iter()
            .all(|request| request.method != SingBoxClashMethod::Delete)
    );
}

#[tokio::test]
async fn a_scope_generation_change_starts_a_new_revision() {
    let http = Arc::new(ScriptedHttpPort::default());
    let first = scope(1);
    let mut second = first.clone();
    second.generation = CoreGeneration::new(2);
    let adapter = port(Arc::clone(&http), second.clone());
    assert_eq!(
        adapter
            .observe(first)
            .await
            .expect_err("the first generation is retired")
            .error_code(),
        ErrorCode::InvalidState
    );
    enqueue_observation(&http, serde_json::json!([connection("c1", 1, 2)]));
    assert_eq!(
        adapter.observe(second).await.unwrap().revision(),
        SnapshotRevision::new(1)
    );
}
