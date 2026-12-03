//! Application settings: mirroring persisted [`AppSettings`] snapshots onto
//! the UI state and routing admin WebUI host commands.

use crate::state::AppState;
use crate::types::message::bus::Message;
use crate::version_application::normalized_release_channel;
use iced::Task;
use infiltrator_contract::shortcuts::ShortcutRegistry;
use infiltrator_contract::theme::ThemePreference;
use infiltrator_contract::tray_status::TrayIconColorMode;
use infiltrator_domain::connection_view::ConnectionSortKey;
use infiltrator_domain::settings::AppSettings;
use infiltrator_presentation::language_choice::project_language;
use infiltrator_presentation::runtime_probe_settings::project_settings;
use std::path::PathBuf;

impl AppState {
    /// Mirror a loaded [`AppSettings`] snapshot onto the UI state fields.
    /// Returns whether the WebDAV sync-on-startup flow should trigger; the
    /// startup path (`SettingsLoaded`) honors it, the WebUI save path
    /// (`ExternalSettingsLoaded`) deliberately does not.
    fn apply_loaded_settings(&mut self, settings: AppSettings) -> bool {
        if self.commands.is_none() {
            self.observe_probe_settings(&project_settings(Some(&Ok(settings.clone()))));
        }
        if self.commands.is_none() && !settings.language.trim().is_empty() {
            self.observe_language_settings(&project_language(Some(&Ok(settings.clone()))));
        }
        if !settings.theme.trim().is_empty() {
            let preference = ThemePreference::from_setting(&settings.theme);
            self.shell.apply_theme_preference(preference);
        }
        let stored_shortcuts = settings.shortcuts.clone();
        if !stored_shortcuts.is_empty() {
            self.shell.shortcut_registry =
                ShortcutRegistry::from_bindings(stored_shortcuts).normalize();
        }
        self.editor.editor_path = settings.editor_path.clone().map(PathBuf::from);
        self.editor.editor_path_setting = settings.editor_path.unwrap_or_default();
        self.profile.webdav_enabled = settings.webdav.enabled;
        self.profile.webdav_url = settings.webdav.url;
        self.profile.webdav_user = settings.webdav.username;
        self.profile.webdav_pass = settings.webdav.password;
        self.profile.webdav_sync_interval_mins = settings.webdav.sync_interval_mins.to_string();
        self.profile.webdav_sync_on_startup = settings.webdav.sync_on_startup;
        self.runtime.runtime_auto_refresh = settings.runtime_panel.auto_refresh;
        self.runtime.core_channel = normalized_release_channel(&settings.core_channel);
        self.runtime.runtime_panel_delay_sort_order = settings.runtime_panel.delay_sort_order;
        self.runtime.connection_query = settings.runtime_panel.connection_filter;
        self.runtime.connection_sort =
            ConnectionSortKey::from_identifier(&settings.runtime_panel.connection_sort);
        self.diag
            .connections_model
            .edit_query(&self.runtime.connection_query);
        // Both page models only mirror the one typed owner's ranking.
        self.diag
            .connections_model
            .select_sort(self.runtime.connection_sort);
        self.diag
            .closed_connections_model
            .select_sort(self.runtime.connection_sort);
        self.shell.admin_enabled = settings.admin.enabled;
        self.shell.admin_port = settings.admin.port;
        self.shell.admin_port_input = settings.admin.port.to_string();
        // 0.20 OS 系统通知开关镜像（notify.rs 的 system_notify 读它短路）。
        self.shell.notifications_enabled = settings.notifications_enabled;
        self.shell.close_to_tray = settings.close_to_tray;
        self.shell.tray_icon_color_mode = if settings.tray_icon_color_mode == "monochrome" {
            TrayIconColorMode::Monochrome
        } else {
            TrayIconColorMode::Colored
        };
        self.shell.system_proxy_bypass = settings.system_proxy_bypass.unwrap_or_default();
        // DUAL-15-04: restore the persisted Mini HUD placement through the
        // shared contract geometry; the window itself is moved when the host
        // enters HUD mode.
        self.shell.mini_hud_placement = settings.mini_hud;
        self.shell.always_on_top = settings.mini_hud.pinned;
        self.profile.webdav_enabled
            && self.profile.webdav_sync_on_startup
            && !self.profile.webdav_url.trim().is_empty()
            && !self.profile.webdav_user.trim().is_empty()
    }

    /// Settings application and admin host command routing. Unmatched
    /// messages fall through to the next domain in the `update_core` chain.
    pub(super) fn update_core_settings(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::SettingsLoaded(result) => match result {
                Ok(settings) => {
                    let sync_on_startup = self.apply_loaded_settings(settings);
                    let mut tasks = vec![self.apply_admin_server_lifecycle()];
                    if sync_on_startup {
                        tasks.push(Task::done(Message::SyncDownload));
                    }
                    self.refresh_tray();
                    Task::batch(tasks)
                }
                Err(e) => {
                    self.set_error(&e);
                    Task::none()
                }
            },
            Message::ExternalSettingsLoaded(result) => {
                // The admin WebUI saved settings; re-apply without the
                // WebDAV sync-on-startup side effect.
                match result {
                    Ok(settings) => {
                        self.apply_loaded_settings(settings);
                        self.apply_admin_server_lifecycle()
                    }
                    Err(e) => {
                        self.set_error(&e);
                        Task::none()
                    }
                }
            }
            Message::AdminHostCommand(command) => self.handle_admin_host_command(command),
            other => self.update_core_monitoring(other),
        }
    }
}
