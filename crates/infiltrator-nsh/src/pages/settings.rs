//! The Settings page (system-integration slice): the owner's observed
//! shell switches. Close-to-tray and notifications go through the
//! generic typed `UpdateSetting` path, system proxy and TUN through
//! their dedicated intents; the language switcher reads the owner's
//! language-settings readback and writes through `SetLanguage`
//! only while the owner reports it can persist, and the theme
//! switcher writes the owner's theme preference through the same
//! generic path (applying the resolved palette inside the NSH
//! engine is host integration this surface does not have yet).
//! The sidebar switcher writes the owner's expansion preference;
//! painting the collapsed rail in this surface's own sidebar is
//! separate sidebar work. Palette editing is not wired yet.
//! Autostart has no
//! shared intent yet and renders read-only. An `Option` the owner
//! never observed reads as unobserved, never as off.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::shell_sidebar_preference::{
    SidebarExpansionIntent, SidebarExpansionPreference,
};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::theme::ThemePreference;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::nav;
use crate::route::Route;
use crate::store;

pub(crate) fn settings() -> NavPage {
    let heading = store::tr("nav_settings");
    let rows = computed(move || {
        let snapshot = store::snapshot();
        rows_for(&store::locale(), snapshot.as_ref())
    });
    let current_language =
        computed(move || store::snapshot().and_then(|snapshot| published_language(&snapshot)));
    let current_theme =
        computed(move || store::snapshot().map(|snapshot| published_theme(&snapshot)));
    let current_sidebar =
        computed(move || store::snapshot().and_then(|snapshot| published_sidebar(&snapshot)));
    nav_page()
        .title(heading.clone())
        .header(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .p_3()
                .border_b_1()
                .border_b_color(move || theme().border)
                .child(
                    text(move || store::tr("nav_settings"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                ),
        )
        .child(
            view()
                .flex_1()
                .gap_2()
                .p_4()
                .child(
                    text(move || {
                        let snapshot = store::snapshot();
                        summary_line(&store::locale(), snapshot.as_ref())
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(language_switcher(current_language))
                .child(
                    text(move || {
                        language_failure_line(&store::locale(), store::snapshot().as_ref())
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(theme_switcher(current_theme))
                .child(sidebar_switcher(current_sidebar))
                .child(each(
                    move || rows.get(),
                    |row: &Row| row.key(),
                    |row, _depth| {
                        let Row {
                            label,
                            detail,
                            observed,
                            action,
                        } = row.get_untracked();
                        setting_row(label, detail, observed, action)
                    },
                ))
                .child(
                    text(store::tr("nav_tools"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(each(
                    index_rows,
                    |row: &IndexRow| row.key(),
                    |row, _depth| {
                        let IndexRow { label_key, route } = row.get_untracked();
                        button()
                            .on_press(move || nav::push(route))
                            .px_3()
                            .py_2()
                            .rounded(move || theme().radius)
                            .bg(move || theme().sidebar_accent)
                            .child(
                                text(store::tr(label_key)).text_color(move || theme().foreground),
                            )
                    },
                )),
        )
}

/// One entry in the folded-destination index below the switches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct IndexRow {
    label_key: &'static str,
    route: Route,
}

impl IndexRow {
    fn key(&self) -> String {
        format!("index:{:?}", self.route)
    }
}

/// The folded destinations Settings indexes, in registry order.
/// These are the pages the sidebar folds under Settings; each label
/// key comes from the shared navigation owner for that route.
fn index_rows() -> Vec<IndexRow> {
    [
        Route::Dns,
        Route::Doctor,
        Route::AppRouting,
        Route::Sync,
        Route::Tools,
        Route::About,
        Route::Disclaimer,
        Route::Licenses,
    ]
    .into_iter()
    .map(|route| IndexRow {
        // The folded page's own title key, not its sidebar destination
        // (which resolves to Settings for every folded page).
        label_key: route
            .shell_page()
            .map(|page| page.title_key())
            .unwrap_or_else(|| route.navigation_target().label_key()),
        route,
    })
    .collect()
}

/// What pressing a row does, as a typed fact: nothing (read-only or
/// unobserved), or one of the owner's switch paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowAction {
    ReadOnly,
    UpdateSetting { key: SettingKey },
    SetSystemProxy,
    ToggleTun,
}

/// The two generic boolean settings this surface toggles, keyed by
/// the exact strings the shared settings application accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingKey {
    CloseToTray,
    NotificationsEnabled,
}

impl SettingKey {
    fn wire_name(self) -> &'static str {
        match self {
            Self::CloseToTray => "close_to_tray",
            Self::NotificationsEnabled => "notifications_enabled",
        }
    }
}

/// One switch row: label, observed state word, and its typed action.
/// `detail` is resolved at fold time so the row is pure display data.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    label: String,
    detail: String,
    observed: Option<bool>,
    action: RowAction,
}

impl Row {
    fn key(&self) -> String {
        format!("setting:{}:{}", self.label, self.detail)
    }
}

fn setting_row(
    label: String,
    detail: String,
    observed: Option<bool>,
    action: RowAction,
) -> impl IntoElement {
    let mut row = view()
        .flex_row()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .child(text(label).text_color(move || theme().foreground));
    if let Some(intent) = press_intent(action, observed) {
        row = row.child(
            button()
                .on_press(move || dispatch_intent(intent.clone()))
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(text(detail).text_color(move || theme().foreground)),
        );
    } else {
        row = row.child(text(detail).text_color(move || theme().muted_foreground));
    }
    row
}

/// The intent a press sends: the negation of the observed state.
/// Read-only rows and rows whose state was not observed send nothing.
fn press_intent(action: RowAction, observed: Option<bool>) -> Option<CommandIntent> {
    let enabled = observed?;
    Some(match action {
        RowAction::ReadOnly => return None,
        RowAction::UpdateSetting { key } => CommandIntent::UpdateSetting {
            key: key.wire_name().to_owned(),
            value: (!enabled).to_string(),
        },
        RowAction::SetSystemProxy => CommandIntent::SetSystemProxy { enabled: !enabled },
        RowAction::ToggleTun => CommandIntent::ToggleTun { enabled: !enabled },
    })
}

fn dispatch_intent(intent: CommandIntent) {
    spawn(async move {
        if let Err(error) = store::dispatch(intent).await {
            log::warn!("nsh settings: dispatch failed: {error}");
        }
    });
}

/// The owner's published language preference: the selection the
/// switcher renders. `None` is unobserved, never a guessed default.
fn published_language(snapshot: &SurfaceSnapshot) -> Option<LanguagePreference> {
    snapshot.language_settings.preference
}

/// The typed language intent for one switcher press. While the
/// owner reports it cannot persist the choice, no intent is built.
fn language_intent(
    snapshot: &SurfaceSnapshot,
    choice: LanguagePreference,
) -> Option<CommandIntent> {
    if !snapshot.language_settings.can_persist {
        return None;
    }
    Some(CommandIntent::SetLanguage { preference: choice })
}

/// The three shared language choices; the owner's published
/// preference is selected.
fn language_switcher(current_language: Memo<Option<LanguagePreference>>) -> impl IntoElement {
    let mut switcher = view().flex_row().gap_2();
    for choice in LanguagePreference::ALL {
        let label_key = choice.label_key();
        switcher = switcher.child(
            button()
                .selected(move || current_language.get() == Some(choice))
                .on_press(move || {
                    let snapshot = store::snapshot();
                    let Some(intent) = snapshot.as_ref().and_then(|s| language_intent(s, choice))
                    else {
                        return;
                    };
                    dispatch_intent(intent);
                })
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(text(move || store::tr(label_key)).text_color(move || theme().foreground)),
        );
    }
    switcher
}

/// The owner's language-settings failure line, when one is
/// published; empty otherwise.
fn language_failure_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(failure) = snapshot.and_then(|s| s.language_settings.failure.as_ref()) else {
        return String::new();
    };
    format!(
        "{}: {}",
        lang.text("shell_readout_unknown"),
        failure.message
    )
}

/// The owner's published theme preference from the authoritative
/// theme readback every surface consumes.
fn published_theme(snapshot: &SurfaceSnapshot) -> ThemePreference {
    snapshot.theme_readback.preference
}

/// The typed theme intent for one switcher press: the owner's
/// generic setting path under the `theme` key, carrying the
/// preference's canonical setting spelling.
fn theme_intent(choice: ThemePreference) -> CommandIntent {
    CommandIntent::UpdateSetting {
        key: "theme".to_owned(),
        value: choice.as_setting().to_owned(),
    }
}

/// The five shared theme choices; the owner's published
/// preference from the theme readback is selected.
fn theme_switcher(current_theme: Memo<Option<ThemePreference>>) -> impl IntoElement {
    let mut switcher = view().flex_row().gap_2();
    for choice in ThemePreference::ALL {
        let label_key = choice.label_key();
        switcher = switcher.child(
            button()
                .selected(move || current_theme.get() == Some(choice))
                .on_press(move || dispatch_intent(theme_intent(choice)))
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(text(move || store::tr(label_key)).text_color(move || theme().foreground)),
        );
    }
    switcher
}

/// The owner's published sidebar-expansion preference from the
/// settings readback; no settings data reads as unobserved.
fn published_sidebar(snapshot: &SurfaceSnapshot) -> Option<SidebarExpansionPreference> {
    snapshot
        .pages
        .settings
        .data
        .as_ref()
        .map(|data| data.sidebar_expansion)
}

/// The typed sidebar-expansion intent for one switcher press.
fn sidebar_intent(choice: SidebarExpansionPreference) -> CommandIntent {
    CommandIntent::ApplySidebarExpansion {
        intent: SidebarExpansionIntent::Set(choice),
    }
}

/// The two shared sidebar-expansion choices; the owner's published
/// preference is selected.
fn sidebar_switcher(current_sidebar: Memo<Option<SidebarExpansionPreference>>) -> impl IntoElement {
    let mut switcher = view().flex_row().gap_2();
    for choice in SidebarExpansionPreference::ALL {
        let label_key = match choice {
            SidebarExpansionPreference::Expanded => "nav_sidebar_toggle_expand",
            SidebarExpansionPreference::Collapsed => "nav_sidebar_toggle_collapse",
        };
        switcher = switcher.child(
            button()
                .selected(move || current_sidebar.get() == Some(choice))
                .on_press(move || dispatch_intent(sidebar_intent(choice)))
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(text(move || store::tr(label_key)).text_color(move || theme().foreground)),
        );
    }
    switcher
}

fn summary_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    match &snapshot.pages.settings.status {
        PageStatus::Failed { failure } => {
            format!(
                "{}: {}",
                lang.text("shell_readout_unknown"),
                failure.message
            )
        }
        _ if snapshot.pages.settings.data.is_none() => {
            lang.text("shell_readout_unknown").into_owned()
        }
        _ => lang.text("settings_system_integration").into_owned(),
    }
}

fn state_word(lang: &Lang<'_>, observed: Option<bool>) -> String {
    match observed {
        Some(true) => lang.text("enabled").into_owned(),
        Some(false) => lang.text("disabled").into_owned(),
        None => lang.text("shell_readout_unknown").into_owned(),
    }
}

fn rows_for(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let Some(data) = snapshot.pages.settings.data.as_ref() else {
        return Vec::new();
    };
    vec![
        Row {
            label: lang.text("settings_close_to_tray").into_owned(),
            detail: state_word(&lang, data.close_to_tray),
            observed: data.close_to_tray,
            action: if data.close_to_tray.is_some() {
                RowAction::UpdateSetting {
                    key: SettingKey::CloseToTray,
                }
            } else {
                RowAction::ReadOnly
            },
        },
        Row {
            label: lang.text("settings_notifications").into_owned(),
            detail: state_word(&lang, data.notifications_enabled),
            observed: data.notifications_enabled,
            action: if data.notifications_enabled.is_some() {
                RowAction::UpdateSetting {
                    key: SettingKey::NotificationsEnabled,
                }
            } else {
                RowAction::ReadOnly
            },
        },
        Row {
            label: lang.text("system_proxy").into_owned(),
            detail: state_word(&lang, Some(data.system_proxy)),
            observed: Some(data.system_proxy),
            action: RowAction::SetSystemProxy,
        },
        Row {
            label: lang.text("settings_tun_mode_title").into_owned(),
            detail: state_word(&lang, data.tun_enabled),
            observed: data.tun_enabled,
            action: if data.tun_enabled.is_some() {
                RowAction::ToggleTun
            } else {
                RowAction::ReadOnly
            },
        },
        Row {
            label: lang.text("autostart").into_owned(),
            detail: state_word(&lang, Some(data.autostart)),
            observed: Some(data.autostart),
            action: RowAction::ReadOnly,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use infiltrator_contract::surface_snapshot::SettingsPageSnapshot;
    use infiltrator_contract::theme::ThemeSkin;
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::page::PageData;

    fn fixture_snapshot() -> SurfaceSnapshot {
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
                autostart: true,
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
            }),
        };
        snapshot
    }

    #[test]
    fn rows_carry_observed_states_and_unobserved_stays_unobserved() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot));
        assert_eq!(rows.len(), 5);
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
        assert_eq!(rows[4].action, RowAction::ReadOnly);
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
        assert_eq!(
            summary_line("zh-CN", None),
            Lang("zh-CN").text("shell_readout_unknown")
        );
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
}
