//! TEA adapter for the inline rule-row editor.

use crate::state::AppState;
use crate::types::message::RuleListInteractionAction;
use crate::types::message::bus::Message;
use iced::Task;

impl AppState {
    pub(crate) fn update_rule_list_interaction(
        &mut self,
        action: RuleListInteractionAction,
    ) -> Task<Message> {
        let result = match action {
            RuleListInteractionAction::BeginEdit(row_id) => {
                self.editor.rule_list.begin_edit(row_id).map(|()| false)
            }
            RuleListInteractionAction::BeginInsertAfter(anchor) => self
                .editor
                .rule_list
                .begin_insert_after(anchor)
                .map(|()| false),
            RuleListInteractionAction::RequestDelete(row_id) => {
                self.editor.rule_list.request_delete(row_id).map(|()| false)
            }
            RuleListInteractionAction::SetRuleType(rule_type) => {
                self.editor.rule_list.set_interaction_rule_type(rule_type);
                return Task::none();
            }
            RuleListInteractionAction::SetPayload(payload) => {
                self.editor.rule_list.set_interaction_payload(payload);
                return Task::none();
            }
            RuleListInteractionAction::SetTarget(target) => {
                self.editor.rule_list.set_interaction_target(target);
                return Task::none();
            }
            RuleListInteractionAction::Apply => self.editor.rule_list.apply_interaction(),
            RuleListInteractionAction::ConfirmDelete => self.editor.rule_list.confirm_delete(),
            RuleListInteractionAction::Cancel => {
                self.editor.rule_list.cancel_interaction();
                return Task::none();
            }
        };

        match result {
            Ok(true) => {
                self.rebuild_rules_render_cache();
                self.apply_rules_filter();
            }
            Ok(false) => {}
            Err(error) => self.editor.rule_list.record_failure(error.into_failure()),
        }
        Task::none()
    }
}
