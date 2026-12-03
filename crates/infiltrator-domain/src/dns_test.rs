use super::*;
use crate::dns_topology::validate_dns_topology;
use infiltrator_contract::profile_configuration::{DnsPatch, FallbackFilter};
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn test_validate_rejects_empty_nameserver() {
    let config = DnsConfiguration {
        nameserver: Some(vec!["".to_string()]),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());
}

#[test]
fn test_apply_patch_full() {
    let mut config = DnsConfiguration::default();
    let mut policy = BTreeMap::new();
    policy.insert(
        "geosite:cn,private".to_string(),
        json!(["223.5.5.5", "119.29.29.29"]),
    );
    policy.insert(
        "geosite:geolocation-!cn".to_string(),
        json!("https://dns.cloudflare.com/dns-query"),
    );

    let patch = DnsPatch {
        enable: Some(true),
        ipv6: Some(true),
        listen: Some("0.0.0.0:53".to_string()),
        default_nameserver: Some(vec!["223.5.5.5".to_string()]),
        nameserver: Some(vec!["8.8.8.8".to_string()]),
        fallback: Some(vec!["1.1.1.1".to_string()]),
        fallback_filter: Some(FallbackFilter {
            geoip: Some(true),
            geoip_code: Some("CN".to_string()),
            ipcidr: Some(vec!["240.0.0.0/4".to_string()]),
            domain: Some(vec!["+.google.com".to_string()]),
            domain_suffix: Some(vec!["google.com".to_string()]),
            geosite: Some(vec!["cn".to_string()]),
        }),
        fallback_filter_partial: None,
        enhanced_mode: Some("fake-ip".to_string()),
        fake_ip_range: Some("198.18.0.1/16".to_string()),
        clear_fake_ip_range: false,
        fake_ip_filter: Some(vec!["*.lan".to_string()]),
        fake_ip_filter_mode: Some("blacklist".to_string()),
        use_hosts: Some(true),
        use_system_hosts: Some(false),
        respect_rules: Some(true),
        proxy_server_nameserver: Some(vec!["https://223.5.5.5/dns-query".to_string()]),
        direct_nameserver: Some(vec!["https://119.29.29.29/dns-query".to_string()]),
        nameserver_policy: Some(policy.clone()),
        cache: Some(true),
        prefer_h3: Some(true),
        edns_client_subnet: Some("101.0.0.0/24".to_string()),
        cache_algorithm: Some("arc".to_string()),
        max_ttl: Some(7200),
        min_ttl: Some(120),
        search_domains: Some(vec!["home.lan".to_string()]),
        ecs_override_policy: Some("strip".to_string()),
        bogus_nxdomain: Some(vec!["243.185.187.39".to_string()]),
        store_fake_ip: Some(true),
        clear_enhanced_mode: false,
    };

    config.apply_patch(patch);
    validate_dns_config(&config).expect("valid full config");

    assert_eq!(config.enable, Some(true));
    assert_eq!(config.ipv6, Some(true));
    assert_eq!(config.listen, Some("0.0.0.0:53".to_string()));
    assert_eq!(
        config.default_nameserver,
        Some(vec!["223.5.5.5".to_string()])
    );
    assert_eq!(config.nameserver, Some(vec!["8.8.8.8".to_string()]));
    assert_eq!(config.fallback, Some(vec!["1.1.1.1".to_string()]));
    assert_eq!(config.enhanced_mode, Some("fake-ip".to_string()));
    assert_eq!(config.fake_ip_range, Some("198.18.0.1/16".to_string()));
    assert_eq!(config.fake_ip_filter_mode, Some("blacklist".to_string()));
    assert_eq!(config.use_hosts, Some(true));
    assert_eq!(config.use_system_hosts, Some(false));
    assert_eq!(config.respect_rules, Some(true));
    assert_eq!(
        config.proxy_server_nameserver,
        Some(vec!["https://223.5.5.5/dns-query".to_string()])
    );
    assert_eq!(
        config.direct_nameserver,
        Some(vec!["https://119.29.29.29/dns-query".to_string()])
    );
    assert_eq!(config.nameserver_policy, Some(policy));
    assert_eq!(config.cache, Some(true));
    assert_eq!(config.prefer_h3, Some(true));
    assert_eq!(config.edns_client_subnet, Some("101.0.0.0/24".to_string()));
    assert_eq!(config.cache_algorithm, Some("arc".to_string()));
    assert_eq!(config.max_ttl, Some(7200));
    assert_eq!(config.min_ttl, Some(120));
    assert_eq!(config.ecs_override_policy.as_deref(), Some("strip"));
    assert_eq!(config.store_fake_ip, Some(true));

    let filter = config.fallback_filter.as_ref().unwrap();
    assert_eq!(filter.geoip, Some(true));
    assert_eq!(filter.geoip_code, Some("CN".to_string()));
    assert_eq!(filter.geosite, Some(vec!["cn".to_string()]));
    assert_eq!(filter.domain_suffix, Some(vec!["google.com".to_string()]));
}

#[test]
fn test_apply_partial_patch_preserves_existing() {
    let mut config = DnsConfiguration {
        enable: Some(true),
        nameserver: Some(vec!["8.8.8.8".to_string()]),
        listen: Some("127.0.0.1:53".to_string()),
        prefer_h3: Some(true),
        direct_nameserver: Some(vec!["223.5.5.5".to_string()]),
        ..DnsConfiguration::default()
    };

    let patch = DnsPatch {
        enable: Some(false),
        prefer_h3: Some(false),
        ..DnsPatch::default()
    };

    config.apply_patch(patch);

    assert_eq!(config.enable, Some(false));
    assert_eq!(config.prefer_h3, Some(false));
    assert_eq!(config.nameserver, Some(vec!["8.8.8.8".to_string()]));
    assert_eq!(config.listen, Some("127.0.0.1:53".to_string()));
    assert_eq!(
        config.direct_nameserver,
        Some(vec!["223.5.5.5".to_string()])
    );
}

#[test]
fn test_pure_ip_bootstrap_nameserver_enforcement() {
    // Valid pure IPs
    assert!(is_pure_ip_server("223.5.5.5"));
    assert!(is_pure_ip_server("119.29.29.29:53"));
    assert!(is_pure_ip_server("udp://1.1.1.1:53"));
    assert!(is_pure_ip_server("2400:3200::1"));
    assert!(is_pure_ip_server("[2400:3200::1]:53"));

    // Invalid non-IP domain bootstrap
    assert!(!is_pure_ip_server("dns.alidns.com"));
    assert!(!is_pure_ip_server("https://dns.google/dns-query"));
    assert!(!is_pure_ip_server("tls://1dot1dot1dot1.cloudflare-dns.com"));

    // Validation fails if default-nameserver contains domain
    let config = DnsConfiguration {
        default_nameserver: Some(vec!["https://dns.google/dns-query".to_string()]),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());
}

#[test]
fn test_parse_upstream_uri_protocols() {
    // UDP
    let u1 = parse_upstream_uri("1.1.1.1").expect("udp");
    assert_eq!(u1.protocol, DnsUpstreamProtocol::Udp);
    assert_eq!(u1.host, "1.1.1.1");
    assert_eq!(u1.port, 53);

    // TCP with port and tag
    let u2 = parse_upstream_uri("tcp://8.8.8.8:5353#DIRECT").expect("tcp");
    assert_eq!(u2.protocol, DnsUpstreamProtocol::Tcp);
    assert_eq!(u2.host, "8.8.8.8");
    assert_eq!(u2.port, 5353);
    assert_eq!(u2.outbound_tag.as_deref(), Some("DIRECT"));

    // DoT
    let u3 = parse_upstream_uri("tls://1.1.1.1:853#DNS").expect("dot");
    assert_eq!(u3.protocol, DnsUpstreamProtocol::DoT);
    assert_eq!(u3.host, "1.1.1.1");
    assert_eq!(u3.port, 853);
    assert_eq!(u3.outbound_tag.as_deref(), Some("DNS"));

    // DoH
    let u4 = parse_upstream_uri("https://dns.google/dns-query#Proxy").expect("doh");
    assert_eq!(u4.protocol, DnsUpstreamProtocol::DoH);
    assert_eq!(u4.host, "dns.google");
    assert_eq!(u4.port, 443);
    assert_eq!(u4.path.as_deref(), Some("/dns-query"));
    assert_eq!(u4.outbound_tag.as_deref(), Some("Proxy"));

    // DoH3 with query param
    let u5 =
        parse_upstream_uri("https://cloudflare-dns.com/dns-query?h3=true#Proxy").expect("doh3");
    assert_eq!(u5.protocol, DnsUpstreamProtocol::DoH3);
    assert_eq!(u5.host, "cloudflare-dns.com");
    assert_eq!(u5.port, 443);
    assert_eq!(u5.params.get("h3").map(|s| s.as_str()), Some("true"));

    // DoQ (RFC 9250)
    let u6 = parse_upstream_uri("quic://dns.adguard.com:853#Proxy").expect("doq");
    assert_eq!(u6.protocol, DnsUpstreamProtocol::DoQ);
    assert_eq!(u6.host, "dns.adguard.com");
    assert_eq!(u6.port, 853);

    // DNSCrypt
    let u7 = parse_upstream_uri("sdns://AQMAAAAAAAAADDk0LjE0MC4xNC4xNA").expect("dnscrypt");
    assert_eq!(u7.protocol, DnsUpstreamProtocol::DnsCrypt);
}

#[test]
fn test_sanitize_ecs_subnet() {
    // IPv4 host to network sanitization
    assert_eq!(
        sanitize_ecs_subnet("101.10.20.30/24").unwrap(),
        "101.10.20.0/24"
    );
    assert_eq!(sanitize_ecs_subnet("1.2.3.4/32").unwrap(), "1.2.3.4/32");
    assert_eq!(sanitize_ecs_subnet("0.0.0.0/0").unwrap(), "0.0.0.0/0");

    // IPv6 host to network sanitization
    assert_eq!(
        sanitize_ecs_subnet("2400:3200:100:234::1/56").unwrap(),
        "2400:3200:100:200::/56"
    );

    // Invalid subnet formats
    assert!(sanitize_ecs_subnet("101.10.20.30/33").is_err());
    assert!(sanitize_ecs_subnet("invalid/24").is_err());
    assert!(sanitize_ecs_subnet("101.10.20.30").is_err());
}

#[test]
fn test_topology_diagnostics() {
    // Config with missing bootstrap
    let config = DnsConfiguration {
        enable: Some(true),
        nameserver: Some(vec!["https://dns.google/dns-query".to_string()]),
        enhanced_mode: Some("fake-ip".to_string()),
        fallback_filter: Some(FallbackFilter {
            geoip: Some(true),
            ..FallbackFilter::default()
        }),
        edns_client_subnet: Some("101.0.0.0/24".to_string()),
        ..DnsConfiguration::default()
    };

    let diags = validate_dns_topology(&config);
    let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();

    assert!(codes.contains(&"BOOTSTRAP_DNS_MISSING"));
    assert!(codes.contains(&"FALLBACK_FILTER_WITHOUT_FALLBACK"));
    assert!(codes.contains(&"ECS_PRIVACY_LEAK_RISK"));
    assert!(codes.contains(&"FAKE_IP_PERSISTENCE_DISABLED"));
}

#[test]
fn test_validate_dns_config_all_errors() {
    // Empty listen
    let config = DnsConfiguration {
        listen: Some(" ".to_string()),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());

    // Invalid enhanced_mode
    let config = DnsConfiguration {
        enhanced_mode: Some("vpn".to_string()),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());

    // Empty fake_ip_range
    let config = DnsConfiguration {
        fake_ip_range: Some("".to_string()),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());

    // Invalid fake_ip_filter_mode
    let config = DnsConfiguration {
        fake_ip_filter_mode: Some("grey".to_string()),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());

    // Invalid cache_algorithm
    let config = DnsConfiguration {
        cache_algorithm: Some("lfu".to_string()),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());

    // Empty edns_client_subnet
    let config = DnsConfiguration {
        edns_client_subnet: Some("   ".to_string()),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());

    // min_ttl > max_ttl
    let config = DnsConfiguration {
        min_ttl: Some(300),
        max_ttl: Some(60),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());

    // Empty entry in default_nameserver
    let config = DnsConfiguration {
        default_nameserver: Some(vec!["1.1.1.1".to_string(), " ".to_string()]),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());

    // Empty entry in proxy_server_nameserver
    let config = DnsConfiguration {
        proxy_server_nameserver: Some(vec!["".to_string()]),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());

    // Empty entry in direct_nameserver
    let config = DnsConfiguration {
        direct_nameserver: Some(vec![" ".to_string()]),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());

    // Empty entry in fake_ip_filter
    let config = DnsConfiguration {
        fake_ip_filter: Some(vec!["".to_string()]),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());

    // Invalid nameserver-policy empty key
    let mut policy = BTreeMap::new();
    policy.insert("".to_string(), json!("8.8.8.8"));
    let config = DnsConfiguration {
        nameserver_policy: Some(policy),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());

    // Invalid nameserver-policy empty string target
    let mut policy = BTreeMap::new();
    policy.insert("geosite:cn".to_string(), json!("  "));
    let config = DnsConfiguration {
        nameserver_policy: Some(policy),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());

    // Invalid nameserver-policy empty array target
    let mut policy = BTreeMap::new();
    policy.insert("geosite:cn".to_string(), json!([]));
    let config = DnsConfiguration {
        nameserver_policy: Some(policy),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());

    // Invalid nameserver-policy array with empty entry
    let mut policy = BTreeMap::new();
    policy.insert("geosite:cn".to_string(), json!(["223.5.5.5", ""]));
    let config = DnsConfiguration {
        nameserver_policy: Some(policy),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());

    // Invalid nameserver-policy null target
    let mut policy = BTreeMap::new();
    policy.insert("geosite:cn".to_string(), json!(null));
    let config = DnsConfiguration {
        nameserver_policy: Some(policy),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());

    // Invalid nameserver-policy numeric target
    let mut policy = BTreeMap::new();
    policy.insert("geosite:cn".to_string(), json!(1234));
    let config = DnsConfiguration {
        nameserver_policy: Some(policy),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());

    // Fallback filter empty geoip-code
    let config = DnsConfiguration {
        fallback_filter: Some(FallbackFilter {
            geoip_code: Some("  ".to_string()),
            ..FallbackFilter::default()
        }),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());

    // Fallback filter empty geosite entry
    let config = DnsConfiguration {
        fallback_filter: Some(FallbackFilter {
            geosite: Some(vec!["".to_string()]),
            ..FallbackFilter::default()
        }),
        ..DnsConfiguration::default()
    };
    assert!(validate_dns_config(&config).is_err());
}

#[test]
fn test_payload_config_conversions() {
    let config = DnsConfiguration {
        enable: Some(true),
        prefer_h3: Some(true),
        cache_algorithm: Some("arc".to_string()),
        ..DnsConfiguration::default()
    };
    let payload: DnsPatch = config.clone().into();
    assert_eq!(payload.enable, Some(true));
    assert_eq!(payload.prefer_h3, Some(true));
    assert_eq!(payload.cache_algorithm, Some("arc".to_string()));

    let converted_back: DnsConfiguration = payload.into();
    assert_eq!(converted_back, config);
}

#[test]
fn test_filter_mode_accepts_rule_host_value() {
    let config = DnsConfiguration {
        fake_ip_filter_mode: Some("rule".to_string()),
        ..DnsConfiguration::default()
    };
    validate_dns_config(&config).expect("rule filter mode is a supported host value");
}
