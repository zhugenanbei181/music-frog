//! Lossless value mapping between contract rule definitions and domain entries.

use infiltrator_contract::rule_document::RuleDefinition;

pub fn entries_from_definitions(definitions: &[RuleDefinition]) -> Vec<RuleDefinition> {
    definitions
        .iter()
        .map(|definition| RuleDefinition {
            rule: definition.rule.clone(),
            enabled: definition.enabled,
        })
        .collect()
}

pub fn definitions_from_entries(entries: &[RuleDefinition]) -> Vec<RuleDefinition> {
    entries
        .iter()
        .map(|entry| RuleDefinition {
            rule: entry.rule.clone(),
            enabled: entry.enabled,
        })
        .collect()
}
