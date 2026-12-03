//! Advanced-config (DNS / Fake-IP / TUN / sniffer) form types: form drafts
//! and validation state.
//!
//! The page partition, the form/JSON edit mode and the four write/probe
//! phases are owned by the shared page model
//! (`infiltrator_presentation::dns_page_model`); the surface keeps no
//! private copy of them.

use infiltrator_contract::profile_configuration::{
    DnsConfiguration, FakeIpConfiguration, TunProfileConfiguration,
};
use lurker_core_contract::profile_document_identity::ProfileDocumentIdentity;

#[derive(Debug, Clone, Default)]
pub struct FakeIpFormDraft {
    pub fake_ip_range: String,
    pub fake_ip_filter: String,
    pub store_fake_ip: bool,
}

#[derive(Debug, Clone, Default)]
pub struct TunFormDraft {
    pub enable: bool,
    pub stack: String,
    pub mtu: String,
    pub dns_hijack: String,
    pub auto_route: bool,
    pub auto_detect_interface: bool,
    pub strict_route: bool,
}

#[derive(Debug, Clone, Default)]
pub struct AdvancedValidationState {
    pub dns: Option<String>,
    pub fake_ip: Option<String>,
    pub tun: Option<String>,
    /// DUAL-14-11: shared `dns.hosts` editor validation message.
    pub dns_hosts: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct AdvancedConfigsBundle {
    pub identity: Option<ProfileDocumentIdentity>,
    pub dns_json: String,
    pub fake_ip_json: String,
    pub tun_json: String,
    pub dns: DnsConfiguration,
    pub fake_ip: FakeIpConfiguration,
    pub tun: TunProfileConfiguration,
}

/// Configuration and negotiation state for TUN network stacks and MTU probe.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TunStackConfig {
    pub active_stack: String,
    pub negotiated_mtu: u32,
    pub is_probing_mtu: bool,
    pub probe_result_summary: Option<String>,
}
