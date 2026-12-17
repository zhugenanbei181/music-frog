//! Encrypted backup export, verification, local/WebDAV delivery, and scoped restore contract (FLPARITY-013).
//!
//! Establishes the authoritative single-owner model for versioned backup bundles,
//! authenticated encryption verification, local/WebDAV delivery targets, and
//! `ConfigOnly` vs `FullData` restore strategies (FlClash v0.9.2 parity).

use lurker_core_contract::identity::{CoreScope, EngineId};
use serde::{Deserialize, Serialize};

/// Supported delivery targets for encrypted backup bundles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackupDeliveryTarget {
    /// Local file system package (`.encpkg`).
    #[default]
    LocalFile,
    /// Remote WebDAV storage endpoint.
    WebDav,
}

impl BackupDeliveryTarget {
    /// Localized Chinese label.
    pub const fn label_zh(self) -> &'static str {
        match self {
            Self::LocalFile => "本地加密归档",
            Self::WebDav => "WebDAV 云端归档",
        }
    }

    /// Localized English label.
    pub const fn label_en(self) -> &'static str {
        match self {
            Self::LocalFile => "Local Encrypted Archive",
            Self::WebDav => "WebDAV Cloud Archive",
        }
    }
}

/// Restore scope strategy matching FlClash v0.9.2 (`ConfigOnly` vs `FullData`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackupRestoreScope {
    /// Restore application settings and global mixin/override rules only; keep existing local profiles.
    ConfigOnly,
    /// Restore full data including settings, mixin/override rules, and all profile documents.
    #[default]
    FullData,
}

/// A controlled, relative archive destination.
///
/// Passphrases never enter this type. Absolute paths, URLs, drive letters,
/// traversal segments and empty names are rejected at construction.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BackupDestination {
    /// A path relative to the product's local backup directory.
    LocalRelative { path: String },
    /// A key relative to the configured WebDAV backup prefix.
    WebDavRelative { path: String },
}

/// Why a backup destination was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupDestinationError {
    Empty,
    AbsolutePath,
    Url,
    Traversal,
    UnsupportedCharacter,
}

impl BackupDestination {
    /// Validates a local relative destination.
    pub fn local_relative(path: impl Into<String>) -> Result<Self, BackupDestinationError> {
        let path = validate_relative_destination(path.into())?;
        Ok(Self::LocalRelative { path })
    }

    /// Validates a WebDAV-relative destination.
    pub fn webdav_relative(path: impl Into<String>) -> Result<Self, BackupDestinationError> {
        let path = validate_relative_destination(path.into())?;
        Ok(Self::WebDavRelative { path })
    }

    /// The delivery target implied by the destination kind.
    pub const fn target(&self) -> BackupDeliveryTarget {
        match self {
            Self::LocalRelative { .. } => BackupDeliveryTarget::LocalFile,
            Self::WebDavRelative { .. } => BackupDeliveryTarget::WebDav,
        }
    }

    /// The validated relative path.
    pub fn path(&self) -> &str {
        match self {
            Self::LocalRelative { path } | Self::WebDavRelative { path } => path,
        }
    }
}

fn validate_relative_destination(path: String) -> Result<String, BackupDestinationError> {
    if path.trim().is_empty() {
        return Err(BackupDestinationError::Empty);
    }
    if path.contains("://") {
        return Err(BackupDestinationError::Url);
    }
    if path.starts_with('/') || path.starts_with('\\') || path.as_bytes().get(1) == Some(&b':') {
        return Err(BackupDestinationError::AbsolutePath);
    }
    if path
        .split(['/', '\\'])
        .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return Err(BackupDestinationError::Traversal);
    }
    if !path.bytes().all(|byte| {
        byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'/' | b'\\')
    }) {
        return Err(BackupDestinationError::UnsupportedCharacter);
    }
    Ok(path)
}

/// A typed request to export the current state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupExportIntent {
    pub destination: BackupDestination,
    pub scope: BackupRestoreScope,
}

/// A typed request to restore from a controlled archive location.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupRestoreIntent {
    pub source: BackupDestination,
    pub scope: BackupRestoreScope,
}

/// The host's honest backup capability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum BackupRestoreCapability {
    Available,
    Unsupported { reason: String },
}

impl BackupRestoreScope {
    /// Localized Chinese label.
    pub const fn label_zh(self) -> &'static str {
        match self {
            Self::ConfigOnly => "仅恢复应用配置",
            Self::FullData => "恢复全部配置与订阅数据",
        }
    }

    /// Localized English label.
    pub const fn label_en(self) -> &'static str {
        match self {
            Self::ConfigOnly => "Restore Configuration Only",
            Self::FullData => "Restore Full Data & Profiles",
        }
    }

    /// Predicate indicating whether profile documents are included in this restore scope.
    pub const fn includes_profiles(self) -> bool {
        matches!(self, Self::FullData)
    }
}

/// Typed verification or delivery failure reasons for encrypted backup operations.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupVerificationFailure {
    /// Passphrase does not meet the minimum length requirement.
    PassphraseTooShort { min_len: usize },
    /// Decryption failed due to wrong passphrase or AEAD authentication tag mismatch.
    WrongPassphraseOrAuthTag,
    /// Bundle framing or JSON structure is corrupted or truncated.
    CorruptedPayload { detail: String },
    /// Bundle major schema version is incompatible with this client.
    IncompatibleSchemaVersion {
        bundle_version: String,
        supported_major: u32,
    },
    /// Decrypted payload SHA-256 digest does not match the manifest digest.
    IntegrityDigestMismatch {
        expected_sha256: String,
        actual_sha256: String,
    },
    /// Target read/write transport failed.
    DeliveryFailed {
        target: BackupDeliveryTarget,
        detail: String,
    },
    /// Restore transaction failed mid-flight and rolled back without mutating live state.
    PartialRestoreAborted { stage: String, detail: String },
}

impl BackupVerificationFailure {
    /// Human-readable Chinese diagnostic summary.
    pub fn summary_zh(&self) -> String {
        match self {
            Self::PassphraseTooShort { min_len } => {
                format!("加密口令长度不足（至少需要 {min_len} 个字符）")
            }
            Self::WrongPassphraseOrAuthTag => {
                "解密失败：口令错误或加密认证标签校验未通过".to_string()
            }
            Self::CorruptedPayload { detail } => format!("备份归档已损坏或格式无效：{detail}"),
            Self::IncompatibleSchemaVersion {
                bundle_version,
                supported_major,
            } => format!(
                "备份归档版本不兼容：归档版本 {bundle_version}（当前支持主版本 v{supported_major}）"
            ),
            Self::IntegrityDigestMismatch {
                expected_sha256,
                actual_sha256,
            } => format!("完整性摘要校验失败：期望 {expected_sha256}，实际 {actual_sha256}"),
            Self::DeliveryFailed { target, detail } => {
                format!("{}传输失败：{detail}", target.label_zh())
            }
            Self::PartialRestoreAborted { stage, detail } => {
                format!("恢复在阶段 [{stage}] 中止并已原子回滚：{detail}")
            }
        }
    }
}

/// Authoritative receipt for the most recent backup or restore operation.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackupOperationReceipt {
    /// No backup or restore operation has been executed in this session.
    #[default]
    Idle,
    /// Encrypted backup bundle was verified and exported to the target destination.
    ExportSucceeded {
        target: BackupDeliveryTarget,
        destination: String,
        bundle_version: String,
        sha256_digest: String,
        profile_count: usize,
        exported_at_unix_ms: u64,
    },
    /// Encrypted backup bundle was decrypted, verified, and atomically restored.
    RestoreSucceeded {
        target: BackupDeliveryTarget,
        scope: BackupRestoreScope,
        restored_profiles: usize,
        restored_at_unix_ms: u64,
    },
    /// Operation failed verification or delivery; existing state remained untouched.
    Failed {
        failure: BackupVerificationFailure,
        attempted_at_unix_ms: u64,
    },
}

impl BackupOperationReceipt {
    /// Semantic badge tone for UI surfaces.
    pub const fn badge_tone(&self) -> &'static str {
        match self {
            Self::Idle => "neutral",
            Self::ExportSucceeded { .. } | Self::RestoreSucceeded { .. } => "success",
            Self::Failed { .. } => "danger",
        }
    }
}

/// Versioned metadata summary of a verified backup bundle.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BackupBundleHeader {
    /// Semantic schema version (e.g. `"1.0.0"`).
    pub schema_version: String,
    /// Creation timestamp in Unix milliseconds.
    pub created_at_unix_ms: u64,
    /// Client version that produced the bundle.
    pub client_version: String,
    /// Hex-encoded SHA-256 digest of the canonical payload.
    pub sha256_digest: String,
    /// Number of profile documents stored inside the bundle.
    pub profile_count: usize,
    /// Engine that produced the bundle, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine_id: Option<EngineId>,
}

/// Whether the shared archive owner actually published a readback.
///
/// This is observation, not permission to export or restore. An omitted
/// observation in an older payload cannot authorize displaying a receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum BackupOwnerObservation {
    #[default]
    Unavailable,
    Observed {
        /// The scope carried by the latest successful local export command.
        /// Unscoped, remote, failed and restore receipts leave this absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        local_export_scope: Option<CoreScope>,
    },
}

impl BackupOwnerObservation {
    fn is_unavailable(&self) -> bool {
        matches!(self, Self::Unavailable)
    }
}

/// Read-model snapshot of the encrypted backup and restore owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupRestoreSnapshot {
    /// Monotonic state revision.
    pub revision: u64,
    /// Currently selected delivery target.
    pub selected_target: BackupDeliveryTarget,
    /// Currently selected restore scope.
    pub selected_scope: BackupRestoreScope,
    /// Last operation receipt.
    pub last_receipt: BackupOperationReceipt,
    /// Known verified bundle headers available for restore.
    pub available_bundles: Vec<BackupBundleHeader>,
    #[serde(
        default,
        skip_serializing_if = "BackupOwnerObservation::is_unavailable"
    )]
    pub observation: BackupOwnerObservation,
}

impl Default for BackupRestoreSnapshot {
    fn default() -> Self {
        Self {
            revision: 0,
            selected_target: BackupDeliveryTarget::LocalFile,
            selected_scope: BackupRestoreScope::FullData,
            last_receipt: BackupOperationReceipt::Idle,
            available_bundles: Vec::new(),
            observation: BackupOwnerObservation::Unavailable,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archived_wire_without_an_explicit_observation_is_not_observed() {
        let legacy = BackupRestoreSnapshot {
            revision: 8,
            ..BackupRestoreSnapshot::default()
        };
        let json = serde_json::to_value(&legacy).unwrap();
        assert!(json.get("observation").is_none());
        assert_eq!(
            serde_json::from_value::<BackupRestoreSnapshot>(json).unwrap(),
            legacy
        );

        let idle = BackupRestoreSnapshot {
            observation: BackupOwnerObservation::Observed {
                local_export_scope: None,
            },
            ..BackupRestoreSnapshot::default()
        };
        let json = serde_json::to_value(&idle).unwrap();
        assert_eq!(
            serde_json::from_value::<BackupRestoreSnapshot>(json).unwrap(),
            idle
        );
    }

    #[test]
    fn target_and_scope_labels_and_predicates_are_consistent() {
        assert_eq!(BackupDeliveryTarget::LocalFile.label_zh(), "本地加密归档");
        assert_eq!(
            BackupDeliveryTarget::WebDav.label_en(),
            "WebDAV Cloud Archive"
        );
        assert!(!BackupRestoreScope::ConfigOnly.includes_profiles());
        assert!(BackupRestoreScope::FullData.includes_profiles());
    }

    #[test]
    fn backup_destinations_reject_absolute_urls_and_traversal() {
        assert_eq!(
            BackupDestination::local_relative("backups/2026.encpkg")
                .expect("relative archive")
                .target(),
            BackupDeliveryTarget::LocalFile
        );
        assert_eq!(
            BackupDestination::webdav_relative("music-frog/2026.encpkg")
                .expect("relative webdav key")
                .target(),
            BackupDeliveryTarget::WebDav
        );
        for rejected in [
            "",
            "/tmp/a",
            "C:/a",
            "https://example.com/a",
            "../a",
            "a//b",
        ] {
            assert!(BackupDestination::local_relative(rejected).is_err());
        }
    }

    #[test]
    fn failure_summary_and_receipt_tones_cover_all_variants() {
        let short = BackupVerificationFailure::PassphraseTooShort { min_len: 6 };
        assert!(short.summary_zh().contains("6"));
        let incompatible = BackupVerificationFailure::IncompatibleSchemaVersion {
            bundle_version: "2.1.0".to_string(),
            supported_major: 1,
        };
        assert!(incompatible.summary_zh().contains("2.1.0"));

        let idle = BackupOperationReceipt::Idle;
        assert_eq!(idle.badge_tone(), "neutral");
        let failed = BackupOperationReceipt::Failed {
            failure: BackupVerificationFailure::WrongPassphraseOrAuthTag,
            attempted_at_unix_ms: 100,
        };
        assert_eq!(failed.badge_tone(), "danger");
    }
}
