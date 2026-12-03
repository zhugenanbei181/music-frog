//! Canonical typed DTOs for profile configuration sections.
//!
//! This module is the single owner of the serializable section shapes shared
//! by commands, ports, application services, and engine adapters. Domain
//! modules may temporarily re-export these names while their YAML algorithms
//! migrate to the engine adapters.

use crate::tun::{TunDnsMode, TunDnsModeUpdate, TunStackUpdate};
use lurker_core_contract::profile_document_identity::ProfileDocumentIdentity;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One profile's `rule-providers` mapping, preserving each provider's raw
/// JSON members for lossless JSON-editor round trips.
pub type RuleProviderSection = BTreeMap<String, serde_json::Value>;

/// One profile's `proxy-providers` mapping, preserving each provider's raw
/// JSON members for lossless JSON-editor round trips.
pub type ProxyProviderSection = BTreeMap<String, serde_json::Value>;

/// A fully decoded configuration update bound to the document revision that
/// supplied its editor buffer. Adapters still validate the engine-specific
/// schema before producing bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileConfigurationRequest {
    pub identity: ProfileDocumentIdentity,
    pub update: ProfileConfigurationUpdate,
}

/// Typed sections accepted by the profile configuration codec seam.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProfileConfigurationUpdate {
    FakeIp(FakeIpPatch),
    Tun(TunProfilePatch),
    RuleProviders(RuleProviderSection),
    ProxyProviders(ProxyProviderSection),
    Sniffer(SnifferConfiguration),
}

/// Contract DTO for the `dns:` profile section.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct DnsConfiguration {
    pub enable: Option<bool>,
    pub listen: Option<String>,
    pub ipv6: Option<bool>,
    pub default_nameserver: Option<Vec<String>>,
    pub enhanced_mode: Option<String>,
    pub fake_ip_range: Option<String>,
    pub fake_ip_filter: Option<Vec<String>>,
    pub fake_ip_filter_mode: Option<String>,
    pub store_fake_ip: Option<bool>,
    pub nameserver: Option<Vec<String>>,
    pub fallback: Option<Vec<String>>,
    pub proxy_server_nameserver: Option<Vec<String>>,
    pub direct_nameserver: Option<Vec<String>>,
    pub nameserver_policy: Option<BTreeMap<String, serde_json::Value>>,
    pub fallback_filter: Option<FallbackFilter>,
    pub prefer_h3: Option<bool>,
    pub respect_rules: Option<bool>,
    pub use_system_hosts: Option<bool>,
    pub use_hosts: Option<bool>,
    pub cache: Option<bool>,
    pub edns_client_subnet: Option<String>,
    pub cache_algorithm: Option<String>,
    pub max_ttl: Option<u32>,
    pub min_ttl: Option<u32>,
    pub search_domains: Option<Vec<String>>,
    pub ecs_override_policy: Option<String>,
    pub bogus_nxdomain: Option<Vec<String>>,
}

/// Contract DTO for `dns.fallback-filter`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct FallbackFilter {
    pub geoip: Option<bool>,
    pub geoip_code: Option<String>,
    pub ipcidr: Option<Vec<String>>,
    pub domain: Option<Vec<String>>,
    pub domain_suffix: Option<Vec<String>>,
    pub geosite: Option<Vec<String>>,
}

/// Partial `fallback-filter` merge used by the DNS workbench form: only the
/// fields the workbench edits are present, so unedited subfields
/// (`domain`/`domain-suffix`/`geosite`) keep their configured value instead of
/// being erased by a full-list save.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct FallbackFilterPatch {
    pub geoip: Option<bool>,
    pub geoip_code: Option<String>,
    pub ipcidr: Option<Vec<String>>,
}

/// Merge patch for the `dns:` profile section.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct DnsPatch {
    pub enable: Option<bool>,
    pub listen: Option<String>,
    pub ipv6: Option<bool>,
    pub default_nameserver: Option<Vec<String>>,
    pub enhanced_mode: Option<String>,
    /// Clear the `enhanced-mode` key (the workbench `Unmapped` mode). A plain
    /// `enhanced_mode: None` patch cannot express "remove the key" because the
    /// patch is a merge, so this explicit flag carries the intent.
    #[serde(default)]
    pub clear_enhanced_mode: bool,
    pub fake_ip_range: Option<String>,
    /// Clear the `fake-ip-range` key (the workbench form field was emptied).
    /// Mirrors `clear_enhanced_mode`: a merge patch cannot express deletion
    /// with `None` alone.
    #[serde(default)]
    pub clear_fake_ip_range: bool,
    pub fake_ip_filter: Option<Vec<String>>,
    pub fake_ip_filter_mode: Option<String>,
    pub store_fake_ip: Option<bool>,
    pub nameserver: Option<Vec<String>>,
    pub fallback: Option<Vec<String>>,
    pub proxy_server_nameserver: Option<Vec<String>>,
    pub direct_nameserver: Option<Vec<String>>,
    pub nameserver_policy: Option<BTreeMap<String, serde_json::Value>>,
    pub fallback_filter: Option<FallbackFilter>,
    /// Partial `fallback-filter` merge carrying only the workbench form
    /// fields, so unedited subfields survive the save.
    #[serde(default)]
    pub fallback_filter_partial: Option<FallbackFilterPatch>,
    pub prefer_h3: Option<bool>,
    pub respect_rules: Option<bool>,
    pub use_system_hosts: Option<bool>,
    pub use_hosts: Option<bool>,
    pub cache: Option<bool>,
    pub edns_client_subnet: Option<String>,
    pub cache_algorithm: Option<String>,
    pub max_ttl: Option<u32>,
    pub min_ttl: Option<u32>,
    pub search_domains: Option<Vec<String>>,
    pub ecs_override_policy: Option<String>,
    pub bogus_nxdomain: Option<Vec<String>>,
}

impl From<DnsConfiguration> for DnsPatch {
    fn from(config: DnsConfiguration) -> Self {
        Self {
            enable: config.enable,
            listen: config.listen,
            ipv6: config.ipv6,
            default_nameserver: config.default_nameserver,
            enhanced_mode: config.enhanced_mode,
            clear_enhanced_mode: false,
            fake_ip_range: config.fake_ip_range,
            clear_fake_ip_range: false,
            fake_ip_filter: config.fake_ip_filter,
            fake_ip_filter_mode: config.fake_ip_filter_mode,
            store_fake_ip: config.store_fake_ip,
            nameserver: config.nameserver,
            fallback: config.fallback,
            proxy_server_nameserver: config.proxy_server_nameserver,
            direct_nameserver: config.direct_nameserver,
            nameserver_policy: config.nameserver_policy,
            fallback_filter: config.fallback_filter,
            fallback_filter_partial: None,
            prefer_h3: config.prefer_h3,
            respect_rules: config.respect_rules,
            use_system_hosts: config.use_system_hosts,
            use_hosts: config.use_hosts,
            cache: config.cache,
            edns_client_subnet: config.edns_client_subnet,
            cache_algorithm: config.cache_algorithm,
            max_ttl: config.max_ttl,
            min_ttl: config.min_ttl,
            search_domains: config.search_domains,
            ecs_override_policy: config.ecs_override_policy,
            bogus_nxdomain: config.bogus_nxdomain,
        }
    }
}

impl From<DnsPatch> for DnsConfiguration {
    fn from(patch: DnsPatch) -> Self {
        Self {
            enable: patch.enable,
            listen: patch.listen,
            ipv6: patch.ipv6,
            default_nameserver: patch.default_nameserver,
            enhanced_mode: patch.enhanced_mode,
            fake_ip_range: patch.fake_ip_range,
            fake_ip_filter: patch.fake_ip_filter,
            fake_ip_filter_mode: patch.fake_ip_filter_mode,
            store_fake_ip: patch.store_fake_ip,
            nameserver: patch.nameserver,
            fallback: patch.fallback,
            proxy_server_nameserver: patch.proxy_server_nameserver,
            direct_nameserver: patch.direct_nameserver,
            nameserver_policy: patch.nameserver_policy,
            fallback_filter: patch.fallback_filter,
            prefer_h3: patch.prefer_h3,
            respect_rules: patch.respect_rules,
            use_system_hosts: patch.use_system_hosts,
            use_hosts: patch.use_hosts,
            cache: patch.cache,
            edns_client_subnet: patch.edns_client_subnet,
            cache_algorithm: patch.cache_algorithm,
            max_ttl: patch.max_ttl,
            min_ttl: patch.min_ttl,
            search_domains: patch.search_domains,
            ecs_override_policy: patch.ecs_override_policy,
            bogus_nxdomain: patch.bogus_nxdomain,
        }
    }
}

impl DnsConfiguration {
    pub fn apply_patch(&mut self, patch: DnsPatch) {
        if let Some(value) = patch.enable {
            self.enable = Some(value);
        }
        if let Some(value) = patch.listen {
            self.listen = Some(value);
        }
        if let Some(value) = patch.ipv6 {
            self.ipv6 = Some(value);
        }
        if let Some(value) = patch.default_nameserver {
            self.default_nameserver = Some(value);
        }
        if let Some(value) = patch.enhanced_mode {
            self.enhanced_mode = Some(value);
        }
        if patch.clear_enhanced_mode {
            self.enhanced_mode = None;
        }
        if let Some(value) = patch.fake_ip_range {
            self.fake_ip_range = Some(value);
        }
        if patch.clear_fake_ip_range {
            self.fake_ip_range = None;
        }
        if let Some(value) = patch.fake_ip_filter {
            self.fake_ip_filter = Some(value);
        }
        if let Some(value) = patch.fake_ip_filter_mode {
            self.fake_ip_filter_mode = Some(value);
        }
        if let Some(value) = patch.store_fake_ip {
            self.store_fake_ip = Some(value);
        }
        if let Some(value) = patch.nameserver {
            self.nameserver = Some(value);
        }
        if let Some(value) = patch.fallback {
            self.fallback = Some(value);
        }
        if let Some(value) = patch.proxy_server_nameserver {
            self.proxy_server_nameserver = Some(value);
        }
        if let Some(value) = patch.direct_nameserver {
            self.direct_nameserver = Some(value);
        }
        if let Some(value) = patch.nameserver_policy {
            self.nameserver_policy = Some(value);
        }
        if let Some(value) = patch.fallback_filter {
            self.fallback_filter = Some(value);
        }
        if let Some(partial) = patch.fallback_filter_partial {
            let filter = self
                .fallback_filter
                .get_or_insert_with(FallbackFilter::default);
            if let Some(value) = partial.geoip {
                filter.geoip = Some(value);
            }
            if let Some(value) = partial.geoip_code {
                filter.geoip_code = Some(value);
            }
            if let Some(value) = partial.ipcidr {
                filter.ipcidr = Some(value);
            }
        }
        if let Some(value) = patch.prefer_h3 {
            self.prefer_h3 = Some(value);
        }
        if let Some(value) = patch.respect_rules {
            self.respect_rules = Some(value);
        }
        if let Some(value) = patch.use_system_hosts {
            self.use_system_hosts = Some(value);
        }
        if let Some(value) = patch.use_hosts {
            self.use_hosts = Some(value);
        }
        if let Some(value) = patch.cache {
            self.cache = Some(value);
        }
        if let Some(value) = patch.edns_client_subnet {
            self.edns_client_subnet = Some(value);
        }
        if let Some(value) = patch.cache_algorithm {
            self.cache_algorithm = Some(value);
        }
        if let Some(value) = patch.max_ttl {
            self.max_ttl = Some(value);
        }
        if let Some(value) = patch.min_ttl {
            self.min_ttl = Some(value);
        }
        if let Some(value) = patch.search_domains {
            self.search_domains = Some(value);
        }
        if let Some(value) = patch.ecs_override_policy {
            self.ecs_override_policy = Some(value);
        }
        if let Some(value) = patch.bogus_nxdomain {
            self.bogus_nxdomain = Some(value);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.enable.is_none()
            && self.listen.is_none()
            && self.ipv6.is_none()
            && self.default_nameserver.is_none()
            && self.enhanced_mode.is_none()
            && self.fake_ip_range.is_none()
            && self.fake_ip_filter.is_none()
            && self.fake_ip_filter_mode.is_none()
            && self.store_fake_ip.is_none()
            && self.nameserver.is_none()
            && self.fallback.is_none()
            && self.proxy_server_nameserver.is_none()
            && self.direct_nameserver.is_none()
            && self.nameserver_policy.is_none()
            && self.fallback_filter.is_none()
            && self.prefer_h3.is_none()
            && self.respect_rules.is_none()
            && self.use_system_hosts.is_none()
            && self.use_hosts.is_none()
            && self.cache.is_none()
            && self.edns_client_subnet.is_none()
            && self.cache_algorithm.is_none()
            && self.max_ttl.is_none()
            && self.min_ttl.is_none()
            && self.search_domains.is_none()
            && self.ecs_override_policy.is_none()
            && self.bogus_nxdomain.is_none()
    }
}

/// Contract DTO for the `dns.fake-ip-*` fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct FakeIpConfiguration {
    pub fake_ip_range: Option<String>,
    pub fake_ip_filter: Option<Vec<String>>,
    pub fake_ip_filter_mode: Option<String>,
    pub store_fake_ip: Option<bool>,
    pub ipv6_fake_ip_range: Option<String>,
}

/// Merge patch for the `dns.fake-ip-*` fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct FakeIpPatch {
    pub fake_ip_range: Option<String>,
    pub fake_ip_filter: Option<Vec<String>>,
    pub fake_ip_filter_mode: Option<String>,
    pub store_fake_ip: Option<bool>,
    pub ipv6_fake_ip_range: Option<String>,
}

impl FakeIpConfiguration {
    pub fn apply_patch(&mut self, patch: FakeIpPatch) {
        if let Some(value) = patch.fake_ip_range {
            self.fake_ip_range = Some(value);
        }
        if let Some(value) = patch.fake_ip_filter {
            self.fake_ip_filter = Some(value);
        }
        if let Some(value) = patch.fake_ip_filter_mode {
            self.fake_ip_filter_mode = Some(value);
        }
        if let Some(value) = patch.store_fake_ip {
            self.store_fake_ip = Some(value);
        }
        if let Some(value) = patch.ipv6_fake_ip_range {
            self.ipv6_fake_ip_range = Some(value);
        }
    }
}

/// Contract DTO for the `tun:` profile section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct TunProfileConfiguration {
    pub enable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack: Option<String>,
    pub dns_mode: Option<TunDnsMode>,
    pub dns_hijack: Option<Vec<String>>,
    pub auto_route: Option<bool>,
    pub auto_detect_interface: Option<bool>,
    pub mtu: Option<u32>,
    pub strict_route: Option<bool>,
}

/// Merge patch for the `tun:` profile section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct TunProfilePatch {
    pub enable: Option<bool>,
    pub stack: TunStackUpdate,
    #[serde(default)]
    pub dns_mode: TunDnsModeUpdate,
    pub dns_hijack: Option<Vec<String>>,
    pub auto_route: Option<bool>,
    pub auto_detect_interface: Option<bool>,
    pub mtu: Option<u32>,
    pub strict_route: Option<bool>,
}

impl TunProfileConfiguration {
    pub fn apply_patch(&mut self, patch: TunProfilePatch) {
        if let Some(value) = patch.enable {
            self.enable = Some(value);
        }
        match patch.stack {
            TunStackUpdate::Keep => {}
            TunStackUpdate::Clear => self.stack = None,
            TunStackUpdate::Set(value) => self.stack = Some(value.as_str().to_owned()),
        }
        match patch.dns_mode {
            TunDnsModeUpdate::Keep => {}
            TunDnsModeUpdate::Clear => self.dns_mode = None,
            TunDnsModeUpdate::Set(value) => self.dns_mode = Some(value),
        }
        if let Some(value) = patch.dns_hijack {
            self.dns_hijack = Some(value);
        }
        if let Some(value) = patch.auto_route {
            self.auto_route = Some(value);
        }
        if let Some(value) = patch.auto_detect_interface {
            self.auto_detect_interface = Some(value);
        }
        if let Some(value) = patch.mtu {
            self.mtu = Some(value);
        }
        if let Some(value) = patch.strict_route {
            self.strict_route = Some(value);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.enable.is_none()
            && self.stack.is_none()
            && self.dns_mode.is_none()
            && self.dns_hijack.is_none()
            && self.auto_route.is_none()
            && self.auto_detect_interface.is_none()
            && self.mtu.is_none()
            && self.strict_route.is_none()
    }
}

/// Contract DTO for Mihomo's `sniffer` configuration section.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct SnifferConfiguration {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sniff: Option<BTreeMap<String, serde_json::Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skip_domain: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub force_domain: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port_whitelist: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sniffing: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub force_dns_mapping: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parse_pure_ip: Option<bool>,
}

/// Merge patch for the `sniffer:` profile section.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct SnifferConfigurationPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sniff: Option<BTreeMap<String, serde_json::Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skip_domain: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub force_domain: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port_whitelist: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sniffing: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub force_dns_mapping: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parse_pure_ip: Option<bool>,
}

impl From<SnifferConfiguration> for SnifferConfigurationPatch {
    fn from(config: SnifferConfiguration) -> Self {
        Self {
            enable: config.enable,
            sniff: config.sniff,
            skip_domain: config.skip_domain,
            force_domain: config.force_domain,
            port_whitelist: config.port_whitelist,
            sniffing: config.sniffing,
            force_dns_mapping: config.force_dns_mapping,
            parse_pure_ip: config.parse_pure_ip,
        }
    }
}

impl From<SnifferConfigurationPatch> for SnifferConfiguration {
    fn from(patch: SnifferConfigurationPatch) -> Self {
        Self {
            enable: patch.enable,
            sniff: patch.sniff,
            skip_domain: patch.skip_domain,
            force_domain: patch.force_domain,
            port_whitelist: patch.port_whitelist,
            sniffing: patch.sniffing,
            force_dns_mapping: patch.force_dns_mapping,
            parse_pure_ip: patch.parse_pure_ip,
        }
    }
}

impl SnifferConfiguration {
    pub fn apply_patch(&mut self, patch: SnifferConfigurationPatch) {
        if let Some(value) = patch.enable {
            self.enable = Some(value);
        }
        if let Some(value) = patch.sniff {
            self.sniff = Some(value);
        }
        if let Some(value) = patch.skip_domain {
            self.skip_domain = Some(value);
        }
        if let Some(value) = patch.force_domain {
            self.force_domain = Some(value);
        }
        if let Some(value) = patch.port_whitelist {
            self.port_whitelist = Some(value);
        }
        if let Some(value) = patch.sniffing {
            self.sniffing = Some(value);
        }
        if let Some(value) = patch.force_dns_mapping {
            self.force_dns_mapping = Some(value);
        }
        if let Some(value) = patch.parse_pure_ip {
            self.parse_pure_ip = Some(value);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.enable.is_none()
            && self.sniff.as_ref().is_none_or(|map| map.is_empty())
            && self
                .skip_domain
                .as_ref()
                .is_none_or(|values| values.is_empty())
            && self
                .force_domain
                .as_ref()
                .is_none_or(|values| values.is_empty())
            && self
                .port_whitelist
                .as_ref()
                .is_none_or(|values| values.is_empty())
            && self
                .sniffing
                .as_ref()
                .is_none_or(|values| values.is_empty())
            && self.force_dns_mapping.is_none()
            && self.parse_pure_ip.is_none()
    }
}

/// `behavior:` of a rule provider, which decides how a payload line becomes a
/// routing rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProviderBehavior {
    Domain,
    IpCidr,
    Classical,
    Unknown,
}

impl ProviderBehavior {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "domain" => Self::Domain,
            "ipcidr" | "ip-cidr" => Self::IpCidr,
            "classical" => Self::Classical,
            _ => Self::Unknown,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Domain => "domain",
            Self::IpCidr => "ipcidr",
            Self::Classical => "classical",
            Self::Unknown => "unknown",
        }
    }
}

/// `format:` of a provider payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProviderFormat {
    Yaml,
    Text,
    Mrs,
    Unknown,
}

impl ProviderFormat {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "yaml" => Self::Yaml,
            "text" => Self::Text,
            "mrs" => Self::Mrs,
            _ => Self::Unknown,
        }
    }

    /// mihomo defaults `http`/`file` providers to YAML and `inline` payloads
    /// to already-parsed text lines.
    pub fn default_for(provider_type: &str) -> Self {
        match provider_type.trim().to_ascii_lowercase().as_str() {
            "inline" => Self::Text,
            "mrs" => Self::Mrs,
            _ => Self::Yaml,
        }
    }
}

/// One `rule-providers.<name>` declaration, flattened to typed fields.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleProviderDeclaration {
    pub name: String,
    /// `http` | `file` | `inline` (never invented: an absent `type` stays
    /// empty and the provider is treated as undeclared).
    pub provider_type: String,
    pub behavior: ProviderBehavior,
    pub format: ProviderFormat,
    pub url: Option<String>,
    pub path: Option<String>,
    pub payload: Vec<String>,
}

impl RuleProviderDeclaration {
    pub fn from_value(name: &str, value: &serde_json::Value) -> Self {
        let provider_type = value
            .get("type")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        let behavior = value
            .get("behavior")
            .and_then(serde_json::Value::as_str)
            .map(ProviderBehavior::parse)
            .unwrap_or(ProviderBehavior::Unknown);
        let format = value
            .get("format")
            .and_then(serde_json::Value::as_str)
            .map(ProviderFormat::parse)
            .unwrap_or_else(|| ProviderFormat::default_for(&provider_type));
        let url = value
            .get("url")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .map(str::to_owned);
        let path = value
            .get("path")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|path| !path.is_empty())
            .map(str::to_owned);
        let payload = value
            .get("payload")
            .and_then(serde_json::Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        Self {
            name: name.to_owned(),
            provider_type,
            behavior,
            format,
            url,
            path,
            payload,
        }
    }

    /// Whether the kernel keeps this provider's rules in the profile itself.
    pub fn is_inline(&self) -> bool {
        self.provider_type == "inline"
    }

    /// Whether the kernel caches this provider's rules on disk itself.
    pub fn is_remote(&self) -> bool {
        self.provider_type == "http"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::CommandIntent;
    use lurker_core_contract::identity::EngineId;
    use lurker_core_contract::profile_document_identity::{
        ProfileDocumentRevision, ProfileDocumentSourceIdentity, ProfileDocumentSourceKind,
        ProfileId, ProfileSourceId,
    };
    use lurker_core_contract::profile_document_identity::{ProfileFormatId, ProfileSchemaVersion};

    #[test]
    fn typed_profile_configuration_wire_keeps_engine_format_schema_and_revision() {
        let identity = ProfileDocumentIdentity::new(
            ProfileId::new("main").unwrap(),
            EngineId::new("mihomo").unwrap(),
            ProfileDocumentSourceIdentity::new(
                ProfileDocumentSourceKind::Local,
                ProfileSourceId::new("local-main").unwrap(),
            ),
            ProfileDocumentRevision::new("document-r5").unwrap(),
            ProfileFormatId::new("mihomo-yaml").unwrap(),
            ProfileSchemaVersion::new(2).unwrap(),
        );
        let intent = CommandIntent::ApplyProfileConfiguration {
            request: Box::new(ProfileConfigurationRequest {
                identity: identity.clone(),
                update: ProfileConfigurationUpdate::Sniffer(SnifferConfiguration {
                    enable: Some(true),
                    ..Default::default()
                }),
            }),
        };

        let encoded = serde_json::to_value(&intent).unwrap();
        assert_eq!(
            encoded["ApplyProfileConfiguration"]["request"]["identity"]["engine_id"],
            "mihomo"
        );
        assert_eq!(
            encoded["ApplyProfileConfiguration"]["request"]["identity"]["format_id"],
            "mihomo-yaml"
        );
        assert_eq!(
            encoded["ApplyProfileConfiguration"]["request"]["identity"]["schema_version"],
            2
        );
        assert_eq!(
            encoded["ApplyProfileConfiguration"]["request"]["identity"]["revision"],
            "document-r5"
        );
        let decoded: CommandIntent = serde_json::from_value(encoded).unwrap();
        assert_eq!(decoded, intent);
    }

    #[test]
    fn section_dtos_keep_kebab_case_wire_names_and_defaults() {
        let dns = DnsConfiguration {
            enhanced_mode: Some("fake-ip".to_owned()),
            fallback_filter: Some(FallbackFilter {
                geoip: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        };
        let encoded = serde_json::to_value(&dns).expect("serialize DNS configuration");
        assert_eq!(encoded["enhanced-mode"], "fake-ip");
        assert_eq!(encoded["fallback-filter"]["geoip"], true);
        let decoded: DnsConfiguration =
            serde_json::from_value(encoded).expect("deserialize DNS configuration");
        assert_eq!(decoded, dns);

        let fake_ip = FakeIpConfiguration {
            fake_ip_range: Some("198.18.0.1/16".to_owned()),
            ..Default::default()
        };
        let encoded = serde_json::to_value(&fake_ip).expect("serialize Fake-IP configuration");
        assert_eq!(encoded["fake-ip-range"], "198.18.0.1/16");

        let tun = TunProfileConfiguration {
            enable: Some(true),
            ..Default::default()
        };
        let encoded = serde_json::to_value(&tun).expect("serialize TUN configuration");
        assert_eq!(encoded["enable"], true);
        let decoded: TunProfileConfiguration =
            serde_json::from_value(encoded).expect("deserialize TUN configuration");
        assert_eq!(decoded, tun);

        assert_eq!(DnsPatch::default(), DnsPatch::default());
        assert_eq!(
            SnifferConfiguration::default(),
            SnifferConfiguration::default()
        );
    }

    #[test]
    fn provider_declaration_parses_raw_json_members_without_yaml_types() {
        let declaration = RuleProviderDeclaration::from_value(
            "ads",
            &serde_json::json!({
                "type": "http",
                "behavior": "domain",
                "format": "text",
                "url": "https://example.com/ads.txt",
                "payload": [" ads.example.com ", ""],
            }),
        );
        assert_eq!(declaration.name, "ads");
        assert_eq!(declaration.provider_type, "http");
        assert_eq!(declaration.behavior, ProviderBehavior::Domain);
        assert_eq!(declaration.format, ProviderFormat::Text);
        assert_eq!(declaration.payload, vec!["ads.example.com"]);
        assert!(declaration.is_remote());
        assert!(!declaration.is_inline());
    }
}
