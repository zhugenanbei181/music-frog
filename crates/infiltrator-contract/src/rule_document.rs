//! Complete editable source facts, independent of a rendered rule window.
use crate::rule_source::RuleSourceIdentity;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleDefinition {
    pub rule: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleDocumentSnapshot {
    pub source: RuleSourceIdentity,
    pub rules: Vec<RuleDefinition>,
    pub sub_rules: BTreeMap<String, Vec<RuleDefinition>>,
    pub targets: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleListCommit {
    pub expected_source: RuleSourceIdentity,
    pub rules: Vec<RuleDefinition>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleListOperationId(pub u64);

/// One staged row, distinct even when two rule expressions are identical.
/// Identities are retired when a draft is discarded or a new source is adopted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RuleRowId(pub u64);

#[cfg(test)]
mod tests {
    use super::RuleDefinition;

    #[test]
    fn rule_definition_round_trips_without_losing_enabled_state() {
        let enabled = RuleDefinition {
            rule: "DOMAIN-SUFFIX,example.com,PROXY".to_owned(),
            enabled: true,
        };
        let disabled = RuleDefinition {
            rule: "DOMAIN,ads.example.com,REJECT".to_owned(),
            enabled: false,
        };

        let encoded = serde_json::to_string(&enabled).expect("serialize rule definition");
        let decoded: RuleDefinition =
            serde_json::from_str(&encoded).expect("deserialize rule definition");
        assert_eq!(decoded, enabled);
        assert_ne!(enabled, disabled);
        assert_eq!(
            serde_json::to_value(&disabled).expect("serialize disabled rule"),
            serde_json::json!({
                "rule": "DOMAIN,ads.example.com,REJECT",
                "enabled": false,
            })
        );
    }
}
