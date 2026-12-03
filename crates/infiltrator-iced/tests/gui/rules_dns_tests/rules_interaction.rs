//! Inline rule-row edit, insert and confirmed delete through the real command owner.
//! test-intent: behavior

use super::rules_tracer::setup;
use crate::state::AppState;
use crate::types::message::RuleListInteractionAction;
use crate::types::message::bus::Message;
use futures_util::StreamExt;
use iced::Task;
use iced_runtime::{Action, task::into_stream};
use infiltrator_presentation::rule_list_editor::interaction::RuleListInteraction;
use std::sync::atomic::Ordering;
use tokio::runtime::Builder;

fn complete(state: &mut AppState, task: Task<Message>) {
    let message = Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let mut stream = into_stream(task).expect("actual rule-list command");
            let Some(Action::Output(message)) = stream.next().await else {
                panic!("terminal message");
            };
            message
        });
    let _ = state.update(message);
}

fn save(state: &mut AppState) {
    let task = state.update(Message::SaveRules);
    assert!(task.units() > 0);
    complete(state, task);
}

fn rule_lines(content: &str) -> Vec<&str> {
    content
        .lines()
        .skip_while(|line| line.trim() != "rules:")
        .skip(1)
        .take_while(|line| line.starts_with("  - "))
        .filter_map(|line| line.trim().strip_prefix("- "))
        .collect()
}

#[test]
fn edit_row_updates_the_committed_rule_at_the_same_position() {
    let (mut state, _reader, store) = setup();
    let id = state.editor.rule_list.row_id(1).unwrap();

    let _ = state.update(Message::RuleListInteraction(
        RuleListInteractionAction::BeginEdit(id),
    ));
    assert!(matches!(
        state.editor.rule_list.interaction(),
        RuleListInteraction::Editing { row_id, .. } if *row_id == id
    ));
    let _ = state.update(Message::RuleListInteraction(
        RuleListInteractionAction::SetPayload("edited.test".into()),
    ));
    let _ = state.update(Message::RuleListInteraction(
        RuleListInteractionAction::SetTarget("PROXY".into()),
    ));
    let _ = state.update(Message::RuleListInteraction(
        RuleListInteractionAction::Apply,
    ));

    assert_eq!(
        state.editor.rule_list.draft[1].rule,
        "DOMAIN,edited.test,PROXY"
    );
    assert!(state.editor.rule_list.interaction().is_idle());
    save(&mut state);

    assert_eq!(
        rule_lines(&store.content()),
        vec![
            "SRC-IP-CIDR,10.0.0.0/8,DIRECT",
            "DOMAIN,edited.test,PROXY",
            "DOMAIN-SUFFIX,google.com,PROXY",
            "MATCH,REJECT",
        ]
    );
    assert_eq!(store.writes.load(Ordering::SeqCst), 1);
}

#[test]
fn confirmed_delete_removes_only_the_armed_row() {
    let (mut state, _reader, store) = setup();
    let id = state.editor.rule_list.row_id(2).unwrap();

    let _ = state.update(Message::RuleListInteraction(
        RuleListInteractionAction::RequestDelete(id),
    ));
    assert_eq!(
        state.editor.rule_list.interaction(),
        &RuleListInteraction::ConfirmingDelete { row_id: id }
    );
    assert_eq!(state.editor.rule_list.draft.len(), 4);
    let _ = state.update(Message::RuleListInteraction(
        RuleListInteractionAction::ConfirmDelete,
    ));

    assert_eq!(state.editor.rule_list.draft.len(), 3);
    assert!(state.editor.rule_list.interaction().is_idle());
    save(&mut state);

    assert_eq!(
        rule_lines(&store.content()),
        vec![
            "SRC-IP-CIDR,10.0.0.0/8,DIRECT",
            "DOMAIN,special.com,DIRECT",
            "MATCH,REJECT",
        ]
    );
}

#[test]
fn insert_after_selected_row_lands_at_the_next_index() {
    let (mut state, _reader, store) = setup();
    let anchor = state.editor.rule_list.row_id(1).unwrap();

    let _ = state.update(Message::RuleListInteraction(
        RuleListInteractionAction::BeginInsertAfter(anchor),
    ));
    let _ = state.update(Message::RuleListInteraction(
        RuleListInteractionAction::SetRuleType("DOMAIN-SUFFIX".into()),
    ));
    let _ = state.update(Message::RuleListInteraction(
        RuleListInteractionAction::SetPayload("inserted.test".into()),
    ));
    let _ = state.update(Message::RuleListInteraction(
        RuleListInteractionAction::SetTarget("REJECT".into()),
    ));
    let _ = state.update(Message::RuleListInteraction(
        RuleListInteractionAction::Apply,
    ));

    assert_eq!(
        state.editor.rule_list.draft[2].rule,
        "DOMAIN-SUFFIX,inserted.test,REJECT"
    );
    assert!(state.editor.rule_list.interaction().is_idle());
    save(&mut state);

    assert_eq!(
        rule_lines(&store.content()),
        vec![
            "SRC-IP-CIDR,10.0.0.0/8,DIRECT",
            "DOMAIN,special.com,DIRECT",
            "DOMAIN-SUFFIX,inserted.test,REJECT",
            "DOMAIN-SUFFIX,google.com,PROXY",
            "MATCH,REJECT",
        ]
    );
}

#[test]
fn cancelled_delete_emits_no_command_and_keeps_the_draft() {
    let (mut state, _reader, store) = setup();
    let id = state.editor.rule_list.row_id(1).unwrap();
    let before = state.editor.rule_list.draft.clone();

    let _ = state.update(Message::RuleListInteraction(
        RuleListInteractionAction::RequestDelete(id),
    ));
    let _ = state.update(Message::RuleListInteraction(
        RuleListInteractionAction::Cancel,
    ));

    assert!(state.editor.rule_list.interaction().is_idle());
    assert_eq!(state.editor.rule_list.draft, before);
    assert_eq!(state.update(Message::SaveRules).units(), 0);
    assert_eq!(store.writes.load(Ordering::SeqCst), 0);
}
