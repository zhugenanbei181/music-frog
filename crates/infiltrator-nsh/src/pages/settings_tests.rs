use super::index::index_rows;
use super::palette::{draft_intent, parse_seed, save_intent};
use super::services::{
    port_conflict_intent, port_conflict_lines, service_mode_actionable, service_mode_intent,
    service_mode_line,
};
use super::switchers::{
    log_level_intent, published_log_level_raw, published_tun_stack_raw, tun_stack_intent,
};
use super::*;
use crate::route::Route;
use infiltrator_contract::command::CoreLogLevel;
use infiltrator_contract::lan::{LanSecuritySnapshot, LanSharingSnapshot};
use infiltrator_contract::palette_preference::PalettePreferenceSnapshot;
use infiltrator_contract::palette_preference::SeedColorSource;
use infiltrator_contract::port_conflict::PortConflictSnapshot;
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::SettingsPageSnapshot;
use infiltrator_contract::theme::ThemeSkin;
use lurker_core_contract::error::Failure;
use lurker_core_contract::page::PageData;

pub(super) fn fixture_snapshot() -> SurfaceSnapshot {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SurfaceKind::NshDesktop,
        HostKind::Desktop,
        Failure::unsupported("test host"),
    );
    snapshot.pages.settings = PageData {
        status: PageStatus::Ready,
        data: Some(SettingsPageSnapshot {
            close_to_tray: Some(true),
            notifications_enabled: None,
            language: "zh-CN".to_owned(),
            theme: "system".to_owned(),
            autostart: Some(true),
            system_proxy: false,
            lan_sharing: None,
            lan_security: None,
            ipv6_routing: None,
            pac: Default::default(),
            tun_enabled: Some(false),
            tun_stack: None,
            tun_auto_route: None,
            tun_strict_route: None,
            controller_port: None,
            controller_revision: 0,
            log_level: None,
            core_channel: String::new(),
            mini_hud: Default::default(),
            refresh_current_profile_on_start: false,
            custom_accent_color: None,
            tray_icon_color_mode: Default::default(),
            sidebar_expansion: Default::default(),
            connection_view: Default::default(),
            core_channel_selection: None,
            webdav_credentials: None,
        }),
    };
    snapshot
}

#[test]
fn rows_carry_observed_states_and_unobserved_stays_unobserved() {
    let snapshot = fixture_snapshot();
    let rows = rows_for("zh-CN", Some(&snapshot));
    assert_eq!(rows.len(), 9);
    assert_eq!(rows[0].detail, "已开启");
    assert_eq!(
        rows[0].action,
        RowAction::UpdateSetting {
            key: SettingKey::CloseToTray
        }
    );
    // Never observed: neither on nor off, and not pressable.
    assert_eq!(rows[1].detail, Lang("zh-CN").text("shell_readout_unknown"));
    assert_eq!(rows[1].action, RowAction::ReadOnly);
    assert_eq!(rows[3].detail, "已关闭");
    // The host confirmed the launch-at-login registration, so the row is
    // pressable and the press negates the confirmed state.
    assert_eq!(rows[4].observed, Some(true));
    assert_eq!(rows[4].action, RowAction::SetAutostart);
    assert_eq!(
        press_intent(rows[4].action.clone(), rows[4].observed),
        Some(CommandIntent::SetAutostart { enabled: false })
    );
    // LAN sharing and auth unobserved in the fixture: not pressable.
    assert_eq!(rows[5].observed, None);
    assert_eq!(rows[5].action, RowAction::ReadOnly);
    assert_eq!(rows[6].observed, None);
    assert_eq!(rows[6].action, RowAction::ReadOnly);
    // TUN auto/strict route unobserved in the fixture: not pressable.
    assert_eq!(rows[7].observed, None);
    assert_eq!(rows[7].action, RowAction::ReadOnly);
    assert_eq!(rows[8].observed, None);
    assert_eq!(rows[8].action, RowAction::ReadOnly);
}

#[test]
fn lan_rows_carry_the_readback_and_presses_preserve_it() {
    let mut snapshot = fixture_snapshot();
    if let Some(data) = snapshot.pages.settings.data.as_mut() {
        data.lan_sharing = Some(LanSharingSnapshot {
            enabled: false,
            mixed_port: 7890,
            bind_address: "0.0.0.0".to_owned(),
            revision: 3,
        });
        data.lan_security = Some(LanSecuritySnapshot {
            allowed_ips: vec!["192.168.0.0/16".to_owned()],
            disallowed_ips: vec!["10.0.0.0/8".to_owned()],
            skip_auth_prefixes: vec!["/healthz".to_owned()],
            authentication_enabled: true,
            authentication_user_count: 1,
            authentication_username: Some("u".to_owned()),
            revision: 4,
        });
    }
    let rows = rows_for("zh-CN", Some(&snapshot));
    assert_eq!(
        rows[5].listener,
        Some(LanListener {
            bind_address: "0.0.0.0".to_owned(),
            mixed_port: 7890,
        }),
        "the listener's address and port are their own fields, not one glued line"
    );
    assert_eq!(rows[5].observed, Some(false));
    assert_eq!(
        press_intent(rows[5].action.clone(), rows[5].observed),
        Some(CommandIntent::SetLanSharing {
            enabled: true,
            mixed_port: 7890,
            bind_address: "0.0.0.0".to_owned(),
        }),
        "sharing press negates enabled and preserves the readback listener"
    );
    assert_eq!(rows[6].observed, Some(true));
    assert_eq!(
        press_intent(rows[6].action.clone(), rows[6].observed),
        Some(CommandIntent::SetLanSecurity {
            allowed_ips: vec!["192.168.0.0/16".to_owned()],
            disallowed_ips: vec!["10.0.0.0/8".to_owned()],
            skip_auth_prefixes: vec!["/healthz".to_owned()],
            authentication_enabled: false,
            credentials: None,
        }),
        "auth press negates authentication and preserves the ACL lists untouched"
    );
}

#[test]
fn press_intents_negate_the_observed_state_only() {
    assert_eq!(
        press_intent(
            RowAction::UpdateSetting {
                key: SettingKey::CloseToTray
            },
            Some(true)
        ),
        Some(CommandIntent::UpdateSetting {
            key: "close_to_tray".to_owned(),
            value: "false".to_owned()
        })
    );
    assert_eq!(
        press_intent(RowAction::SetSystemProxy, Some(false)),
        Some(CommandIntent::SetSystemProxy { enabled: true })
    );
    assert_eq!(
        press_intent(RowAction::ToggleTun, Some(false)),
        Some(CommandIntent::ToggleTun { enabled: true })
    );
    assert_eq!(press_intent(RowAction::ReadOnly, Some(true)), None);
    assert_eq!(
        press_intent(
            RowAction::UpdateSetting {
                key: SettingKey::CloseToTray
            },
            None
        ),
        None,
        "an unobserved switch must not be pressable"
    );
}

#[test]
fn index_rows_cover_every_folded_destination() {
    let rows = index_rows();
    let routes: Vec<Route> = rows.iter().map(|row| row.route).collect();
    assert_eq!(
        routes,
        vec![
            Route::Dns,
            Route::Doctor,
            Route::AppRouting,
            Route::Sync,
            Route::Tools,
            Route::About,
            Route::Disclaimer,
            Route::Licenses,
        ]
    );
    assert_eq!(rows[0].label_key, "cmd_nav_dns");
}

#[test]
fn without_a_snapshot_the_page_is_honestly_empty() {
    assert!(rows_for("zh-CN", None).is_empty());
    assert_eq!(settings_status(None), PageStatus::Loading);
}

fn snapshot_with_language(
    preference: Option<LanguagePreference>,
    can_persist: bool,
) -> SurfaceSnapshot {
    let mut snapshot = fixture_snapshot();
    snapshot.language_settings.preference = preference;
    snapshot.language_settings.can_persist = can_persist;
    snapshot
}

#[test]
fn published_language_is_the_owner_readback_untouched() {
    assert_eq!(
        published_language(&snapshot_with_language(
            Some(LanguagePreference::English),
            true
        )),
        Some(LanguagePreference::English)
    );
    assert_eq!(
        published_language(&snapshot_with_language(None, true)),
        None
    );
    assert_eq!(published_language(&fixture_snapshot()), None);
}

#[test]
fn language_intent_requires_the_owner_to_be_able_to_persist() {
    match language_intent(
        &snapshot_with_language(Some(LanguagePreference::English), true),
        LanguagePreference::SimplifiedChinese,
    )
    .unwrap()
    {
        CommandIntent::SetLanguage { preference } => {
            assert_eq!(preference, LanguagePreference::SimplifiedChinese)
        }
        other => panic!("expected a language intent: {other:?}"),
    }
    assert_eq!(
        language_intent(
            &snapshot_with_language(None, false),
            LanguagePreference::System,
        ),
        None,
        "an owner that cannot persist must not be asked"
    );
}

#[test]
fn language_failure_line_surfaces_the_owner_reason() {
    assert_eq!(
        language_failure_line("zh-CN", Some(&fixture_snapshot())),
        ""
    );
    let mut snapshot = snapshot_with_language(None, false);
    snapshot.language_settings.failure = Some(Failure::unsupported("no durable store"));
    let line = language_failure_line("zh-CN", Some(&snapshot));
    assert!(line.contains("no durable store"), "{line}");
    assert_eq!(language_failure_line("zh-CN", None), "");
}

#[test]
fn theme_intent_carries_the_canonical_setting_spelling() {
    match theme_intent(ThemePreference::System) {
        CommandIntent::UpdateSetting { key, value } => {
            assert_eq!(key, "theme");
            assert_eq!(value, "system");
        }
        other => panic!("expected a theme setting intent: {other:?}"),
    }
    match theme_intent(ThemePreference::Fixed(ThemeSkin::Dark)) {
        CommandIntent::UpdateSetting { key, value } => {
            assert_eq!(key, "theme");
            assert_eq!(value, "dark");
        }
        other => panic!("expected a theme setting intent: {other:?}"),
    }
}

#[test]
fn published_theme_is_the_readback_preference() {
    let mut snapshot = fixture_snapshot();
    assert_eq!(published_theme(&snapshot), ThemePreference::System);
    snapshot.theme_readback.preference = ThemePreference::Fixed(ThemeSkin::Forest);
    assert_eq!(
        published_theme(&snapshot),
        ThemePreference::Fixed(ThemeSkin::Forest)
    );
}

#[test]
fn sidebar_intent_sets_the_published_preference() {
    match sidebar_intent(SidebarExpansionPreference::Collapsed) {
        CommandIntent::ApplySidebarExpansion {
            intent: SidebarExpansionIntent::Set(choice),
        } => assert_eq!(choice, SidebarExpansionPreference::Collapsed),
        other => panic!("expected a sidebar-expansion intent: {other:?}"),
    }
    match sidebar_intent(SidebarExpansionPreference::Expanded) {
        CommandIntent::ApplySidebarExpansion {
            intent: SidebarExpansionIntent::Set(choice),
        } => assert_eq!(choice, SidebarExpansionPreference::Expanded),
        other => panic!("expected a sidebar-expansion intent: {other:?}"),
    }
}

#[test]
fn published_sidebar_is_the_settings_readback() {
    let mut snapshot = fixture_snapshot();
    assert_eq!(
        published_sidebar(&snapshot),
        Some(SidebarExpansionPreference::Expanded)
    );
    if let Some(data) = snapshot.pages.settings.data.as_mut() {
        data.sidebar_expansion = SidebarExpansionPreference::Collapsed;
    }
    assert_eq!(
        published_sidebar(&snapshot),
        Some(SidebarExpansionPreference::Collapsed)
    );
    assert_eq!(
        published_sidebar(&SurfaceSnapshot::unavailable(
            SurfaceKind::NshDesktop,
            HostKind::Desktop,
            Failure::unsupported("test host"),
        )),
        None
    );
}

fn snapshot_with_palette(
    seed: SeedColorSource,
    style: PaletteStylePreference,
    revision: u64,
    has_unsaved_draft: bool,
) -> SurfaceSnapshot {
    let mut snapshot = fixture_snapshot();
    snapshot.palette_preference = PalettePreferenceSnapshot {
        seed,
        style,
        revision,
        has_unsaved_draft,
        last_saved_epoch_ms: 0,
    };
    snapshot
}

#[test]
fn seed_text_round_trips_through_the_draft_parser() {
    assert_eq!(seed_text(SeedColorSource::FollowTheme), "");
    assert_eq!(
        seed_text(SeedColorSource::Custom { rgb: 0x00A0B0 }),
        "00A0B0"
    );
    assert_eq!(parse_seed(""), Some(SeedColorSource::FollowTheme));
    assert_eq!(
        parse_seed(" #aabbcc "),
        Some(SeedColorSource::Custom { rgb: 0xAA_BB_CC })
    );
    assert_eq!(parse_seed("GGGGGG"), None);
    assert_eq!(parse_seed("1234567"), None);
}

#[test]
fn palette_draft_intent_is_fenced_to_the_saved_revision() {
    let snapshot = snapshot_with_palette(
        SeedColorSource::FollowTheme,
        PaletteStylePreference::Vibrant,
        3,
        false,
    );
    match draft_intent(&snapshot, "FF8800", PaletteStylePreference::Expressive).unwrap() {
        CommandIntent::UpdatePalettePreferenceDraft { command } => {
            assert_eq!(command.revision, 3);
            assert_eq!(command.seed, SeedColorSource::Custom { rgb: 0xFF_88_00 });
            assert_eq!(command.style, PaletteStylePreference::Expressive);
        }
        other => panic!("expected a palette draft intent: {other:?}"),
    }
    assert_eq!(
        draft_intent(&snapshot, "not-hex!", PaletteStylePreference::Vibrant),
        None
    );
}

#[test]
fn palette_save_intent_requires_an_unsaved_draft() {
    let saved = snapshot_with_palette(
        SeedColorSource::FollowTheme,
        PaletteStylePreference::TonalSpot,
        5,
        false,
    );
    assert_eq!(save_intent(&saved), None);
    let drafted = snapshot_with_palette(
        SeedColorSource::Custom { rgb: 0x112233 },
        PaletteStylePreference::Rainbow,
        5,
        true,
    );
    match save_intent(&drafted).unwrap() {
        CommandIntent::SavePalettePreference { command } => {
            assert_eq!(command.revision, 5)
        }
        other => panic!("expected a palette save intent: {other:?}"),
    }
}

#[test]
fn port_conflict_lines_render_the_shared_format_and_intent() {
    use infiltrator_contract::port_conflict::{PortBinding, PortConflict};
    assert_eq!(
        port_conflict_intent(),
        CommandIntent::RepairPortConflicts,
        "the probe button dispatches the shared repair intent"
    );
    let unprobed = port_conflict_lines("zh-CN", &PortConflictSnapshot::default());
    assert_eq!(
        unprobed,
        vec![Lang("zh-CN").text("core_status_not_probed").into_owned()],
        "an unprobed snapshot says so instead of listing nothing silently"
    );
    let probed = PortConflictSnapshot {
        revision: 1,
        conflicts: vec![PortConflict {
            binding: PortBinding::MixedProxy,
            port: 7890,
            available: false,
            owner_pid: Some(4242),
            owner_name: Some("otherapp".to_owned()),
            can_release: false,
        }],
    };
    let lines = port_conflict_lines("zh-CN", &probed);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains("7890"), "{}", lines[0]);
    assert!(lines[0].contains("4242"), "{}", lines[0]);
}

#[test]
fn log_level_readback_parses_and_intent_carries_the_level() {
    let mut snapshot = fixture_snapshot();
    assert_eq!(published_log_level_raw(&snapshot), None);
    if let Some(data) = snapshot.pages.settings.data.as_mut() {
        data.log_level = Some("warn".to_owned());
    }
    assert_eq!(
        published_log_level_raw(&snapshot).as_deref(),
        Some("warn"),
        "the raw readback passes through untouched"
    );
    assert_eq!(
        log_level_intent(CoreLogLevel::Warn),
        CommandIntent::SetCoreLogLevel {
            level: CoreLogLevel::Warn,
        }
    );
    if let Some(data) = snapshot.pages.settings.data.as_mut() {
        data.log_level = Some("bogus".to_owned());
    }
    assert_eq!(
        published_log_level_raw(&snapshot).as_deref(),
        Some("bogus"),
        "an unparseable readback stays raw instead of guessing a level"
    );
}

#[test]
fn tun_stack_readback_passes_through_and_intent_carries_the_stack() {
    use infiltrator_contract::tun::TunStack;
    let mut snapshot = fixture_snapshot();
    assert_eq!(published_tun_stack_raw(&snapshot), None);
    if let Some(data) = snapshot.pages.settings.data.as_mut() {
        data.tun_stack = Some("mixed".to_owned());
    }
    assert_eq!(
        published_tun_stack_raw(&snapshot).as_deref(),
        Some("mixed"),
        "the raw readback passes through untouched"
    );
    assert_eq!(
        tun_stack_intent(TunStack::Mixed),
        CommandIntent::SetTunStack {
            stack: TunStack::Mixed,
        }
    );
    let selectable: Vec<TunStack> = TunStack::choices()
        .into_iter()
        .filter(|choice| choice.selectable)
        .map(|choice| choice.stack)
        .collect();
    assert_eq!(
        selectable,
        vec![TunStack::Gvisor, TunStack::System, TunStack::Mixed],
        "the reference-only LWIP entry is never offered as live"
    );
}

#[test]
fn tun_route_presses_negate_the_observed_state() {
    assert_eq!(
        press_intent(RowAction::ToggleTunAutoRoute, Some(true)),
        Some(CommandIntent::SetTunAutoRoute { enabled: false })
    );
    assert_eq!(
        press_intent(RowAction::ToggleTunStrictRoute, Some(false)),
        Some(CommandIntent::SetTunStrictRoute { enabled: true })
    );
    assert_eq!(press_intent(RowAction::ToggleTunAutoRoute, None), None);
}

#[test]
fn service_mode_line_and_gate_follow_the_readback() {
    use infiltrator_contract::service_mode::{
        ServiceModePlatform, ServiceModeSnapshot, ServiceModeState,
    };
    assert_eq!(
        service_mode_intent(),
        CommandIntent::PrepareServiceMode,
        "the prepare button dispatches the shared intent"
    );
    let ready = ServiceModeSnapshot {
        platform: ServiceModePlatform::LinuxPolkit,
        state: ServiceModeState::Ready,
    };
    assert!(
        !service_mode_actionable(&ready),
        "a ready service mode offers no preparation"
    );
    let line = service_mode_line("zh-CN", &ready);
    assert!(line.contains("Linux Polkit"), "{line}");
    let expected = Lang("zh-CN").text("core_service_ready").into_owned();
    assert!(
        line.ends_with(&expected),
        "the state word comes from the shared formatter: {line}"
    );
    let not_installed = ServiceModeSnapshot {
        state: ServiceModeState::NotInstalled,
        ..ready
    };
    assert!(
        service_mode_actionable(&not_installed),
        "a not-installed service mode is actionable"
    );
}
