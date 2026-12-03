//! Production backup/restore adapter over the profile and settings owners.
//!
//! `ConfigOnly` is a real journaled transaction over settings and the global
//! mixin. `FullData` remains a typed `Unsupported` until the profile workspace
//! transaction can be composed with the same journal; this adapter never writes
//! profiles one-by-one and calls that atomic.

use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use infiltrator_contract::backup_restore::{BackupDeliveryTarget, BackupRestoreScope};
use infiltrator_domain::backup::{BackupBundle, ProfileBackupItem};
use infiltrator_domain::settings::AppSettings;
use infiltrator_ports::backup_restore::BackupRestorePort;
use infiltrator_ports::profile_store::ProfileStore;
use infiltrator_ports::settings_store::SettingsStore;
use lurker_core_contract::capability::Capability;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::profile_document_identity::ProfileId;
use lurker_core_ports::error::PortError;
use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::id;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::fs;
use tokio::io::AsyncWriteExt;

/// Filesystem-backed backup/restore adapter.
pub struct FileBackupRestorePort {
    profiles: Arc<dyn ProfileStore>,
    settings: Arc<dyn SettingsStore>,
    mixin_path: PathBuf,
    staging_root: PathBuf,
}

impl FileBackupRestorePort {
    /// Creates the adapter over the active profile, settings and mixin owners.
    pub fn new(
        profiles: Arc<dyn ProfileStore>,
        settings: Arc<dyn SettingsStore>,
        mixin_path: PathBuf,
    ) -> Self {
        let staging_root = profiles.config_dir().join(".backup-staging");
        Self {
            profiles,
            settings,
            mixin_path,
            staging_root,
        }
    }

    async fn capture_profiles(&self) -> Result<Vec<ProfileBackupItem>, PortError> {
        let mut items = Vec::new();
        for info in self.profiles.list_profiles().await? {
            let profile_id = ProfileId::new(info.name.clone()).map_err(|error| {
                PortError::Rejected(Failure::new(
                    ErrorCode::InvalidInput,
                    error.to_string(),
                    false,
                ))
            })?;
            let workspace = self.profiles.load_workspace(&profile_id).await?;
            let content = String::from_utf8(workspace.document.raw_bytes).map_err(|error| {
                PortError::Failed(format!(
                    "profile `{}` is not valid UTF-8: {error}",
                    info.name
                ))
            })?;
            let metadata = self.profiles.get_profile_metadata(&info.name).await.ok();
            items.push(
                ProfileBackupItem::new(info.name.clone(), content).with_identity(
                    info.name,
                    workspace.sidecar_bytes.as_deref(),
                    metadata,
                ),
            );
        }
        items.sort_by(|left, right| left.name.cmp(&right.name));
        Ok(items)
    }

    async fn apply_config_only(&self, bundle: &BackupBundle) -> Result<usize, PortError> {
        self.recover_pending_journals().await?;
        bundle.validate_checksum().map_err(|error| {
            PortError::Failed(format!("backup bundle checksum failed: {error}"))
        })?;

        let previous_settings = self.settings.load().await?;
        let previous_settings_toml = toml::to_string_pretty(&previous_settings)
            .map_err(|error| PortError::Failed(format!("settings encode failed: {error}")))?;
        let previous_mixin = fs::read(&self.mixin_path).await.ok();
        let journal = ConfigJournal {
            previous_settings_toml: Some(previous_settings_toml),
            previous_mixin_b64: previous_mixin.map(|bytes| STANDARD.encode(bytes)),
        };
        let journal_path = self.write_journal(&journal).await?;

        let result = self.apply_config_only_inner(bundle).await;
        match result {
            Ok(()) => {
                remove_file_if_exists(&journal_path).await?;
                Ok(0)
            }
            Err(error) => match self.restore_journal(&journal).await {
                Ok(()) => {
                    remove_file_if_exists(&journal_path).await?;
                    Err(error)
                }
                Err(restore_error) => Err(PortError::Rejected(Failure::new(
                    ErrorCode::Storage,
                    format!(
                        "restore failed ({error}); recovery is required and the journal was kept: {restore_error}"
                    ),
                    true,
                ))),
            },
        }
    }

    async fn apply_config_only_inner(&self, bundle: &BackupBundle) -> Result<(), PortError> {
        let settings = if bundle.settings_toml.trim().is_empty() {
            AppSettings::default()
        } else {
            toml::from_str::<AppSettings>(&bundle.settings_toml).map_err(|error| {
                PortError::Failed(format!("backup settings are invalid TOML: {error}"))
            })?
        };
        self.settings.save(&settings).await?;
        atomic_write(&self.mixin_path, bundle.mixin_yaml.as_bytes()).await?;
        Ok(())
    }

    async fn write_journal(&self, journal: &ConfigJournal) -> Result<PathBuf, PortError> {
        fs::create_dir_all(&self.staging_root)
            .await
            .map_err(|error| PortError::Io(error.to_string()))?;
        let path = self
            .staging_root
            .join(format!("{}.journal.json", journal_id()));
        let bytes = serde_json::to_vec_pretty(journal)
            .map_err(|error| PortError::Failed(format!("journal encode failed: {error}")))?;
        atomic_write(&path, &bytes).await?;
        Ok(path)
    }

    async fn recover_pending_journals(&self) -> Result<(), PortError> {
        let mut entries = match fs::read_dir(&self.staging_root).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(PortError::Io(error.to_string())),
        };
        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(|error| PortError::Io(error.to_string()))?
        {
            let path = entry.path();
            if !path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".journal.json"))
            {
                continue;
            }
            let bytes = fs::read(&path)
                .await
                .map_err(|error| PortError::Io(error.to_string()))?;
            let journal: ConfigJournal = serde_json::from_slice(&bytes)
                .map_err(|error| PortError::Failed(format!("journal decode failed: {error}")))?;
            self.restore_journal(&journal).await?;
            remove_file_if_exists(&path).await?;
        }
        Ok(())
    }

    async fn restore_journal(&self, journal: &ConfigJournal) -> Result<(), PortError> {
        if let Some(settings_toml) = &journal.previous_settings_toml {
            let settings = toml::from_str::<AppSettings>(settings_toml).map_err(|error| {
                PortError::Failed(format!("journal settings decode failed: {error}"))
            })?;
            self.settings.save(&settings).await?;
        }
        match &journal.previous_mixin_b64 {
            Some(encoded) => {
                let bytes = STANDARD.decode(encoded).map_err(|error| {
                    PortError::Failed(format!("journal mixin decode failed: {error}"))
                })?;
                atomic_write(&self.mixin_path, &bytes).await?;
            }
            None => remove_file_if_exists(&self.mixin_path).await?,
        }
        Ok(())
    }

    fn local_archive_path(&self, relative: &str) -> Result<PathBuf, PortError> {
        validate_relative_path(relative)?;
        Ok(self.profiles.config_dir().join("backups").join(relative))
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct ConfigJournal {
    previous_settings_toml: Option<String>,
    previous_mixin_b64: Option<String>,
}

fn journal_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!("{}-{nanos}", id())
}

fn validate_relative_path(path: &str) -> Result<(), PortError> {
    if path.trim().is_empty()
        || path.starts_with('/')
        || path.starts_with('\\')
        || path.contains("://")
        || path
            .split(['/', '\\'])
            .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return Err(PortError::Rejected(Failure::new(
            ErrorCode::InvalidInput,
            format!("unsafe backup destination: {path}"),
            false,
        )));
    }
    Ok(())
}

async fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), PortError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .await
            .map_err(|error| PortError::Io(error.to_string()))?;
    }
    let temporary = path.with_extension(format!("tmp-{}", journal_id()));
    let mut file = fs::File::create(&temporary)
        .await
        .map_err(|error| PortError::Io(error.to_string()))?;
    file.write_all(bytes)
        .await
        .map_err(|error| PortError::Io(error.to_string()))?;
    file.sync_all()
        .await
        .map_err(|error| PortError::Io(error.to_string()))?;
    drop(file);
    fs::rename(&temporary, path)
        .await
        .map_err(|error| PortError::Io(error.to_string()))?;
    Ok(())
}

async fn remove_file_if_exists(path: &Path) -> Result<(), PortError> {
    match fs::remove_file(path).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(PortError::Io(error.to_string())),
    }
}

#[async_trait]
impl BackupRestorePort for FileBackupRestorePort {
    async fn capture_current_bundle(&self) -> Result<BackupBundle, PortError> {
        let profiles = self.capture_profiles().await?;
        let active_profile_id = self.profiles.get_current().await.ok();
        let settings = self.settings.load().await?;
        let settings_toml = toml::to_string_pretty(&settings)
            .map_err(|error| PortError::Failed(format!("settings encode failed: {error}")))?;
        let mixin_yaml = fs::read_to_string(&self.mixin_path)
            .await
            .unwrap_or_default();
        Ok(BackupBundle::new_for_engine(
            self.profiles.engine_id(),
            active_profile_id,
            profiles,
            settings_toml,
            mixin_yaml,
        ))
    }

    async fn deliver_encrypted_archive(
        &self,
        target: BackupDeliveryTarget,
        destination_hint: &str,
        encrypted_bytes: &[u8],
    ) -> Result<String, PortError> {
        if target == BackupDeliveryTarget::WebDav {
            return Err(PortError::unsupported(
                Capability::WebDavSync,
                "the file backup adapter has no WebDAV delivery owner",
            ));
        }
        let path = self.local_archive_path(destination_hint)?;
        atomic_write(&path, encrypted_bytes).await?;
        Ok(path.to_string_lossy().into_owned())
    }

    async fn fetch_encrypted_archive(
        &self,
        target: BackupDeliveryTarget,
        source_uri: &str,
    ) -> Result<Vec<u8>, PortError> {
        if target == BackupDeliveryTarget::WebDav {
            return Err(PortError::unsupported(
                Capability::WebDavSync,
                "the file backup adapter has no WebDAV fetch owner",
            ));
        }
        let path = self.local_archive_path(source_uri)?;
        fs::read(&path).await.map_err(|error| {
            if error.kind() == ErrorKind::NotFound {
                PortError::NotFound(format!("backup archive not found: {source_uri}"))
            } else {
                PortError::Io(error.to_string())
            }
        })
    }

    async fn apply_restored_bundle(
        &self,
        bundle: &BackupBundle,
        scope: BackupRestoreScope,
    ) -> Result<usize, PortError> {
        match scope {
            BackupRestoreScope::ConfigOnly => self.apply_config_only(bundle).await,
            BackupRestoreScope::FullData => Err(PortError::unsupported(
                Capability::Profiles,
                "full-data restore requires the profile-workspace transaction journal",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings_store::FileSettingsStore;
    use async_trait::async_trait;
    use infiltrator_domain::profiles::{ProfileInfo, ProfileMetadata};
    use infiltrator_ports::profile_workspace::ProfileWorkspace;
    use lurker_core_contract::identity::EngineId;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tempfile::tempdir;

    struct EmptyProfiles {
        root: PathBuf,
    }

    #[async_trait]
    impl ProfileStore for EmptyProfiles {
        fn engine_id(&self) -> EngineId {
            EngineId::mihomo()
        }

        fn config_dir(&self) -> PathBuf {
            self.root.clone()
        }

        async fn list_profiles(&self) -> Result<Vec<ProfileInfo>, PortError> {
            Ok(Vec::new())
        }

        async fn get_current(&self) -> Result<String, PortError> {
            Ok("main".to_string())
        }

        async fn load(&self, _profile: &str) -> Result<String, PortError> {
            Err(PortError::NotFound("unused".into()))
        }

        async fn save_inactive_profile(
            &self,
            _profile: &str,
            _content: &str,
        ) -> Result<(), PortError> {
            Err(PortError::unsupported(Capability::Profiles, "unused"))
        }

        async fn delete_profile(&self, _profile: &str) -> Result<(), PortError> {
            Err(PortError::unsupported(Capability::Profiles, "unused"))
        }

        async fn get_profile_metadata(&self, _profile: &str) -> Result<ProfileMetadata, PortError> {
            Ok(ProfileMetadata::default())
        }

        async fn update_profile_metadata(
            &self,
            _profile: &str,
            _metadata: &ProfileMetadata,
        ) -> Result<(), PortError> {
            Err(PortError::unsupported(Capability::Profiles, "unused"))
        }

        async fn delete_subscription_credential(&self, _profile: &str) -> Result<(), PortError> {
            Err(PortError::unsupported(Capability::Profiles, "unused"))
        }

        async fn clear_backup(&self, _profile: &str) -> Result<(), PortError> {
            Err(PortError::unsupported(Capability::Profiles, "unused"))
        }

        async fn restore_inactive_profile_backup(&self, _profile: &str) -> Result<bool, PortError> {
            Err(PortError::unsupported(Capability::Profiles, "unused"))
        }

        async fn load_workspace(
            &self,
            _profile: &ProfileId,
        ) -> Result<ProfileWorkspace, PortError> {
            Err(PortError::unsupported(Capability::Profiles, "unused"))
        }
    }

    struct FlakySettingsStore {
        settings: Mutex<AppSettings>,
        fail_next: AtomicBool,
    }

    #[async_trait]
    impl SettingsStore for FlakySettingsStore {
        async fn load(&self) -> Result<AppSettings, PortError> {
            Ok(self.settings.lock().unwrap().clone())
        }

        async fn load_hydrated(&self) -> Result<AppSettings, PortError> {
            self.load().await
        }

        async fn save(&self, settings: &AppSettings) -> Result<(), PortError> {
            if self.fail_next.swap(false, Ordering::SeqCst) {
                return Err(PortError::Io("injected settings write failure".into()));
            }
            *self.settings.lock().unwrap() = settings.clone();
            Ok(())
        }
    }

    async fn fixture() -> (
        tempfile::TempDir,
        Arc<FileBackupRestorePort>,
        Arc<dyn SettingsStore>,
        PathBuf,
    ) {
        let dir = tempdir().unwrap();
        let settings = Arc::new(FileSettingsStore::for_home(dir.path().to_path_buf()));
        let mixin = dir.path().join("mixin.yaml");
        fs::write(&mixin, "mode: old\n").await.unwrap();
        let initial = AppSettings {
            close_to_tray: true,
            ..AppSettings::default()
        };
        settings.save(&initial).await.unwrap();

        let profiles: Arc<dyn ProfileStore> = Arc::new(EmptyProfiles {
            root: dir.path().join("engine"),
        });
        let port = Arc::new(FileBackupRestorePort::new(
            profiles,
            settings.clone(),
            mixin.clone(),
        ));
        (dir, port, settings, mixin)
    }

    #[tokio::test]
    async fn config_only_restore_rolls_settings_and_mixin_back() {
        let (dir, port, settings, mixin) = fixture().await;
        let backup = port.capture_current_bundle().await.unwrap();
        assert_eq!(backup.engine_id, Some(EngineId::mihomo()));

        let mut live = settings.load().await.unwrap();
        live.close_to_tray = false;
        settings.save(&live).await.unwrap();
        fs::write(&mixin, "mode: live\n").await.unwrap();

        port.apply_restored_bundle(&backup, BackupRestoreScope::ConfigOnly)
            .await
            .expect("config-only restore");
        assert!(settings.load().await.unwrap().close_to_tray);
        assert_eq!(fs::read_to_string(&mixin).await.unwrap(), "mode: old\n");
        assert!(
            port.apply_restored_bundle(&backup, BackupRestoreScope::FullData)
                .await
                .is_err()
        );
        drop(dir);
    }

    #[tokio::test]
    async fn local_delivery_rejects_absolute_and_traversal_paths() {
        let (_dir, port, _settings, _mixin) = fixture().await;
        for path in [
            "../escape.encpkg",
            "/tmp/escape.encpkg",
            "https://example.com/a",
        ] {
            assert!(
                port.deliver_encrypted_archive(BackupDeliveryTarget::LocalFile, path, b"bytes")
                    .await
                    .is_err()
            );
        }
        let canonical = port
            .deliver_encrypted_archive(
                BackupDeliveryTarget::LocalFile,
                "daily/main.encpkg",
                b"bytes",
            )
            .await
            .unwrap();
        assert!(Path::new(&canonical).ends_with("daily/main.encpkg"));
    }

    #[tokio::test]
    async fn mid_restore_settings_failure_restores_the_live_value() {
        let dir = tempdir().unwrap();
        let mixin = dir.path().join("mixin.yaml");
        fs::write(&mixin, "mode: old\n").await.unwrap();
        let settings = AppSettings {
            close_to_tray: true,
            ..AppSettings::default()
        };
        let settings = Arc::new(FlakySettingsStore {
            settings: Mutex::new(settings),
            fail_next: AtomicBool::new(false),
        });
        let profiles: Arc<dyn ProfileStore> = Arc::new(EmptyProfiles {
            root: dir.path().join("engine"),
        });
        let port = FileBackupRestorePort::new(profiles, settings.clone(), mixin.clone());
        let backup = port.capture_current_bundle().await.unwrap();

        let mut live = settings.load().await.unwrap();
        live.close_to_tray = false;
        settings.save(&live).await.unwrap();
        fs::write(&mixin, "mode: live\n").await.unwrap();

        settings.fail_next.store(true, Ordering::SeqCst);
        assert!(
            port.apply_restored_bundle(&backup, BackupRestoreScope::ConfigOnly)
                .await
                .is_err()
        );
        assert!(!settings.load().await.unwrap().close_to_tray);
        assert_eq!(fs::read_to_string(&mixin).await.unwrap(), "mode: live\n");

        port.apply_restored_bundle(&backup, BackupRestoreScope::ConfigOnly)
            .await
            .expect("retry after recovery");
        assert!(settings.load().await.unwrap().close_to_tray);
        assert_eq!(fs::read_to_string(&mixin).await.unwrap(), "mode: old\n");
        drop(dir);
    }
}
