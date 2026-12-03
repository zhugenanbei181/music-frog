//! Rule management, static analysis, and tracer simulation for Mihomo / Clash.Meta.
//!
//! Provides typed access to the `rules:` and `rule-providers:` sections of a
//! profile document, comprehensive rule parsing, shadow rule detection, and
//! traffic routing simulation.

use crate::error::{DomainContext, DomainError};
use crate::rules::types::parse_rule_str;
use crate::yaml_edit::SourceDoc;
use crate::yaml_edit::rules_fidelity::apply_rule_list;
use infiltrator_contract::profile_configuration::RuleProviderSection;
use infiltrator_contract::rule_document::RuleDefinition;
use serde::{Deserialize, Serialize};
use serde_yaml_ng::{Mapping, Value};
use std::collections::{BTreeMap, HashSet};

pub mod analyzer;
pub mod document;
pub mod edit;
pub mod logical;
pub mod matrix;
pub mod provider_store;
pub mod source_identity;
pub mod tracer;
pub mod types;
pub mod view;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleProvidersPayload {
    pub providers: RuleProviderSection,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RulesPayload {
    pub rules: Vec<RuleDefinition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleProviderDiff {
    pub provider_name: String,
    pub local_count: usize,
    pub remote_count: usize,
    pub added_rules: Vec<String>,
    pub removed_rules: Vec<String>,
    pub unchanged_count: usize,
}

pub fn diff_rule_provider_contents(
    provider_name: &str,
    local: &[String],
    remote: &[String],
) -> RuleProviderDiff {
    let local_set: HashSet<&str> = local
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    let remote_set: HashSet<&str> = remote
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    let added_rules: Vec<String> = remote_set
        .difference(&local_set)
        .map(|s| s.to_string())
        .collect();
    let removed_rules: Vec<String> = local_set
        .difference(&remote_set)
        .map(|s| s.to_string())
        .collect();
    let unchanged_count = local_set.intersection(&remote_set).count();
    RuleProviderDiff {
        provider_name: provider_name.to_string(),
        local_count: local_set.len(),
        remote_count: remote_set.len(),
        added_rules,
        removed_rules,
        unchanged_count,
    }
}

pub fn game_routing_presets(target: &str) -> Vec<RuleDefinition> {
    vec![
        RuleDefinition {
            rule: format!("PROCESS-NAME,steam.exe,{}", target),
            enabled: true,
        },
        RuleDefinition {
            rule: format!("PROCESS-NAME,steamwebhelper.exe,{}", target),
            enabled: true,
        },
        RuleDefinition {
            rule: format!("PROCESS-NAME,EpicGamesLauncher.exe,{}", target),
            enabled: true,
        },
        RuleDefinition {
            rule: format!("PROCESS-NAME,RiotClientServices.exe,{}", target),
            enabled: true,
        },
        RuleDefinition {
            rule: format!("PROCESS-NAME,Battle.net.exe,{}", target),
            enabled: true,
        },
        RuleDefinition {
            rule: format!("PROCESS-NAME,Origin.exe,{}", target),
            enabled: true,
        },
        RuleDefinition {
            rule: format!("PROCESS-NAME,EADesktop.exe,{}", target),
            enabled: true,
        },
        RuleDefinition {
            rule: format!("DOMAIN-SUFFIX,steamcommunity.com,{}", target),
            enabled: true,
        },
        RuleDefinition {
            rule: format!("DOMAIN-SUFFIX,steampowered.com,{}", target),
            enabled: true,
        },
        RuleDefinition {
            rule: format!("DOMAIN-SUFFIX,epicgames.com,{}", target),
            enabled: true,
        },
    ]
}

/// Apply rule-provider changes to an in-memory profile document.
pub fn apply_rule_providers_to_yaml(
    content: &str,
    providers: &RuleProviderSection,
) -> Result<String, DomainError> {
    let mut doc: Value = serde_yaml_ng::from_str(content).domain_context("parse profile yaml")?;
    apply_rule_providers(&mut doc, providers)?;
    serde_yaml_ng::to_string(&doc).domain_context("serialize profile yaml")
}

/// Extract the rule list from an already-loaded profile document.
pub fn load_rules_from_yaml(content: &str) -> Result<Vec<RuleDefinition>, DomainError> {
    let doc: Value = serde_yaml_ng::from_str(content).domain_context("parse profile yaml")?;
    extract_rules_from_doc(&doc)
}

/// Apply a complete rule list to an in-memory profile document.
///
/// DUAL-09-01 / LEFT-05 L1: the byte-faithful splice is attempted first so
/// comments, blank lines, anchors and formatting survive an add/remove/toggle
/// save. The splice self-verifies against the structural reader below; any
/// shape it cannot express falls back to the structural rewrite with no
/// behavior change.
pub fn apply_rules_to_yaml(content: &str, rules: &[RuleDefinition]) -> Result<String, DomainError> {
    validate_rules(rules)?;
    if let Ok(mut doc) = SourceDoc::parse(content)
        && apply_rule_list(&mut doc, rules).is_ok()
    {
        return Ok(doc.render());
    }
    let mut doc: Value = serde_yaml_ng::from_str(content).domain_context("parse profile yaml")?;
    apply_rules(&mut doc, rules)?;
    serde_yaml_ng::to_string(&doc).domain_context("serialize profile yaml")
}

pub fn extract_rule_providers_from_doc(doc: &Value) -> Result<RuleProviderSection, DomainError> {
    let value = doc
        .get("rule-providers")
        .cloned()
        .unwrap_or(Value::Mapping(Mapping::new()));
    let mapping = value
        .as_mapping()
        .ok_or_else(|| DomainError::invalid("rule-providers is not a mapping"))?;
    let mut providers = BTreeMap::new();
    for (key, val) in mapping {
        let name = key
            .as_str()
            .ok_or_else(|| DomainError::invalid("rule-providers contains non-string key"))?;
        let json_value = serde_json::to_value(val).domain_context("encode rule provider")?;
        providers.insert(name.to_string(), json_value);
    }
    Ok(providers)
}

fn apply_rule_providers(
    doc: &mut Value,
    providers: &RuleProviderSection,
) -> Result<(), DomainError> {
    let map = doc
        .as_mapping_mut()
        .ok_or_else(|| DomainError::invalid("profile config is not a mapping"))?;
    if providers.is_empty() {
        map.remove(Value::String("rule-providers".to_string()));
        return Ok(());
    }

    let mut yaml_map = Mapping::new();
    for (name, value) in providers {
        let yaml_value = serde_yaml_ng::to_value(value).domain_context("decode rule provider")?;
        yaml_map.insert(Value::String(name.to_string()), yaml_value);
    }
    map.insert(
        Value::String("rule-providers".to_string()),
        Value::Mapping(yaml_map),
    );
    Ok(())
}

pub fn extract_rules_from_doc(doc: &Value) -> Result<Vec<RuleDefinition>, DomainError> {
    let value = match doc.get("rules") {
        Some(v) => v.clone(),
        None => return Ok(Vec::new()),
    };
    let seq = value
        .as_sequence()
        .ok_or_else(|| DomainError::invalid("rules is not a list"))?;
    let mut rules = Vec::with_capacity(seq.len());
    for item in seq {
        if let Some(rule) = item.as_str() {
            rules.push(parse_rule_entry(rule));
        }
    }
    Ok(rules)
}

fn apply_rules(doc: &mut Value, rules: &[RuleDefinition]) -> Result<(), DomainError> {
    let map = doc
        .as_mapping_mut()
        .ok_or_else(|| DomainError::invalid("profile config is not a mapping"))?;
    if rules.is_empty() {
        map.remove(Value::String("rules".to_string()));
        return Ok(());
    }
    let entries: Vec<Value> = rules
        .iter()
        .map(|entry| Value::String(format_rule_entry(entry)))
        .collect();
    map.insert(Value::String("rules".to_string()), Value::Sequence(entries));
    Ok(())
}

pub fn parse_rule_entry(value: &str) -> RuleDefinition {
    let trimmed = value.trim_start();
    if let Some(rest) = trimmed.strip_prefix('#') {
        RuleDefinition {
            rule: rest.trim_start().to_string(),
            enabled: false,
        }
    } else {
        RuleDefinition {
            rule: trimmed.to_string(),
            enabled: true,
        }
    }
}

pub fn format_rule_entry(entry: &RuleDefinition) -> String {
    let rule = entry.rule.trim();
    if entry.enabled {
        rule.to_string()
    } else {
        format!("# {rule}")
    }
}

pub fn validate_rules(rules: &[RuleDefinition]) -> Result<(), DomainError> {
    for entry in rules {
        if entry.rule.trim().is_empty() {
            return Err(DomainError::invalid("rule entry is empty"));
        }
    }
    Ok(())
}

/// Rewrite only the native target segment; retain regex commas and all trailing parameters.
pub fn rewrite_rule_target(rule: &str, new_target: &str) -> Option<String> {
    let trimmed = rule.trim();
    let parsed = parse_rule_str(trimmed).ok()?;
    let new_target = new_target.trim();
    if new_target.is_empty() || parsed.target.is_empty() {
        return None;
    }
    let kind = trimmed.split(',').next()?.to_ascii_uppercase();
    let commas: Vec<usize> = trimmed.match_indices(',').map(|(index, _)| index).collect();
    let separator = if [
        "AND",
        "OR",
        "NOT",
        "SUB-RULE",
        "DOMAIN-REGEX",
        "PROCESS-NAME-REGEX",
        "PROCESS-PATH-REGEX",
    ]
    .contains(&kind.as_str())
    {
        *commas.last()?
    } else if kind == "MATCH" {
        *commas.first()?
    } else {
        *commas.get(1)?
    };
    let end = if kind == "MATCH"
        || ![
            "AND",
            "OR",
            "NOT",
            "SUB-RULE",
            "DOMAIN-REGEX",
            "PROCESS-NAME-REGEX",
            "PROCESS-PATH-REGEX",
        ]
        .contains(&kind.as_str())
    {
        commas
            .iter()
            .copied()
            .find(|index| *index > separator)
            .unwrap_or(trimmed.len())
    } else {
        trimmed.len()
    };
    let token = &trimmed[separator + 1..end];
    let start = separator + 1 + token.len() - token.trim_start().len();
    let end = end - (token.len() - token.trim_end().len());
    Some(format!(
        "{}{new_target}{}",
        &trimmed[..start],
        &trimmed[end..]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn d12_08_rewrite_rule_target_preserves_rule_shape() {
        assert_eq!(
            rewrite_rule_target("DOMAIN-SUFFIX,github.com,PROXY", "DIRECT").as_deref(),
            Some("DOMAIN-SUFFIX,github.com,DIRECT")
        );
        assert_eq!(
            rewrite_rule_target("MATCH,FALLBACK", "REJECT").as_deref(),
            Some("MATCH,REJECT")
        );
        // no-resolve flag is preserved.
        assert_eq!(
            rewrite_rule_target("IP-CIDR,1.1.1.1/32,DIRECT,no-resolve", "PROXY").as_deref(),
            Some("IP-CIDR,1.1.1.1/32,PROXY,no-resolve")
        );
        // Logical subrules keep their nested commas; only the final target moves.
        assert_eq!(
            rewrite_rule_target(
                "AND,((DOMAIN,api.openai.com),(DST-PORT,443)),AI_PROXY",
                "DIRECT"
            )
            .as_deref(),
            Some("AND,((DOMAIN,api.openai.com),(DST-PORT,443)),DIRECT")
        );
        assert_eq!(rewrite_rule_target("DIRECT", "PROXY"), None);
        assert_eq!(rewrite_rule_target("", "PROXY"), None);
    }
}

#[cfg(test)]
mod native_syntax_test;
