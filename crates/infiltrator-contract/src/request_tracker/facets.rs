//! Typed identities for the five upstream request facets.
//!
//! The request tracker root keeps the record, tracker and filter state; this
//! module owns the typed `rule`, `MITM`, `app` and facet-option vocabulary so
//! every surface reads one contract-owned answer.

use super::{RequestNetwork, RequestRecord};
use serde::{Deserialize, Serialize};
use std::fmt::{self, Display, Formatter};

/// Typed rule-matcher family reported for a request.
///
/// This is the contract-owned identity behind the upstream `rule` facet. The
/// raw rule name remains the wire fact on [`RequestRecord::rule`]; this type
/// prevents a surface from filtering on a bare, misspelled string.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestRuleKind {
    /// No rule name was reported for the request.
    Unobserved,
    Domain,
    DomainSuffix,
    DomainKeyword,
    DomainRegex,
    GeoSite,
    GeoIp,
    SrcGeoIp,
    IpCidr,
    IpCidr6,
    IpSuffix,
    SrcIpSuffix,
    IpAsn,
    SrcIpCidr,
    SrcIpAsn,
    DstPort,
    SrcPort,
    InPort,
    InType,
    InName,
    InUser,
    Network,
    Dscp,
    Uid,
    PackageName,
    ProcessPath,
    ProcessPathRegex,
    ProcessName,
    ProcessNameRegex,
    RuleSet,
    Match,
    /// A rule family this build does not know yet; the wire name is kept.
    Other(String),
}

impl RequestRuleKind {
    pub fn from_wire(name: &str) -> Self {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Self::Unobserved;
        }
        let normalized = trimmed.to_ascii_uppercase().replace('_', "-");
        match normalized.as_str() {
            "DOMAIN" => Self::Domain,
            "DOMAIN-SUFFIX" | "DOMAINSUFFIX" => Self::DomainSuffix,
            "DOMAIN-KEYWORD" | "DOMAINKEYWORD" => Self::DomainKeyword,
            "DOMAIN-REGEX" | "DOMAINREGEX" => Self::DomainRegex,
            "GEOSITE" => Self::GeoSite,
            "GEOIP" => Self::GeoIp,
            "SRC-GEOIP" => Self::SrcGeoIp,
            "IP-CIDR" => Self::IpCidr,
            "IP-CIDR6" => Self::IpCidr6,
            "IP-SUFFIX" => Self::IpSuffix,
            "SRC-IP-SUFFIX" => Self::SrcIpSuffix,
            "IP-ASN" => Self::IpAsn,
            "SRC-IP-CIDR" => Self::SrcIpCidr,
            "SRC-IP-ASN" => Self::SrcIpAsn,
            "DST-PORT" => Self::DstPort,
            "SRC-PORT" => Self::SrcPort,
            "IN-PORT" => Self::InPort,
            "IN-TYPE" => Self::InType,
            "IN-NAME" => Self::InName,
            "IN-USER" => Self::InUser,
            "NETWORK" => Self::Network,
            "DSCP" => Self::Dscp,
            "UID" => Self::Uid,
            "PACKAGE-NAME" => Self::PackageName,
            "PROCESS-PATH" => Self::ProcessPath,
            "PROCESS-PATH-REGEX" => Self::ProcessPathRegex,
            "PROCESS-NAME" => Self::ProcessName,
            "PROCESS-NAME-REGEX" => Self::ProcessNameRegex,
            "RULE-SET" | "RULESET" => Self::RuleSet,
            "MATCH" => Self::Match,
            _ => Self::Other(trimmed.to_owned()),
        }
    }

    /// The canonical display name of this rule family.
    pub fn wire_name(&self) -> &str {
        match self {
            Self::Unobserved => "",
            Self::Domain => "Domain",
            Self::DomainSuffix => "DomainSuffix",
            Self::DomainKeyword => "DomainKeyword",
            Self::DomainRegex => "DomainRegex",
            Self::GeoSite => "GeoSite",
            Self::GeoIp => "GeoIP",
            Self::SrcGeoIp => "SrcGeoIP",
            Self::IpCidr => "IPCIDR",
            Self::IpCidr6 => "IPCIDR6",
            Self::IpSuffix => "IPSuffix",
            Self::SrcIpSuffix => "SrcIPSuffix",
            Self::IpAsn => "IPASN",
            Self::SrcIpCidr => "SrcIPCIDR",
            Self::SrcIpAsn => "SrcIPASN",
            Self::DstPort => "DstPort",
            Self::SrcPort => "SrcPort",
            Self::InPort => "InPort",
            Self::InType => "InType",
            Self::InName => "InName",
            Self::InUser => "InUser",
            Self::Network => "Network",
            Self::Dscp => "Dscp",
            Self::Uid => "Uid",
            Self::PackageName => "PackageName",
            Self::ProcessPath => "ProcessPath",
            Self::ProcessPathRegex => "ProcessPathRegex",
            Self::ProcessName => "ProcessName",
            Self::ProcessNameRegex => "ProcessNameRegex",
            Self::RuleSet => "RuleSet",
            Self::Match => "Match",
            Self::Other(name) => name,
        }
    }
}

/// Contract-owned client application identity for the upstream `app` facet.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RequestAppId(String);

impl RequestAppId {
    /// Build an app identity from the engine's process/package name.
    pub fn from_process_name(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        (!trimmed.is_empty()).then(|| Self(trimmed.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Display for RequestAppId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// TLS interception observation for one request.
///
/// This product does not ship a MITM engine, so the default is
/// [`Self::Unsupported`] rather than a guessed "not intercepted" fact.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestMitmObservation {
    /// The engine boundary does not perform TLS interception.
    #[default]
    Unsupported,
    /// The engine reports that this connection was TLS-intercepted.
    Intercepted,
    /// The engine reports that this connection was not TLS-intercepted.
    NotIntercepted,
}

impl RequestMitmObservation {
    /// The upstream facet only offers a value when interception is true.
    pub const fn facet(self) -> Option<RequestMitmFacet> {
        match self {
            Self::Intercepted => Some(RequestMitmFacet::Intercepted),
            Self::Unsupported | Self::NotIntercepted => None,
        }
    }
}

/// Typed value of the upstream `MITM` facet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestMitmFacet {
    /// Only connections the engine reports as TLS-intercepted.
    Intercepted,
}

/// The five facet selections the upstream Requests view publishes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestFacetSelection {
    pub network: Option<RequestNetwork>,
    pub rule: Option<RequestRuleKind>,
    pub mitm: Option<RequestMitmFacet>,
    pub app: Option<RequestAppId>,
    pub outbound: Option<String>,
}

/// Contract-owned option lists for the five request facets.
///
/// Surfaces render these lists instead of scanning records and inventing
/// their own facet vocabulary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestFacetOptions {
    pub networks: Vec<RequestNetwork>,
    pub rules: Vec<RequestRuleKind>,
    pub mitm: Vec<RequestMitmFacet>,
    pub apps: Vec<RequestAppId>,
    pub outbounds: Vec<String>,
}

impl RequestFacetOptions {
    pub(crate) fn observe(&mut self, record: &RequestRecord) {
        self.networks.push(record.network);
        let rule = record.rule_kind();
        if rule != RequestRuleKind::Unobserved {
            self.rules.push(rule);
        }
        if let Some(mitm) = record.mitm_facet() {
            self.mitm.push(mitm);
        }
        if let Some(app) = record.app_id() {
            self.apps.push(app);
        }
        if !record.outbound.is_empty() {
            self.outbounds.push(record.outbound.clone());
        }
    }

    pub(crate) fn sort_and_dedup(&mut self) {
        self.networks.sort_by_key(RequestNetwork::as_str);
        self.networks.dedup();
        self.rules
            .sort_by_key(|rule| rule.wire_name().to_ascii_lowercase());
        self.rules.dedup();
        self.mitm.dedup();
        self.apps
            .sort_by(|left, right| left.as_str().cmp(right.as_str()));
        self.apps.dedup();
        self.outbounds
            .sort_by_key(|outbound| outbound.to_ascii_lowercase());
        self.outbounds.dedup();
    }
}
