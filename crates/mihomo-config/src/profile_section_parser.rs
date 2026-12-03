//! Mihomo profile section YAML parsers.
//!
//! These functions own the YAML grammar for the `tun`, `dns`, `fake_ip`,
//! `sniffer`, `proxy_providers`, and `dns_hosts` sections of a Mihomo
//! profile. They were migrated from `infiltrator-domain` so that domain
//! stays free of YAML parsing and writing; domain keeps only pure values,
//! pure validation, and pure algorithms.

use infiltrator_contract::dns_hosts::DnsHostEntry;
use infiltrator_contract::profile_configuration::{
    DnsConfiguration, DnsPatch, FakeIpConfiguration, FakeIpPatch, ProxyProviderSection,
    SnifferConfiguration, SnifferConfigurationPatch, TunProfileConfiguration, TunProfilePatch,
};
use infiltrator_domain::dns::validate_dns_config;
use infiltrator_domain::dns_hosts::{hosts_entries_from_map, hosts_map_from_entries};
use infiltrator_domain::error::{DomainContext, DomainError};
use infiltrator_domain::fake_ip::validate_fake_ip_config;
use infiltrator_domain::sniffer::{validate_sniffer_config, validate_typed_sniffer_config};
use infiltrator_domain::tun::validate_tun_config;
use serde_yaml_ng::{Mapping, Value};
use std::collections::BTreeMap;
use std::mem;

// ---------------------------------------------------------------------------
// DNS
// ---------------------------------------------------------------------------

pub fn apply_dns_config_to_yaml(
    content: &str,
    config: &DnsConfiguration,
) -> Result<String, DomainError> {
    validate_dns_config(config)?;
    let mut doc: Value = serde_yaml_ng::from_str(content).domain_context("parse profile yaml")?;
    apply_dns_config(&mut doc, config)?;
    serde_yaml_ng::to_string(&doc).domain_context("serialize profile yaml")
}

#[cfg(test)]
#[path = "profile_section_parser_tests.rs"]
mod tests;

pub fn apply_dns_patch_to_yaml(content: &str, patch: DnsPatch) -> Result<String, DomainError> {
    let mut doc: Value = serde_yaml_ng::from_str(content).domain_context("parse profile yaml")?;
    let mut config = extract_dns_config_from_doc(&doc)?;
    config.apply_patch(patch);
    validate_dns_config(&config)?;
    apply_dns_config(&mut doc, &config)?;
    serde_yaml_ng::to_string(&doc).domain_context("serialize profile yaml")
}

pub fn extract_dns_config_from_doc(doc: &Value) -> Result<DnsConfiguration, DomainError> {
    let value = doc
        .get("dns")
        .cloned()
        .unwrap_or(Value::Mapping(Mapping::new()));
    let config = serde_yaml_ng::from_value(value).domain_context("decode dns config")?;
    Ok(config)
}

pub fn apply_dns_config_to_doc(
    doc: &mut Value,
    config: &DnsConfiguration,
) -> Result<(), DomainError> {
    apply_dns_config(doc, config)
}

fn apply_dns_config(doc: &mut Value, config: &DnsConfiguration) -> Result<(), DomainError> {
    let map = doc
        .as_mapping_mut()
        .ok_or_else(|| DomainError::invalid("profile config is not a mapping"))?;
    let key = Value::String("dns".to_string());
    let mut preserved = match map.get(&key) {
        Some(Value::Mapping(existing)) => existing.clone(),
        None | Some(Value::Null) => Mapping::new(),
        _ => return Err(DomainError::invalid("dns config is not a mapping")),
    };
    // Own only declared DNS fields. Unknown options and historical dns.hosts remain
    // intact until their specific owner performs an explicit migration.
    let declared =
        serde_yaml_ng::to_value(DnsConfiguration::default()).domain_context("encode DNS keys")?;
    for declared_key in declared
        .as_mapping()
        .expect("DNS structure serializes as a mapping")
        .keys()
    {
        preserved.remove(declared_key);
    }
    if !config.is_empty() {
        let mut encoded = serde_yaml_ng::to_value(config).domain_context("encode dns config")?;
        remove_absent_option_values(&mut encoded);
        preserved.extend(
            encoded
                .as_mapping()
                .expect("DNS structure serializes as a mapping")
                .clone(),
        );
    }
    if preserved.is_empty() {
        map.remove(&key);
    } else {
        map.insert(key, Value::Mapping(preserved));
    }
    Ok(())
}

fn remove_absent_option_values(value: &mut Value) {
    match value {
        Value::Mapping(mapping) => {
            let mut retained = Mapping::new();
            for (key, mut child) in mem::take(mapping) {
                remove_absent_option_values(&mut child);
                if !matches!(child, Value::Null) {
                    retained.insert(key, child);
                }
            }
            *mapping = retained;
        }
        Value::Sequence(sequence) => {
            for child in sequence {
                remove_absent_option_values(child);
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Fake-IP
// ---------------------------------------------------------------------------

pub fn apply_fake_ip_patch_to_yaml(
    content: &str,
    patch: FakeIpPatch,
) -> Result<String, DomainError> {
    let mut doc: Value = serde_yaml_ng::from_str(content).domain_context("parse profile yaml")?;
    let mut config = extract_fake_ip_config_from_doc(&doc)?;
    config.apply_patch(patch);
    validate_fake_ip_config(&config)?;
    apply_fake_ip_config(&mut doc, &config)?;
    serde_yaml_ng::to_string(&doc).domain_context("serialize profile yaml")
}

pub fn extract_fake_ip_config_from_doc(doc: &Value) -> Result<FakeIpConfiguration, DomainError> {
    let dns_value = doc
        .get("dns")
        .cloned()
        .unwrap_or(Value::Mapping(Mapping::new()));
    let config = serde_yaml_ng::from_value(dns_value).domain_context("decode fake-ip config")?;
    Ok(config)
}

fn apply_fake_ip_config(doc: &mut Value, config: &FakeIpConfiguration) -> Result<(), DomainError> {
    let map = doc
        .as_mapping_mut()
        .ok_or_else(|| DomainError::invalid("profile config is not a mapping"))?;
    let dns_entry = map
        .entry(Value::String("dns".to_string()))
        .or_insert_with(|| Value::Mapping(Mapping::new()));
    let dns_map = dns_entry
        .as_mapping_mut()
        .ok_or_else(|| DomainError::invalid("dns section is not a mapping"))?;

    if let Some(range) = config.fake_ip_range.as_ref() {
        dns_map.insert(
            Value::String("fake-ip-range".to_string()),
            Value::String(range.clone()),
        );
    }
    if let Some(filter) = config.fake_ip_filter.as_ref() {
        let value = serde_yaml_ng::to_value(filter).domain_context("encode fake-ip-filter")?;
        dns_map.insert(Value::String("fake-ip-filter".to_string()), value);
    }
    if let Some(mode) = config.fake_ip_filter_mode.as_ref() {
        dns_map.insert(
            Value::String("fake-ip-filter-mode".to_string()),
            Value::String(mode.clone()),
        );
    }
    if let Some(store) = config.store_fake_ip {
        dns_map.insert(
            Value::String("store-fake-ip".to_string()),
            Value::Bool(store),
        );
    }
    if let Some(ipv6_range) = config.ipv6_fake_ip_range.as_ref() {
        dns_map.insert(
            Value::String("ipv6-fake-ip-range".to_string()),
            Value::String(ipv6_range.clone()),
        );
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// TUN
// ---------------------------------------------------------------------------

pub fn apply_tun_patch_to_yaml(
    content: &str,
    patch: TunProfilePatch,
) -> Result<String, DomainError> {
    let mut doc: Value = serde_yaml_ng::from_str(content).domain_context("parse profile yaml")?;
    let mut config = extract_tun_config_from_doc(&doc)?;
    config.apply_patch(patch);
    validate_tun_config(&config)?;
    apply_tun_config(&mut doc, &config)?;
    serde_yaml_ng::to_string(&doc).domain_context("serialize profile yaml")
}

pub fn extract_tun_config_from_doc(doc: &Value) -> Result<TunProfileConfiguration, DomainError> {
    let value = doc
        .get("tun")
        .cloned()
        .unwrap_or(Value::Mapping(Mapping::new()));
    let config = serde_yaml_ng::from_value(value).domain_context("decode tun config")?;
    Ok(config)
}

fn apply_tun_config(doc: &mut Value, config: &TunProfileConfiguration) -> Result<(), DomainError> {
    let map = doc
        .as_mapping_mut()
        .ok_or_else(|| DomainError::invalid("profile config is not a mapping"))?;
    if config.is_empty() {
        map.remove(Value::String("tun".to_string()));
        return Ok(());
    }
    let tun_value = serde_yaml_ng::to_value(config).domain_context("encode tun config")?;
    map.insert(Value::String("tun".to_string()), tun_value);
    Ok(())
}

// ---------------------------------------------------------------------------
// Sniffer
// ---------------------------------------------------------------------------

pub fn extract_sniffer_config(doc: &Value) -> Result<SnifferConfiguration, DomainError> {
    let json_val = extract_sniffer_config_from_doc(doc)?;
    let config: SnifferConfiguration =
        serde_json::from_value(json_val).domain_context("parse sniffer config")?;
    validate_typed_sniffer_config(&config)?;
    Ok(config)
}

pub fn extract_sniffer_config_from_doc(doc: &Value) -> Result<serde_json::Value, DomainError> {
    let value = doc
        .get("sniffer")
        .cloned()
        .unwrap_or(Value::Mapping(Mapping::new()));
    let config = serde_json::to_value(value).domain_context("encode sniffer config")?;
    validate_sniffer_config(&config)?;
    Ok(config)
}

pub fn apply_sniffer_config(
    doc: &mut Value,
    config: &serde_json::Value,
) -> Result<(), DomainError> {
    validate_sniffer_config(config)?;
    let map = doc
        .as_mapping_mut()
        .ok_or_else(|| DomainError::invalid("profile config is not a mapping"))?;
    let is_empty = config.as_object().is_some_and(|value| value.is_empty());
    if is_empty {
        map.remove(Value::String("sniffer".to_string()));
        return Ok(());
    }

    let yaml_value = serde_yaml_ng::to_value(config).domain_context("decode sniffer config")?;
    map.insert(Value::String("sniffer".to_string()), yaml_value);
    Ok(())
}

pub fn apply_typed_sniffer_config(
    doc: &mut Value,
    config: &SnifferConfiguration,
) -> Result<(), DomainError> {
    validate_typed_sniffer_config(config)?;
    let map = doc
        .as_mapping_mut()
        .ok_or_else(|| DomainError::invalid("profile config is not a mapping"))?;
    if config.is_empty() {
        map.remove(Value::String("sniffer".to_string()));
        return Ok(());
    }

    let yaml_value =
        serde_yaml_ng::to_value(config).domain_context("serialize sniffer config to yaml")?;
    map.insert(Value::String("sniffer".to_string()), yaml_value);
    Ok(())
}

pub fn apply_sniffer_patch(
    doc: &mut Value,
    patch: &SnifferConfigurationPatch,
) -> Result<(), DomainError> {
    let mut current = extract_sniffer_config(doc).unwrap_or_default();
    current.apply_patch(patch.clone());
    apply_typed_sniffer_config(doc, &current)
}

pub fn apply_sniffer_to_yaml(
    content: &str,
    config: &serde_json::Value,
) -> Result<String, DomainError> {
    let mut doc: Value = serde_yaml_ng::from_str(content).domain_context("parse profile yaml")?;
    apply_sniffer_config(&mut doc, config)?;
    serde_yaml_ng::to_string(&doc).domain_context("serialize profile yaml")
}

pub fn apply_typed_sniffer_to_yaml(
    content: &str,
    config: &SnifferConfiguration,
) -> Result<String, DomainError> {
    let mut doc: Value = serde_yaml_ng::from_str(content).domain_context("parse profile yaml")?;
    apply_typed_sniffer_config(&mut doc, config)?;
    serde_yaml_ng::to_string(&doc).domain_context("serialize profile yaml")
}

pub fn apply_sniffer_patch_to_yaml(
    content: &str,
    patch: &SnifferConfigurationPatch,
) -> Result<String, DomainError> {
    let mut doc: Value = serde_yaml_ng::from_str(content).domain_context("parse profile yaml")?;
    apply_sniffer_patch(&mut doc, patch)?;
    serde_yaml_ng::to_string(&doc).domain_context("serialize profile yaml")
}

// ---------------------------------------------------------------------------
// Proxy providers
// ---------------------------------------------------------------------------

pub fn apply_proxy_providers_to_yaml(
    content: &str,
    providers: &ProxyProviderSection,
) -> Result<String, DomainError> {
    let mut doc: Value = serde_yaml_ng::from_str(content).domain_context("parse profile yaml")?;
    apply_proxy_providers(&mut doc, providers)?;
    serde_yaml_ng::to_string(&doc).domain_context("serialize profile yaml")
}

pub fn extract_proxy_providers_from_doc(doc: &Value) -> Result<ProxyProviderSection, DomainError> {
    let value = doc
        .get("proxy-providers")
        .cloned()
        .unwrap_or(Value::Mapping(Mapping::new()));
    let mapping = value
        .as_mapping()
        .ok_or_else(|| DomainError::invalid("proxy-providers is not a mapping"))?;
    let mut providers = BTreeMap::new();
    for (key, val) in mapping {
        let name = key
            .as_str()
            .ok_or_else(|| DomainError::invalid("proxy-providers contains non-string key"))?;
        let json_value = serde_json::to_value(val).domain_context("encode proxy provider")?;
        providers.insert(name.to_string(), json_value);
    }
    Ok(providers)
}

fn apply_proxy_providers(
    doc: &mut Value,
    providers: &ProxyProviderSection,
) -> Result<(), DomainError> {
    let map = doc
        .as_mapping_mut()
        .ok_or_else(|| DomainError::invalid("profile config is not a mapping"))?;
    if providers.is_empty() {
        map.remove(Value::String("proxy-providers".to_string()));
        return Ok(());
    }

    let mut yaml_map = Mapping::new();
    for (name, value) in providers {
        let yaml_value = serde_yaml_ng::to_value(value).domain_context("decode proxy provider")?;
        yaml_map.insert(Value::String(name.to_string()), yaml_value);
    }
    map.insert(
        Value::String("proxy-providers".to_string()),
        Value::Mapping(yaml_map),
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// DNS hosts
// ---------------------------------------------------------------------------

pub fn entries_from_document(doc: &Value, legacy: bool) -> Result<Vec<DnsHostEntry>, DomainError> {
    if !doc.is_mapping() {
        return Err(DomainError::invalid("profile config is not a mapping"));
    }
    let container = if legacy { doc.get("dns") } else { Some(doc) };
    let Some(raw) = container.and_then(|container| container.get("hosts")) else {
        return Ok(Vec::new());
    };
    let map: BTreeMap<String, serde_json::Value> =
        serde_yaml_ng::from_value(raw.clone()).domain_context("decode Hosts mapping")?;
    hosts_entries_from_map(&map)
}

pub fn apply_hosts_patch_to_yaml(
    content: &str,
    entries: &[DnsHostEntry],
    remove_legacy: bool,
) -> Result<String, DomainError> {
    let map = hosts_map_from_entries(entries)?;
    let mut doc: Value = serde_yaml_ng::from_str(content).domain_context("parse profile yaml")?;
    let root = doc
        .as_mapping_mut()
        .ok_or_else(|| DomainError::invalid("profile config is not a mapping"))?;
    let key = Value::String("hosts".into());
    if map.is_empty() {
        root.remove(&key);
    } else {
        root.insert(
            key,
            serde_yaml_ng::to_value(map).domain_context("encode Hosts mapping")?,
        );
    }
    if remove_legacy
        && let Some(dns) = root
            .get_mut(Value::String("dns".into()))
            .and_then(Value::as_mapping_mut)
    {
        dns.remove(Value::String("hosts".into()));
    }
    serde_yaml_ng::to_string(&doc).domain_context("serialize profile yaml")
}
