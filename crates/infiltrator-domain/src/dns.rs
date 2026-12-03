//! DNS configuration management for Mihomo / Clash.Meta profiles.
//!
//! Provides typed access to the `dns:` section of a profile, supporting
//! full anti-leak topologies (multi-tier upstreams, domain routing policies,
//! fallback filters, Fake-IP controls, ECS subnet governance, and DNS cache tuning).

use crate::error::{DomainContext, DomainError};
use infiltrator_contract::profile_configuration::DnsConfiguration;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Nameserver isolation tiers in high-assurance DNS topology.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NameserverTier {
    /// Tier 1: Bootstrap DNS for resolving DoH/DoT domains & proxy hostnames (must be pure IP).
    Bootstrap,
    /// Tier 2: Direct DNS for domestic and direct-routed requests.
    Direct,
    /// Tier 3: Dedicated DNS for resolving proxy node server endpoints to prevent recursion loops.
    ProxyServer,
    /// Tier 4: Primary remote DNS for proxy and domain routing.
    Remote,
    /// Tier 4 Fallback: Secondary anti-pollution fallback DNS for untrusted networks.
    Fallback,
}

/// Upstream protocol format recognized by the DNS engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DnsUpstreamProtocol {
    Udp,
    Tcp,
    DoH,
    DoH3,
    DoT,
    DoQ,
    DnsCrypt,
    Unknown,
}

/// A parsed DNS upstream configuration endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedUpstream {
    pub raw: String,
    pub protocol: DnsUpstreamProtocol,
    pub host: String,
    pub port: u16,
    pub path: Option<String>,
    pub outbound_tag: Option<String>,
    pub params: BTreeMap<String, String>,
}

/// Parse a raw DNS upstream string into structured metadata.
///
/// Supports:
/// - `8.8.8.8` / `8.8.8.8:53` -> UDP
/// - `udp://1.1.1.1:53#DIRECT` -> UDP with tag
/// - `tcp://8.8.8.8:53` -> TCP
/// - `tls://1.1.1.1:853#DNS` -> DoT (RFC 7858)
/// - `https://dns.google/dns-query#Proxy` -> DoH (RFC 8484)
/// - `https://cloudflare-dns.com/dns-query?h3=true#Proxy` -> DoH3
/// - `quic://dns.adguard.com:853#Proxy` -> DoQ (RFC 9250)
/// - `sdns://...` -> DNSCrypt
pub fn parse_upstream_uri(server: &str) -> Result<ParsedUpstream, DomainError> {
    let trimmed = server.trim();
    if trimmed.is_empty() {
        return Err(DomainError::invalid(
            "upstream server address cannot be empty",
        ));
    }

    // Split outbound tag anchor `#...`
    let (body, outbound_tag) = match trimmed.split_once('#') {
        Some((b, tag)) => (b.trim(), Some(tag.trim().to_string())),
        None => (trimmed, None),
    };

    // DNSCrypt Stamp
    if body.starts_with("sdns://") {
        return Ok(ParsedUpstream {
            raw: trimmed.to_string(),
            protocol: DnsUpstreamProtocol::DnsCrypt,
            host: body.to_string(),
            port: 443,
            path: None,
            outbound_tag,
            params: BTreeMap::new(),
        });
    }

    let (scheme, rest) = if let Some((s, r)) = body.split_once("://") {
        (s.to_ascii_lowercase(), r)
    } else {
        ("udp".to_string(), body)
    };

    let (host_port_path, query_str) = match rest.split_once('?') {
        Some((hp, q)) => (hp, Some(q)),
        None => (rest, None),
    };

    let mut params = BTreeMap::new();
    if let Some(qs) = query_str {
        for pair in qs.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                params.insert(k.trim().to_string(), v.trim().to_string());
            } else if !pair.trim().is_empty() {
                params.insert(pair.trim().to_string(), "true".to_string());
            }
        }
    }

    let (host_port, path) = match host_port_path.split_once('/') {
        Some((hp, p)) => (hp, Some(format!("/{}", p))),
        None => (host_port_path, None),
    };

    // Parse host and port (handling IPv6 `[::1]:53` or `[::1]`)
    let (host, port) = parse_host_port(host_port, &scheme)?;

    let protocol = match scheme.as_str() {
        "udp" => DnsUpstreamProtocol::Udp,
        "tcp" => DnsUpstreamProtocol::Tcp,
        "tls" | "dot" => DnsUpstreamProtocol::DoT,
        "quic" | "doq" => DnsUpstreamProtocol::DoQ,
        "https" | "doh" => {
            if params.get("h3").map(|v| v == "true").unwrap_or(false) {
                DnsUpstreamProtocol::DoH3
            } else {
                DnsUpstreamProtocol::DoH
            }
        }
        _ => DnsUpstreamProtocol::Unknown,
    };

    Ok(ParsedUpstream {
        raw: trimmed.to_string(),
        protocol,
        host,
        port,
        path,
        outbound_tag,
        params,
    })
}

fn parse_host_port(hp: &str, scheme: &str) -> Result<(String, u16), DomainError> {
    if hp.starts_with('[') {
        // IPv6 bracket notation
        if let Some(closing) = hp.find(']') {
            let host = hp[1..closing].to_string();
            let remainder = &hp[closing + 1..];
            let port = if let Some(port_str) = remainder.strip_prefix(':') {
                port_str.parse::<u16>().map_err(|_| {
                    DomainError::invalid(format!("invalid port in upstream: {}", remainder))
                })?
            } else {
                default_port_for_scheme(scheme)
            };
            return Ok((host, port));
        } else {
            return Err(DomainError::invalid(format!(
                "unclosed IPv6 bracket in upstream: {hp}"
            )));
        }
    }

    if let Some((h, p_str)) = hp.rsplit_once(':') {
        // Check if `h` is an IPv6 without brackets (multiple colons)
        if h.contains(':') {
            // Raw IPv6 address without port
            let port = default_port_for_scheme(scheme);
            return Ok((hp.to_string(), port));
        }
        let port = p_str
            .parse::<u16>()
            .map_err(|_| DomainError::invalid(format!("invalid port in upstream: {}", p_str)))?;
        Ok((h.to_string(), port))
    } else {
        let port = default_port_for_scheme(scheme);
        Ok((hp.to_string(), port))
    }
}

fn default_port_for_scheme(scheme: &str) -> u16 {
    match scheme {
        "tls" | "dot" | "quic" | "doq" => 853,
        "https" | "doh" => 443,
        _ => 53,
    }
}

/// Checks whether a server specification is a pure IP address (not a domain name).
/// Used for Tier-1 `default-nameserver` to guarantee no circular dependencies.
pub fn is_pure_ip_server(server: &str) -> bool {
    let parsed = match parse_upstream_uri(server) {
        Ok(p) => p,
        Err(_) => return false,
    };
    parsed.host.parse::<IpAddr>().is_ok()
}

/// Sanitizes and validates an EDNS Client Subnet CIDR string.
///
/// Converts host addresses to network prefix (e.g. `101.10.20.30/24` -> `101.10.20.0/24`).
pub fn sanitize_ecs_subnet(cidr: &str) -> Result<String, DomainError> {
    let parts: Vec<&str> = cidr.trim().split('/').collect();
    if parts.len() != 2 {
        return Err(DomainError::invalid(format!(
            "invalid EDNS client subnet format (expected IP/prefix): {cidr}"
        )));
    }

    let ip_str = parts[0].trim();
    let prefix_len: u8 = parts[1]
        .trim()
        .parse()
        .map_err(|_| DomainError::invalid(format!("invalid subnet prefix length: {}", parts[1])))?;

    if let Ok(ipv4) = ip_str.parse::<Ipv4Addr>() {
        if prefix_len > 32 {
            return Err(DomainError::invalid(format!(
                "IPv4 subnet prefix cannot exceed /32: {prefix_len}"
            )));
        }
        let ip_num = u32::from(ipv4);
        let mask = if prefix_len == 0 {
            0
        } else {
            !((1u32 << (32 - prefix_len)) - 1)
        };
        let sanitized = Ipv4Addr::from(ip_num & mask);
        Ok(format!("{}/{}", sanitized, prefix_len))
    } else if let Ok(ipv6) = ip_str.parse::<Ipv6Addr>() {
        if prefix_len > 128 {
            return Err(DomainError::invalid(format!(
                "IPv6 subnet prefix cannot exceed /128: {prefix_len}"
            )));
        }
        let ip_num = u128::from(ipv6);
        let mask = if prefix_len == 0 {
            0
        } else {
            !((1u128 << (128 - prefix_len)) - 1)
        };
        let sanitized = Ipv6Addr::from(ip_num & mask);
        Ok(format!("{}/{}", sanitized, prefix_len))
    } else {
        Err(DomainError::invalid(format!(
            "invalid IP address in EDNS client subnet: {ip_str}"
        )))
    }
}

/// Comprehensive DNS topology auditor and validator.
pub fn validate_dns_config(config: &DnsConfiguration) -> Result<(), DomainError> {
    if let Some(l) = config.listen.as_ref()
        && l.trim().is_empty()
    {
        return Err(DomainError::invalid("listen cannot be empty"));
    }
    if let Some(f) = config.fake_ip_range.as_ref() {
        if f.trim().is_empty() {
            return Err(DomainError::invalid("fake-ip-range cannot be empty"));
        }
        // Validate CIDR format
        if let Err(e) = sanitize_ecs_subnet(f) {
            return Err(DomainError::invalid(format!(
                "invalid fake-ip-range CIDR: {e}"
            )));
        }
    }
    if let Some(e) = config.edns_client_subnet.as_ref() {
        if e.trim().is_empty() {
            return Err(DomainError::invalid("edns-client-subnet cannot be empty"));
        }
        sanitize_ecs_subnet(e).domain_context("validate edns-client-subnet")?;
    }
    if let Some(mode) = config.enhanced_mode.as_ref() {
        let lower = mode.trim().to_ascii_lowercase();
        if lower != "fake-ip" && lower != "redir-host" {
            return Err(DomainError::invalid(format!(
                "unsupported dns enhanced-mode: {mode}"
            )));
        }
    }
    if let Some(mode) = config.fake_ip_filter_mode.as_ref() {
        let lower = mode.trim().to_ascii_lowercase();
        if lower != "whitelist" && lower != "blacklist" && lower != "rule" {
            return Err(DomainError::invalid(format!(
                "unsupported fake-ip-filter-mode: {mode}"
            )));
        }
    }
    if let Some(algo) = config.cache_algorithm.as_ref() {
        let lower = algo.trim().to_ascii_lowercase();
        if lower != "lru" && lower != "arc" {
            return Err(DomainError::invalid(format!(
                "unsupported cache-algorithm: {algo}"
            )));
        }
    }
    if let Some(policy) = config.ecs_override_policy.as_ref() {
        let lower = policy.trim().to_ascii_lowercase();
        if lower != "strip" && lower != "pass" && lower != "custom" {
            return Err(DomainError::invalid(format!(
                "unsupported ecs-override-policy: {policy}"
            )));
        }
    }

    // Validate Tier-1 Bootstrap Nameservers (MUST be pure IP)
    validate_bootstrap_server_list(config.default_nameserver.as_ref())?;

    // Validate other nameserver tiers
    validate_server_list(config.nameserver.as_ref(), "nameserver")?;
    validate_server_list(config.fallback.as_ref(), "fallback")?;
    validate_server_list(
        config.proxy_server_nameserver.as_ref(),
        "proxy-server-nameserver",
    )?;
    validate_server_list(config.direct_nameserver.as_ref(), "direct-nameserver")?;

    if let Some(policy) = config.nameserver_policy.as_ref() {
        for (k, v) in policy {
            if k.trim().is_empty() {
                return Err(DomainError::invalid(
                    "nameserver-policy contains empty domain key",
                ));
            }
            match v {
                serde_json::Value::String(s) => {
                    if s.trim().is_empty() {
                        return Err(DomainError::invalid(format!(
                            "nameserver-policy for '{k}' has empty server"
                        )));
                    }
                    parse_upstream_uri(s).map_err(|e| {
                        DomainError::invalid(format!(
                            "nameserver-policy for '{k}' invalid URI: {e}"
                        ))
                    })?;
                }
                serde_json::Value::Array(arr) => {
                    if arr.is_empty() {
                        return Err(DomainError::invalid(format!(
                            "nameserver-policy for '{k}' has empty server list"
                        )));
                    }
                    for item in arr {
                        if let Some(s) = item.as_str() {
                            if s.trim().is_empty() {
                                return Err(DomainError::invalid(format!(
                                    "nameserver-policy for '{k}' contains empty server entry"
                                )));
                            }
                            parse_upstream_uri(s).map_err(|e| {
                                DomainError::invalid(format!(
                                    "nameserver-policy for '{k}' invalid URI: {e}"
                                ))
                            })?;
                        } else {
                            return Err(DomainError::invalid(format!(
                                "nameserver-policy for '{k}' contains non-string entry"
                            )));
                        }
                    }
                }
                _ => {
                    return Err(DomainError::invalid(format!(
                        "nameserver-policy for '{k}' has invalid value type"
                    )));
                }
            }
        }
    }

    if let Some(ff) = config.fallback_filter.as_ref() {
        if let Some(ref code) = ff.geoip_code
            && code.trim().is_empty()
        {
            return Err(DomainError::invalid(
                "fallback-filter geoip-code cannot be empty",
            ));
        }
        if let Some(ref ipcidr) = ff.ipcidr {
            for entry in ipcidr {
                if entry.trim().is_empty() {
                    return Err(DomainError::invalid(
                        "fallback-filter ipcidr contains empty entry",
                    ));
                }
                sanitize_ecs_subnet(entry).map_err(|e| {
                    DomainError::invalid(format!("fallback-filter ipcidr entry invalid: {e}"))
                })?;
            }
        }
        if let Some(ref domain) = ff.domain {
            ensure_all_non_empty(Some(domain), "fallback-filter domain")?;
        }
        if let Some(ref domain_suffix) = ff.domain_suffix {
            ensure_all_non_empty(Some(domain_suffix), "fallback-filter domain-suffix")?;
        }
        if let Some(ref geosite) = ff.geosite {
            ensure_all_non_empty(Some(geosite), "fallback-filter geosite")?;
        }
    }

    ensure_all_non_empty(config.fake_ip_filter.as_ref(), "fake-ip-filter")?;
    ensure_all_non_empty(config.bogus_nxdomain.as_ref(), "bogus-nxdomain")?;

    if let Some(min) = config.min_ttl
        && let Some(max) = config.max_ttl
        && min > max
    {
        return Err(DomainError::invalid(format!(
            "min-ttl ({}) cannot exceed max-ttl ({})",
            min, max
        )));
    }
    Ok(())
}

fn ensure_all_non_empty(entries: Option<&Vec<String>>, name: &str) -> Result<(), DomainError> {
    if let Some(list) = entries {
        for entry in list {
            if entry.trim().is_empty() {
                return Err(DomainError::invalid(format!("{name} contains empty entry")));
            }
        }
    }
    Ok(())
}

fn validate_server_list(list: Option<&Vec<String>>, name: &str) -> Result<(), DomainError> {
    if let Some(servers) = list {
        for server in servers {
            if server.trim().is_empty() {
                return Err(DomainError::invalid(format!(
                    "{} contains empty server entry",
                    name
                )));
            }
            parse_upstream_uri(server).map_err(|e| {
                DomainError::invalid(format!("{} invalid entry '{}': {}", name, server, e))
            })?;
        }
    }
    Ok(())
}

fn validate_bootstrap_server_list(list: Option<&Vec<String>>) -> Result<(), DomainError> {
    if let Some(servers) = list {
        for server in servers {
            if server.trim().is_empty() {
                return Err(DomainError::invalid(
                    "default-nameserver contains empty server entry",
                ));
            }
            if !is_pure_ip_server(server) {
                return Err(DomainError::invalid(format!(
                    "default-nameserver '{}' must be a pure IP address to prevent bootstrap loops",
                    server
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "dns_test.rs"]
mod tests;
