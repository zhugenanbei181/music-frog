//! Sync-conflict key-level diff merge. The diff itself comes from
//! `infiltrator_domain::sync::diff_yaml_configs`; the user then picks
//! local/remote per top-level key and the merged document commits through the
//! shared apply transaction.
//!
//! Note the merge recomputes nothing behind the user's back: values are read
//! again at apply time and the validated apply transaction (with rollback)
//! protects the live core, so a file changed after the diff was computed can
//! only fail loudly, never silently corrupt.

use super::sync::sync_application;
use crate::configs_dir::{config_manager, configs_dir};
use crate::state::AppState;
use crate::types::app::{SyncConflict, ToastStatus};
use crate::types::message::bus::Message;
use crate::types::options::{SyncDiffBundle, SyncDiffState};
use crate::update::core::profile_apply::runtime_access;
use crate::update::core::profile_apply::save_profile_content_with_binding;
use iced::Task;
use infiltrator_domain::apply::ApplyStrategy;
use infiltrator_domain::config::validate_yaml;
use infiltrator_domain::mixin::merge_yaml_key_picks;
use infiltrator_domain::sync::diff_yaml_configs;
use infiltrator_presentation::profiles_page_model::ProfilesOperation;
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::error::{InfiltratorError, from_backend};
use std::collections::HashSet;

impl AppState {
    pub(super) fn update_sync_diff(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::LoadSyncDiff(profile) => {
                if self
                    .profile
                    .operation_running(ProfilesOperation::LoadSyncDiff)
                {
                    return Task::none();
                }
                let Some(conflict) = self
                    .profile
                    .sync_conflicts
                    .iter()
                    .find(|conflict| conflict.profile == profile)
                    .cloned()
                else {
                    return Task::none();
                };
                self.profile
                    .begin_operation(ProfilesOperation::LoadSyncDiff);
                Task::perform(
                    async move {
                        let manager = config_manager().await?;
                        let local = manager
                            .load(&conflict.profile)
                            .await
                            .map_err(from_backend)?;
                        let remote = read_conflict_file(&conflict).await?;
                        let summary = diff_yaml_configs(&local, &remote)
                            .map_err(|error| InfiltratorError::Config(error.to_string()))?;
                        Ok(SyncDiffBundle {
                            profile: conflict.profile,
                            remote_path: conflict.remote_path,
                            added: summary.added_keys,
                            removed: summary.removed_keys,
                            modified: summary.modified_keys,
                        })
                    },
                    Message::SyncDiffLoaded,
                )
            }
            Message::SyncDiffLoaded(result) => {
                self.profile
                    .reset_operation(ProfilesOperation::LoadSyncDiff);
                match result {
                    Ok(bundle) => {
                        self.profile.sync_diff = Some(SyncDiffState::new(bundle));
                    }
                    Err(error) => {
                        self.set_error(&error);
                        return Task::done(Message::ShowToast(
                            error.to_string(),
                            ToastStatus::Error,
                        ));
                    }
                }
                Task::none()
            }
            Message::PickSyncDiffKey(key, take_remote) => {
                if let Some(diff) = &mut self.profile.sync_diff {
                    diff.picks.insert(key, take_remote);
                }
                Task::none()
            }
            Message::SetSyncDiffPicks(take_remote) => {
                if let Some(diff) = &mut self.profile.sync_diff {
                    let keys = diff.bundle.all_keys();
                    for key in keys {
                        diff.picks.insert(key, take_remote);
                    }
                }
                Task::none()
            }
            Message::CloseSyncDiff => {
                self.profile.sync_diff = None;
                Task::none()
            }
            Message::ApplySyncDiffMerge => {
                if self
                    .profile
                    .operation_running(ProfilesOperation::ApplySyncDiff)
                {
                    return Task::none();
                }
                let Some(diff) = self.profile.sync_diff.clone() else {
                    return Task::none();
                };
                let Some(conflict) = self
                    .profile
                    .sync_conflicts
                    .iter()
                    .find(|conflict| conflict.profile == diff.bundle.profile)
                    .cloned()
                else {
                    self.profile.sync_diff = None;
                    return Task::none();
                };
                self.profile
                    .begin_operation(ProfilesOperation::ApplySyncDiff);
                let runtime = self.runtime.runtime.clone();
                let profiles = self.profiles();
                Task::perform(
                    async move {
                        let removed_keys: HashSet<String> =
                            diff.bundle.removed.iter().cloned().collect();
                        let mut take_remote = Vec::new();
                        let mut accept_removals = Vec::new();
                        for (key, pick) in &diff.picks {
                            if !pick {
                                continue;
                            }
                            if removed_keys.contains(key) {
                                accept_removals.push(key.clone());
                            } else {
                                take_remote.push(key.clone());
                            }
                        }
                        let manager = config_manager().await?;
                        let local = manager
                            .load(&conflict.profile)
                            .await
                            .map_err(from_backend)?;
                        let remote = read_conflict_file(&conflict).await?;
                        let merged =
                            merge_yaml_key_picks(&local, &remote, &take_remote, &accept_removals)
                                .map_err(|error| InfiltratorError::Config(error.to_string()))?;
                        validate_yaml(&merged)
                            .map_err(|error| InfiltratorError::Config(error.to_string()))?;
                        save_profile_content_with_binding(
                            profiles,
                            runtime_access(runtime),
                            conflict.profile.clone(),
                            merged,
                            ApplyStrategy::PreferReload,
                        )
                        .await?;
                        delete_conflict_file(&conflict).await?;
                        Ok(conflict.profile)
                    },
                    Message::SyncDiffMerged,
                )
            }
            Message::SyncDiffMerged(result) => {
                self.profile
                    .reset_operation(ProfilesOperation::ApplySyncDiff);
                match result {
                    Ok(profile) => {
                        self.profile.sync_diff = None;
                        self.profile
                            .sync_conflicts
                            .retain(|conflict| conflict.profile != profile);
                        if let Some(runtime) = self.runtime.runtime.clone() {
                            self.sync_runtime_slot(Some(runtime));
                        }
                        self.invalidate_rules_dns_views();
                        let lang = Lang(&self.shell.lang);
                        Task::batch(vec![
                            Task::done(Message::LoadProfiles),
                            Task::done(Message::ShowToast(
                                format!("{}：{profile}", lang.tr("toast_diff_merged")),
                                ToastStatus::Success,
                            )),
                        ])
                    }
                    Err(error) => {
                        self.set_error(&error);
                        Task::done(Message::ShowToast(error.to_string(), ToastStatus::Error))
                    }
                }
            }
            _ => Task::none(),
        }
    }
}

async fn read_conflict_file(conflict: &SyncConflict) -> Result<String, InfiltratorError> {
    let configs_dir = configs_dir().await?;
    sync_application()?
        .read_conflict(
            configs_dir.to_string_lossy().into_owned(),
            conflict.remote_path.to_string_lossy().into_owned(),
        )
        .await
        .map_err(|failure| InfiltratorError::Io(failure.message))
}

async fn delete_conflict_file(conflict: &SyncConflict) -> Result<(), InfiltratorError> {
    let configs_dir = configs_dir().await?;
    sync_application()?
        .delete_conflict(
            configs_dir.to_string_lossy().into_owned(),
            conflict.remote_path.to_string_lossy().into_owned(),
        )
        .await
        .map_err(|failure| InfiltratorError::Io(failure.message))
}
