//! The application-wide [`Message`] bus plus its compact `Debug`
//! implementation used by tracing and tests.

pub mod aggregator_action;
/// The canonical module that defines [`Message`].
pub mod bus;
pub mod controller_endpoint;
pub mod core_control_outcome;
mod debug;
pub mod host_startup;
pub mod mtu_probe;
pub mod profile_page_intent;
pub mod proxy_group_editor_intent;
pub mod proxy_page_intent;
pub mod startup_policy;
pub mod traffic_page_intent;

use infiltrator_contract::rule_document::RuleRowId;

/// One typed step of the inline rule-row editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleListInteractionAction {
    BeginEdit(RuleRowId),
    BeginInsertAfter(RuleRowId),
    RequestDelete(RuleRowId),
    SetRuleType(String),
    SetPayload(String),
    SetTarget(String),
    Apply,
    ConfirmDelete,
    Cancel,
}
