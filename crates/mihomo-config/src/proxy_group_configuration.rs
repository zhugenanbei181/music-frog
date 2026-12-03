//! Mihomo YAML proxy-group codec.
//!
//! Mihomo declares its groups in the `proxy-groups` section of the profile
//! document. This adapter maps that section onto the neutral
//! [`lurker_core_contract::proxy_group`] vocabulary and owns the Mihomo
//! grammar rules the neutral contract does not state: the wire spelling of a
//! policy, the built-in targets, the fact that a group needs at least one
//! member, and the fact that a group may be referenced by other groups and
//! by rules.
//!
//! The adapter never rewrites a reference it cannot find and never leaves a
//! dangling reference behind: a rename carries every reference with it, and
//! a delete that would orphan a reference is refused with a typed failure.

use crate::profile_configuration_codec::ensure_scope;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::outbound::inventory::OutboundGroupVisibility;
use lurker_core_contract::profile_document_identity::ProfileDocumentIdentity;
use lurker_core_contract::proxy_group::{
    ProxyGroupConfiguration, ProxyGroupConfigurationSnapshot, ProxyGroupConfigurationState,
    ProxyGroupDefinition, ProxyGroupEdit, ProxyGroupKind, ProxyGroupMember,
};
use lurker_core_ports::error::PortError;
use lurker_core_ports::profile_document_codec::{
    ProfileDocumentCodecPort, ProfileDocumentCodecScope,
};
use lurker_core_ports::proxy_group::{
    ProxyGroupConfigurationMutation, ProxyGroupConfigurationPort,
};
use mihomo_driver::codec::profile_document_codec::MihomoProfileDocumentCodec;
use serde_yaml_ng::{Mapping, Value};
use std::collections::BTreeSet;
use std::fmt::Display;
use std::str::from_utf8;

/// The section that declares the groups.
const GROUPS_SECTION: &str = "proxy-groups";
/// The section that declares the outbounds a group may take as a member.
const PROXIES_SECTION: &str = "proxies";
/// The section that declares the traffic rules.
const RULES_SECTION: &str = "rules";
/// The section that declares the named rule tables.
const SUB_RULES_SECTION: &str = "sub-rules";

/// The targets Mihomo always provides, whatever the profile declares.
const BUILTIN_TARGETS: [&str; 5] = ["DIRECT", "REJECT", "REJECT-DROP", "PASS", "COMPATIBLE"];

/// The rule types whose target is a rule table rather than a group.
const LOGICAL_RULE_TYPES: [&str; 4] = ["SUB-RULE", "AND", "OR", "NOT"];

/// The Mihomo YAML proxy-group codec.
#[derive(Clone, Copy, Debug, Default)]
pub struct MihomoProxyGroupConfiguration;

impl MihomoProxyGroupConfiguration {
    /// Builds the codec.
    pub const fn new() -> Self {
        Self
    }
}

impl ProxyGroupConfigurationPort for MihomoProxyGroupConfiguration {
    fn scope(&self) -> ProfileDocumentCodecScope {
        ProfileDocumentCodecPort::scope(&MihomoProfileDocumentCodec::new())
    }

    fn read(
        &self,
        identity: &ProfileDocumentIdentity,
        raw_bytes: &[u8],
    ) -> Result<ProxyGroupConfigurationSnapshot, PortError> {
        ensure_scope(identity)?;
        let document = parse_document(raw_bytes)?;
        let configuration = read_configuration(&document)?;
        Ok(ProxyGroupConfigurationSnapshot::new(
            identity.clone(),
            ProxyGroupConfigurationState::Ready { configuration },
        ))
    }

    fn apply(
        &self,
        identity: &ProfileDocumentIdentity,
        raw_bytes: &[u8],
        edit: &ProxyGroupEdit,
    ) -> Result<ProxyGroupConfigurationMutation, PortError> {
        ensure_scope(identity)?;
        let mut document = parse_document(raw_bytes)?;
        let configuration = read_configuration(&document)?;
        edit.validate(&configuration)
            .map_err(|error| invalid_input(error.to_string()))?;
        apply_edit(&mut document, &configuration, edit)?;
        let document_bytes = serde_yaml_ng::to_string(&document)
            .map_err(|error| {
                configuration_error(format!("proxy-groups were not serializable: {error}"))
            })?
            .into_bytes();
        let readback = self.read(identity, &document_bytes)?;
        Ok(ProxyGroupConfigurationMutation {
            document_bytes,
            readback,
        })
    }
}

fn parse_document(raw_bytes: &[u8]) -> Result<Value, PortError> {
    let content = from_utf8(raw_bytes).map_err(|error| {
        configuration_error(format!("the profile document is not UTF-8 text: {error}"))
    })?;
    serde_yaml_ng::from_str(content).map_err(|error| {
        configuration_error(format!("the profile document is not valid YAML: {error}"))
    })
}

fn read_configuration(document: &Value) -> Result<ProxyGroupConfiguration, PortError> {
    let groups = read_groups(document)?;
    let member_candidates = read_member_candidates(document, &groups)?;
    Ok(ProxyGroupConfiguration {
        groups,
        member_candidates,
        editable_kinds: vec![
            ProxyGroupKind::Select,
            ProxyGroupKind::UrlTest,
            ProxyGroupKind::Fallback,
            ProxyGroupKind::LoadBalance,
            ProxyGroupKind::Relay,
        ],
    })
}

fn read_groups(document: &Value) -> Result<Vec<ProxyGroupDefinition>, PortError> {
    let Some(raw_groups) = document.get(GROUPS_SECTION) else {
        return Ok(Vec::new());
    };
    let groups = raw_groups
        .as_sequence()
        .ok_or_else(|| configuration_error("proxy-groups must be a sequence"))?;
    let mut declarations = Vec::with_capacity(groups.len());
    let mut names = BTreeSet::new();
    for group in groups {
        let mapping = group
            .as_mapping()
            .ok_or_else(|| configuration_error("proxy-groups entries must be mappings"))?;
        let name = read_group_name(mapping)?;
        if !names.insert(name.clone()) {
            return Err(configuration_error(format!(
                "proxy-group name {name} is declared more than once"
            )));
        }
        declarations.push(ProxyGroupDefinition {
            name,
            kind: read_kind(mapping)?,
            members: read_members(mapping)?,
            hidden: read_visibility(mapping)?,
        });
    }
    Ok(declarations)
}

fn read_group_name(mapping: &Mapping) -> Result<String, PortError> {
    mapping
        .get(key("name"))
        .and_then(Value::as_str)
        .filter(|name| !name.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| configuration_error("proxy-group needs a nonempty name"))
}

fn read_kind(mapping: &Mapping) -> Result<ProxyGroupKind, PortError> {
    let raw = mapping
        .get(key("type"))
        .ok_or_else(|| configuration_error("proxy-group needs a type"))?;
    let kind = raw
        .as_str()
        .ok_or_else(|| configuration_error("proxy-group type must be a string"))?;
    Ok(match kind {
        "select" => ProxyGroupKind::Select,
        "url-test" => ProxyGroupKind::UrlTest,
        "fallback" => ProxyGroupKind::Fallback,
        "load-balance" => ProxyGroupKind::LoadBalance,
        "relay" => ProxyGroupKind::Relay,
        other => ProxyGroupKind::EngineSpecific {
            engine_value: other.to_owned(),
        },
    })
}

fn read_members(mapping: &Mapping) -> Result<Vec<ProxyGroupMember>, PortError> {
    let Some(raw) = mapping.get(key("proxies")) else {
        return Ok(Vec::new());
    };
    let entries = raw
        .as_sequence()
        .ok_or_else(|| configuration_error("proxy-group proxies must be a sequence"))?;
    let mut members = Vec::with_capacity(entries.len());
    for entry in entries {
        let name = entry
            .as_str()
            .ok_or_else(|| configuration_error("proxy-group proxies must be strings"))?;
        members.push(member(name)?);
    }
    Ok(members)
}

fn read_visibility(mapping: &Mapping) -> Result<OutboundGroupVisibility, PortError> {
    match mapping.get(key("hidden")) {
        None => Ok(OutboundGroupVisibility::Visible),
        Some(Value::Bool(true)) => Ok(OutboundGroupVisibility::Hidden),
        Some(Value::Bool(false)) => Ok(OutboundGroupVisibility::Visible),
        Some(_) => Err(configuration_error("proxy-group hidden must be a boolean")),
    }
}

fn read_member_candidates(
    document: &Value,
    groups: &[ProxyGroupDefinition],
) -> Result<Vec<ProxyGroupMember>, PortError> {
    let mut candidates = Vec::new();
    if let Some(raw) = document.get(PROXIES_SECTION) {
        let entries = raw
            .as_sequence()
            .ok_or_else(|| configuration_error("proxies must be a sequence"))?;
        for entry in entries {
            let mapping = entry
                .as_mapping()
                .ok_or_else(|| configuration_error("proxies entries must be mappings"))?;
            let name = mapping
                .get(key("name"))
                .and_then(Value::as_str)
                .filter(|name| !name.trim().is_empty())
                .ok_or_else(|| configuration_error("proxy needs a nonempty name"))?;
            candidates.push(member(name)?);
        }
    }
    for group in groups {
        candidates.push(member(&group.name)?);
    }
    for builtin in BUILTIN_TARGETS {
        candidates.push(member(builtin)?);
    }
    Ok(candidates)
}

fn member(name: &str) -> Result<ProxyGroupMember, PortError> {
    ProxyGroupMember::new(name).map_err(|error| configuration_error(error.to_string()))
}

fn key(name: &str) -> Value {
    Value::String(name.to_owned())
}

fn apply_edit(
    document: &mut Value,
    configuration: &ProxyGroupConfiguration,
    edit: &ProxyGroupEdit,
) -> Result<(), PortError> {
    match edit {
        ProxyGroupEdit::Create {
            name,
            kind,
            members,
        } => create_group(document, configuration, name, kind, members),
        ProxyGroupEdit::Rename { group, name } => rename_group(document, group, name),
        ProxyGroupEdit::ChangeKind { group, kind } => change_kind(document, group, kind),
        ProxyGroupEdit::AddMember { group, member } => {
            add_member(document, configuration, group, &member.name)
        }
        ProxyGroupEdit::RemoveMember { group, member } => remove_member(document, group, member),
        ProxyGroupEdit::MoveMember {
            group,
            member,
            to_index,
        } => move_member(document, group, member, *to_index),
        ProxyGroupEdit::Delete { group } => delete_group(document, group),
    }
}

fn create_group(
    document: &mut Value,
    configuration: &ProxyGroupConfiguration,
    name: &str,
    kind: &ProxyGroupKind,
    members: &[ProxyGroupMember],
) -> Result<(), PortError> {
    if members.is_empty() {
        return Err(invalid_input(
            "a Mihomo proxy group needs at least one member",
        ));
    }
    if configuration.has_member_candidate(name) {
        return Err(invalid_input(format!(
            "the profile already declares {name}"
        )));
    }
    let mut mapping = Mapping::new();
    mapping.insert(key("name"), Value::String(name.to_owned()));
    mapping.insert(key("type"), Value::String(kind_name(kind).to_owned()));
    mapping.insert(
        key("proxies"),
        Value::Sequence(
            members
                .iter()
                .map(|member| Value::String(member.name.clone()))
                .collect(),
        ),
    );
    groups_section(document)?.push(Value::Mapping(mapping));
    Ok(())
}

fn rename_group(document: &mut Value, group: &str, name: &str) -> Result<(), PortError> {
    let mapping = group_mapping_mut(document, group)?;
    mapping.insert(key("name"), Value::String(name.to_owned()));
    rewrite_group_member_references(document, group, name)?;
    rewrite_rule_references(document, group, name)?;
    Ok(())
}

fn change_kind(document: &mut Value, group: &str, kind: &ProxyGroupKind) -> Result<(), PortError> {
    let mapping = group_mapping_mut(document, group)?;
    mapping.insert(key("type"), Value::String(kind_name(kind).to_owned()));
    Ok(())
}

fn add_member(
    document: &mut Value,
    configuration: &ProxyGroupConfiguration,
    group: &str,
    member: &str,
) -> Result<(), PortError> {
    if !configuration.has_member_candidate(member) {
        return Err(invalid_input(format!(
            "the profile does not declare {member}"
        )));
    }
    let mapping = group_mapping_mut(document, group)?;
    let entries = member_entries_mut(mapping)?;
    entries.push(Value::String(member.to_owned()));
    Ok(())
}

fn remove_member(document: &mut Value, group: &str, member: &str) -> Result<(), PortError> {
    let mapping = group_mapping_mut(document, group)?;
    let entries = member_entries_mut(mapping)?;
    let position = entries
        .iter()
        .position(|entry| entry.as_str() == Some(member))
        .ok_or_else(|| {
            invalid_input(format!(
                "proxy group {group} does not contain member {member}"
            ))
        })?;
    entries.remove(position);
    Ok(())
}

fn move_member(
    document: &mut Value,
    group: &str,
    member: &str,
    to_index: usize,
) -> Result<(), PortError> {
    let mapping = group_mapping_mut(document, group)?;
    let entries = member_entries_mut(mapping)?;
    let position = entries
        .iter()
        .position(|entry| entry.as_str() == Some(member))
        .ok_or_else(|| {
            invalid_input(format!(
                "proxy group {group} does not contain member {member}"
            ))
        })?;
    let moved = entries.remove(position);
    let target = to_index.min(entries.len());
    entries.insert(target, moved);
    Ok(())
}

fn delete_group(document: &mut Value, group: &str) -> Result<(), PortError> {
    let references = group_references(document, group)?;
    if !references.is_empty() {
        return Err(invalid_input(format!(
            "proxy group {group} is still referenced by {}",
            references.join(", ")
        )));
    }
    let groups = groups_section(document)?;
    let position = groups
        .iter()
        .position(|entry| group_name(entry).as_deref() == Some(group))
        .ok_or_else(|| invalid_input(format!("proxy group {group} does not exist")))?;
    groups.remove(position);
    Ok(())
}

/// Every place one group is referenced from.
///
/// A group is referenced by the member list of another group and by the
/// target of a traffic rule. A delete that would orphan one of them leaves
/// the profile unloadable, so the adapter refuses it instead.
fn group_references(document: &Value, group: &str) -> Result<Vec<String>, PortError> {
    let mut references = Vec::new();
    for entry in groups_entries(document)? {
        let Some(mapping) = entry.as_mapping() else {
            continue;
        };
        let name = group_name(entry).unwrap_or_default();
        if name == group {
            continue;
        }
        if mapping
            .get(key("proxies"))
            .and_then(Value::as_sequence)
            .is_some_and(|members| members.iter().any(|member| member.as_str() == Some(group)))
        {
            references.push(format!("the member list of group {name}"));
        }
    }
    references.extend(rule_references(document, group)?);
    Ok(references)
}

fn rewrite_group_member_references(
    document: &mut Value,
    group: &str,
    name: &str,
) -> Result<(), PortError> {
    for entry in groups_entries_mut(document)? {
        let Some(mapping) = entry.as_mapping_mut() else {
            continue;
        };
        let owns_name = mapping
            .get(key("name"))
            .and_then(Value::as_str)
            .is_some_and(|declared| declared == group);
        if owns_name {
            continue;
        }
        let Some(members) = mapping
            .get_mut(key("proxies"))
            .and_then(Value::as_sequence_mut)
        else {
            continue;
        };
        for member in members.iter_mut() {
            if member.as_str() == Some(group) {
                *member = Value::String(name.to_owned());
            }
        }
    }
    Ok(())
}

fn rewrite_rule_references(document: &mut Value, group: &str, name: &str) -> Result<(), PortError> {
    if let Some(entries) = document
        .get_mut(RULES_SECTION)
        .and_then(Value::as_sequence_mut)
    {
        rewrite_rule_entries(entries, group, name);
    }
    if let Some(tables) = document
        .get_mut(SUB_RULES_SECTION)
        .and_then(Value::as_mapping_mut)
    {
        for (_, entries) in tables.iter_mut() {
            if let Some(entries) = entries.as_sequence_mut() {
                rewrite_rule_entries(entries, group, name);
            }
        }
    }
    Ok(())
}

fn rewrite_rule_entries(entries: &mut [Value], group: &str, name: &str) {
    for entry in entries.iter_mut() {
        let Some(rule) = entry.as_str() else {
            continue;
        };
        let Some(rewritten) = rewrite_rule_target(rule, group, name) else {
            continue;
        };
        *entry = Value::String(rewritten);
    }
}

fn rule_references(document: &Value, group: &str) -> Result<Vec<String>, PortError> {
    let mut references = Vec::new();
    if let Some(entries) = document.get(RULES_SECTION).and_then(Value::as_sequence) {
        collect_rule_references(entries, group, &mut references);
    }
    if let Some(tables) = document.get(SUB_RULES_SECTION).and_then(Value::as_mapping) {
        for (table, entries) in tables.iter() {
            let Some(entries) = entries.as_sequence() else {
                continue;
            };
            let mut found = Vec::new();
            collect_rule_references(entries, group, &mut found);
            let table = table.as_str().unwrap_or_default();
            for reference in found {
                references.push(format!("rule {reference} in table {table}"));
            }
        }
    }
    Ok(references)
}

fn collect_rule_references(entries: &[Value], group: &str, references: &mut Vec<String>) {
    for entry in entries {
        let Some(rule) = entry.as_str() else {
            continue;
        };
        if rule_target(rule) == Some(group) {
            references.push(rule.to_owned());
        }
    }
}

/// The target of one Mihomo rule.
///
/// A rule reads `TYPE,payload,TARGET` with an optional trailing `no-resolve`,
/// and `MATCH,TARGET` carries the target right after the type. A logical
/// rule targets a rule table rather than a group, so it never names a group.
fn rule_target(rule: &str) -> Option<&str> {
    let fields: Vec<&str> = rule.split(',').collect();
    if fields.len() < 2 {
        return None;
    }
    let kind = fields[0].trim();
    if LOGICAL_RULE_TYPES.contains(&kind) {
        return None;
    }
    let index = if fields
        .last()
        .is_some_and(|last| last.trim() == "no-resolve")
    {
        fields.len().checked_sub(2)?
    } else {
        fields.len() - 1
    };
    Some(fields[index].trim())
}

fn rewrite_rule_target(rule: &str, group: &str, name: &str) -> Option<String> {
    if rule_target(rule) != Some(group) {
        return None;
    }
    let fields: Vec<&str> = rule.split(',').collect();
    let index = if fields
        .last()
        .is_some_and(|last| last.trim() == "no-resolve")
    {
        fields.len().checked_sub(2)?
    } else {
        fields.len() - 1
    };
    let mut rewritten = fields.clone();
    rewritten[index] = name;
    Some(rewritten.join(","))
}

fn kind_name(kind: &ProxyGroupKind) -> &str {
    kind.canonical_name()
}

fn group_name(entry: &Value) -> Option<String> {
    entry
        .as_mapping()
        .and_then(|mapping| mapping.get(key("name")))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

fn groups_entries(document: &Value) -> Result<&Vec<Value>, PortError> {
    document
        .get(GROUPS_SECTION)
        .and_then(Value::as_sequence)
        .ok_or_else(|| configuration_error("proxy-groups must be a sequence"))
}

fn groups_entries_mut(document: &mut Value) -> Result<&mut Vec<Value>, PortError> {
    document
        .get_mut(GROUPS_SECTION)
        .and_then(Value::as_sequence_mut)
        .ok_or_else(|| configuration_error("proxy-groups must be a sequence"))
}

fn groups_section(document: &mut Value) -> Result<&mut Vec<Value>, PortError> {
    if document.get(GROUPS_SECTION).is_none() {
        let mapping = document
            .as_mapping_mut()
            .ok_or_else(|| configuration_error("the profile document must be a mapping"))?;
        mapping.insert(key(GROUPS_SECTION), Value::Sequence(Vec::new()));
    }
    groups_entries_mut(document)
}

fn group_mapping_mut<'a>(
    document: &'a mut Value,
    group: &str,
) -> Result<&'a mut Mapping, PortError> {
    let entries = groups_entries_mut(document)?;
    let position = entries
        .iter()
        .position(|entry| group_name(entry).as_deref() == Some(group))
        .ok_or_else(|| invalid_input(format!("proxy group {group} does not exist")))?;
    entries[position]
        .as_mapping_mut()
        .ok_or_else(|| configuration_error("proxy-groups entries must be mappings"))
}

fn member_entries_mut(mapping: &mut Mapping) -> Result<&mut Vec<Value>, PortError> {
    if mapping.get(key("proxies")).is_none() {
        mapping.insert(key("proxies"), Value::Sequence(Vec::new()));
    }
    mapping
        .get_mut(key("proxies"))
        .and_then(Value::as_sequence_mut)
        .ok_or_else(|| configuration_error("proxy-group proxies must be a sequence"))
}

fn invalid_input(error: impl Display) -> PortError {
    PortError::Rejected(Failure::new(
        ErrorCode::InvalidInput,
        error.to_string(),
        false,
    ))
}

fn configuration_error(error: impl Display) -> PortError {
    PortError::Rejected(Failure::new(
        ErrorCode::Configuration,
        error.to_string(),
        false,
    ))
}

#[cfg(test)]
#[path = "proxy_group_configuration_tests.rs"]
mod tests;
