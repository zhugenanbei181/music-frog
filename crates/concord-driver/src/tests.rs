//! test-intent: behavior
use super::*;
use crate::operations::{Inventory, decode_inventory};
use crate::runtime::check_warnings;
use lurker_core_contract::identity::{CoreGeneration, CoreScope};
use lurker_core_contract::outbound::identity::SnapshotRevision;
use lurker_core_contract::outbound::inventory::OutboundInventoryState;
use lurker_core_contract::session::SessionToken;
use serde_json::json;
use serde_yaml_ng::Value;
use std::fs;
use std::net::SocketAddr;
use tempfile::tempdir;

fn instance() -> CoreInstanceId {
    CoreInstanceId::new("test-desktop").unwrap()
}

#[test]
fn pure_codec_has_its_own_namespace_and_redacts_profile_data() {
    let codec = ConcordProfileDocumentCodec;
    assert_eq!(codec.scope().engine_id, EngineId::concord());
    assert_eq!(codec.scope().format_id.as_str(), "concord-yaml");
    assert_eq!(codec.scope().schema_version.value(), 1);
    assert_eq!(
        codec.inspect(b"rules: ['MATCH,REJECT']").unwrap(),
        DocumentValidation::Valid
    );
    for bytes in [
        b"secret: [private-123".as_slice(),
        b"- item",
        b"x: a\n---\ny: b",
        b"secret: a\nsecret: b",
        b"\xff",
    ] {
        let result = codec.inspect(bytes).unwrap();
        assert!(matches!(result, DocumentValidation::Invalid { .. }));
        assert!(!format!("{result:?}").contains("private-123"));
    }
}

#[test]
fn managed_copy_pins_the_controller_and_drops_alternate_surfaces() {
    let raw = b"external-controller: 0.0.0.0:9999\nexternal-controller-unix: other.sock\nsecret: from-subscription\nallow-lan: true\nmode: rule";
    let managed = ManagedProfile::new(raw).unwrap();
    let address: SocketAddr = "127.0.0.1:32001".parse().unwrap();
    let copy = managed.render(address, "owner-secret").unwrap();
    let value: Value = serde_yaml_ng::from_str(&copy).unwrap();
    assert_eq!(value["external-controller"], "127.0.0.1:32001");
    assert_eq!(value["secret"], "owner-secret");
    assert_eq!(value["mode"], "rule");
    assert_eq!(value["allow-lan"], false);
    assert!(value.get("external-controller-unix").is_none());
    assert!(!copy.contains("from-subscription"));
    assert!(Controller::new("0.0.0.0:8800".parse().unwrap()).is_err());
    assert!(Controller::new("127.0.0.1:0".parse().unwrap()).is_err());
}

#[test]
fn native_warning_and_nonlocal_side_effects_do_not_pass_silently() {
    for raw in [
        "tun: {enable: true}",
        "dns: {listen: '0.0.0.0:1053'}",
        "listeners: [{name: server}]",
        "redir-port: 9999",
    ] {
        assert!(matches!(
            ManagedProfile::new(raw.as_bytes()),
            Err(PortError::Rejected(_))
        ));
    }
    check_warnings(br#"{"warnings":[{"level":"info"}]}"#).unwrap();
    for message in [
        r#"{"warnings":[{"level":"warning","message":"private-123"}]}"#,
        r#"{"error":"private-123"}"#,
        "malformed",
    ] {
        let error = check_warnings(message.as_bytes()).unwrap_err();
        assert!(!error.to_string().contains("private-123"));
    }
}

#[tokio::test]
async fn construction_is_pure_and_replaced_binaries_are_rejected_before_launch() {
    let directory = tempdir().unwrap();
    let home = directory.path().join("work");
    let binary = directory.path().join("concord");
    let process = ConcordProcess::new(
        binary.clone(),
        home.clone(),
        b"mode: rule".to_vec(),
        instance(),
    )
    .unwrap();
    assert!(!home.exists());
    assert!(process.controller_endpoint().is_none());
    assert!(process.probe().await.is_err());
    let foreign = CoreProcessStartContext::standalone(CoreIdentity::new(
        EngineId::mihomo(),
        instance(),
        None,
    ));
    assert!(process.prepare_start(&foreign).await.is_err());
    assert!(process.start(foreign).await.is_err());
    let unowned = CoreProcessStartContext::managed(
        process.core_identity().unwrap(),
        CoreGeneration::new(1),
        SessionToken::ZERO,
    );
    assert!(process.prepare_start(&unowned).await.is_err());
    assert!(process.start(unowned).await.is_err());
    fs::write(&binary, b"not an engine").unwrap();
    let context = CoreProcessStartContext::standalone(process.core_identity().unwrap());
    assert!(process.validate_profile().await.is_err());
    assert!(process.start(context).await.is_err());
    assert_eq!(process.status().await.unwrap(), CoreLifecycle::Stopped);
    assert!(process.pid().await.is_none());
    assert!(!home.exists());
    process.stop().await.unwrap();
    assert!(matches!(
        verify_binary(&binary, "x86_64-unknown-linux-gnu").await,
        Err(PortError::PermissionDenied(_))
    ));
    assert!(matches!(
        verify_binary(&binary, "aarch64-linux-android").await,
        Err(PortError::Unsupported { .. })
    ));
}

#[test]
fn revisions_change_only_on_new_facts_and_are_scope_bound() {
    let mut inventory = Inventory::Unobserved;
    let scope = CoreScope {
        identity: CoreIdentity::new(
            EngineId::concord(),
            instance(),
            Some(CoreVersion::new(VERSION).unwrap()),
        ),
        generation: CoreGeneration::new(1),
        session_token: Some(SessionToken::new(3)),
    };
    assert!(inventory.require(&scope, SnapshotRevision::new(1)).is_err());
    let raw = json!({"proxies":{
        "A":{"name":"A","type":"Direct"},
        "Select":{"name":"Select","type":"Selector","all":["A"],"now":"A"}
    }});
    let facts = decode_inventory(&raw).unwrap();
    let first = inventory.record(&scope, facts.clone()).unwrap();
    assert_eq!(inventory.record(&scope, facts).unwrap(), first);
    let mut stale = scope.clone();
    stale.generation = CoreGeneration::new(2);
    assert!(inventory.require(&stale, first.revision()).is_err());
    let second = inventory
        .record(&scope, OutboundInventoryState::Empty)
        .unwrap();
    assert_ne!(first.revision(), second.revision());
    assert!(inventory.require(&scope, first.revision()).is_err());
    let invalid =
        json!({"proxies":{"Select":{"name":"Select","type":"Selector","all":["absent"]}}});
    assert!(
        inventory
            .record(&scope, decode_inventory(&invalid).unwrap())
            .is_err()
    );
}
