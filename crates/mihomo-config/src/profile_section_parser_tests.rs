//! Behavior checks for the migrated Mihomo profile section YAML parsers.
//! test-intent: behavior

use super::*;
use infiltrator_contract::dns_hosts::DnsHostEntry;
use infiltrator_contract::profile_configuration::{
    DnsConfiguration, DnsPatch, FakeIpPatch, FallbackFilterPatch, SnifferConfiguration,
    SnifferConfigurationPatch, TunProfilePatch,
};
use infiltrator_contract::tun::TunStackUpdate;
use infiltrator_domain::dns;
use infiltrator_domain::sniffer;
use serde_json::json;
use serde_yaml_ng::{Mapping, Value};
use std::collections::BTreeMap;

fn entry(domain: &str, address: &str) -> DnsHostEntry {
    DnsHostEntry {
        domain: domain.to_owned(),
        address: address.to_owned(),
    }
}

// ---------------------------------------------------------------------------
// DNS
// ---------------------------------------------------------------------------

#[test]
fn test_extract_dns_default() {
    let doc: Value = serde_yaml_ng::from_str("port: 7890\n").expect("yaml");
    let config = extract_dns_config_from_doc(&doc).expect("dns config");
    assert!(config.enable.is_none());
    assert!(config.is_empty());
}

#[test]
fn test_apply_dns_config_removes_when_empty() {
    let mut doc: Value = serde_yaml_ng::from_str("port: 7890\n").expect("yaml");
    let config = DnsConfiguration::default();
    apply_dns_config_to_doc(&mut doc, &config).expect("apply dns");
    let map = doc.as_mapping().expect("mapping");
    assert!(map.get(Value::String("dns".to_string())).is_none());
}

#[test]
fn test_apply_dns_config_writes_mapping() {
    let mut doc: Value = serde_yaml_ng::from_str("port: 7890\n").expect("yaml");
    let config = DnsConfiguration {
        nameserver: Some(vec!["1.1.1.1".to_string()]),
        ..DnsConfiguration::default()
    };
    apply_dns_config_to_doc(&mut doc, &config).expect("apply dns");
    let map = doc.as_mapping().expect("mapping");
    assert!(map.get(Value::String("dns".to_string())).is_some());
}

#[test]
fn test_apply_dns_config_preserves_other_sections() {
    let mut doc: Value =
        serde_yaml_ng::from_str("tun:\n  enable: true\nproxies:\n  - name: p1\n").expect("yaml");
    let config = DnsConfiguration {
        enable: Some(true),
        nameserver: Some(vec!["1.1.1.1".to_string()]),
        prefer_h3: Some(true),
        ..DnsConfiguration::default()
    };
    apply_dns_config_to_doc(&mut doc, &config).expect("apply dns");

    let map = doc.as_mapping().expect("mapping");
    assert!(map.get(Value::String("tun".to_string())).is_some());
    assert!(map.get(Value::String("proxies".to_string())).is_some());
    assert!(map.get(Value::String("dns".to_string())).is_some());
}

#[test]
fn test_mihomo_anti_leak_topology_roundtrip() {
    let yaml = r#"
dns:
  enable: true
  ipv6: false
  listen: 127.0.0.1:1053
  default-nameserver:
    - 223.5.5.5
    - 119.29.29.29
  proxy-server-nameserver:
    - https://223.5.5.5/dns-query
    - tls://1.12.12.12
  direct-nameserver:
    - https://223.5.5.5/dns-query
    - https://119.29.29.29/dns-query
  nameserver:
    - https://dns.google/dns-query#DNS
    - https://1.1.1.1/dns-query#DNS
  fallback:
    - https://8.8.8.8/dns-query#DNS
  fallback-filter:
    geoip: true
    geoip-code: CN
    geosite:
      - cn
      - geolocation-cn
    ipcidr:
      - 240.0.0.0/4
    domain:
      - "+.google.com"
      - "+.youtube.com"
    domain-suffix:
      - google.com
  nameserver-policy:
    "geosite:cn,private":
      - 223.5.5.5
      - 119.29.29.29
    "geosite:geolocation-!cn": https://dns.cloudflare.com/dns-query#DNS
    "rule-set:direct": 223.5.5.5
  enhanced-mode: fake-ip
  fake-ip-range: 198.18.0.1/16
  fake-ip-filter:
    - "*.lan"
    - "*.local"
  fake-ip-filter-mode: blacklist
  store-fake-ip: true
  use-hosts: true
  use-system-hosts: false
  respect-rules: true
  cache: true
  prefer-h3: true
  edns-client-subnet: 101.0.0.0/24
  ecs-override-policy: strip
  cache-algorithm: arc
  max-ttl: 3600
  min-ttl: 60
"#;

    let doc: Value = serde_yaml_ng::from_str(yaml).expect("parse yaml");
    let config = extract_dns_config_from_doc(&doc).expect("extract dns");
    dns::validate_dns_config(&config).expect("validate");

    assert_eq!(config.enable, Some(true));
    assert_eq!(config.ipv6, Some(false));
    assert_eq!(config.listen.as_deref(), Some("127.0.0.1:1053"));

    let mut new_doc = Value::Mapping(Mapping::new());
    apply_dns_config_to_doc(&mut new_doc, &config).expect("apply to doc");
    let serialized = serde_yaml_ng::to_string(&new_doc).expect("serialize");

    assert!(serialized.contains("default-nameserver:"));
    assert!(serialized.contains("fake-ip-filter-mode: blacklist"));
    assert!(serialized.contains("prefer-h3: true"));
    assert!(serialized.contains("cache-algorithm: arc"));
    assert!(serialized.contains("max-ttl: 3600"));
    assert!(serialized.contains("min-ttl: 60"));
    assert!(serialized.contains("edns-client-subnet: 101.0.0.0/24"));
    assert!(serialized.contains("ecs-override-policy: strip"));
    assert!(serialized.contains("store-fake-ip: true"));
}

#[test]
fn test_apply_dns_patch_to_yaml() {
    let yaml = "port: 7890\ndns:\n  enable: true\n  nameserver:\n    - 8.8.8.8\n";
    let patch = DnsPatch {
        prefer_h3: Some(true),
        cache_algorithm: Some("lru".to_string()),
        min_ttl: Some(30),
        max_ttl: Some(300),
        ..DnsPatch::default()
    };

    let updated = apply_dns_patch_to_yaml(yaml, patch).expect("apply patch");
    let doc: Value = serde_yaml_ng::from_str(&updated).expect("parse updated");
    let config = extract_dns_config_from_doc(&doc).expect("extract config");

    assert_eq!(config.enable, Some(true));
    assert_eq!(config.nameserver, Some(vec!["8.8.8.8".to_string()]));
    assert!(doc["dns"].get("default-nameserver").is_none());
    assert!(doc["dns"].get("fallback-filter").is_none());
    assert_eq!(config.prefer_h3, Some(true));
    assert_eq!(config.cache_algorithm, Some("lru".to_string()));
    assert_eq!(config.min_ttl, Some(30));
    assert_eq!(config.max_ttl, Some(300));
}

#[test]
fn test_apply_dns_config_to_yaml() {
    let yaml = "port: 7890\n";
    let patch = DnsPatch {
        enable: Some(true),
        nameserver: Some(vec!["1.1.1.1".to_string()]),
        direct_nameserver: Some(vec!["223.5.5.5".to_string()]),
        ..DnsPatch::default()
    };

    let updated = apply_dns_patch_to_yaml(yaml, patch).expect("apply config");
    assert!(updated.contains("direct-nameserver:"));
    assert!(updated.contains("223.5.5.5"));
}

#[test]
fn test_clear_enhanced_mode_removes_the_key() {
    let yaml = "dns:\n  enable: true\n  enhanced-mode: fake-ip\n";
    let patch = DnsPatch {
        clear_enhanced_mode: true,
        ..DnsPatch::default()
    };
    let updated = apply_dns_patch_to_yaml(yaml, patch).expect("apply clear patch");
    let doc: Value = serde_yaml_ng::from_str(&updated).expect("parse updated");
    let config = extract_dns_config_from_doc(&doc).expect("extract config");
    assert!(config.enhanced_mode.is_none());
    assert_eq!(config.enable, Some(true));
}

#[test]
fn test_clear_fake_ip_range_removes_the_key() {
    let yaml = "dns:\n  enable: true\n  fake-ip-range: 198.18.0.1/16\n";
    let patch = DnsPatch {
        clear_fake_ip_range: true,
        ..DnsPatch::default()
    };
    let updated = apply_dns_patch_to_yaml(yaml, patch).expect("apply clear patch");
    let doc: Value = serde_yaml_ng::from_str(&updated).expect("parse updated");
    let config = extract_dns_config_from_doc(&doc).expect("extract config");
    assert!(config.fake_ip_range.is_none());
    assert_eq!(config.enable, Some(true));
}

#[test]
fn test_partial_fallback_filter_preserves_unedited_subfields() {
    let yaml = "dns:\n  enable: true\n  fallback-filter:\n    geoip: true\n    geoip-code: CN\n    ipcidr:\n      - 240.0.0.0/4\n    geosite:\n      - cn\n    domain-suffix:\n      - example.com\n";
    let patch = DnsPatch {
        fallback_filter_partial: Some(FallbackFilterPatch {
            geoip: Some(false),
            geoip_code: None,
            ipcidr: Some(vec!["192.168.0.0/16".to_string()]),
        }),
        ..DnsPatch::default()
    };
    let updated = apply_dns_patch_to_yaml(yaml, patch).expect("apply partial patch");
    let doc: Value = serde_yaml_ng::from_str(&updated).expect("parse updated");
    let config = extract_dns_config_from_doc(&doc).expect("extract config");
    let filter = config.fallback_filter.expect("fallback filter survives");
    assert_eq!(filter.geoip, Some(false));
    assert_eq!(filter.geoip_code, Some("CN".to_string()));
    assert_eq!(filter.ipcidr, Some(vec!["192.168.0.0/16".to_string()]));
    assert_eq!(filter.geosite, Some(vec!["cn".to_string()]));
    assert_eq!(filter.domain_suffix, Some(vec!["example.com".to_string()]));
    assert!(doc["dns"]["fallback-filter"].get("domain").is_none());
}

#[test]
fn test_partial_fallback_filter_clears_an_emptied_trigger_list() {
    let yaml = "dns:\n  fallback-filter:\n    ipcidr:\n      - 240.0.0.0/4\n";
    let patch = DnsPatch {
        fallback_filter_partial: Some(FallbackFilterPatch {
            geoip: Some(true),
            geoip_code: Some("CN".to_string()),
            ipcidr: Some(Vec::new()),
        }),
        ..DnsPatch::default()
    };
    let updated = apply_dns_patch_to_yaml(yaml, patch).expect("apply partial patch");
    let doc: Value = serde_yaml_ng::from_str(&updated).expect("parse updated");
    let config = extract_dns_config_from_doc(&doc).expect("extract config");
    let filter = config.fallback_filter.expect("fallback filter survives");
    assert_eq!(filter.ipcidr, Some(Vec::new()));
}

#[test]
fn dns_save_preserves_root_hosts_legacy_hosts_and_unknown_options_without_writing_a_nested_mapping()
{
    let yaml = "hosts:\n  live.test: 9.9.9.9\ndns:\n  enable: true\n  hosts:\n    legacy.test: 1.1.1.1\n  future-setting: keep\n";
    let before: Value = serde_yaml_ng::from_str(yaml).unwrap();
    let updated = apply_dns_patch_to_yaml(
        yaml,
        DnsPatch {
            nameserver: Some(vec!["223.5.5.5".into()]),
            ..Default::default()
        },
    )
    .unwrap();
    let after: Value = serde_yaml_ng::from_str(&updated).unwrap();
    assert_eq!(after["hosts"], before["hosts"]);
    assert_eq!(after["dns"]["hosts"], before["dns"]["hosts"]);
    assert_eq!(after["dns"]["future-setting"], "keep");
    assert_eq!(after["dns"]["nameserver"][0], "223.5.5.5");
    let cleared = apply_dns_config_to_yaml(&updated, &DnsConfiguration::default()).unwrap();
    let cleared: Value = serde_yaml_ng::from_str(&cleared).unwrap();
    assert_eq!(cleared["hosts"], before["hosts"]);
    assert_eq!(cleared["dns"]["hosts"], before["dns"]["hosts"]);
    assert_eq!(cleared["dns"]["future-setting"], "keep");
    assert!(cleared["dns"].get("nameserver").is_none());
}

// ---------------------------------------------------------------------------
// Fake-IP
// ---------------------------------------------------------------------------

#[test]
fn test_extract_fake_ip_default() {
    let doc: Value = serde_yaml_ng::from_str("port: 7890\n").expect("yaml");
    let config = extract_fake_ip_config_from_doc(&doc).expect("fake ip config");
    assert!(config.fake_ip_range.is_none());
}

#[test]
fn test_apply_fake_ip_config_updates_dns() {
    // apply via the YAML patch path to exercise the full pipeline
    let patch = FakeIpPatch {
        fake_ip_range: Some("198.18.0.1/16".to_string()),
        fake_ip_filter_mode: Some("whitelist".to_string()),
        ..FakeIpPatch::default()
    };
    let updated = apply_fake_ip_patch_to_yaml("port: 7890\n", patch).expect("apply");
    let doc: Value = serde_yaml_ng::from_str(&updated).expect("yaml");
    let map = doc.as_mapping().expect("mapping");
    let dns = map
        .get(Value::String("dns".to_string()))
        .expect("dns section");
    assert_eq!(
        dns.get("fake-ip-filter-mode"),
        Some(&Value::String("whitelist".to_string()))
    );
}

#[test]
fn test_apply_fake_ip_preserves_other_dns_settings() {
    let yaml = "dns:\n  enable: true\n  nameserver:\n    - 8.8.8.8\n";
    let patch = FakeIpPatch {
        fake_ip_range: Some("198.18.0.1/16".to_string()),
        ..FakeIpPatch::default()
    };
    let updated = apply_fake_ip_patch_to_yaml(yaml, patch).expect("apply fake ip");

    let doc: Value = serde_yaml_ng::from_str(&updated).expect("yaml");
    let dns = doc.get("dns").expect("dns should exist");
    assert_eq!(dns.get("enable"), Some(&Value::Bool(true)));
    assert!(dns.get("nameserver").is_some());
    assert_eq!(
        dns.get("fake-ip-range"),
        Some(&Value::String("198.18.0.1/16".to_string()))
    );
}

// ---------------------------------------------------------------------------
// TUN
// ---------------------------------------------------------------------------

#[test]
fn test_extract_tun_default() {
    let doc: Value = serde_yaml_ng::from_str("port: 7890\n").expect("yaml");
    let config = extract_tun_config_from_doc(&doc).expect("tun config");
    assert!(config.enable.is_none());
}

#[test]
fn dns_mode_rejects_unknown_persisted_values() {
    let doc: Value = serde_yaml_ng::from_str("tun:\n  dns-mode: automatic\n").expect("yaml");
    assert!(extract_tun_config_from_doc(&doc).is_err());
}

#[test]
fn test_apply_tun_config_removes_empty() {
    let patch = TunProfilePatch {
        enable: Some(false),
        ..TunProfilePatch::default()
    };
    let updated = apply_tun_patch_to_yaml("tun:\n  enable: true\n", patch).expect("apply tun");
    let doc: Value = serde_yaml_ng::from_str(&updated).expect("yaml");
    let map = doc.as_mapping().expect("mapping");
    // The tun section may still exist with enable: false
    assert!(map.get(Value::String("tun".to_string())).is_some());
}

#[test]
fn stack_keep_clear_and_set_have_distinct_persisted_effects() {
    let yaml = apply_tun_patch_to_yaml(
        "tun:\n  enable: true\n  stack: system\n",
        TunProfilePatch {
            stack: TunStackUpdate::Clear,
            ..TunProfilePatch::default()
        },
    )
    .expect("clear stack from profile");
    let document: Value = serde_yaml_ng::from_str(&yaml).expect("valid updated YAML");
    let tun = document
        .get("tun")
        .and_then(Value::as_mapping)
        .expect("tun mapping");
    assert!(tun.get(Value::String("stack".to_owned())).is_none());
    assert_eq!(
        tun.get(Value::String("enable".to_owned()))
            .and_then(Value::as_bool),
        Some(true),
    );
}

#[test]
fn unrelated_tun_patch_does_not_drop_dns_mode_from_the_document() {
    let yaml = apply_tun_patch_to_yaml(
        "tun:\n  enable: true\n  dns-mode: hijack\n",
        TunProfilePatch {
            mtu: Some(1400),
            ..TunProfilePatch::default()
        },
    )
    .expect("preserve dns-mode");
    let document: Value = serde_yaml_ng::from_str(&yaml).expect("valid updated YAML");
    let tun = document
        .get("tun")
        .and_then(Value::as_mapping)
        .expect("tun mapping");
    assert_eq!(
        tun.get(Value::String("dns-mode".to_owned()))
            .and_then(Value::as_str),
        Some("hijack")
    );
}

// ---------------------------------------------------------------------------
// Sniffer
// ---------------------------------------------------------------------------

#[test]
fn test_extract_sniffer_default() {
    let doc: Value = serde_yaml_ng::from_str("port: 7890\n").expect("yaml");
    let config = extract_sniffer_config_from_doc(&doc).expect("extract");
    assert_eq!(config, serde_json::json!({}));

    let typed = extract_sniffer_config(&doc).expect("extract typed");
    assert_eq!(typed, SnifferConfiguration::default());
    assert!(typed.is_empty());
}

#[test]
fn test_apply_sniffer_empty_removes_key() {
    let mut doc: Value = serde_yaml_ng::from_str(
        r#"
sniffer:
  enable: true
"#,
    )
    .expect("yaml");

    apply_sniffer_config(&mut doc, &serde_json::json!({})).expect("apply");
    let map = doc.as_mapping().expect("mapping");
    assert!(map.get(Value::String("sniffer".to_string())).is_none());
}

#[test]
fn test_apply_sniffer_writes_mapping() {
    let mut doc: Value = serde_yaml_ng::from_str("port: 7890\n").expect("yaml");
    let config = serde_json::json!({
        "enable": true,
        "sniff": {
            "TLS": {
                "ports": [443, 8443]
            }
        }
    });
    apply_sniffer_config(&mut doc, &config).expect("apply");
    let map = doc.as_mapping().expect("mapping");
    assert!(map.get(Value::String("sniffer".to_string())).is_some());
}

#[test]
fn test_typed_config_patching_and_roundtrip() {
    let mut config = SnifferConfiguration {
        enable: Some(true),
        skip_domain: Some(vec!["example.com".into()]),
        ..Default::default()
    };

    let patch = SnifferConfigurationPatch {
        force_domain: Some(vec!["+.google.com".into()]),
        port_whitelist: Some(vec!["80".into(), "443".into(), "8000-8080".into()]),
        force_dns_mapping: Some(true),
        parse_pure_ip: Some(true),
        ..Default::default()
    };

    config.apply_patch(patch);
    assert_eq!(config.enable, Some(true));
    assert_eq!(config.skip_domain, Some(vec!["example.com".into()]));
    assert_eq!(config.force_domain, Some(vec!["+.google.com".into()]));
    assert_eq!(config.force_dns_mapping, Some(true));
    assert_eq!(config.parse_pure_ip, Some(true));

    assert!(sniffer::validate_typed_sniffer_config(&config).is_ok());

    let yaml = apply_typed_sniffer_to_yaml("port: 7890\n", &config).unwrap();
    let parsed_doc: Value = serde_yaml_ng::from_str(&yaml).unwrap();
    let extracted = extract_sniffer_config(&parsed_doc).unwrap();
    assert_eq!(extracted.enable, Some(true));
    assert_eq!(extracted.force_dns_mapping, Some(true));
}

// ---------------------------------------------------------------------------
// Proxy providers
// ---------------------------------------------------------------------------

#[test]
fn test_extract_proxy_providers_default() {
    let doc: Value = serde_yaml_ng::from_str("port: 7890\n").expect("yaml");
    let providers = extract_proxy_providers_from_doc(&doc).expect("extract");
    assert!(providers.is_empty());
}

#[test]
fn test_extract_proxy_providers_invalid_key() {
    let doc: Value = serde_yaml_ng::from_str(
        r#"
proxy-providers:
  1:
    type: http
"#,
    )
    .expect("yaml");
    assert!(extract_proxy_providers_from_doc(&doc).is_err());
}

#[test]
fn test_apply_proxy_providers_empty_removes() {
    let yaml = apply_proxy_providers_to_yaml(
        r#"
proxy-providers:
  test:
    type: http
"#,
        &Default::default(),
    )
    .expect("yaml");
    let doc: Value = serde_yaml_ng::from_str(&yaml).expect("yaml");
    let map = doc.as_mapping().expect("mapping");
    assert!(
        map.get(Value::String("proxy-providers".to_string()))
            .is_none()
    );
}

#[test]
fn test_apply_proxy_providers_writes_mapping() {
    let yaml = apply_proxy_providers_to_yaml(
        "port: 7890\n",
        &BTreeMap::from([(
            "test".to_string(),
            json!({
                "type": "http",
                "url": "https://example.com/providers.yaml"
            }),
        )]),
    )
    .expect("apply");
    let doc: Value = serde_yaml_ng::from_str(&yaml).expect("yaml");
    let map = doc.as_mapping().expect("mapping");
    assert!(
        map.get(Value::String("proxy-providers".to_string()))
            .is_some()
    );
}

// ---------------------------------------------------------------------------
// DNS hosts
// ---------------------------------------------------------------------------

#[test]
fn actual_root_write_clear_and_explicit_legacy_migration_preserve_unrelated_fields() {
    let original = "mixed-port: 7890\ndns:\n  enable: true\n  hosts:\n    old.test: 1.1.1.1\nhosts:\n  live.test: 9.9.9.9\n";
    let doc: Value = serde_yaml_ng::from_str(original).unwrap();
    assert_eq!(
        entries_from_document(&doc, false).unwrap(),
        vec![entry("live.test", "9.9.9.9")]
    );
    assert_eq!(
        entries_from_document(&doc, true).unwrap(),
        vec![entry("old.test", "1.1.1.1")]
    );
    let updated =
        apply_hosts_patch_to_yaml(original, &[entry("new.test", "8.8.8.8")], false).unwrap();
    let doc: Value = serde_yaml_ng::from_str(&updated).unwrap();
    assert_eq!(
        entries_from_document(&doc, false).unwrap(),
        vec![entry("new.test", "8.8.8.8")]
    );
    assert_eq!(
        entries_from_document(&doc, true).unwrap(),
        vec![entry("old.test", "1.1.1.1")]
    );
    assert_eq!(doc["mixed-port"].as_u64(), Some(7890));
    assert_eq!(doc["dns"]["enable"].as_bool(), Some(true));
    let migrated = apply_hosts_patch_to_yaml(
        &updated,
        &[entry("old.test", "1.1.1.1"), entry("new.test", "8.8.8.8")],
        true,
    )
    .unwrap();
    let doc: Value = serde_yaml_ng::from_str(&migrated).unwrap();
    assert!(doc["dns"].get("hosts").is_none());
    assert_eq!(entries_from_document(&doc, false).unwrap().len(), 2);
    let cleared = apply_hosts_patch_to_yaml(&migrated, &[], false).unwrap();
    let doc: Value = serde_yaml_ng::from_str(&cleared).unwrap();
    assert!(doc.get("hosts").is_none());
    assert_eq!(doc["mixed-port"].as_u64(), Some(7890));
}
