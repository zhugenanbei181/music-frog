//! Settings delegates persistence to the owner. Unobserved values never
//! become default switches; tools remain reachable without a connection.

use super::{runtime::entry, workspace_status};
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::command_catalogue::ShellPage;
use infiltrator_contract::design_resources::TextRole;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::palette_preference::PaletteStylePreference;
use infiltrator_contract::port_conflict::PortConflictSnapshot;
use infiltrator_contract::service_mode::{ServiceModeSnapshot, ServiceModeState};
use infiltrator_contract::shell_navigation::pages_folded_under;
use infiltrator_contract::shell_sidebar_preference::{
    SidebarExpansionIntent, SidebarExpansionPreference,
};
use infiltrator_contract::surface_snapshot::{SettingsPageSnapshot, SurfaceSnapshot};
use infiltrator_contract::system_toggle::SystemToggleState;
use infiltrator_contract::theme::ThemePreference;
use infiltrator_presentation::settings_status_projection::{
    format_port_conflicts, format_service_mode,
};
use infiltrator_presentation::system_toggle_projection;
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::page::PageStatus;
use lurker_core_contract::redact::redact_line;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::components::ui::{self, Tone};
use crate::nav;
use crate::route::Route;
use crate::store;

#[path = "settings_palette.rs"]
mod palette;
use self::palette::{palette_editor, seed_text};
#[path = "settings_network.rs"]
mod network;
#[path = "settings_switchers.rs"]
mod switchers;
#[path = "settings_tun_permission.rs"]
mod tun_permission;

pub(crate) fn settings() -> NavPage {
    let heading = store::tr("nav_settings");
    let rows = computed(|| store::read(|s| rows_for(&store::locale(), s)));
    let port_lines = computed(|| {
        store::read(|s| {
            s.map(|s| port_conflict_lines(&store::locale(), &s.port_conflicts))
                .unwrap_or_default()
        })
    });
    let current_language = computed(|| store::read(|s| s.and_then(published_language)));
    let current_theme = computed(|| store::read(|s| s.map(published_theme)));
    let current_sidebar = computed(|| store::read(|s| s.and_then(published_sidebar)));
    let current_log_level =
        computed(|| store::read(|s| s.and_then(switchers::published_log_level_raw)));
    let current_tun_stack =
        computed(|| store::read(|s| s.and_then(switchers::published_tun_stack_raw)));
    let draft_style = signal(PaletteStylePreference::TonalSpot);
    let draft_seed = signal(String::new());
    let seeded_revision = signal(None::<u64>);
    // Seed the palette draft exactly once per saved revision: a
    // snapshot refresh of the same save never clobbers edits, and a
    // new save reseeds from its readback.
    effect(move || {
        let Some(snapshot) = store::snapshot() else {
            return;
        };
        let preferences = snapshot.palette_preference;
        if seeded_revision.get() != Some(preferences.revision) {
            seeded_revision.set(Some(preferences.revision));
            draft_style.set(preferences.style);
            draft_seed.set(seed_text(preferences.seed));
        }
    });
    nav_page().title(heading.clone()).child(
        scroll().flex_1().child(
            view()
                .flex_col()
                .gap_3()
                .p_4()
                .child(workspace_status::banner(
                    "settings-observation",
                    "nav_settings",
                    "workspace_settings_empty",
                    || store::read(settings_status),
                ))
                .child(
                    ui::surface_card()
                        .child(section_title("settings_workspace_title"))
                        .child(index_links()),
                )
                .child(
                    ui::surface_card()
                        .child(section_title("settings_general_title"))
                        .child(
                            view()
                                .flex_col()
                                .gap_1()
                                .child(field_label("settings_language_label", "界面语言"))
                                .child(language_switcher(current_language)),
                        )
                        .child(
                            when(
                                || {
                                    !language_failure_line(
                                        &store::locale(),
                                        store::snapshot().as_ref(),
                                    )
                                    .is_empty()
                                },
                                || {
                                    text(move || {
                                        language_failure_line(
                                            &store::locale(),
                                            store::snapshot().as_ref(),
                                        )
                                    })
                                    .text_color(move || theme().muted_foreground)
                                },
                            )
                            .otherwise(view),
                        )
                        .child(
                            view()
                                .flex_col()
                                .gap_1()
                                .child(field_label("settings_theme_label", "外观主题"))
                                .child(theme_switcher(current_theme)),
                        )
                        .child(
                            view()
                                .flex_col()
                                .gap_1()
                                .child(field_label("settings_sidebar_label", "侧栏形态"))
                                .child(sidebar_switcher(current_sidebar)),
                        ),
                )
                .child(
                    ui::surface_card()
                        .child(switchers::log_level_switcher(current_log_level))
                        .child(switchers::tun_stack_switcher(current_tun_stack)),
                )
                .child(tun_permission::panel())
                .child(palette_editor(draft_style, draft_seed))
                .child(each(
                    move || rows.get(),
                    |row: &Row| row.key,
                    move |row, _| setting_row(row, rows),
                ))
                .child(network::controller())
                .child(network::runtime_probe_settings())
                .child(network::network())
                .child(network::recovery())
                .child(network::pac_editor())
                .child(port_conflict_section(port_lines))
                .child(service_mode_section()),
        ),
    )
}

fn section_title(key: &'static str) -> impl IntoElement {
    text(move || store::tr(key))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(|| theme().foreground)
}

fn field_label(key: &'static str, zh_fallback: &'static str) -> impl IntoElement {
    text(move || {
        let translated = store::tr(key);
        if translated == key {
            Lang(&store::locale()).tr(zh_fallback).into_owned()
        } else {
            translated
        }
    })
    .text_size(ui::role_size(TextRole::Caption))
    .text_color(|| theme().muted_foreground)
}

fn index_links() -> impl IntoElement {
    let mut links = view().flex_row().flex_wrap().gap_2().child(entry());
    for IndexRow { label_key, route } in index_rows() {
        let opener = element_ref();
        links = links.child(
            button()
                .test_id(&format!("settings-link-{label_key}"))
                .element_ref(&opener)
                .on_press(move || {
                    nav::push_from(route, opener);
                })
                .px_3()
                .py_2()
                .rounded(|| theme().radius)
                .bg(|| theme().sidebar_accent)
                .child(text(move || store::tr(label_key)).text_color(|| theme().foreground)),
        );
    }
    links
}

/// One entry in the folded-destination index below the switches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct IndexRow {
    label_key: &'static str,
    route: Route,
}

/// The folded destinations Settings indexes, in registry order.
/// These are the pages the sidebar folds under Settings; each label
/// key comes from the shared navigation owner for that route.
fn index_rows() -> Vec<IndexRow> {
    pages_folded_under(ShellPage::Settings)
        .into_iter()
        .map(|page| IndexRow {
            label_key: page.title_key(),
            route: Route::from_shell_page(page),
        })
        .collect()
}

/// What pressing a row does, as a typed fact: nothing (read-only or
/// unobserved), or one of the owner's switch paths.
#[derive(Clone, Debug, PartialEq, Eq)]
enum RowAction {
    ReadOnly,
    UpdateSetting {
        key: SettingKey,
    },
    SetSystemProxy,
    ToggleTun,
    ToggleTunAutoRoute,
    ToggleTunStrictRoute,
    /// The host-owned launch-at-login registration (CORE-098).
    SetAutostart,
    SetLanSharing {
        mixed_port: u16,
        bind_address: String,
    },
    SetLanSecurity {
        allowed_ips: Vec<String>,
        disallowed_ips: Vec<String>,
        skip_auth_prefixes: Vec<String>,
    },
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
    key: &'static str,
    label: String,
    detail: String,
    observed: Option<bool>,
    action: RowAction,
}

impl Row {
    fn intent(&self) -> Option<CommandIntent> {
        press_intent(self.action.clone(), self.observed)
    }
}

fn setting_row(row: ReadSignal<Row>, rows: Memo<Vec<Row>>) -> impl IntoElement {
    let busy = signal(false);
    let actionable = computed(move || row.with(|row| row.intent().is_some()));
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .child(text(move || row.with(|row| row.label.clone())).text_color(|| theme().foreground))
        .child(
            button()
                .test_id(&format!("setting-{}", row.get_untracked().key))
                .accessibility_label(move || {
                    row.with(|row| Some(format!("{} · {}", row.label, row.detail).into()))
                })
                .disabled(move || !actionable.get())
                .busy(move || busy.get())
                .on_press(move || {
                    let displayed = row.get_untracked();
                    // A delayed event must not toggle a superseded readback.
                    if rows.with(|latest| latest.contains(&displayed))
                        && let Some(intent) = displayed.intent()
                    {
                        store::run_once(busy, intent);
                    }
                })
                .px_3()
                .py_1()
                .rounded(|| theme().radius)
                .bg(|| theme().sidebar_accent)
                .group()
                .focus_visible(|style| {
                    style
                        .bg(|| theme().primary)
                        .ring(px(2.))
                        .ring_color(|| theme().ring)
                })
                .child(
                    text(move || row.with(|row| row.detail.clone()))
                        .text_color(move || {
                            if actionable.get() {
                                theme().foreground
                            } else {
                                theme().muted_foreground
                            }
                        })
                        .group_focus_visible(|style| {
                            style.text_color(|| theme().primary_foreground)
                        }),
                ),
        )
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
        RowAction::SetAutostart => CommandIntent::SetAutostart { enabled: !enabled },
        RowAction::ToggleTun => CommandIntent::ToggleTun { enabled: !enabled },
        RowAction::ToggleTunAutoRoute => CommandIntent::SetTunAutoRoute { enabled: !enabled },
        RowAction::ToggleTunStrictRoute => CommandIntent::SetTunStrictRoute { enabled: !enabled },
        RowAction::SetLanSharing {
            mixed_port,
            bind_address,
        } => CommandIntent::SetLanSharing {
            enabled: !enabled,
            mixed_port,
            bind_address,
        },
        RowAction::SetLanSecurity {
            allowed_ips,
            disallowed_ips,
            skip_auth_prefixes,
        } => CommandIntent::SetLanSecurity {
            allowed_ips,
            disallowed_ips,
            skip_auth_prefixes,
            authentication_enabled: !enabled,
            credentials: None,
        },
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
    let busy = signal(false);
    let mut switcher = view().flex_row().flex_wrap().gap_2();
    for choice in LanguagePreference::ALL {
        let label_key = choice.label_key();
        switcher = switcher.child(
            button()
                .selected(move || current_language.get() == Some(choice))
                .disabled(move || {
                    busy.get()
                        || current_language.get().is_none()
                        || current_language.get() == Some(choice)
                        || !store::read(|s| s.is_some_and(|s| s.language_settings.can_persist))
                })
                .on_press(move || {
                    let snapshot = store::snapshot();
                    let Some(intent) = snapshot.as_ref().and_then(|s| language_intent(s, choice))
                    else {
                        return;
                    };
                    store::run_once(busy, intent);
                })
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || {
                    if current_language.get() == Some(choice) {
                        ui::tint(Tone::Accent)
                    } else {
                        theme().background
                    }
                })
                .border_1()
                .border_color(move || {
                    if current_language.get() == Some(choice) {
                        ui::tone_border(Tone::Accent)
                    } else {
                        theme().border
                    }
                })
                .child(text(move || store::tr(label_key)).text_color(move || {
                    if current_language.get() == Some(choice) {
                        ui::tone_ink(Tone::Accent)
                    } else {
                        theme().foreground
                    }
                })),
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
    let mut switcher = view().flex_row().flex_wrap().gap_2();
    for choice in ThemePreference::ALL {
        let label_key = choice.label_key();
        switcher = switcher.child(
            button()
                .selected(move || current_theme.get() == Some(choice))
                .disabled(move || {
                    current_theme.get().is_none() || current_theme.get() == Some(choice)
                })
                .on_press(move || dispatch_intent(theme_intent(choice)))
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || {
                    if current_theme.get() == Some(choice) {
                        ui::tint(Tone::Accent)
                    } else {
                        theme().background
                    }
                })
                .border_1()
                .border_color(move || {
                    if current_theme.get() == Some(choice) {
                        ui::tone_border(Tone::Accent)
                    } else {
                        theme().border
                    }
                })
                .child(text(move || store::tr(label_key)).text_color(move || {
                    if current_theme.get() == Some(choice) {
                        ui::tone_ink(Tone::Accent)
                    } else {
                        theme().foreground
                    }
                })),
        );
    }
    switcher
}

/// The owner's published sidebar-expansion preference from the
/// settings readback; no settings data reads as unobserved.
fn published_sidebar(snapshot: &SurfaceSnapshot) -> Option<SidebarExpansionPreference> {
    ready_settings(snapshot).map(|data| data.sidebar_expansion)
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
    let mut switcher = view().flex_row().flex_wrap().gap_2();
    for choice in SidebarExpansionPreference::ALL {
        let label_key = match choice {
            SidebarExpansionPreference::Expanded => "nav_sidebar_toggle_expand",
            SidebarExpansionPreference::Collapsed => "nav_sidebar_toggle_collapse",
        };
        switcher = switcher.child(
            button()
                .selected(move || current_sidebar.get() == Some(choice))
                .disabled(move || {
                    current_sidebar.get().is_none() || current_sidebar.get() == Some(choice)
                })
                .on_press(move || dispatch_intent(sidebar_intent(choice)))
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || {
                    if current_sidebar.get() == Some(choice) {
                        ui::tint(Tone::Accent)
                    } else {
                        theme().background
                    }
                })
                .border_1()
                .border_color(move || {
                    if current_sidebar.get() == Some(choice) {
                        ui::tone_border(Tone::Accent)
                    } else {
                        theme().border
                    }
                })
                .child(text(move || store::tr(label_key)).text_color(move || {
                    if current_sidebar.get() == Some(choice) {
                        ui::tone_ink(Tone::Accent)
                    } else {
                        theme().foreground
                    }
                })),
        );
    }
    switcher
}

/// The typed port-conflict probe/repair intent.
fn port_conflict_intent() -> CommandIntent {
    CommandIntent::RepairPortConflicts
}

/// The shared port-conflict formatter's lines: one line per
/// probed binding, or the single not-probed line when the owner
/// has not probed yet.
fn port_conflict_lines(locale: &str, snapshot: &PortConflictSnapshot) -> Vec<String> {
    format_port_conflicts(snapshot, &Lang(locale))
        .lines()
        .map(str::to_owned)
        .collect()
}

/// The port-conflict section: title, the probe/repair button, and
/// one line per formatted conflict from the owner readback.
fn port_conflict_section(lines: Memo<Vec<String>>) -> impl IntoElement {
    let busy = signal(false);
    view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_3()
                .child(
                    text(move || store::tr("settings_port_conflict_title"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
                    button()
                        .disabled(move || busy.get() || !store::read(|s| s.is_some()))
                        .on_press(move || store::run_once(busy, port_conflict_intent()))
                        .px_3()
                        .py_1()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(move || store::tr("settings_port_conflict_probe_action"))
                                .text_color(move || theme().foreground),
                        ),
                ),
        )
        .child(each(
            move || lines.get(),
            |line: &String| line.clone(),
            |line, _depth| text(line.get_untracked()).text_color(move || theme().muted_foreground),
        ))
}

/// The typed service-mode preparation intent.
fn service_mode_intent() -> CommandIntent {
    CommandIntent::PrepareServiceMode
}

/// The shared service-mode formatter over one readback.
fn service_mode_line(locale: &str, snapshot: &ServiceModeSnapshot) -> String {
    format_service_mode(snapshot, &Lang(locale))
}

/// Do not offer preparation on unsupported or unavailable hosts.
fn service_mode_actionable(snapshot: &ServiceModeSnapshot) -> bool {
    !matches!(
        snapshot.state,
        ServiceModeState::Ready | ServiceModeState::Unavailable | ServiceModeState::Unsupported
    )
}

/// The service-mode section: the formatted platform/state line
/// plus the preparation button while the readback is not Ready.
fn service_mode_section() -> impl IntoElement {
    let busy = signal(false);
    let line = computed(move || {
        store::snapshot()
            .map(|snapshot| service_mode_line(&store::locale(), &snapshot.service_mode))
    });
    let actionable = computed(move || {
        store::snapshot().is_some_and(|snapshot| service_mode_actionable(&snapshot.service_mode))
    });
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_3()
        .child(
            text(move || {
                line.get()
                    .unwrap_or_else(|| store::tr("shell_readout_unknown"))
            })
            .text_color(move || theme().muted_foreground),
        )
        .child(
            when(
                move || actionable.get(),
                move || {
                    button()
                        .disabled(move || busy.get())
                        .on_press(move || store::run_once(busy, service_mode_intent()))
                        .px_3()
                        .py_1()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(move || store::tr("core_prepare_service_action"))
                                .text_color(move || theme().foreground),
                        )
                },
            )
            .otherwise(view),
        )
}

fn settings_status(snapshot: Option<&SurfaceSnapshot>) -> PageStatus {
    workspace_status::status(snapshot.map(|snapshot| &snapshot.pages.settings))
}

fn ready_settings(snapshot: &SurfaceSnapshot) -> Option<&SettingsPageSnapshot> {
    workspace_status::ready(&snapshot.pages.settings)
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
    let Some(data) = ready_settings(snapshot) else {
        return Vec::new();
    };
    // The Settings scalar collapses failed and unsupported reads to off.
    // Only the dedicated host observation can authorize a proxy switch.
    let mut proxy = system_toggle_projection::from_surface(snapshot).system_proxy;
    if let SystemToggleState::Failed { failure } | SystemToggleState::Unsupported { failure } =
        &mut proxy
    {
        failure.message = redact_line(&failure.message, &[])
            .chars()
            .take(240)
            .collect();
    }
    let proxy_enabled = proxy.can_toggle().then(|| proxy.is_enabled());
    vec![
        Row {
            key: "settings_close_to_tray",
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
            key: "settings_notifications",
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
            key: "system_proxy",
            label: lang.text("system_proxy").into_owned(),
            detail: system_toggle_projection::status_label(&proxy, &lang),
            observed: proxy_enabled,
            action: if proxy_enabled.is_some() {
                RowAction::SetSystemProxy
            } else {
                RowAction::ReadOnly
            },
        },
        Row {
            key: "settings_tun_mode_title",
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
            key: "autostart",
            label: lang.text("autostart").into_owned(),
            // The registration lives in the operating system, so this row
            // publishes what the host confirmed and offers the typed write
            // only when the host answered.
            detail: state_word(&lang, data.autostart),
            observed: data.autostart,
            action: if data.autostart.is_some() {
                RowAction::SetAutostart
            } else {
                RowAction::ReadOnly
            },
        },
        Row {
            key: "lan_sharing_enable",
            label: lang.text("lan_sharing_enable").into_owned(),
            detail: match &data.lan_sharing {
                Some(sharing) => format!(
                    "{} · {}:{}",
                    state_word(&lang, Some(sharing.enabled)),
                    sharing.bind_address,
                    sharing.mixed_port
                ),
                None => state_word(&lang, None),
            },
            observed: data.lan_sharing.as_ref().map(|sharing| sharing.enabled),
            action: match &data.lan_sharing {
                Some(sharing) => RowAction::SetLanSharing {
                    mixed_port: sharing.mixed_port,
                    bind_address: sharing.bind_address.clone(),
                },
                None => RowAction::ReadOnly,
            },
        },
        Row {
            key: "lan_security_auth",
            label: lang.text("lan_security_auth").into_owned(),
            detail: state_word(
                &lang,
                data.lan_security
                    .as_ref()
                    .map(|security| security.authentication_enabled),
            ),
            observed: data
                .lan_security
                .as_ref()
                .map(|security| security.authentication_enabled),
            action: match &data.lan_security {
                Some(security) => RowAction::SetLanSecurity {
                    allowed_ips: security.allowed_ips.clone(),
                    disallowed_ips: security.disallowed_ips.clone(),
                    skip_auth_prefixes: security.skip_auth_prefixes.clone(),
                },
                None => RowAction::ReadOnly,
            },
        },
        Row {
            key: "tun_auto_route",
            label: lang.text("tun_auto_route").into_owned(),
            detail: state_word(&lang, data.tun_auto_route),
            observed: data.tun_auto_route,
            action: if data.tun_auto_route.is_some() {
                RowAction::ToggleTunAutoRoute
            } else {
                RowAction::ReadOnly
            },
        },
        Row {
            key: "tun_strict_route",
            label: lang.text("tun_strict_route").into_owned(),
            detail: state_word(&lang, data.tun_strict_route),
            observed: data.tun_strict_route,
            action: if data.tun_strict_route.is_some() {
                RowAction::ToggleTunStrictRoute
            } else {
                RowAction::ReadOnly
            },
        },
    ]
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
