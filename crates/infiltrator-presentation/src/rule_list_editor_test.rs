//! Behavior guards for row-level rule draft arithmetic.

use super::*;
use crate::rule_fixtures::list_document;
use crate::rule_list_editor::interaction::RuleListEditError;
use std::collections::HashSet;

fn entry(rule: &str, enabled: bool) -> RuleDefinition {
    RuleDefinition {
        rule: rule.to_owned(),
        enabled,
    }
}

fn editor() -> RuleListEditor {
    let mut editor = RuleListEditor::default();
    let document = list_document(vec![
        entry("DOMAIN,a.test,DIRECT", true),
        entry("DOMAIN,b.test,PROXY", false),
        entry("MATCH,REJECT", true),
    ]);
    assert!(editor.observe_readback(RuleListReadback::Observed(document)));
    editor
}

#[test]
fn replace_preserves_row_identity_and_replacement_facts() {
    let mut editor = editor();
    let id = editor.row_id(1).expect("second row identity");

    assert_eq!(
        editor.replace(id, entry("DOMAIN,edited.test,REJECT", false)),
        Ok(true)
    );
    assert_eq!(editor.row_id(1), Some(id));
    assert_eq!(editor.draft[1], entry("DOMAIN,edited.test,REJECT", false));
    assert!(editor.dirty());
}

#[test]
fn replace_refuses_a_missing_row_without_mutation() {
    let mut editor = editor();
    let before = editor.draft.clone();
    let missing = RuleRowId(9_999);

    assert_eq!(
        editor.replace(missing, entry("DOMAIN,new.test,DIRECT", true)),
        Err(RuleListEditError::MissingRow(missing))
    );
    assert_eq!(editor.draft, before);
}

#[test]
fn insert_at_accepts_the_append_boundary_and_refuses_beyond_it() {
    let mut editor = editor();
    let before = editor.draft.clone();
    let len = before.len();

    assert_eq!(
        editor.insert_at(len + 1, [entry("DOMAIN,too-far.test,DIRECT", true)]),
        Err(RuleListEditError::IndexOutOfBounds {
            index: len + 1,
            len,
        })
    );
    assert_eq!(editor.draft, before);

    assert_eq!(
        editor.insert_at(len, [entry("DOMAIN,appended.test,DIRECT", true)]),
        Ok(1)
    );
    assert_eq!(editor.draft[len].rule, "DOMAIN,appended.test,DIRECT");
    assert_eq!(editor.row_ids.len(), editor.draft.len());
    let unique: HashSet<_> = editor.row_ids.iter().copied().collect();
    assert_eq!(unique.len(), editor.row_ids.len());
}

#[test]
fn duplicate_row_identities_are_a_typed_refusal() {
    let mut editor = editor();
    let duplicate = editor.row_ids[0];
    editor.row_ids[1] = duplicate;

    assert_eq!(
        editor.replace(duplicate, entry("DOMAIN,blocked.test,DIRECT", true)),
        Err(RuleListEditError::DuplicateRowId(duplicate))
    );
    assert_eq!(
        editor.insert_at(0, [entry("DOMAIN,blocked.test,DIRECT", true)]),
        Err(RuleListEditError::DuplicateRowId(duplicate))
    );
}

#[test]
fn edit_refuses_parameters_the_structured_form_cannot_preserve() {
    let mut editor = RuleListEditor::default();
    let document = list_document(vec![entry("IP-CIDR,192.0.2.0/24,DIRECT,no-resolve", true)]);
    assert!(editor.observe_readback(RuleListReadback::Observed(document)));
    let id = editor.row_id(0).expect("row identity");

    assert_eq!(
        editor.begin_edit(id),
        Err(RuleListEditError::UnrepresentableRow(id))
    );
    assert!(editor.interaction().is_idle());
}

#[test]
fn delete_is_armed_then_cancelled_without_mutating_the_draft() {
    let mut editor = editor();
    let id = editor.row_id(1).expect("second row identity");
    let before = editor.draft.clone();

    assert_eq!(editor.request_delete(id), Ok(()));
    assert_eq!(
        editor.interaction(),
        &RuleListInteraction::ConfirmingDelete { row_id: id }
    );
    assert!(editor.cancel_interaction());

    assert!(editor.interaction().is_idle());
    assert_eq!(editor.draft, before);
    assert!(!editor.dirty());
}

#[test]
fn insert_after_anchor_uses_the_shared_builder_and_fresh_identity() {
    let mut editor = editor();
    let anchor = editor.row_id(0).expect("first row identity");
    let before_ids = editor.row_ids.clone();

    assert_eq!(editor.begin_insert_after(anchor), Ok(()));
    assert!(editor.set_interaction_rule_type("DOMAIN-SUFFIX".to_owned()));
    assert!(editor.set_interaction_payload("inserted.test".to_owned()));
    assert!(editor.set_interaction_target("DIRECT".to_owned()));
    assert_eq!(editor.apply_interaction(), Ok(true));

    assert_eq!(editor.draft[1].rule, "DOMAIN-SUFFIX,inserted.test,DIRECT");
    assert!(editor.draft[1].enabled);
    assert!(!before_ids.contains(&editor.row_ids[1]));
    assert!(editor.interaction().is_idle());
}

#[test]
fn logical_edit_round_trips_without_doubling_the_operator() {
    let mut editor = RuleListEditor::default();
    let document = list_document(vec![entry(
        "AND,((DOMAIN,a.test),(DST-PORT,443)),DIRECT",
        true,
    )]);
    assert!(editor.observe_readback(RuleListReadback::Observed(document)));
    let id = editor.row_id(0).expect("logical row identity");

    assert_eq!(editor.begin_edit(id), Ok(()));
    match editor.interaction() {
        RuleListInteraction::Editing { draft, .. } => {
            assert_eq!(draft.rule_type.as_str(), "AND");
            assert_eq!(draft.payload.as_str(), "(DOMAIN,a.test),(DST-PORT,443)");
        }
        other => panic!("expected logical edit form, got {other:?}"),
    }
    assert!(editor.set_interaction_target("PROXY".to_owned()));
    assert_eq!(editor.apply_interaction(), Ok(true));
    assert_eq!(
        editor.draft[0].rule,
        "AND,((DOMAIN,a.test),(DST-PORT,443)),PROXY"
    );
}

#[test]
fn sub_rule_edit_keeps_the_payload_parentheses_required_by_the_builder() {
    let mut editor = RuleListEditor::default();
    let document = list_document(vec![entry(
        "SUB-RULE,(DOMAIN-SUFFIX,google.com),media",
        true,
    )]);
    assert!(editor.observe_readback(RuleListReadback::Observed(document)));
    let id = editor.row_id(0).expect("sub-rule row identity");

    assert_eq!(editor.begin_edit(id), Ok(()));
    match editor.interaction() {
        RuleListInteraction::Editing { draft, .. } => {
            assert_eq!(draft.rule_type.as_str(), "SUB-RULE");
            assert_eq!(draft.payload.as_str(), "(DOMAIN-SUFFIX,google.com)");
        }
        other => panic!("expected sub-rule edit form, got {other:?}"),
    }
    assert_eq!(editor.apply_interaction(), Ok(false));
    assert_eq!(
        editor.draft[0].rule,
        "SUB-RULE,(DOMAIN-SUFFIX,google.com),media"
    );
}

#[test]
fn match_edit_updates_only_its_target() {
    let mut editor = RuleListEditor::default();
    let document = list_document(vec![entry("MATCH,REJECT", true)]);
    assert!(editor.observe_readback(RuleListReadback::Observed(document)));
    let id = editor.row_id(0).expect("match row identity");

    assert_eq!(editor.begin_edit(id), Ok(()));
    assert!(editor.set_interaction_target("PROXY".to_owned()));
    assert_eq!(editor.apply_interaction(), Ok(true));
    assert_eq!(editor.draft[0].rule, "MATCH,PROXY");
}
