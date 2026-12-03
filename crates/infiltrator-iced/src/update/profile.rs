//! Profile-domain message handlers (the `update_profile` dispatch).
//!
//! Handlers are grouped by business topic in the sibling submodules; the
//! root keeps only the dispatcher and the shared cache invalidation helper.

use crate::types::editor::EditorLazyState;
mod admin;
mod editor;
mod import;
mod options;
mod profiles;
mod settings;
pub(crate) mod subscription;
mod sync;
mod sync_diff;

use crate::state::AppState;
use crate::state::profiles::ProfileShareDialogState;
use crate::types::message::bus::Message;
use crate::types::message::profile_page_intent::{ProfileMoveDirection, ProfilePageIntent};
use iced::Task;
use infiltrator_contract::command::CommandIntent;
use infiltrator_domain::profiles::ProfileInfo;
use infiltrator_presentation::profile_share_projection::project_profile_share_qr;
use lurker_core_contract::error::Failure;

impl AppState {
    /// Invalidate every rules / advanced-config cache so the next visit to
    /// those pages re-reads from disk (profiles, rules and editor writes all
    /// funnel through here).
    fn invalidate_rules_dns_views(&mut self) {
        self.editor.rules_loaded_once = false;
        self.editor.advanced_configs_loaded_once = false;
        self.editor.rules_render_cache.clear();
        self.editor.rules_page = 0;
        self.editor.rules_heavy_ready = false;
        self.editor.dns_heavy_ready = false;
        self.editor.rule_providers_editor_state = EditorLazyState::Unloaded;
        self.editor.proxy_providers_editor_state = EditorLazyState::Unloaded;
        self.editor.sniffer_editor_state = EditorLazyState::Unloaded;
        self.editor.dns_editor_state = EditorLazyState::Unloaded;
        self.editor.fake_ip_editor_state = EditorLazyState::Unloaded;
        self.editor.tun_editor_state = EditorLazyState::Unloaded;
    }

    pub fn update_profile(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::ProfilePage(intent) => self.update_profile_page_intent(intent),

            // Profile catalog: load / filter / reset / activate / delete.
            Message::LoadProfiles
            | Message::ProfilesLoaded(_)
            | Message::UpdateProfilesFilter(_)
            | Message::ClearProfiles
            | Message::ProfilesCleared(_)
            | Message::SetActiveProfile(_)
            | Message::ProfileActivationFinished(_)
            | Message::DeleteProfile(_)
            | Message::ProfileDeleted(_) => self.update_profiles(message),

            // Profile import: subscription URL + local YAML file.
            Message::UpdateImportUrl(_)
            | Message::UpdateImportName(_)
            | Message::UpdateImportActivate(_)
            | Message::ImportProfile
            | Message::ProfileImported(_)
            | Message::BrowseLocalImportFile
            | Message::LocalImportFilePicked(_)
            | Message::UpdateLocalImportPath(_)
            | Message::UpdateLocalImportName(_)
            | Message::UpdateLocalImportActivate(_)
            | Message::ImportLocalProfile
            | Message::LocalProfileImported(_) => self.update_import(message),

            // Subscription settings and (auto-)updates.
            Message::SelectSubscriptionProfile(_)
            | Message::UpdateSubscriptionUrl(_)
            | Message::UpdateSubscriptionAutoUpdate(_)
            | Message::UpdateSubscriptionInterval(_)
            | Message::UpdateSubscriptionCron(_)
            | Message::UpdateSubscriptionUserAgent(_)
            | Message::UpdateSubscriptionInsecureSkipVerify(_)
            | Message::UpdateSubscriptionAutoReload(_)
            | Message::SaveSubscriptionSettings
            | Message::SubscriptionSettingsSaved(_)
            | Message::SubscriptionAutoUpdated(_)
            // Tray bulk entries (update-all / per-profile auto-update).
            | Message::UpdateAllSubscriptionsNow
            | Message::AllSubscriptionsUpdated(_)
            | Message::SetProfileAutoUpdate { .. }
            | Message::ProfileAutoUpdateSet(_)
            | Message::TickSubUpdate => self.update_subscription(message),

            // Profile YAML editor.
            Message::EditProfile(_)
            | Message::EditProfileAs(_, _)
            | Message::ProfileContentLoaded(_)
            | Message::LoadProfileSnapshots
            | Message::ProfileSnapshotsLoaded(_)
            | Message::BackupProfileSnapshot
            | Message::ProfileSnapshotBackedUp(_)
            | Message::SetSnapshotPruneKeep(_)
            | Message::PruneProfileSnapshots
            | Message::ProfileSnapshotsPruned(_)
            | Message::ArmRestoreProfileSnapshot(_)
            | Message::CancelRestoreProfileSnapshot
            | Message::RestoreProfileSnapshot(_)
            | Message::EditorAction(_)
            | Message::InsertYamlSnippet(_)
            | Message::SaveProfile
            | Message::DiscardProfileDraft
            | Message::ProfileSaved(_) => self.update_editor(message),

            // Profile options: mixin overlay editor + subscription filter.
            Message::SetEditorPane(_)
            | Message::MixinEditorAction(_)
            | Message::MixinLoaded(_)
            | Message::SaveMixin
            | Message::DiscardMixinDraft
            | Message::MixinSaved(_)
            | Message::ToggleMixinPreset(_, _)
            | Message::LoadProfileFilter
            | Message::ProfileFilterLoaded { .. }
            | Message::UpdateFilterInclude(_)
            | Message::UpdateFilterExclude(_)
            | Message::UpdateFilterExcludeTypes(_)
            | Message::UpdateFilterRenames(_)
            | Message::UpdateFilterAdvancedPolicy(_)
            | Message::UpdateFilterDedup(_)
            | Message::SaveProfileFilter
            | Message::ProfileFilterSaved { .. }
            | Message::DiscardProfileFilter => self.update_options(message),

            // App settings: WebDAV account, editor path, language/theme.
            Message::UpdateWebDavUrl(_)
            | Message::UpdateWebDavUser(_)
            | Message::UpdateWebDavPass(_)
            | Message::UpdateWebDavEnabled(_)
            | Message::UpdateWebDavSyncInterval(_)
            | Message::UpdateWebDavSyncOnStartup(_)
            | Message::UpdateEditorPathSetting(_)
            | Message::UpdateNotificationsEnabled(_)
            | Message::SetLanguage(_)
            | Message::SaveAppSettings
            | Message::AppSettingsSaved(_) => self.update_settings(message),

            // Web admin server settings.
            Message::SetAdminEnabled(_)
            | Message::UpdateAdminPort(_)
            | Message::ApplyAdminSettings
            | Message::AdminSettingsSaved(_)
            | Message::AdminServerStarted(_)
            => self.update_admin(message),

            // WebDAV sync.
            Message::SyncUpload
            | Message::SyncDownload
            | Message::SyncFinished(_)
            | Message::SyncProgress(_)
            | Message::ResolveSyncConflict(_)
            | Message::DismissSyncConflict(_)
            | Message::SyncConflictResolved(_)
            | Message::SyncConflictDismissed(_)
            | Message::LoadSyncDiff(_)
            | Message::SyncDiffLoaded(_)
            | Message::PickSyncDiffKey(_, _)
            | Message::SetSyncDiffPicks(_)
            | Message::ApplySyncDiffMerge
            | Message::SyncDiffMerged(_)
            | Message::CloseSyncDiff
            | Message::CancelWebDavSync
            | Message::TestWebDavConnection
            | Message::WebDavConnectionTested(_)
            | Message::TickWebDavSync => self.update_sync(message),

            _ => Task::none(),
        }
    }

    fn update_profile_page_intent(&mut self, intent: ProfilePageIntent) -> Task<Message> {
        match intent {
            ProfilePageIntent::RefreshSelectedSubscription => self.refresh_selected_subscription(),
            ProfilePageIntent::SelectedSubscriptionRefreshed(result) => {
                self.selected_subscription_refreshed(result)
            }
            ProfilePageIntent::RestoreSelectedSubscriptionBackup => {
                self.restore_selected_subscription_backup()
            }
            ProfilePageIntent::SelectedSubscriptionBackupRestored(result) => {
                self.selected_subscription_backup_restored(result)
            }
            ProfilePageIntent::RefreshSubscriptionCard { profile_name } => {
                self.refresh_subscription_card(profile_name)
            }
            ProfilePageIntent::SubscriptionCardRefreshed {
                profile_name,
                result,
            } => self.subscription_card_refreshed(profile_name, result),
            ProfilePageIntent::MoveProfile {
                profile_name,
                direction,
            } => self.move_profile(profile_name, direction),
            ProfilePageIntent::ProfileOrderFinished(result) => self.profile_order_finished(result),
            ProfilePageIntent::OpenShareQr { profile_name } => {
                self.profile.share_qr = profile_share_dialog_state(self, &profile_name);
                Task::none()
            }
            ProfilePageIntent::CloseShareQr => {
                self.profile.share_qr = ProfileShareDialogState::Closed;
                Task::none()
            }
        }
    }

    fn move_profile(
        &mut self,
        profile_name: String,
        direction: ProfileMoveDirection,
    ) -> Task<Message> {
        let Some(order) = reordered_profile_ids(&self.profile.profiles, &profile_name, direction)
        else {
            return Task::none();
        };
        let Some(ingress) = self.command_ingress() else {
            self.set_error("The profile command service is unavailable");
            return Task::none();
        };
        Task::perform(
            async move {
                ingress
                    .execute(CommandIntent::ReorderProfiles { order })
                    .await
                    .into_unit()
            },
            |result| Message::ProfilePage(ProfilePageIntent::ProfileOrderFinished(result)),
        )
    }

    fn profile_order_finished(&mut self, result: Result<(), Failure>) -> Task<Message> {
        match result {
            Ok(()) => Task::done(Message::LoadProfiles),
            Err(failure) => {
                self.set_error(&failure);
                Task::none()
            }
        }
    }
}

fn profile_share_dialog_state(state: &AppState, profile_name: &str) -> ProfileShareDialogState {
    let Some(profile) = state
        .surface
        .latest()
        .and_then(|snapshot| snapshot.pages.profiles.data.as_ref())
        .and_then(|page| {
            page.profiles
                .iter()
                .find(|profile| profile.id == profile_name || profile.name == profile_name)
        })
        .cloned()
    else {
        return ProfileShareDialogState::Failed(Failure::unsupported(
            "The profiles owner has not published this profile yet",
        ));
    };
    match project_profile_share_qr(&profile) {
        Ok(projection) => ProfileShareDialogState::Open(projection),
        Err(failure) => ProfileShareDialogState::Failed(failure),
    }
}

fn reordered_profile_ids(
    profiles: &[ProfileInfo],
    profile_name: &str,
    direction: ProfileMoveDirection,
) -> Option<Vec<String>> {
    let mut order = profiles
        .iter()
        .map(|profile| profile.name.clone())
        .collect::<Vec<_>>();
    let index = order.iter().position(|name| name == profile_name)?;
    match direction {
        ProfileMoveDirection::Up if index > 0 => order.swap(index, index - 1),
        ProfileMoveDirection::Down if index + 1 < order.len() => order.swap(index, index + 1),
        ProfileMoveDirection::ToTop if index > 0 => {
            let name = order.remove(index);
            order.insert(0, name);
        }
        _ => return None,
    }
    Some(order)
}

#[cfg(test)]
#[path = "../../tests/gui/profile_page_intent_tests.rs"]
mod tests;
