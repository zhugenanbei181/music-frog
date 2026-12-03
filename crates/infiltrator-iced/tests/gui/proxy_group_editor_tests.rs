//! `proxy_group_editor` unit tests (mounted from
//! `src/state/proxy_group_editor.rs`): the typed consumer state over the
//! Core proxy-group owner — stale read and edit answers, the revision fence
//! every edit carries, the selection that follows the owner's readback, and
//! the refusal of a policy the owner cannot create.

use super::*;
use lurker_core_contract::identity::EngineId;
use lurker_core_contract::outbound::inventory::OutboundGroupVisibility;
use lurker_core_contract::profile_document_identity::{
    ProfileDocumentRevision, ProfileDocumentSourceIdentity, ProfileDocumentSourceKind,
    ProfileFormatId, ProfileId, ProfileSchemaVersion, ProfileSourceId,
};
use lurker_core_contract::proxy_group::{ProxyGroupConfigurationState, ProxyGroupMember};

fn identity(revision: &str) -> ProfileDocumentIdentity {
    ProfileDocumentIdentity::new(
        ProfileId::new("profile").expect("profile id"),
        EngineId::new("mihomo").expect("engine id"),
        ProfileDocumentSourceIdentity::new(
            ProfileDocumentSourceKind::Local,
            ProfileSourceId::new("profile").expect("source id"),
        ),
        ProfileDocumentRevision::new(revision).expect("revision"),
        ProfileFormatId::new("mihomo-yaml").expect("format id"),
        ProfileSchemaVersion::new(1).expect("schema version"),
    )
}

fn group(name: &str) -> ProxyGroupDefinition {
    ProxyGroupDefinition {
        name: name.to_owned(),
        kind: ProxyGroupKind::Select,
        members: vec![ProxyGroupMember::new("node-a").expect("member")],
        hidden: OutboundGroupVisibility::Visible,
    }
}

fn snapshot(revision: &str, groups: Vec<ProxyGroupDefinition>) -> ProxyGroupConfigurationSnapshot {
    let configuration = ProxyGroupConfiguration {
        groups,
        member_candidates: vec![ProxyGroupMember::new("node-a").expect("member")],
        editable_kinds: vec![ProxyGroupKind::Select, ProxyGroupKind::UrlTest],
    };
    ProxyGroupConfigurationSnapshot::new(
        identity(revision),
        ProxyGroupConfigurationState::Ready { configuration },
    )
}

fn observed(revision: &str, groups: Vec<ProxyGroupDefinition>) -> ProxyGroupEditor {
    let mut editor = ProxyGroupEditor::default();
    let token = editor.open().expect("read token");
    assert!(editor.finish_read(token, Ok(snapshot(revision, groups))));
    editor
}

fn selection_of(editor: &ProxyGroupEditor) -> Option<String> {
    editor
        .phase()
        .session()
        .and_then(|session| session.selection().name())
        .map(str::to_owned)
}

fn draft_of(editor: &ProxyGroupEditor) -> Option<ProxyGroupEditorDraft> {
    editor
        .phase()
        .session()
        .map(|session| session.draft().clone())
}

#[test]
fn a_stale_read_answer_is_refused() {
    let mut editor = ProxyGroupEditor::default();
    let token = editor.open().expect("read token");
    let stale = token.saturating_add(1);
    assert!(!editor.finish_read(stale, Ok(snapshot("rev-1", vec![]))));
    assert!(editor.finish_read(token, Ok(snapshot("rev-1", vec![]))));
    assert!(matches!(editor.phase(), ProxyGroupEditorPhase::Observed(_)));
}

#[test]
fn an_open_editor_does_not_start_a_second_read() {
    let mut editor = observed("rev-1", vec![]);
    assert!(editor.open().is_none());
    assert!(editor.phase().is_open());
}

#[test]
fn an_edit_without_an_observation_is_refused() {
    let mut editor = ProxyGroupEditor::default();
    let failure = editor
        .begin_edit(ProxyGroupEdit::Delete {
            group: "g".to_owned(),
        })
        .expect_err("no observation yet");
    assert_eq!(failure.code, ErrorCode::NotReady);
}

#[test]
fn every_edit_carries_the_observed_revision() {
    let mut editor = observed("rev-1", vec![group("g")]);
    let (token, expected) = editor
        .begin_edit(ProxyGroupEdit::Delete {
            group: "g".to_owned(),
        })
        .expect("edit token");
    assert_eq!(expected, identity("rev-1"));
    let stale = token.saturating_add(1);
    assert!(!editor.finish_edit(stale, Ok(snapshot("rev-2", vec![]))));
    assert!(editor.finish_edit(token, Ok(snapshot("rev-2", vec![]))));
}

#[test]
fn a_stale_edit_answer_leaves_the_request_in_flight() {
    let mut editor = observed("rev-1", vec![group("g")]);
    let (token, _) = editor
        .begin_edit(ProxyGroupEdit::Delete {
            group: "g".to_owned(),
        })
        .expect("edit token");
    let stale = token.saturating_add(1);
    assert!(!editor.finish_edit(stale, Ok(snapshot("rev-2", vec![]))));
    assert!(matches!(
        editor.phase(),
        ProxyGroupEditorPhase::Applying { .. }
    ));
}

#[test]
fn the_editor_shows_the_owners_readback_and_no_second_copy() {
    let owner = snapshot("rev-1", vec![group("g")]);
    let mut editor = ProxyGroupEditor::default();
    let token = editor.open().expect("read token");
    assert!(editor.finish_read(token, Ok(owner.clone())));
    assert_eq!(editor.phase().snapshot(), Some(&owner));
}

#[test]
fn the_selection_follows_the_rename_the_owner_applied() {
    let mut editor = observed("rev-1", vec![group("old")]);
    assert!(editor.select_group("old"));
    let (token, _) = editor
        .begin_edit(ProxyGroupEdit::Rename {
            group: "old".to_owned(),
            name: "new".to_owned(),
        })
        .expect("edit token");
    assert!(editor.finish_edit(token, Ok(snapshot("rev-2", vec![group("new")]))));
    assert_eq!(selection_of(&editor).as_deref(), Some("new"));
}

#[test]
fn a_selection_the_owner_no_longer_declares_is_dropped() {
    let mut editor = observed("rev-1", vec![group("g")]);
    assert!(editor.select_group("g"));
    let (token, _) = editor
        .begin_edit(ProxyGroupEdit::Delete {
            group: "g".to_owned(),
        })
        .expect("edit token");
    assert!(editor.finish_edit(token, Ok(snapshot("rev-2", vec![]))));
    assert!(selection_of(&editor).is_none());
}

#[test]
fn a_group_the_owner_never_published_is_not_a_selection() {
    let mut editor = observed("rev-1", vec![group("g")]);
    assert!(!editor.select_group("other"));
    assert!(selection_of(&editor).is_none());
}

#[test]
fn a_policy_the_owner_cannot_create_is_refused() {
    let mut editor = observed("rev-1", vec![]);
    assert!(editor.begin_create());
    assert!(editor.set_create_kind(ProxyGroupKind::Select));
    assert!(!editor.set_create_kind(ProxyGroupKind::Fallback));
}

#[test]
fn a_new_group_starts_with_a_policy_the_owner_offers() {
    let mut editor = observed("rev-1", vec![]);
    assert!(editor.begin_create());
    let Some(ProxyGroupEditorDraft::Create { kind, .. }) = draft_of(&editor) else {
        panic!("the create draft is open");
    };
    assert_eq!(kind, ProxyGroupKind::Select);
}

#[test]
fn a_request_that_never_reached_the_owner_is_a_refusal_that_keeps_the_groups() {
    let mut editor = observed("rev-1", vec![group("g")]);
    editor.refuse(Failure::new(ErrorCode::InvalidInput, "blank name", false));
    assert!(matches!(
        editor.phase(),
        ProxyGroupEditorPhase::Refused { .. }
    ));
    assert!(editor.phase().session().is_some());
    assert!(editor.phase().failure().is_some());
}

#[test]
fn the_form_is_closed_once_the_owner_answers() {
    let mut editor = observed("rev-1", vec![group("g")]);
    assert!(editor.select_group("g"));
    assert!(editor.begin_rename());
    assert!(editor.set_rename("renamed".to_owned()));
    let (token, _) = editor
        .begin_edit(ProxyGroupEdit::Rename {
            group: "g".to_owned(),
            name: "renamed".to_owned(),
        })
        .expect("edit token");
    assert!(editor.finish_edit(token, Ok(snapshot("rev-2", vec![group("renamed")]))));
    assert!(matches!(
        draft_of(&editor),
        Some(ProxyGroupEditorDraft::Idle)
    ));
}

#[test]
fn a_refused_edit_keeps_the_text_the_user_typed() {
    let mut editor = observed("rev-1", vec![group("g")]);
    assert!(editor.select_group("g"));
    assert!(editor.begin_rename());
    assert!(editor.set_rename("renamed".to_owned()));
    let (token, _) = editor
        .begin_edit(ProxyGroupEdit::Rename {
            group: "g".to_owned(),
            name: "renamed".to_owned(),
        })
        .expect("edit token");
    let refused = Err(Failure::new(ErrorCode::InvalidState, "stale", true));
    assert!(editor.finish_edit(token, refused));
    assert!(matches!(
        draft_of(&editor),
        Some(ProxyGroupEditorDraft::Rename { .. })
    ));
}
