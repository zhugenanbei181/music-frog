//! Engine-neutral proxy-group configuration port.
//!
//! The port owns one document format's proxy-group grammar: Mihomo's YAML
//! `proxy-groups` and sing-box's JSON `outbounds` are two implementations of
//! the same neutral vocabulary
//! ([`lurker_core_contract::proxy_group`]). The port is pure: it reads and
//! rewrites exact document bytes and never touches profile storage, a
//! running core or a transport.
//!
//! The compare-and-swap fence lives above this port: the application commits
//! the returned bytes through the profile workspace owner, which rejects a
//! document whose revision moved while the edit was prepared.

use crate::error::PortError;
use crate::profile_document_codec::ProfileDocumentCodecScope;
use lurker_core_contract::profile_document_identity::ProfileDocumentIdentity;
use lurker_core_contract::proxy_group::{ProxyGroupConfigurationSnapshot, ProxyGroupEdit};

/// The exact document bytes an applied proxy-group edit produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProxyGroupConfigurationMutation {
    /// The document bytes after the edit.
    pub document_bytes: Vec<u8>,
    /// The proxy groups read back from the new bytes.
    pub readback: ProxyGroupConfigurationSnapshot,
}

/// Reads and edits the proxy groups of one profile document format.
///
/// An adapter owns the format grammar and the policy names of its engine; it
/// never interprets a business rule the neutral contract already states.
pub trait ProxyGroupConfigurationPort: Send + Sync {
    /// The immutable engine/format/schema identity this adapter serves.
    fn scope(&self) -> ProfileDocumentCodecScope;

    /// The proxy groups the document declares.
    ///
    /// The returned snapshot is fenced to the supplied identity, so a caller
    /// can bind a draft to the exact document revision it observed.
    fn read(
        &self,
        identity: &ProfileDocumentIdentity,
        raw_bytes: &[u8],
    ) -> Result<ProxyGroupConfigurationSnapshot, PortError>;

    /// Apply one typed edit and return the new document bytes.
    ///
    /// The adapter validates the edit against the groups it observes in
    /// `raw_bytes` and reads the groups back from the bytes it produced, so
    /// the readback always describes the document that was written.
    fn apply(
        &self,
        identity: &ProfileDocumentIdentity,
        raw_bytes: &[u8],
        edit: &ProxyGroupEdit,
    ) -> Result<ProxyGroupConfigurationMutation, PortError>;
}
