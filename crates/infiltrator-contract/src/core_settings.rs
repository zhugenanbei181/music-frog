//! Typed readbacks and write intents for the settings fields that this
//! product owns but surfaces must not write directly (CORE-099).
//!
//! Three facts live here:
//!
//! * the selected Core release channel — persisted as a free-form string by
//!   older settings files, but validated and published as a typed channel ID;
//! * WebDAV credentials — the URL and username are public configuration, the
//!   password is a secret and never appears in a surface snapshot;
//! * field-level profile merge — a conflict is resolved field by field, not
//!   by choosing one whole side.

use crate::version::ReleaseChannelId;
use serde::{Deserialize, Serialize};

/// The observed Core release channel selection.
///
/// `None` means the settings owner never published a channel, not that the
/// product selected no channel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreChannelSelection {
    /// The channel identifier the settings owner read back.
    pub channel_id: ReleaseChannelId,
}

/// Ask the settings owner to change the selected Core release channel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetCoreChannel {
    pub channel_id: ReleaseChannelId,
}

/// Public WebDAV configuration fields.
///
/// The password deliberately has no field here: it is a secret, stored in the
/// host secure store and never projected into a surface snapshot. A write
/// intent carries it separately, and the receipt never echoes it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebDavCredentialReadback {
    pub enabled: bool,
    pub url: String,
    pub username: String,
    /// Whether the host secure store answered with a stored password.
    /// `None` means unobserved, not "no password".
    #[serde(default)]
    pub password_present: Option<bool>,
    pub sync_interval_mins: u32,
    pub sync_on_startup: bool,
}

/// A typed WebDAV credential edit.
///
/// `password = None` keeps the stored password; `Some("")` clears it. An
/// empty URL or username is refused by the owner rather than silently
/// disabling synchronization.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetWebDavCredentials {
    pub enabled: bool,
    pub url: String,
    pub username: String,
    pub password: Option<String>,
    pub sync_interval_mins: u32,
    pub sync_on_startup: bool,
}

/// The receipt the owner publishes after a credential write.
///
/// It carries the public fields it accepted and whether a password is now
/// stored, never the password itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebDavCredentialsApplied {
    pub enabled: bool,
    pub url: String,
    pub username: String,
    pub password_present: bool,
    pub sync_interval_mins: u32,
    pub sync_on_startup: bool,
}

/// Which side of one field-level merge won.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldMergeChoice {
    Local,
    Remote,
}

/// A single field's conflict and the choice applied to it.
///
/// The field name is the owner's canonical field key, not a translated label,
/// so every surface refers to the same field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldMergeDecision {
    pub field: String,
    pub choice: FieldMergeChoice,
}

/// Apply field-level choices to the owner's pending conflict.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyFieldMerge {
    pub decisions: Vec<FieldMergeDecision>,
}

/// The owner's readback of the field-level merge it applied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldMergeApplied {
    pub decisions: Vec<FieldMergeDecision>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_credential_receipt_never_carries_a_password() {
        let receipt = WebDavCredentialsApplied {
            enabled: true,
            url: "https://dav.example.com".to_owned(),
            username: "user".to_owned(),
            password_present: true,
            sync_interval_mins: 60,
            sync_on_startup: false,
        };
        let json = serde_json::to_string(&receipt).expect("serialize receipt");
        // The receipt may carry the boolean `password_present`, but never the
        // secret itself. Check the serialized field set, not the substring.
        let fields: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(&json).expect("receipt is an object");
        assert!(!fields.contains_key("password"), "{json}");
        assert!(fields.contains_key("password_present"), "{json}");
    }

    #[test]
    fn field_merge_decisions_keep_the_owner_field_names() {
        let intent = ApplyFieldMerge {
            decisions: vec![FieldMergeDecision {
                field: "proxy_groups".to_owned(),
                choice: FieldMergeChoice::Remote,
            }],
        };
        let json = serde_json::to_string(&intent).expect("serialize merge intent");
        assert!(json.contains("proxy_groups"), "{json}");
    }
}
