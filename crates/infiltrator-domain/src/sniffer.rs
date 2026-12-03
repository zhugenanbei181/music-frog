use crate::error::{DomainContext, DomainError};
use infiltrator_contract::profile_configuration::SnifferConfiguration;
use serde::{Deserialize, Serialize};

/// Sniffer protocol configuration for a single protocol (e.g. HTTP, TLS, QUIC).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub struct ProtocolSniffConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ports: Option<Vec<u16>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub override_destination: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_payload: Option<u32>,
}

impl ProtocolSniffConfig {
    pub fn new(ports: Vec<u16>, override_destination: Option<bool>) -> Self {
        Self {
            ports: Some(ports),
            override_destination,
            max_payload: None,
        }
    }

    pub fn to_json_value(&self) -> Result<serde_json::Value, DomainError> {
        serde_json::to_value(self).domain_context("serialize protocol sniff config")
    }
}

/// Validate individual port or port range string (e.g. "80", "443", "8000-8080").
pub fn is_valid_port_or_range(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() {
        return false;
    }
    if let Ok(port) = s.parse::<u16>() {
        return port > 0;
    }
    if let Some((start_s, end_s)) = s.split_once('-')
        && let (Ok(start), Ok(end)) = (start_s.trim().parse::<u16>(), end_s.trim().parse::<u16>())
    {
        return start > 0 && start <= end;
    }
    false
}

/// Validate domain pattern string (e.g. "example.com", "+.example.com", "*.google.com").
pub fn is_valid_domain_pattern(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() {
        return false;
    }
    !s.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Validate typed `SnifferConfiguration`.
pub fn validate_typed_sniffer_config(config: &SnifferConfiguration) -> Result<(), DomainError> {
    if let Some(ref domains) = config.skip_domain {
        for domain in domains {
            if !is_valid_domain_pattern(domain) {
                return Err(DomainError::invalid(format!(
                    "Invalid domain pattern in skip-domain: '{domain}'"
                )));
            }
        }
    }

    if let Some(ref domains) = config.force_domain {
        for domain in domains {
            if !is_valid_domain_pattern(domain) {
                return Err(DomainError::invalid(format!(
                    "Invalid domain pattern in force-domain: '{domain}'"
                )));
            }
        }
    }

    if let Some(ref ports) = config.port_whitelist {
        for port in ports {
            if !is_valid_port_or_range(port) {
                return Err(DomainError::invalid(format!(
                    "Invalid port or port range in port-whitelist: '{port}'"
                )));
            }
        }
    }

    if let Some(ref sniff_map) = config.sniff {
        for (proto, val) in sniff_map {
            if proto.trim().is_empty() {
                return Err(DomainError::invalid("Sniff protocol name cannot be empty"));
            }
            if !val.is_object() {
                return Err(DomainError::invalid(format!(
                    "Sniff configuration for protocol '{proto}' must be an object"
                )));
            }
        }
    }

    Ok(())
}

/// Validate a generic JSON `Value` representing sniffer configuration.
pub fn validate_sniffer_config(config: &serde_json::Value) -> Result<(), DomainError> {
    let obj = config
        .as_object()
        .ok_or_else(|| DomainError::invalid("sniffer config must be a JSON object"))?;

    if let Some(enable) = obj.get("enable")
        && !enable.is_boolean()
    {
        return Err(DomainError::invalid("sniffer 'enable' must be a boolean"));
    }

    if let Some(val) = obj
        .get("force_dns_mapping")
        .or_else(|| obj.get("force-dns-mapping"))
        && !val.is_boolean()
    {
        return Err(DomainError::invalid(
            "sniffer 'force-dns-mapping' must be a boolean",
        ));
    }

    if let Some(val) = obj
        .get("parse_pure_ip")
        .or_else(|| obj.get("parse-pure-ip"))
        && !val.is_boolean()
    {
        return Err(DomainError::invalid(
            "sniffer 'parse-pure-ip' must be a boolean",
        ));
    }

    if let Some(skip) = obj.get("skip_domain").or_else(|| obj.get("skip-domain")) {
        let arr = skip
            .as_array()
            .ok_or_else(|| DomainError::invalid("sniffer 'skip-domain' must be an array"))?;
        for item in arr {
            let s = item
                .as_str()
                .ok_or_else(|| DomainError::invalid("'skip-domain' entries must be strings"))?;
            if !is_valid_domain_pattern(s) {
                return Err(DomainError::invalid(format!(
                    "Invalid domain in 'skip-domain': '{s}'"
                )));
            }
        }
    }

    if let Some(force) = obj.get("force_domain").or_else(|| obj.get("force-domain")) {
        let arr = force
            .as_array()
            .ok_or_else(|| DomainError::invalid("sniffer 'force-domain' must be an array"))?;
        for item in arr {
            let s = item
                .as_str()
                .ok_or_else(|| DomainError::invalid("'force-domain' entries must be strings"))?;
            if !is_valid_domain_pattern(s) {
                return Err(DomainError::invalid(format!(
                    "Invalid domain in 'force-domain': '{s}'"
                )));
            }
        }
    }

    if let Some(whitelist) = obj
        .get("port_whitelist")
        .or_else(|| obj.get("port-whitelist"))
    {
        let arr = whitelist
            .as_array()
            .ok_or_else(|| DomainError::invalid("sniffer 'port-whitelist' must be an array"))?;
        for item in arr {
            let s = if let Some(str_val) = item.as_str() {
                str_val.to_string()
            } else if let Some(num_val) = item.as_u64() {
                num_val.to_string()
            } else {
                return Err(DomainError::invalid(
                    "'port-whitelist' entries must be strings or port numbers",
                ));
            };
            if !is_valid_port_or_range(&s) {
                return Err(DomainError::invalid(format!(
                    "Invalid port or range in 'port-whitelist': '{s}'"
                )));
            }
        }
    }

    if let Some(sniff) = obj.get("sniff") {
        let sniff_obj = sniff
            .as_object()
            .ok_or_else(|| DomainError::invalid("sniffer 'sniff' must be an object"))?;
        for (proto, val) in sniff_obj {
            if proto.trim().is_empty() {
                return Err(DomainError::invalid("Sniff protocol name cannot be empty"));
            }
            if !val.is_object() {
                return Err(DomainError::invalid(format!(
                    "Sniff configuration for protocol '{proto}' must be an object"
                )));
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn test_validate_sniffer_rejects_non_object() {
        assert!(validate_sniffer_config(&serde_json::json!([])).is_err());
        assert!(validate_sniffer_config(&serde_json::json!(null)).is_err());
        assert!(validate_sniffer_config(&serde_json::json!("text")).is_err());
    }

    #[test]
    fn test_port_and_range_validation() {
        assert!(is_valid_port_or_range("80"));
        assert!(is_valid_port_or_range("443"));
        assert!(is_valid_port_or_range("8000-8080"));
        assert!(is_valid_port_or_range("1-65535"));

        assert!(!is_valid_port_or_range("0"));
        assert!(!is_valid_port_or_range("65536"));
        assert!(!is_valid_port_or_range("8080-8000"));
        assert!(!is_valid_port_or_range("invalid"));
        assert!(!is_valid_port_or_range(""));
        assert!(!is_valid_port_or_range("80-"));
    }

    #[test]
    fn test_domain_validation() {
        assert!(is_valid_domain_pattern("example.com"));
        assert!(is_valid_domain_pattern("+.example.com"));
        assert!(is_valid_domain_pattern("*.google.com"));

        assert!(!is_valid_domain_pattern(""));
        assert!(!is_valid_domain_pattern("   "));
        assert!(!is_valid_domain_pattern("example .com"));
    }

    #[test]
    fn test_protocol_sniff_config_helper() {
        let http = ProtocolSniffConfig::new(vec![80, 8080], Some(true));
        let tls = ProtocolSniffConfig::new(vec![443, 8443], None);
        let quic = ProtocolSniffConfig::new(vec![443], Some(true));

        let mut sniff_map = BTreeMap::new();
        sniff_map.insert("HTTP".to_string(), http.to_json_value().unwrap());
        sniff_map.insert("TLS".to_string(), tls.to_json_value().unwrap());
        sniff_map.insert("QUIC".to_string(), quic.to_json_value().unwrap());

        let config = SnifferConfiguration {
            enable: Some(true),
            sniff: Some(sniff_map),
            ..Default::default()
        };

        assert!(validate_typed_sniffer_config(&config).is_ok());
    }
}
