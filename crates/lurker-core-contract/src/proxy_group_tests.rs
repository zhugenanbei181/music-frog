use super::{
    ProxyGroupConfiguration, ProxyGroupConfigurationSnapshot, ProxyGroupConfigurationState,
    ProxyGroupDefinition, ProxyGroupEdit, ProxyGroupEditError, ProxyGroupKind, ProxyGroupMember,
};
use crate::error::{ErrorCode, Failure};
use crate::identity::EngineId;
use crate::outbound::inventory::OutboundGroupVisibility;
use crate::profile_document_identity::{
    ProfileDocumentIdentity, ProfileDocumentRevision, ProfileDocumentSourceIdentity,
    ProfileDocumentSourceKind, ProfileFormatId, ProfileId, ProfileSchemaVersion, ProfileSourceId,
};

fn member(name: &str) -> ProxyGroupMember {
    ProxyGroupMember::new(name).expect("valid member name")
}

fn group(name: &str, kind: ProxyGroupKind, members: &[&str]) -> ProxyGroupDefinition {
    ProxyGroupDefinition::new(
        name,
        kind,
        members.iter().map(|name| member(name)).collect(),
    )
    .expect("valid group name")
}

fn configuration() -> ProxyGroupConfiguration {
    ProxyGroupConfiguration {
        groups: vec![
            group("Manual", ProxyGroupKind::Select, &["node-a", "node-b"]),
            group("Auto", ProxyGroupKind::UrlTest, &["node-a", "node-c"]),
        ],
        member_candidates: vec![member("node-a"), member("node-b"), member("node-c")],
        editable_kinds: vec![
            ProxyGroupKind::Select,
            ProxyGroupKind::UrlTest,
            ProxyGroupKind::Fallback,
        ],
    }
}

fn identity() -> ProfileDocumentIdentity {
    ProfileDocumentIdentity::new(
        ProfileId::new("main").expect("valid profile ID"),
        EngineId::new("mihomo").expect("valid engine ID"),
        ProfileDocumentSourceIdentity::new(
            ProfileDocumentSourceKind::Local,
            ProfileSourceId::new("local-main").expect("valid source ID"),
        ),
        ProfileDocumentRevision::new("rev-1").expect("valid revision"),
        ProfileFormatId::new("mihomo-yaml").expect("valid format ID"),
        ProfileSchemaVersion::new(1).expect("positive schema version"),
    )
}

#[test]
fn a_snapshot_carries_the_document_identity_that_fences_the_readback() {
    let snapshot =
        ProxyGroupConfigurationSnapshot::new(identity(), ProxyGroupConfigurationState::Unknown);

    assert_eq!(snapshot.identity().revision.as_str(), "rev-1");
    assert_eq!(snapshot.state(), &ProxyGroupConfigurationState::Unknown);
    assert!(snapshot.configuration().is_none());
}

#[test]
fn a_ready_snapshot_exposes_the_observed_configuration() {
    let snapshot = ProxyGroupConfigurationSnapshot::new(
        identity(),
        ProxyGroupConfigurationState::Ready {
            configuration: configuration(),
        },
    );

    let observed = snapshot.configuration().expect("observed configuration");
    assert_eq!(observed.group_names(), vec!["Manual", "Auto"]);
    assert!(observed.has_member_candidate("node-b"));
    assert!(!observed.has_member_candidate("node-z"));
    assert_eq!(
        observed
            .group("Auto")
            .expect("declared group")
            .kind
            .canonical_name(),
        "url-test"
    );
}

#[test]
fn an_unsupported_document_never_looks_like_an_empty_configuration() {
    let snapshot =
        ProxyGroupConfigurationSnapshot::new(identity(), ProxyGroupConfigurationState::Unsupported);

    assert!(snapshot.configuration().is_none());
    assert!(snapshot.into_configuration().is_none());
}

#[test]
fn a_failed_read_keeps_its_typed_reason() {
    let failure = Failure::new(ErrorCode::Configuration, "broken document", false);
    let snapshot = ProxyGroupConfigurationSnapshot::new(
        identity(),
        ProxyGroupConfigurationState::Failed {
            failure: failure.clone(),
        },
    );

    match snapshot.state() {
        ProxyGroupConfigurationState::Failed { failure: observed } => {
            assert_eq!(observed, &failure);
        }
        other => panic!("expected a failed read, observed {other:?}"),
    }
}

#[test]
fn a_blank_or_controlled_name_is_refused_at_the_boundary() {
    assert!(matches!(
        ProxyGroupMember::new("  "),
        Err(ProxyGroupEditError::InvalidMemberName(_))
    ));
    assert!(matches!(
        ProxyGroupMember::new("node\nname"),
        Err(ProxyGroupEditError::InvalidMemberName(_))
    ));
    assert!(matches!(
        ProxyGroupDefinition::new("", ProxyGroupKind::Select, Vec::new()),
        Err(ProxyGroupEditError::InvalidGroupName(_))
    ));
}

#[test]
fn creating_a_group_requires_a_free_name_and_an_editable_policy() {
    let configuration = configuration();

    assert!(matches!(
        ProxyGroupEdit::Create {
            name: "Manual".to_owned(),
            kind: ProxyGroupKind::Select,
            members: Vec::new(),
        }
        .validate(&configuration),
        Err(ProxyGroupEditError::GroupAlreadyExists(_))
    ));
    assert!(matches!(
        ProxyGroupEdit::Create {
            name: "Fresh".to_owned(),
            kind: ProxyGroupKind::Relay,
            members: Vec::new(),
        }
        .validate(&configuration),
        Err(ProxyGroupEditError::UnsupportedKind(_))
    ));
    assert!(
        ProxyGroupEdit::Create {
            name: "Fresh".to_owned(),
            kind: ProxyGroupKind::Select,
            members: vec![member("node-a")],
        }
        .validate(&configuration)
        .is_ok()
    );
}

#[test]
fn creating_a_group_refuses_a_repeated_member() {
    let configuration = configuration();

    assert!(matches!(
        ProxyGroupEdit::Create {
            name: "Fresh".to_owned(),
            kind: ProxyGroupKind::Select,
            members: vec![member("node-a"), member("node-a")],
        }
        .validate(&configuration),
        Err(ProxyGroupEditError::DuplicateMember { group, member })
            if group == "Fresh" && member == "node-a"
    ));
}

#[test]
fn renaming_a_group_refuses_a_name_another_group_already_owns() {
    let configuration = configuration();

    assert!(matches!(
        ProxyGroupEdit::Rename {
            group: "Manual".to_owned(),
            name: "Auto".to_owned(),
        }
        .validate(&configuration),
        Err(ProxyGroupEditError::GroupAlreadyExists(_))
    ));
    assert!(
        ProxyGroupEdit::Rename {
            group: "Manual".to_owned(),
            name: "Manual ".to_owned(),
        }
        .validate(&configuration)
        .is_ok()
    );
}

#[test]
fn every_edit_names_the_group_it_targets() {
    assert_eq!(
        ProxyGroupEdit::Delete {
            group: "Manual".to_owned()
        }
        .target_group(),
        Some("Manual")
    );
    assert_eq!(
        ProxyGroupEdit::Create {
            name: "Fresh".to_owned(),
            kind: ProxyGroupKind::Select,
            members: Vec::new(),
        }
        .target_group(),
        None
    );
}

#[test]
fn member_transitions_refuse_members_the_group_does_not_own() {
    let configuration = configuration();

    assert!(matches!(
        ProxyGroupEdit::AddMember {
            group: "Manual".to_owned(),
            member: member("node-a"),
        }
        .validate(&configuration),
        Err(ProxyGroupEditError::DuplicateMember { .. })
    ));
    assert!(matches!(
        ProxyGroupEdit::RemoveMember {
            group: "Manual".to_owned(),
            member: "node-c".to_owned(),
        }
        .validate(&configuration),
        Err(ProxyGroupEditError::UnknownMember { .. })
    ));
    assert!(matches!(
        ProxyGroupEdit::MoveMember {
            group: "Manual".to_owned(),
            member: "node-c".to_owned(),
            to_index: 0,
        }
        .validate(&configuration),
        Err(ProxyGroupEditError::UnknownMember { .. })
    ));
}

#[test]
fn moving_a_member_refuses_a_position_outside_the_group() {
    let configuration = configuration();

    assert!(matches!(
        ProxyGroupEdit::MoveMember {
            group: "Manual".to_owned(),
            member: "node-b".to_owned(),
            to_index: 2,
        }
        .validate(&configuration),
        Err(ProxyGroupEditError::MemberIndexOutOfRange {
            index: 2,
            len: 2,
            ..
        })
    ));
    assert!(
        ProxyGroupEdit::MoveMember {
            group: "Manual".to_owned(),
            member: "node-b".to_owned(),
            to_index: 1,
        }
        .validate(&configuration)
        .is_ok()
    );
}

#[test]
fn an_edit_against_an_unknown_group_is_refused() {
    let configuration = configuration();

    assert!(matches!(
        ProxyGroupEdit::Delete {
            group: "Ghost".to_owned()
        }
        .validate(&configuration),
        Err(ProxyGroupEditError::UnknownGroup(_))
    ));
}

#[test]
fn a_group_keeps_the_visibility_the_document_declared() {
    let mut declared = group("Manual", ProxyGroupKind::Select, &["node-a"]);
    declared.hidden = OutboundGroupVisibility::Hidden;

    assert_eq!(declared.hidden, OutboundGroupVisibility::Hidden);
    assert_eq!(
        group("Manual", ProxyGroupKind::Select, &["node-a"]).hidden,
        OutboundGroupVisibility::Visible
    );
}

#[test]
fn an_engine_specific_policy_is_readable_but_not_offered() {
    let policy = ProxyGroupKind::EngineSpecific {
        engine_value: "smart".to_owned(),
    };

    assert!(!policy.is_known());
    assert_eq!(policy.canonical_name(), "smart");
    assert!(ProxyGroupKind::Select.is_known());
}
