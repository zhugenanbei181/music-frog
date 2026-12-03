//! Behavior checks for the Mihomo YAML proxy-group codec.
//! test-intent: behavior

use crate::proxy_group_configuration::MihomoProxyGroupConfiguration;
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
use lurker_core_ports::proxy_group::ProxyGroupConfigurationPort;

const DOCUMENT: &[u8] = b"proxies:\n  - name: node-a\n    type: ss\n  - name: node-b\n    type: ss\nproxy-groups:\n  - name: Manual\n    type: select\n    proxies:\n      - node-a\n      - node-b\n  - name: Auto\n    type: url-test\n    proxies:\n      - node-a\n    hidden: true\nrules:\n  - MATCH,Manual\n";

fn identity() -> ProfileDocumentIdentity {
    ProfileDocumentIdentity::new(
        ProfileId::new("main").expect("profile ID"),
        EngineId::new("mihomo").expect("engine ID"),
        ProfileDocumentSourceIdentity::new(
            ProfileDocumentSourceKind::Local,
            ProfileSourceId::new("local-source").expect("source ID"),
        ),
        ProfileDocumentRevision::new("sha256:source").expect("document revision"),
        ProfileFormatId::new("mihomo-yaml").expect("format ID"),
        ProfileSchemaVersion::new(1).expect("schema version"),
    )
}

fn codec() -> MihomoProxyGroupConfiguration {
    MihomoProxyGroupConfiguration::new()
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
fn the_codec_serves_the_mihomo_document_scope() {
    let scope = codec().scope();

    assert_eq!(scope.engine_id, EngineId::mihomo());
    assert_eq!(scope.format_id.as_str(), "mihomo-yaml");
    assert_eq!(scope.schema_version.value(), 1);
}

#[test]
fn a_document_without_groups_reads_as_an_empty_declaration() {
    let configuration = read(b"mode: rule\n");

    assert!(configuration.groups.is_empty());
    assert!(configuration.has_member_candidate("DIRECT"));
}

#[test]
fn the_declared_groups_are_read_without_guessing() {
    let configuration = read(DOCUMENT);

    assert_eq!(configuration.group_names(), vec!["Manual", "Auto"]);
    let manual = configuration.group("Manual").expect("declared group");
    assert_eq!(manual.kind, ProxyGroupKind::Select);
    assert_eq!(manual.members, vec![member("node-a"), member("node-b")]);
    assert_eq!(manual.hidden, OutboundGroupVisibility::Visible);
    let auto = configuration.group("Auto").expect("declared group");
    assert_eq!(auto.kind, ProxyGroupKind::UrlTest);
    assert_eq!(auto.hidden, OutboundGroupVisibility::Hidden);
    assert!(configuration.has_member_candidate("node-a"));
    assert!(configuration.has_member_candidate("Auto"));
}

#[test]
fn a_malformed_declaration_is_refused_before_any_body_consumes_it() {
    assert!(
        codec()
            .read(
                &identity(),
                b"proxy-groups:\n  - name: bad\n    type: select\n    hidden: \"yes\"\n",
            )
            .is_err()
    );
    assert!(
        codec()
            .read(
                &identity(),
                b"proxy-groups:\n  - name: duplicate\n    type: select\n  - name: duplicate\n    type: select\n",
            )
            .is_err()
    );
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
fn creating_a_group_without_a_member_is_refused_by_the_format_rule() {
    assert!(
        codec()
            .apply(
                &identity(),
                DOCUMENT,
                &ProxyGroupEdit::Create {
                    name: "Streaming".to_owned(),
                    kind: ProxyGroupKind::Select,
                    members: Vec::new(),
                },
            )
            .is_err()
    );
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
    assert!(
        codec()
            .apply(
                &identity(),
                &added,
                &ProxyGroupEdit::AddMember {
                    group: "Auto".to_owned(),
                    member: member("node-b"),
                },
            )
            .is_err()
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

    let moved = apply(
        DOCUMENT,
        &ProxyGroupEdit::MoveMember {
            group: "Manual".to_owned(),
            member: "node-b".to_owned(),
            to_index: 0,
        },
    );
    let configuration = read(&moved);
    assert_eq!(
        configuration
            .group("Manual")
            .expect("declared group")
            .members,
        vec![member("node-b"), member("node-a")]
    );
}

#[test]
fn adding_a_member_the_profile_does_not_declare_is_refused() {
    assert!(
        codec()
            .apply(
                &identity(),
                DOCUMENT,
                &ProxyGroupEdit::AddMember {
                    group: "Manual".to_owned(),
                    member: member("ghost"),
                },
            )
            .is_err()
    );
}

#[test]
fn changing_the_policy_rewrites_the_declared_type() {
    let bytes = apply(
        DOCUMENT,
        &ProxyGroupEdit::ChangeKind {
            group: "Manual".to_owned(),
            kind: ProxyGroupKind::Fallback,
        },
    );

    let configuration = read(&bytes);
    assert_eq!(
        configuration.group("Manual").expect("declared group").kind,
        ProxyGroupKind::Fallback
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
    let document = String::from_utf8(bytes).expect("utf-8 document");
    assert!(document.contains("MATCH,Primary"));
    assert!(!document.contains("MATCH,Manual"));
}

#[test]
fn renaming_a_group_rewrites_the_member_lists_of_other_groups() {
    let document = b"proxy-groups:\n  - name: Manual\n    type: select\n    proxies:\n      - node-a\n  - name: Outer\n    type: select\n    proxies:\n      - Manual\n";
    let bytes = apply(
        document,
        &ProxyGroupEdit::Rename {
            group: "Manual".to_owned(),
            name: "Primary".to_owned(),
        },
    );

    let content = String::from_utf8(bytes).expect("utf-8 document");
    assert!(content.contains("Primary"));
    assert!(!content.contains("Manual"));
}

#[test]
fn renaming_a_group_leaves_a_logical_rule_target_alone() {
    let document = b"proxy-groups:\n  - name: Manual\n    type: select\n    proxies:\n      - node-a\nrules:\n  - SUB-RULE,(AND),Manual\n";
    let bytes = apply(
        document,
        &ProxyGroupEdit::Rename {
            group: "Manual".to_owned(),
            name: "Primary".to_owned(),
        },
    );

    let content = String::from_utf8(bytes).expect("utf-8 document");
    assert!(content.contains("SUB-RULE,(AND),Manual"));
}

#[test]
fn renaming_a_group_keeps_the_no_resolve_suffix_on_its_rule() {
    let document = b"proxy-groups:\n  - name: Manual\n    type: select\n    proxies:\n      - node-a\nrules:\n  - DOMAIN,example.com,Manual,no-resolve\n";
    let bytes = apply(
        document,
        &ProxyGroupEdit::Rename {
            group: "Manual".to_owned(),
            name: "Primary".to_owned(),
        },
    );

    let content = String::from_utf8(bytes).expect("utf-8 document");
    assert!(content.contains("DOMAIN,example.com,Primary,no-resolve"));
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
    let message = error.to_string();

    assert!(message.contains("MATCH,Manual"), "{message}");
}

#[test]
fn deleting_an_unreferenced_group_removes_it() {
    let document = b"proxy-groups:\n  - name: Manual\n    type: select\n    proxies:\n      - node-a\n  - name: Spare\n    type: select\n    proxies:\n      - node-a\n";
    let bytes = apply(
        document,
        &ProxyGroupEdit::Delete {
            group: "Spare".to_owned(),
        },
    );

    let configuration = read(&bytes);
    assert_eq!(configuration.group_names(), vec!["Manual"]);
}

#[test]
fn a_document_of_another_engine_is_refused() {
    let mut foreign = identity();
    foreign.engine_id = EngineId::new("sing-box").expect("engine ID");

    assert!(codec().read(&foreign, DOCUMENT).is_err());
    assert!(
        codec()
            .apply(
                &foreign,
                DOCUMENT,
                &ProxyGroupEdit::Delete {
                    group: "Auto".to_owned()
                },
            )
            .is_err()
    );
}
