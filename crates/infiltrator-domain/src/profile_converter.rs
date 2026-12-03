//! High-fidelity profile converter for Mihomo / Clash.Meta plus the structured
//! inputs consumed by the aggregation domain.
//!
//! Provides bidirectional lossless translation between Clash YAML,
//! Shadowrocket/V2Ray/QuantumultX URI formats, raw JSON, and Base64 subscriptions.

use crate::error::DomainError;
use crate::filter::{ContentDedupStrategy, DeduplicationStrategy, NodeSortOrder};
use crate::proxy_nodes::model::PortHopping;
use crate::proxy_nodes::model::ProxyNode;
use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use infiltrator_contract::aggregator::{AggregationCustomGroup, AggregationRenameRule};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[path = "profile_converter/uri_export.rs"]
pub(crate) mod uri_export;
#[path = "profile_converter/uri_parse.rs"]
pub(crate) mod uri_parse;
#[path = "profile_converter/uri_parse_aux.rs"]
pub(crate) mod uri_parse_aux;

#[cfg(test)]
#[path = "profile_converter_test.rs"]
mod profile_converter_test;

/// WireGuard `reserved` value: a byte list (`[1, 2, 3]`) or a base64 string.
///
/// The shape that parsed is the shape that serializes, so neither form is
/// normalised into the other (DUAL-05-04 保形).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(untagged)]
pub enum ReservedField {
    Array(Vec<u8>),
    Base64(String),
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub struct ProxyNodeItem {
    pub name: String,
    pub server: String,
    pub port: u16,
    #[serde(rename = "type")]
    pub node_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cipher: Option<String>,
    #[serde(default)]
    pub tls: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flow: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_fingerprint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub servername: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sni: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alpn: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skip_cert_verify: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub packet_encoding: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network: Option<String>,
    /// DUAL-05-13: `fingerprint:` — SHA-256 of the peer certificate
    /// (certificate whitelist). Distinct from `client-fingerprint` (uTLS).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub public_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spider_x: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reality_opts: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ports: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hop_interval: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub obfs: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub obfs_password: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auth: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub up: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub down: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cwnd: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recv_window_conn: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recv_window: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub congestion_controller: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub udp_relay_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reduce_rtt: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heartbeat_interval: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_timeout: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fast_open: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disable_sni: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding_range: Option<String>,
    /// mihomo's key is `idle-session-timeout` (milliseconds); the old
    /// `idle-timeout` shape still parses as an alias (DUAL-05-08 fix).
    #[serde(
        rename = "idle-session-timeout",
        alias = "idle-timeout",
        skip_serializing_if = "Option::is_none"
    )]
    pub idle_timeout: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub private_key: Option<String>,
    /// mihomo's key is `pre-shared-key`; the old `preshared-key` shape still
    /// parses as an alias (DUAL-05-04 key-name fidelity fix).
    #[serde(
        rename = "pre-shared-key",
        alias = "preshared-key",
        skip_serializing_if = "Option::is_none"
    )]
    pub preshared_key: Option<String>,
    /// WireGuard `reserved` in either authored shape (byte list or base64),
    /// matching mihomo's "保形" behaviour (DUAL-05-04).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reserved: Option<ReservedField>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ip: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ipv6: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mtu: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote_dns_resolve: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workers: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persistent_keepalive: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_ips: Option<Vec<String>>,
    /// mihomo's key is `amnezia-wg-option`; the old `amnezia-opts` shape still
    /// parses as an alias (DUAL-05-04 key-name fidelity fix).
    #[serde(
        rename = "amnezia-wg-option",
        alias = "amnezia-opts",
        skip_serializing_if = "Option::is_none"
    )]
    pub amnezia_opts: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin_opts: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub udp_over_tcp: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uot_version: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// mihomo's key is `private-key-passphrase`; `passphrase` still parses as
    /// an alias (DUAL-05-07 key-name fidelity fix).
    #[serde(
        rename = "private-key-passphrase",
        alias = "passphrase",
        skip_serializing_if = "Option::is_none"
    )]
    pub passphrase: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host_key_algorithms: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dialer_proxy: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub smux: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tfo: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mptcp: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub udp: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ws_opts: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grpc_opts: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub h2_opts: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_opts: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xhttp_opts: Option<serde_json::Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml_ng::Value>,
}

impl ProxyNodeItem {
    pub fn new(
        name: impl Into<String>,
        node_type: impl Into<String>,
        server: impl Into<String>,
        port: u16,
    ) -> Self {
        Self {
            name: name.into(),
            server: server.into(),
            port,
            node_type: node_type.into(),
            password: None,
            uuid: None,
            cipher: None,
            tls: false,
            flow: None,
            client_fingerprint: None,
            servername: None,
            sni: None,
            alpn: None,
            skip_cert_verify: None,
            packet_encoding: None,
            network: None,
            fingerprint: None,
            public_key: None,
            short_id: None,
            spider_x: None,
            reality_opts: None,
            ports: None,
            hop_interval: None,
            obfs: None,
            obfs_password: None,
            auth: None,
            up: None,
            down: None,
            cwnd: None,
            recv_window_conn: None,
            recv_window: None,
            congestion_controller: None,
            udp_relay_mode: None,
            reduce_rtt: None,
            heartbeat_interval: None,
            request_timeout: None,
            fast_open: None,
            disable_sni: None,
            version: None,
            padding_range: None,
            idle_timeout: None,
            private_key: None,
            preshared_key: None,
            reserved: None,
            ip: None,
            ipv6: None,
            mtu: None,
            remote_dns_resolve: None,
            workers: None,
            persistent_keepalive: None,
            allowed_ips: None,
            amnezia_opts: None,
            peers: None,
            plugin: None,
            plugin_opts: None,
            udp_over_tcp: None,
            uot_version: None,
            username: None,
            passphrase: None,
            host_key_algorithms: None,
            dialer_proxy: None,
            smux: None,
            tfo: None,
            mptcp: None,
            udp: Some(true),
            ws_opts: None,
            grpc_opts: None,
            h2_opts: None,
            http_opts: None,
            xhttp_opts: None,
            extra: BTreeMap::new(),
        }
    }

    pub fn get_effective_public_key(&self) -> Option<&str> {
        if let Some(ref pk) = self.public_key {
            return Some(pk.as_str());
        }
        if let Some(ref ro) = self.reality_opts
            && let Some(pk) = ro.get("public-key").and_then(|v| v.as_str())
        {
            return Some(pk);
        }
        None
    }

    pub fn get_effective_short_id(&self) -> Option<&str> {
        if let Some(ref sid) = self.short_id {
            return Some(sid.as_str());
        }
        if let Some(ref ro) = self.reality_opts
            && let Some(sid) = ro.get("short-id").and_then(|v| v.as_str())
        {
            return Some(sid);
        }
        None
    }

    pub fn get_effective_sni(&self) -> Option<&str> {
        self.sni.as_deref().or(self.servername.as_deref())
    }

    pub fn get_effective_password(&self) -> Option<&str> {
        self.password.as_deref().or(self.auth.as_deref())
    }

    /// `reserved` as the authored comma list or base64 text; `None` when unset.
    pub fn reserved_text(&self) -> Option<String> {
        match self.reserved.as_ref()? {
            ReservedField::Array(bytes) => Some(
                bytes
                    .iter()
                    .map(u8::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            ReservedField::Base64(text) => Some(text.clone()),
        }
    }

    /// `true` when `reserved` was authored as a base64 string.
    pub fn reserved_is_base64(&self) -> bool {
        matches!(self.reserved, Some(ReservedField::Base64(_)))
    }

    /// `reserved` decoded to bytes (base64 form decoded with the standard
    /// alphabet; an undecodable string yields `None`).
    pub fn reserved_bytes(&self) -> Option<Vec<u8>> {
        match self.reserved.as_ref()? {
            ReservedField::Array(bytes) => Some(bytes.clone()),
            ReservedField::Base64(text) => STANDARD.decode(text.trim()).ok(),
        }
    }

    pub fn get_ports_spec(&self) -> Option<PortHopping> {
        self.ports
            .as_deref()
            .and_then(|s| PortHopping::parse(s).ok())
    }

    pub fn get_grpc_service_name(&self) -> Option<&str> {
        self.grpc_opts
            .as_ref()
            .and_then(|v| v.get("grpc-service-name"))
            .and_then(|v| v.as_str())
    }

    pub fn get_ws_path(&self) -> Option<&str> {
        self.ws_opts
            .as_ref()
            .and_then(|v| v.get("path"))
            .and_then(|v| v.as_str())
    }

    pub fn get_ws_host(&self) -> Option<&str> {
        self.ws_opts
            .as_ref()
            .and_then(|v| v.get("headers"))
            .and_then(|v| v.get("Host"))
            .and_then(|v| v.as_str())
    }

    pub fn get_xhttp_path(&self) -> Option<&str> {
        self.xhttp_opts
            .as_ref()
            .and_then(|v| v.get("path"))
            .and_then(|v| v.as_str())
    }

    pub fn get_xhttp_mode(&self) -> Option<&str> {
        self.xhttp_opts
            .as_ref()
            .and_then(|v| v.get("mode"))
            .and_then(|v| v.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileFormat {
    ClashYaml,
    ShadowrocketUriList,
    RawJson,
    Base64Subscription,
}

#[derive(Serialize, Deserialize, Default)]
struct ClashProfile {
    #[serde(default)]
    proxies: Vec<ProxyNodeItem>,
    #[serde(flatten)]
    extra: BTreeMap<String, serde_yaml_ng::Value>,
}

pub struct ProfileConverter;

impl ProfileConverter {
    pub fn parse_uri(uri: &str) -> Result<ProxyNodeItem, DomainError> {
        uri_parse::parse_uri(uri)
    }

    pub fn export_uri(node: &ProxyNodeItem) -> Result<String, DomainError> {
        uri_export::export_uri(node)
    }

    pub fn parse_nodes(
        input: &str,
        format: ProfileFormat,
    ) -> Result<Vec<ProxyNodeItem>, DomainError> {
        match format {
            ProfileFormat::ClashYaml => {
                let profile: ClashProfile = serde_yaml_ng::from_str(input)
                    .map_err(|e| DomainError::invalid(format!("Failed to parse YAML: {e}")))?;
                Ok(profile.proxies)
            }
            ProfileFormat::RawJson => {
                let nodes: Vec<ProxyNodeItem> = serde_json::from_str(input)
                    .map_err(|e| DomainError::invalid(format!("Failed to parse JSON: {e}")))?;
                Ok(nodes)
            }
            ProfileFormat::ShadowrocketUriList => {
                let mut nodes = Vec::new();
                for line in input.lines() {
                    let line = line.trim();
                    if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
                        continue;
                    }
                    if let Ok(node) = uri_parse::parse_uri(line) {
                        nodes.push(node);
                    }
                }
                Ok(nodes)
            }
            ProfileFormat::Base64Subscription => {
                let text = decode_base64_flexible(input)?;
                Self::parse_nodes(&text, ProfileFormat::ShadowrocketUriList)
            }
        }
    }

    pub fn export_nodes(
        nodes: &[ProxyNodeItem],
        target_format: ProfileFormat,
    ) -> Result<String, DomainError> {
        match target_format {
            ProfileFormat::ClashYaml => {
                let profile = ClashProfile {
                    proxies: nodes.to_vec(),
                    extra: BTreeMap::new(),
                };
                serde_yaml_ng::to_string(&profile)
                    .map_err(|e| DomainError::invalid(format!("Failed to export YAML: {e}")))
            }
            ProfileFormat::RawJson => serde_json::to_string_pretty(nodes)
                .map_err(|e| DomainError::invalid(format!("Failed to export JSON: {e}"))),
            ProfileFormat::ShadowrocketUriList => {
                let mut out = String::new();
                for node in nodes {
                    out.push_str(&uri_export::export_uri(node)?);
                    out.push('\n');
                }
                Ok(out)
            }
            ProfileFormat::Base64Subscription => {
                let uri_list = Self::export_nodes(nodes, ProfileFormat::ShadowrocketUriList)?;
                Ok(STANDARD.encode(uri_list))
            }
        }
    }

    pub fn detect_and_convert(input: &str) -> Result<String, DomainError> {
        let trimmed = input.trim();
        let Some(format) = detect_subscription_format(trimmed) else {
            return Err(DomainError::invalid(
                "Unrecognized subscription or node format",
            ));
        };
        if format == ProfileFormat::ClashYaml {
            return Ok(trimmed.to_string());
        }
        let nodes = Self::parse_nodes(trimmed, format)?;
        Self::export_nodes(&nodes, ProfileFormat::ClashYaml)
    }

    /// Detect a subscription document and decode it directly into typed nodes.
    ///
    /// Aggregation uses this structured seam instead of converting through an
    /// intermediate Clash YAML string; the format detector remains shared with
    /// the existing format-conversion entry point.
    pub fn parse_subscription_nodes(input: &str) -> Result<Vec<ProxyNodeItem>, DomainError> {
        let trimmed = input.trim();
        let Some(format) = detect_subscription_format(trimmed) else {
            return Err(DomainError::invalid(
                "Unrecognized subscription or node format",
            ));
        };
        Self::parse_nodes(trimmed, format)
    }

    /// Decode the rich protocol model from already-structured flat nodes.
    ///
    /// The aggregation precheck needs the protocol-specific validators without
    /// round-tripping through a document string. `None`-equivalent failures are
    /// handled by the caller as "rich validation unavailable"; the flat
    /// precheck still applies.
    pub(crate) fn decode_rich_nodes(
        nodes: &[ProxyNodeItem],
    ) -> Result<Vec<ProxyNode>, DomainError> {
        nodes
            .iter()
            .enumerate()
            .map(|(index, node)| {
                let value = serde_yaml_ng::to_value(node).map_err(|error| {
                    DomainError::invalid(format!(
                        "failed to encode proxies[{index}] for rich validation: {error}"
                    ))
                })?;
                serde_yaml_ng::from_value(value).map_err(|error| {
                    DomainError::invalid(format!(
                        "failed to decode proxies[{index}] for rich validation: {error}"
                    ))
                })
            })
            .collect()
    }

    pub fn convert(
        input: &str,
        from_fmt: ProfileFormat,
        to_fmt: ProfileFormat,
    ) -> Result<String, DomainError> {
        let nodes = Self::parse_nodes(input, from_fmt)?;
        Self::export_nodes(&nodes, to_fmt)
    }
}

fn detect_subscription_format(input: &str) -> Option<ProfileFormat> {
    if input.starts_with("proxies:") || (input.contains("proxies:") && input.contains("port:")) {
        return Some(ProfileFormat::ClashYaml);
    }
    if (input.starts_with('{') || input.starts_with('['))
        && ProfileConverter::parse_nodes(input, ProfileFormat::RawJson).is_ok()
    {
        return Some(ProfileFormat::RawJson);
    }
    if input.starts_with("ss://")
        || input.starts_with("vmess://")
        || input.starts_with("trojan://")
        || input.starts_with("vless://")
        || input.starts_with("hysteria2://")
        || input.starts_with("hy2://")
        || input.starts_with("tuic://")
        || input.starts_with("wireguard://")
        || input.starts_with("wg://")
        || input.starts_with("awg://")
        || input.starts_with("amnezia-wg://")
        || input.starts_with("anytls://")
        || input.starts_with("ssh://")
    {
        return Some(ProfileFormat::ShadowrocketUriList);
    }
    if ProfileConverter::parse_nodes(input, ProfileFormat::Base64Subscription).is_ok() {
        return Some(ProfileFormat::Base64Subscription);
    }
    None
}

pub(crate) fn decode_base64_flexible(input: &str) -> Result<String, DomainError> {
    let sanitized: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    let decoded = STANDARD
        .decode(&sanitized)
        .or_else(|_| URL_SAFE.decode(&sanitized))
        .or_else(|_| STANDARD_NO_PAD.decode(&sanitized))
        .or_else(|_| URL_SAFE_NO_PAD.decode(&sanitized))
        .map_err(|e| DomainError::invalid(format!("Failed to decode Base64: {e}")))?;
    String::from_utf8(decoded)
        .map_err(|e| DomainError::invalid(format!("Invalid UTF-8 in Base64: {e}")))
}

/// Source subscription input for multi-subscription aggregation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSubscription {
    pub name: String,
    pub content: String,
    pub prefix: Option<String>,
}

impl SourceSubscription {
    pub fn new(name: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            content: content.into(),
            prefix: None,
        }
    }

    pub fn with_prefix(
        name: impl Into<String>,
        content: impl Into<String>,
        prefix: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            content: content.into(),
            prefix: Some(prefix.into()),
        }
    }
}

/// Aggregation tuning options for [`crate::profile_aggregator::ProfileAggregator`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AggregationOptions {
    pub content_dedup: ContentDedupStrategy,
    pub name_dedup: DeduplicationStrategy,
    pub normalize_country_code: bool,
    pub remove_emojis: bool,
    pub sort_by: NodeSortOrder,
    pub generate_proxy_groups: bool,
    /// DUAL-08-08: regex rename rules applied before cleaning and grouping.
    pub rename_rules: Vec<AggregationRenameRule>,
    /// DUAL-08-10: user-authored groups appended to the synthesized cascade.
    pub custom_groups: Vec<AggregationCustomGroup>,
    /// DUAL-08-09: drop nodes failing the required-field precheck.
    pub availability_precheck: bool,
}
