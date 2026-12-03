//! Behavior checks for the sing-box JSON proxy-group codec.
//! test-intent: behavior

use crate::profile_document_codec::SingBoxProfileConfigurationCodec;
use lurker_core_contract::identity::EngineId;
use lurker_core_contract::outbound::inventory::OutboundGroupVisibility;
use lurker_core_contract::profile_document_identity::{
    ProfileDocumentIdentity, ProfileDocumentRevision, ProfileDocumentSourceIdentity,
    ProfileDocumentSourceKind, ProfileFormatId, ProfileId, ProfileSchemaVersion, ProfileSourceId,
};
use lurker_core_contract::proxy_group::{
    ProxyGroupConfiguration, ProxyGroupConfigurationState, ProxyGroupEdit, ProxyGroupKind,
    ProxyGroupMember,
};
use lurker_core_ports::profile_document_codec::ProfileDocumentCodecPort;
use lurker_core_ports::proxy_group::ProxyGroupConfigurationPort;

const DOCUMENT: &[u8] = br#"{
  "outbounds": [
    { "type": "shadowsocks", "tag": "node-a" },
    { "type": "shadowsocks", "tag": "node-b" },
    { "type": "selector", "tag": "Manual", "outbounds": ["node-a", "node-b"], "default": "node-a" },
    { "type": "urltest", "tag": "Auto", "outbounds": ["node-a"] }
  ],
  "route": { "rules": [{ "outbound": "Manual" }], "final": "Manual" }
}"#;

fn identity() -> ProfileDocumentIdentity {
    ProfileDocumentIdentity::new(
        ProfileId::new("main").expect("profile ID"),
        EngineId::sing_box(),
        ProfileDocumentSourceIdentity::new(
            ProfileDocumentSourceKind::Local,
            ProfileSourceId::new("local-source").expect("source ID"),
        ),
        ProfileDocumentRevision::new("sha256:source").expect("document revision"),
        ProfileFormatId::new("sing-box-json").expect("format ID"),
        ProfileSchemaVersion::new(1).expect("schema version"),
    )
}

fn codec() -> &'static dyn ProxyGroupConfigurationPort {
    static CONFIGURATION: SingBoxProfileConfigurationCodec =
        SingBoxProfileConfigurationCodec::new();
    CONFIGURATION.proxy_group_configuration().unwrap()
}

fn member(name: &str) -> ProxyGroupMember {
    ProxyGroupMember::new(name).expect("valid member name")
}

fn read(bytes: &[u8]) -> ProxyGroupConfiguration {
    let snapshot = codec().read(&identity(), bytes).expect("read proxy groups");
    match snapshot.state() {
        ProxyGroupConfigurationState::Ready { configuration } => configuration.clone(),
        other => panic!("expected a ready read, observed {other:?}"),
    }
}

fn apply(bytes: &[u8], edit: &ProxyGroupEdit) -> Vec<u8> {
    codec()
        .apply(&identity(), bytes, edit)
        .expect("apply proxy group edit")
        .document_bytes
}

#[test]
fn the_codec_serves_the_sing_box_document_scope() {
    let scope = codec().scope();

    assert_eq!(scope.engine_id, EngineId::sing_box());
    assert_eq!(scope.format_id.as_str(), "sing-box-json");
    assert_eq!(scope.schema_version.value(), 1);
}

#[test]
fn only_selector_and_urltest_outbounds_are_groups() {
    let configuration = read(DOCUMENT);

    assert_eq!(configuration.group_names(), vec!["Manual", "Auto"]);
    let manual = configuration.group("Manual").expect("declared group");
    assert_eq!(manual.kind, ProxyGroupKind::Select);
    assert_eq!(manual.members, vec![member("node-a"), member("node-b")]);
    assert_eq!(manual.hidden, OutboundGroupVisibility::Visible);
    assert_eq!(
        configuration.group("Auto").expect("declared group").kind,
        ProxyGroupKind::UrlTest
    );
    assert!(configuration.has_member_candidate("node-a"));
    assert!(configuration.has_member_candidate("Manual"));
}

#[test]
fn sing_box_only_offers_the_policies_it_can_express() {
    let configuration = read(DOCUMENT);

    assert!(configuration.can_edit_kind(&ProxyGroupKind::Select));
    assert!(configuration.can_edit_kind(&ProxyGroupKind::UrlTest));
    assert!(!configuration.can_edit_kind(&ProxyGroupKind::Fallback));
}

#[test]
fn creating_a_group_appends_it_and_the_readback_confirms() {
    let bytes = apply(
        DOCUMENT,
        &ProxyGroupEdit::Create {
            name: "Streaming".to_owned(),
            kind: ProxyGroupKind::Select,
            members: vec![member("node-b")],
        },
    );

    let configuration = read(&bytes);
    assert_eq!(
        configuration.group_names(),
        vec!["Manual", "Auto", "Streaming"]
    );
    let created = configuration.group("Streaming").expect("created group");
    assert_eq!(created.kind, ProxyGroupKind::Select);
    assert_eq!(created.members, vec![member("node-b")]);
}

#[test]
fn member_transitions_edit_the_declared_member_list() {
    let added = apply(
        DOCUMENT,
        &ProxyGroupEdit::AddMember {
            group: "Auto".to_owned(),
            member: member("node-b"),
        },
    );
    let configuration = read(&added);
    assert_eq!(
        configuration.group("Auto").expect("declared group").members,
        vec![member("node-a"), member("node-b")]
    );

    let removed = apply(
        DOCUMENT,
        &ProxyGroupEdit::RemoveMember {
            group: "Manual".to_owned(),
            member: "node-a".to_owned(),
        },
    );
    let configuration = read(&removed);
    assert_eq!(
        configuration
            .group("Manual")
            .expect("declared group")
            .members,
        vec![member("node-b")]
    );
}

#[test]
fn removing_the_default_member_drops_the_stale_default() {
    let bytes = apply(
        DOCUMENT,
        &ProxyGroupEdit::RemoveMember {
            group: "Manual".to_owned(),
            member: "node-a".to_owned(),
        },
    );
    let document: serde_json::Value = serde_json::from_slice(&bytes).expect("json document");
    let manual = document["outbounds"]
        .as_array()
        .expect("outbounds")
        .iter()
        .find(|outbound| outbound["tag"] == "Manual")
        .expect("declared group");

    assert!(manual.get("default").is_none());
}

#[test]
fn moving_a_member_reorders_the_member_list() {
    let bytes = apply(
        DOCUMENT,
        &ProxyGroupEdit::MoveMember {
            group: "Manual".to_owned(),
            member: "node-b".to_owned(),
            to_index: 0,
        },
    );

    let configuration = read(&bytes);
    assert_eq!(
        configuration
            .group("Manual")
            .expect("declared group")
            .members,
        vec![member("node-b"), member("node-a")]
    );
}

#[test]
fn changing_the_policy_rewrites_the_outbound_type() {
    let bytes = apply(
        DOCUMENT,
        &ProxyGroupEdit::ChangeKind {
            group: "Manual".to_owned(),
            kind: ProxyGroupKind::UrlTest,
        },
    );

    let configuration = read(&bytes);
    assert_eq!(
        configuration.group("Manual").expect("declared group").kind,
        ProxyGroupKind::UrlTest
    );
}

#[test]
fn renaming_a_group_carries_every_reference_with_it() {
    let bytes = apply(
        DOCUMENT,
        &ProxyGroupEdit::Rename {
            group: "Manual".to_owned(),
            name: "Primary".to_owned(),
        },
    );

    let configuration = read(&bytes);
    assert!(configuration.group("Manual").is_none());
    assert!(configuration.group("Primary").is_some());
    let document: serde_json::Value = serde_json::from_slice(&bytes).expect("json document");
    assert_eq!(document["route"]["final"], "Primary");
    assert_eq!(document["route"]["rules"][0]["outbound"], "Primary");
}

#[test]
fn deleting_a_referenced_group_is_refused_with_the_offending_reference() {
    let error = codec()
        .apply(
            &identity(),
            DOCUMENT,
            &ProxyGroupEdit::Delete {
                group: "Manual".to_owned(),
            },
        )
        .expect_err("a referenced group cannot be deleted");

    assert!(error.to_string().contains("route"), "{error}");
}

#[test]
fn deleting_an_unreferenced_group_removes_it() {
    let bytes = apply(
        DOCUMENT,
        &ProxyGroupEdit::Delete {
            group: "Auto".to_owned(),
        },
    );

    let configuration = read(&bytes);
    assert_eq!(configuration.group_names(), vec!["Manual"]);
}

#[test]
fn a_document_of_another_engine_is_refused() {
    let mut foreign = identity();
    foreign.engine_id = EngineId::new("mihomo").expect("engine ID");

    assert!(codec().read(&foreign, DOCUMENT).is_err());
}
