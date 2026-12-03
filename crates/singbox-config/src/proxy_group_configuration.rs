//! sing-box JSON proxy-group codec.
//!
//! sing-box expresses a proxy group as an outbound whose `type` is `selector`
//! or `urltest`: the group name is the outbound `tag` and its members are the
//! `outbounds` array. This adapter maps that shape onto the neutral
//! [`lurker_core_contract::proxy_group`] vocabulary.
//!
//! The adapter owns the sing-box rules the neutral contract does not state:
//! only `selector` and `urltest` are groups, a selector's `default` must name
//! one of its own members, and a group is referenced by other groups, by
//! `route.rules[].outbound`, by `route.final` and by a DNS server's
//! `detour`.

use lurker_core_contract::capability::Capability;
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
use serde_json::Value;
use singbox_driver::codec::profile_document_codec::SingBoxProfileDocumentCodec;
use std::fmt::Display;

/// The section that declares the outbounds, groups included.
const OUTBOUNDS_SECTION: &str = "outbounds";
/// The section that declares the routing rules.
const ROUTE_SECTION: &str = "route";
/// The section that declares the DNS servers.
const DNS_SECTION: &str = "dns";

/// The sing-box proxy-group codec.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SingBoxProxyGroupConfiguration;

impl ProxyGroupConfigurationPort for SingBoxProxyGroupConfiguration {
    fn scope(&self) -> ProfileDocumentCodecScope {
        ProfileDocumentCodecPort::scope(&SingBoxProfileDocumentCodec)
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
        let document_bytes = serde_json::to_vec_pretty(&document).map_err(|error| {
            configuration_error(format!("outbounds were not serializable: {error}"))
        })?;
        let readback = self.read(identity, &document_bytes)?;
        Ok(ProxyGroupConfigurationMutation {
            document_bytes,
            readback,
        })
    }
}

fn ensure_scope(identity: &ProfileDocumentIdentity) -> Result<(), PortError> {
    let scope = ProfileDocumentCodecPort::scope(&SingBoxProfileDocumentCodec);
    if identity.engine_id != scope.engine_id
        || identity.format_id != scope.format_id
        || identity.schema_version != scope.schema_version
    {
        return Err(PortError::unsupported(
            Capability::Profiles,
            format!(
                "the sing-box proxy-group codec does not serve engine `{}`, format `{}`, schema {}",
                identity.engine_id.as_str(),
                identity.format_id.as_str(),
                identity.schema_version.value()
            ),
        ));
    }
    Ok(())
}

fn parse_document(raw_bytes: &[u8]) -> Result<Value, PortError> {
    serde_json::from_slice(raw_bytes).map_err(|error| {
        configuration_error(format!("the profile document is not valid JSON: {error}"))
    })
}

fn read_configuration(document: &Value) -> Result<ProxyGroupConfiguration, PortError> {
    let groups = read_groups(document)?;
    let member_candidates = read_member_candidates(document, &groups)?;
    Ok(ProxyGroupConfiguration {
        groups,
        member_candidates,
        editable_kinds: vec![ProxyGroupKind::Select, ProxyGroupKind::UrlTest],
    })
}

fn read_groups(document: &Value) -> Result<Vec<ProxyGroupDefinition>, PortError> {
    let mut declarations = Vec::new();
    for outbound in outbounds(document)? {
        let Some(kind) = group_kind(outbound) else {
            continue;
        };
        let name = outbound
            .get("tag")
            .and_then(Value::as_str)
            .filter(|tag| !tag.trim().is_empty())
            .ok_or_else(|| configuration_error("a sing-box group needs a nonempty tag"))?
            .to_owned();
        if declarations
            .iter()
            .any(|group: &ProxyGroupDefinition| group.name == name)
        {
            return Err(configuration_error(format!(
                "the sing-box group {name} is declared more than once"
            )));
        }
        declarations.push(ProxyGroupDefinition {
            name,
            kind,
            members: read_members(outbound)?,
            hidden: OutboundGroupVisibility::Visible,
        });
    }
    Ok(declarations)
}

fn read_member_candidates(
    document: &Value,
    groups: &[ProxyGroupDefinition],
) -> Result<Vec<ProxyGroupMember>, PortError> {
    let mut candidates = Vec::new();
    for outbound in outbounds(document)? {
        let Some(tag) = outbound.get("tag").and_then(Value::as_str) else {
            continue;
        };
        if tag.trim().is_empty() {
            continue;
        }
        candidates.push(member(tag)?);
    }
    for group in groups {
        candidates.push(member(&group.name)?);
    }
    Ok(candidates)
}

fn read_members(outbound: &Value) -> Result<Vec<ProxyGroupMember>, PortError> {
    let Some(raw) = outbound.get("outbounds") else {
        return Ok(Vec::new());
    };
    let entries = raw
        .as_array()
        .ok_or_else(|| configuration_error("a sing-box group outbounds must be an array"))?;
    let mut members = Vec::with_capacity(entries.len());
    for entry in entries {
        let tag = entry
            .as_str()
            .ok_or_else(|| configuration_error("a sing-box group outbounds must be strings"))?;
        members.push(member(tag)?);
    }
    Ok(members)
}

/// The policy of one outbound, when the outbound is a group.
fn group_kind(outbound: &Value) -> Option<ProxyGroupKind> {
    match outbound.get("type").and_then(Value::as_str)? {
        "selector" => Some(ProxyGroupKind::Select),
        "urltest" => Some(ProxyGroupKind::UrlTest),
        _ => None,
    }
}

fn kind_type(kind: &ProxyGroupKind) -> Result<&'static str, PortError> {
    match kind {
        ProxyGroupKind::Select => Ok("selector"),
        ProxyGroupKind::UrlTest => Ok("urltest"),
        other => Err(invalid_input(format!(
            "sing-box cannot express the proxy group policy {other}"
        ))),
    }
}

fn member(name: &str) -> Result<ProxyGroupMember, PortError> {
    ProxyGroupMember::new(name).map_err(|error| configuration_error(error.to_string()))
}

fn outbounds(document: &Value) -> Result<&Vec<Value>, PortError> {
    let Some(raw) = document.get(OUTBOUNDS_SECTION) else {
        return Ok(&EMPTY_OUTBOUNDS);
    };
    raw.as_array()
        .ok_or_else(|| configuration_error("outbounds must be an array"))
}

fn outbounds_mut(document: &mut Value) -> Result<&mut Vec<Value>, PortError> {
    let mapping = document
        .as_object_mut()
        .ok_or_else(|| configuration_error("the profile document must be a JSON object"))?;
    let entries = mapping
        .entry(OUTBOUNDS_SECTION)
        .or_insert_with(|| Value::Array(Vec::new()));
    entries
        .as_array_mut()
        .ok_or_else(|| configuration_error("outbounds must be an array"))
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
        return Err(invalid_input("a sing-box group needs at least one member"));
    }
    if configuration.has_member_candidate(name) {
        return Err(invalid_input(format!(
            "the profile already declares {name}"
        )));
    }
    let mut outbound = serde_json::Map::new();
    outbound.insert(
        "type".to_owned(),
        Value::String(kind_type(kind)?.to_owned()),
    );
    outbound.insert("tag".to_owned(), Value::String(name.to_owned()));
    outbound.insert(
        "outbounds".to_owned(),
        Value::Array(
            members
                .iter()
                .map(|member| Value::String(member.name.clone()))
                .collect(),
        ),
    );
    outbounds_mut(document)?.push(Value::Object(outbound));
    Ok(())
}

fn rename_group(document: &mut Value, group: &str, name: &str) -> Result<(), PortError> {
    let outbound = group_outbound_mut(document, group)?;
    outbound.insert("tag".to_owned(), Value::String(name.to_owned()));
    rewrite_references(document, group, name)?;
    Ok(())
}

fn change_kind(document: &mut Value, group: &str, kind: &ProxyGroupKind) -> Result<(), PortError> {
    let kind = kind_type(kind)?;
    let outbound = group_outbound_mut(document, group)?;
    outbound.insert("type".to_owned(), Value::String(kind.to_owned()));
    if kind == "urltest" {
        outbound.remove("default");
    }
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
    let outbound = group_outbound_mut(document, group)?;
    let members = outbound
        .entry("outbounds")
        .or_insert_with(|| Value::Array(Vec::new()));
    let members = members
        .as_array_mut()
        .ok_or_else(|| configuration_error("a sing-box group outbounds must be an array"))?;
    members.push(Value::String(member.to_owned()));
    Ok(())
}

fn remove_member(document: &mut Value, group: &str, member: &str) -> Result<(), PortError> {
    let outbound = group_outbound_mut(document, group)?;
    let members = outbound
        .get_mut("outbounds")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| configuration_error("a sing-box group outbounds must be an array"))?;
    let position = members
        .iter()
        .position(|entry| entry.as_str() == Some(member))
        .ok_or_else(|| {
            invalid_input(format!(
                "proxy group {group} does not contain member {member}"
            ))
        })?;
    members.remove(position);
    if outbound.get("default").and_then(Value::as_str) == Some(member) {
        outbound.remove("default");
    }
    Ok(())
}

fn move_member(
    document: &mut Value,
    group: &str,
    member: &str,
    to_index: usize,
) -> Result<(), PortError> {
    let outbound = group_outbound_mut(document, group)?;
    let members = outbound
        .get_mut("outbounds")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| configuration_error("a sing-box group outbounds must be an array"))?;
    let position = members
        .iter()
        .position(|entry| entry.as_str() == Some(member))
        .ok_or_else(|| {
            invalid_input(format!(
                "proxy group {group} does not contain member {member}"
            ))
        })?;
    let moved = members.remove(position);
    let target = to_index.min(members.len());
    members.insert(target, moved);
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
    let outbounds = outbounds_mut(document)?;
    let position = outbounds
        .iter()
        .position(|outbound| outbound.get("tag").and_then(Value::as_str) == Some(group))
        .ok_or_else(|| invalid_input(format!("proxy group {group} does not exist")))?;
    outbounds.remove(position);
    Ok(())
}

fn group_outbound_mut<'a>(
    document: &'a mut Value,
    group: &str,
) -> Result<&'a mut serde_json::Map<String, Value>, PortError> {
    let outbounds = outbounds_mut(document)?;
    let position = outbounds
        .iter()
        .position(|outbound| outbound.get("tag").and_then(Value::as_str) == Some(group))
        .ok_or_else(|| invalid_input(format!("proxy group {group} does not exist")))?;
    outbounds[position]
        .as_object_mut()
        .ok_or_else(|| configuration_error("outbounds entries must be objects"))
}

/// Every place one group is referenced from.
fn group_references(document: &Value, group: &str) -> Result<Vec<String>, PortError> {
    let mut references = Vec::new();
    for outbound in outbounds(document)? {
        let tag = outbound
            .get("tag")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if tag == group {
            continue;
        }
        if outbound
            .get("outbounds")
            .and_then(Value::as_array)
            .is_some_and(|members| members.iter().any(|member| member.as_str() == Some(group)))
        {
            references.push(format!("the member list of group {tag}"));
        }
    }
    if let Some(rules) = document
        .get(ROUTE_SECTION)
        .and_then(|route| route.get("rules"))
        .and_then(Value::as_array)
    {
        for rule in rules {
            if rule.get("outbound").and_then(Value::as_str) == Some(group) {
                references.push("a route rule".to_owned());
            }
        }
    }
    if document
        .get(ROUTE_SECTION)
        .and_then(|route| route.get("final"))
        .and_then(Value::as_str)
        == Some(group)
    {
        references.push("the route final".to_owned());
    }
    if let Some(servers) = document
        .get(DNS_SECTION)
        .and_then(|dns| dns.get("servers"))
        .and_then(Value::as_array)
    {
        for server in servers {
            if server.get("detour").and_then(Value::as_str) == Some(group) {
                references.push("a DNS server detour".to_owned());
            }
        }
    }
    Ok(references)
}

fn rewrite_references(document: &mut Value, group: &str, name: &str) -> Result<(), PortError> {
    for outbound in outbounds_mut(document)? {
        let tag = outbound
            .get("tag")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if tag == group {
            continue;
        }
        let Some(members) = outbound.get_mut("outbounds").and_then(Value::as_array_mut) else {
            continue;
        };
        for member in members.iter_mut() {
            if member.as_str() == Some(group) {
                *member = Value::String(name.to_owned());
            }
        }
    }
    if let Some(route) = document.get_mut(ROUTE_SECTION) {
        if let Some(rules) = route.get_mut("rules").and_then(Value::as_array_mut) {
            for rule in rules.iter_mut() {
                if rule.get("outbound").and_then(Value::as_str) == Some(group) {
                    rule["outbound"] = Value::String(name.to_owned());
                }
            }
        }
        if route.get("final").and_then(Value::as_str) == Some(group) {
            route["final"] = Value::String(name.to_owned());
        }
    }
    if let Some(servers) = document
        .get_mut(DNS_SECTION)
        .and_then(|dns| dns.get_mut("servers"))
        .and_then(Value::as_array_mut)
    {
        for server in servers.iter_mut() {
            if server.get("detour").and_then(Value::as_str) == Some(group) {
                server["detour"] = Value::String(name.to_owned());
            }
        }
    }
    Ok(())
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

/// The outbounds of a document that declares none.
static EMPTY_OUTBOUNDS: Vec<Value> = Vec::new();

#[cfg(test)]
#[path = "proxy_group_configuration_tests.rs"]
mod tests;
