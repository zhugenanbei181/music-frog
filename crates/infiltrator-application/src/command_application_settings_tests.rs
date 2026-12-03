//! Headless tests for the shared `UpdateSetting` write path: appearance
//! preferences and global shortcut capture (DUAL-15-06/15-09).
//!
//! An in-memory `SettingsStore` proves the application validates and
//! canonicalises both values instead of persisting whatever string a surface
//! happened to send.

use super::*;
use async_trait::async_trait;
use infiltrator_contract::connection_view_preference::{
    CONNECTION_COLUMN_WIDTH_STEP_PX, ConnectionColumn, ConnectionColumnWidthDelta,
    ConnectionViewIntent, ConnectionViewMode, ConnectionViewPreference,
};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::mini_hud::MiniHudPlacement;
use infiltrator_contract::runtime_settings::RuntimeProbeSettings;
use infiltrator_contract::shell_sidebar_preference::{
    SidebarExpansionIntent, SidebarExpansionPreference,
};
use infiltrator_contract::shortcuts::ShortcutAction;
use infiltrator_domain::settings::AppSettings;
use infiltrator_ports::settings_store::SettingsStore;
use lurker_core_ports::error::PortError;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct FakeSettingsStore {
    settings: Mutex<AppSettings>,
    reject_save: AtomicBool,
}

#[async_trait]
impl SettingsStore for FakeSettingsStore {
    async fn load(&self) -> Result<AppSettings, PortError> {
        Ok(self.settings.lock().expect("settings lock").clone())
    }

    async fn load_hydrated(&self) -> Result<AppSettings, PortError> {
        self.load().await
    }

    async fn save(&self, settings: &AppSettings) -> Result<(), PortError> {
        if self.reject_save.load(Ordering::SeqCst) {
            return Err(PortError::Io("probe settings write denied".into()));
        }
        *self.settings.lock().expect("settings lock") = settings.clone();
        Ok(())
    }
}

fn settings_application() -> (CommandApplication, Arc<FakeSettingsStore>) {
    let store = Arc::new(FakeSettingsStore::default());
    let application =
        CommandApplication::new().with_settings(SettingsApplication::new(store.clone()));
    (application, store)
}

#[test]
fn the_persisted_settings_owner_is_exposed_to_core_consumers() {
    let (application, _store) = settings_application();
    assert!(application.settings_application().is_ok());
}

#[tokio::test]
async fn theme_writes_are_validated_and_canonicalised() {
    let (application, store) = settings_application();

    application
        .execute(CommandIntent::UpdateSetting {
            key: "theme".to_owned(),
            value: "EyeForest".to_owned(),
        })
        .await
        .expect("aliases resolve to a canonical skin");
    assert_eq!(store.settings.lock().expect("lock").theme, "forest");

    application
        .execute(CommandIntent::UpdateSetting {
            key: "theme".to_owned(),
            value: "system".to_owned(),
        })
        .await
        .expect("system is a preference");
    assert_eq!(store.settings.lock().expect("lock").theme, "system");

    let failure = application
        .execute(CommandIntent::UpdateSetting {
            key: "theme".to_owned(),
            value: "banana".to_owned(),
        })
        .await
        .expect_err("unknown skins are rejected");
    assert_eq!(failure.code, ErrorCode::InvalidInput);
    assert_eq!(store.settings.lock().expect("lock").theme, "system");
}

#[tokio::test]
async fn open_logs_writes_the_persisted_navigation_capability_owner() {
    let (application, store) = settings_application();
    assert!(store.settings.lock().expect("lock").open_logs);

    application
        .execute(CommandIntent::UpdateSetting {
            key: "open_logs".to_owned(),
            value: "false".to_owned(),
        })
        .await
        .expect("open_logs is a persisted boolean");
    assert!(!store.settings.lock().expect("lock").open_logs);

    let failure = application
        .execute(CommandIntent::UpdateSetting {
            key: "open_logs".to_owned(),
            value: "maybe".to_owned(),
        })
        .await
        .expect_err("non-boolean values are rejected");
    assert_eq!(failure.code, ErrorCode::InvalidInput);
    assert!(!store.settings.lock().expect("lock").open_logs);
}

#[tokio::test]
async fn shortcut_capture_persists_and_rejects_conflicts() {
    let (application, store) = settings_application();

    application
        .execute(CommandIntent::UpdateSetting {
            key: "shortcut.toggle_tun".to_owned(),
            value: "Ctrl+Alt+Y".to_owned(),
        })
        .await
        .expect("free chord capture");
    let settings = store.settings.lock().expect("lock").clone();
    let captured = settings
        .shortcuts
        .iter()
        .find(|binding| binding.action == ShortcutAction::ToggleTun)
        .expect("captured binding")
        .chord
        .display_string(false);
    assert_eq!(captured, "Ctrl+Alt+Y");

    let conflict = application
        .execute(CommandIntent::UpdateSetting {
            key: "shortcut.toggle_mini_hud".to_owned(),
            value: "Ctrl+Alt+Y".to_owned(),
        })
        .await
        .expect_err("occupied chord");
    assert_eq!(conflict.code, ErrorCode::InvalidInput);
    assert!(conflict.message.contains("shortcut conflict"));

    let unknown = application
        .execute(CommandIntent::UpdateSetting {
            key: "shortcut.banana".to_owned(),
            value: "Ctrl+K".to_owned(),
        })
        .await
        .expect_err("unknown action");
    assert_eq!(unknown.code, ErrorCode::InvalidInput);

    let malformed = application
        .execute(CommandIntent::UpdateSetting {
            key: "shortcut.toggle_tun".to_owned(),
            value: "Ctrl+Alt+Delete".to_owned(),
        })
        .await
        .expect_err("multi-letter key");
    assert_eq!(malformed.code, ErrorCode::InvalidInput);
}

#[tokio::test]
async fn mini_hud_placement_writes_are_validated_per_field() {
    let (application, store) = settings_application();

    for (key, value) in [("mini_hud.x", "320"), ("mini_hud.y", "-40")] {
        application
            .execute(CommandIntent::UpdateSetting {
                key: key.to_owned(),
                value: value.to_owned(),
            })
            .await
            .expect("coordinate write");
    }
    application
        .execute(CommandIntent::UpdateSetting {
            key: "mini_hud.pinned".to_owned(),
            value: "true".to_owned(),
        })
        .await
        .expect("pin write");

    let placement = store.settings.lock().expect("lock").mini_hud;
    assert_eq!(
        placement,
        MiniHudPlacement {
            x: 320,
            y: -40,
            pinned: true,
        }
    );

    let bad_coordinate = application
        .execute(CommandIntent::UpdateSetting {
            key: "mini_hud.x".to_owned(),
            value: "left".to_owned(),
        })
        .await
        .expect_err("reject a non-numeric coordinate");
    assert_eq!(bad_coordinate.code, ErrorCode::InvalidInput);

    let bad_field = application
        .execute(CommandIntent::UpdateSetting {
            key: "mini_hud.z".to_owned(),
            value: "1".to_owned(),
        })
        .await
        .expect_err("reject an unknown HUD field");
    assert_eq!(bad_field.code, ErrorCode::InvalidInput);
    // Rejected writes leave the stored placement untouched.
    assert_eq!(store.settings.lock().expect("lock").mini_hud.x, 320);
}

#[tokio::test]
async fn runtime_probe_settings_persist_preserve_unrelated_settings_and_refuse_failed_writes() {
    let (application, store) = settings_application();
    let original = store.settings.lock().unwrap().clone();
    let probe_settings =
        RuntimeProbeSettings::new("https://probe.example.test/check", 60_000).unwrap();
    let intent = CommandIntent::SetRuntimeProbeSettings {
        settings: probe_settings.clone(),
    };
    application.execute(intent.clone()).await.unwrap();
    let stored = store.settings.lock().unwrap().clone();
    assert_eq!(stored.runtime_panel.probe_settings, probe_settings);
    assert_eq!(stored.theme, original.theme);
    assert_eq!(
        stored.runtime_panel.connection_sort,
        original.runtime_panel.connection_sort
    );
    assert!(RuntimeProbeSettings::new("https://probe.example.test/check", 0).is_err());
    assert_eq!(*store.settings.lock().unwrap(), stored);
    store.reject_save.store(true, Ordering::SeqCst);
    let failure = application
        .execute(CommandIntent::SetRuntimeProbeSettings {
            settings: RuntimeProbeSettings::default(),
        })
        .await
        .unwrap_err();
    assert_eq!(failure.code, ErrorCode::Storage);
    assert!(failure.retryable);
    assert_eq!(*store.settings.lock().unwrap(), stored);
    store.reject_save.store(false, Ordering::SeqCst);
    application.execute(intent.clone()).await.unwrap();
    let failure = CommandApplication::new().execute(intent).await.unwrap_err();
    assert_eq!(failure.code, ErrorCode::NotReady);
}

#[tokio::test]
async fn language_commands_canonicalize_and_persist_only_after_success_without_overwriting_unrelated_settings()
 {
    let (application, store) = settings_application();
    for (raw, expected) in [("en", "en-US"), (" ZH_cn ", "zh-CN"), ("SYSTEM", "system")] {
        application
            .execute(CommandIntent::UpdateSetting {
                key: "language".into(),
                value: raw.into(),
            })
            .await
            .unwrap();
        assert_eq!(store.settings.lock().unwrap().language, expected);
    }
    let original = store.settings.lock().unwrap().clone();
    for invalid in ["", "unsupported", "zh-TW"] {
        assert_eq!(
            application
                .execute(CommandIntent::UpdateSetting {
                    key: "language".into(),
                    value: invalid.into()
                })
                .await
                .unwrap_err()
                .code,
            ErrorCode::InvalidInput
        );
        assert_eq!(*store.settings.lock().unwrap(), original);
    }
    store.reject_save.store(true, Ordering::SeqCst);
    assert_eq!(
        application
            .execute(CommandIntent::SetLanguage {
                preference: LanguagePreference::English
            })
            .await
            .unwrap_err()
            .code,
        ErrorCode::Storage
    );
    assert_eq!(*store.settings.lock().unwrap(), original);
    store.reject_save.store(false, Ordering::SeqCst);
    application
        .execute(CommandIntent::SetLanguage {
            preference: LanguagePreference::English,
        })
        .await
        .unwrap();
    let mut expected = original;
    expected.language = "en-US".into();
    assert_eq!(*store.settings.lock().unwrap(), expected);
    assert_eq!(
        CommandApplication::new()
            .execute(CommandIntent::SetLanguage {
                preference: LanguagePreference::English
            })
            .await
            .unwrap_err()
            .code,
        ErrorCode::NotReady
    );
}

#[tokio::test]
async fn refresh_profile_on_start_and_custom_accent_color_are_validated_and_persisted() {
    let (application, store) = settings_application();

    // 1. refresh_current_profile_on_start
    application
        .execute(CommandIntent::UpdateSetting {
            key: "refresh_current_profile_on_start".into(),
            value: "true".into(),
        })
        .await
        .unwrap();
    assert!(
        store
            .settings
            .lock()
            .unwrap()
            .refresh_current_profile_on_start
    );

    application
        .execute(CommandIntent::UpdateSetting {
            key: "refresh_profile_on_start".into(),
            value: "false".into(),
        })
        .await
        .unwrap();
    assert!(
        !store
            .settings
            .lock()
            .unwrap()
            .refresh_current_profile_on_start
    );

    // Invalid boolean is rejected
    assert_eq!(
        application
            .execute(CommandIntent::UpdateSetting {
                key: "refresh_current_profile_on_start".into(),
                value: "not_a_bool".into(),
            })
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );

    // 2. custom_accent_color
    application
        .execute(CommandIntent::UpdateSetting {
            key: "custom_accent_color".into(),
            value: "#016888".into(),
        })
        .await
        .unwrap();
    assert_eq!(
        store
            .settings
            .lock()
            .unwrap()
            .custom_accent_color
            .as_deref(),
        Some("#016888")
    );

    // Bare hex without hash is normalized
    application
        .execute(CommandIntent::UpdateSetting {
            key: "custom_accent_color".into(),
            value: "FF5733".into(),
        })
        .await
        .unwrap();
    assert_eq!(
        store
            .settings
            .lock()
            .unwrap()
            .custom_accent_color
            .as_deref(),
        Some("#FF5733")
    );

    // "none" resets to None
    application
        .execute(CommandIntent::UpdateSetting {
            key: "custom_accent_color".into(),
            value: "none".into(),
        })
        .await
        .unwrap();
    assert_eq!(store.settings.lock().unwrap().custom_accent_color, None);

    // Invalid hex is rejected
    assert_eq!(
        application
            .execute(CommandIntent::UpdateSetting {
                key: "custom_accent_color".into(),
                value: "invalid_hex".into(),
            })
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );
}

#[tokio::test]
async fn sidebar_expansion_intents_persist_one_typed_preference() {
    let (application, store) = settings_application();

    assert_eq!(
        store.settings.lock().expect("lock").sidebar_expansion,
        SidebarExpansionPreference::Expanded
    );

    application
        .execute(CommandIntent::ApplySidebarExpansion {
            intent: SidebarExpansionIntent::Toggle,
        })
        .await
        .expect("toggle applies to the settings owner");
    assert_eq!(
        store.settings.lock().expect("lock").sidebar_expansion,
        SidebarExpansionPreference::Collapsed
    );

    application
        .execute(CommandIntent::ApplySidebarExpansion {
            intent: SidebarExpansionIntent::Set(SidebarExpansionPreference::Expanded),
        })
        .await
        .expect("a typed set applies to the settings owner");
    assert_eq!(
        store.settings.lock().expect("lock").sidebar_expansion,
        SidebarExpansionPreference::Expanded
    );
}

#[tokio::test]
async fn connection_view_defaults_to_one_persisted_typed_preference() {
    let (_application, store) = settings_application();

    assert_eq!(
        store.settings.lock().expect("lock").connection_view,
        ConnectionViewPreference::default()
    );
    assert_eq!(
        store.settings.lock().expect("lock").connection_view.mode,
        ConnectionViewMode::List
    );
    assert_eq!(
        store
            .settings
            .lock()
            .expect("lock")
            .connection_view
            .visible_columns
            .wire_ids(),
        ConnectionViewPreference::default()
            .visible_columns
            .wire_ids()
    );
}

#[tokio::test]
async fn connection_view_intents_write_the_exact_typed_preference_to_the_store() {
    let (application, store) = settings_application();

    application
        .execute(CommandIntent::ApplyConnectionViewPreference {
            intent: ConnectionViewIntent::SetViewMode {
                mode: ConnectionViewMode::Table,
            },
        })
        .await
        .expect("typed view mode applies");
    let after_mode = store.settings.lock().expect("lock").connection_view.clone();
    assert_eq!(after_mode.mode, ConnectionViewMode::Table);
    assert_eq!(
        after_mode.visible_columns.wire_ids(),
        ConnectionViewPreference::default()
            .visible_columns
            .wire_ids()
    );

    application
        .execute(CommandIntent::ApplyConnectionViewPreference {
            intent: ConnectionViewIntent::ToggleColumn {
                column: ConnectionColumn::Status,
            },
        })
        .await
        .expect("typed visible-column toggle applies");
    let after_toggle = store.settings.lock().expect("lock").connection_view.clone();
    assert_eq!(after_toggle.mode, ConnectionViewMode::Table);
    assert!(
        !after_toggle
            .visible_columns
            .contains(ConnectionColumn::Status)
    );
    assert_eq!(
        after_toggle.visible_columns.wire_ids(),
        [
            "establishTime",
            "type",
            "host",
            "process",
            "rule",
            "proxyChain",
            "remoteDestination",
            "uploadSpeed",
            "downloadSpeed",
            "upload",
            "download",
        ]
    );

    application
        .execute(CommandIntent::ApplyConnectionViewPreference {
            intent: ConnectionViewIntent::ResetColumns,
        })
        .await
        .expect("typed column reset applies");
    let after_reset = store.settings.lock().expect("lock").connection_view.clone();
    assert_eq!(after_reset.mode, ConnectionViewMode::Table);
    assert_eq!(
        after_reset.visible_columns.wire_ids(),
        ConnectionViewPreference::default()
            .visible_columns
            .wire_ids()
    );
}

#[tokio::test]
async fn connection_view_readback_equals_the_persisted_store_value() {
    let (application, store) = settings_application();

    application
        .execute(CommandIntent::ApplyConnectionViewPreference {
            intent: ConnectionViewIntent::SetViewMode {
                mode: ConnectionViewMode::Table,
            },
        })
        .await
        .expect("typed view mode applies");
    application
        .execute(CommandIntent::ApplyConnectionViewPreference {
            intent: ConnectionViewIntent::ToggleColumn {
                column: ConnectionColumn::DnsMode,
            },
        })
        .await
        .expect("typed visible-column addition applies");

    let stored = store.settings.lock().expect("lock").connection_view.clone();
    let readback = application
        .settings()
        .expect("settings application is composed")
        .load()
        .await
        .expect("settings store readback")
        .connection_view;
    assert_eq!(readback, stored);
    assert_eq!(readback.mode, ConnectionViewMode::Table);
    assert_eq!(
        readback.visible_columns.wire_ids().last().copied(),
        Some("dnsMode")
    );
}

#[tokio::test]
async fn connection_column_width_is_written_and_read_back_by_the_settings_owner() {
    let (application, store) = settings_application();

    application
        .execute(CommandIntent::ApplyConnectionViewPreference {
            intent: ConnectionViewIntent::ResizeColumn {
                column: ConnectionColumn::Host,
                delta: ConnectionColumnWidthDelta::Wider,
            },
        })
        .await
        .expect("typed width adjustment applies");

    let stored = store.settings.lock().expect("lock").connection_view.clone();
    assert_eq!(
        stored.visible_columns.width(ConnectionColumn::Host).px(),
        ConnectionColumn::Host.default_width_px() + CONNECTION_COLUMN_WIDTH_STEP_PX
    );
    let readback = application
        .settings()
        .expect("settings application is composed")
        .load()
        .await
        .expect("settings store readback")
        .connection_view;
    assert_eq!(readback, stored);
}

#[tokio::test]
async fn removing_the_last_connection_view_column_fails_without_changing_the_store() {
    let (application, store) = settings_application();
    let single_column =
        ConnectionViewPreference::from_wire("table", &["host"]).expect("single column is valid");
    *store.settings.lock().expect("lock") = AppSettings {
        connection_view: single_column.clone(),
        ..AppSettings::default()
    };

    let failure = application
        .execute(CommandIntent::ApplyConnectionViewPreference {
            intent: ConnectionViewIntent::ToggleColumn {
                column: ConnectionColumn::Host,
            },
        })
        .await
        .expect_err("removing the last visible column is rejected");
    assert_eq!(failure.code, ErrorCode::InvalidInput);
    assert_eq!(
        store.settings.lock().expect("lock").connection_view,
        single_column
    );
}
