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
//! separate sidebar work. The palette editor seeds its draft once
//! per saved revision, writes style/seed edits as revision-fenced
//! draft commands, and saves or cancels the owner's draft through
//! its own commands.
//! The service-mode section renders the shared formatter's line
//! over the owner readback and offers preparation only while the
//! readback state is not Ready.
//! Autostart renders read-only and is a known false fact: the
//! shared reader publishes a hardcoded `false` for it instead of an
//! owner readback, and the shared contract has no write intent for
//! it, so this row shows a constant, not an observation. The fix
//! belongs to the shared reader and contract, never to a UI patch.
//! An `Option` the owner never observed reads as unobserved, never
//! as off.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::palette_preference::{
    PaletteStylePreference, SavePalettePreferenceCommand, SeedColorSource,
    UpdatePalettePreferenceDraftCommand,
};
use infiltrator_contract::port_conflict::PortConflictSnapshot;
use infiltrator_contract::service_mode::{ServiceModeSnapshot, ServiceModeState};
use infiltrator_contract::shell_sidebar_preference::{
    SidebarExpansionIntent, SidebarExpansionPreference,
};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::theme::ThemePreference;
use infiltrator_presentation::palette_preference_projection::project_palette_preference;
use infiltrator_presentation::settings_status_projection::{
    format_port_conflicts, format_service_mode,
};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, input, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::nav;
use crate::route::Route;
use crate::store;

#[path = "settings_switchers.rs"]
mod switchers;

pub(crate) fn settings() -> NavPage {
    let heading = store::tr("nav_settings");
    let rows = computed(move || {
        let snapshot = store::snapshot();
        rows_for(&store::locale(), snapshot.as_ref())
    });
    let port_lines = computed(move || {
        let snapshot = store::snapshot();
        snapshot
            .as_ref()
            .map(|snapshot| port_conflict_lines(&store::locale(), &snapshot.port_conflicts))
            .unwrap_or_default()
    });
    let current_language =
        computed(move || store::snapshot().and_then(|snapshot| published_language(&snapshot)));
    let current_theme =
        computed(move || store::snapshot().map(|snapshot| published_theme(&snapshot)));
    let current_sidebar =
        computed(move || store::snapshot().and_then(|snapshot| published_sidebar(&snapshot)));
    let current_log_level = computed(move || {
        store::snapshot().and_then(|snapshot| switchers::published_log_level_raw(&snapshot))
    });
    let current_tun_stack = computed(move || {
        store::snapshot().and_then(|snapshot| switchers::published_tun_stack_raw(&snapshot))
    });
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
                .child(switchers::log_level_switcher(current_log_level))
                .child(switchers::tun_stack_switcher(current_tun_stack))
                .child(palette_editor(draft_style, draft_seed))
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
                .child(port_conflict_section(port_lines))
                .child(service_mode_section())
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

/// The draft text of a seed source: empty for follow-theme, the
/// six-digit hex value for a custom seed.
fn seed_text(source: SeedColorSource) -> String {
    match source {
        SeedColorSource::FollowTheme => String::new(),
        SeedColorSource::Custom { rgb } => format!("{rgb:06X}"),
    }
}

/// Parse draft seed text: empty is follow-theme, up to six hex
/// digits (optional `#`) is a custom seed. Anything else, or a
/// value the shared validation rejects, builds no source.
fn parse_seed(text: &str) -> Option<SeedColorSource> {
    let digits = text.trim().trim_start_matches('#');
    if digits.is_empty() {
        return Some(SeedColorSource::FollowTheme);
    }
    if digits.len() > 6 {
        return None;
    }
    let rgb = u32::from_str_radix(digits, 16).ok()?;
    let source = SeedColorSource::Custom { rgb };
    source.validate().ok().map(|()| source)
}

/// The typed draft-update intent for the current draft fields,
/// fenced to the snapshot's saved revision.
fn draft_intent(
    snapshot: &SurfaceSnapshot,
    seed_text: &str,
    style: PaletteStylePreference,
) -> Option<CommandIntent> {
    let seed = parse_seed(seed_text)?;
    Some(CommandIntent::UpdatePalettePreferenceDraft {
        command: UpdatePalettePreferenceDraftCommand {
            revision: snapshot.palette_preference.revision,
            seed,
            style,
        },
    })
}

/// The typed save intent, only while the owner publishes an
/// unsaved draft to persist.
fn save_intent(snapshot: &SurfaceSnapshot) -> Option<CommandIntent> {
    if !snapshot.palette_preference.has_unsaved_draft {
        return None;
    }
    Some(CommandIntent::SavePalettePreference {
        command: SavePalettePreferenceCommand {
            revision: snapshot.palette_preference.revision,
        },
    })
}

/// The palette editor: the saved seed readback, the style choices
/// from the shared projection, the seed draft field, and save /
/// cancel for the owner's draft. Style and seed edits write the
/// whole draft back revision-fenced, like the other surfaces.
fn palette_editor(
    draft_style: Signal<PaletteStylePreference>,
    draft_seed: Signal<String>,
) -> impl IntoElement {
    let mut styles = view().flex_row().flex_wrap().gap_2();
    for option in PaletteStylePreference::ALL {
        let label = option.label_zh().to_owned();
        styles = styles.child(
            button()
                .selected(move || draft_style.get() == option)
                .on_press(move || {
                    draft_style.set(option);
                    let snapshot = store::snapshot();
                    let Some(intent) = snapshot
                        .as_ref()
                        .and_then(|s| draft_intent(s, &draft_seed.get(), option))
                    else {
                        return;
                    };
                    dispatch_intent(intent);
                })
                .px_2()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(text(label).text_color(move || theme().foreground)),
        );
    }
    view()
        .flex_col()
        .gap_2()
        .child(
            text(move || {
                store::snapshot().map_or_else(String::new, |snapshot| {
                    project_palette_preference(&snapshot.palette_preference).seed_label
                })
            })
            .text_color(move || theme().muted_foreground),
        )
        .child(styles)
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(
                    input()
                        .value(move || draft_seed.get())
                        .on_change(move |text: &str| draft_seed.set(text.to_owned()))
                        .placeholder(move || {
                            store::snapshot().map_or_else(String::new, |snapshot| {
                                project_palette_preference(&snapshot.palette_preference).seed_label
                            })
                        })
                        .px_3()
                        .py_2(),
                )
                .child(
                    button()
                        .on_press(move || {
                            let snapshot = store::snapshot();
                            let Some(intent) = snapshot.as_ref().and_then(|s| {
                                draft_intent(s, &draft_seed.get(), draft_style.get())
                            }) else {
                                return;
                            };
                            dispatch_intent(intent);
                        })
                        .px_3()
                        .py_1()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(move || store::tr("palette_seed_apply"))
                                .text_color(move || theme().foreground),
                        ),
                ),
        )
        .child(
            when(
                move || store::snapshot().is_some_and(|s| s.palette_preference.has_unsaved_draft),
                move || {
                    view()
                        .flex_row()
                        .gap_2()
                        .child(
                            button()
                                .on_press(move || {
                                    let snapshot = store::snapshot();
                                    let Some(intent) = snapshot.as_ref().and_then(save_intent)
                                    else {
                                        return;
                                    };
                                    dispatch_intent(intent);
                                })
                                .px_3()
                                .py_1()
                                .rounded(move || theme().radius)
                                .bg(move || theme().sidebar_accent)
                                .child(
                                    text(move || store::tr("palette_save_action"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            button()
                                .on_press(move || {
                                    dispatch_intent(CommandIntent::CancelPalettePreferenceDraft);
                                    if let Some(snapshot) = store::snapshot() {
                                        let saved = snapshot.palette_preference;
                                        draft_style.set(saved.style);
                                        draft_seed.set(seed_text(saved.seed));
                                    }
                                })
                                .px_3()
                                .py_1()
                                .rounded(move || theme().radius)
                                .child(
                                    text(move || store::tr("palette_cancel_action"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                },
            )
            .otherwise(view),
        )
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
    view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    text(move || store::tr("settings_port_conflict_title"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
                    button()
                        .on_press(move || dispatch_intent(port_conflict_intent()))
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

/// Whether the preparation action is offered: exactly while the
/// readback state is not already Ready.
fn service_mode_actionable(snapshot: &ServiceModeSnapshot) -> bool {
    snapshot.state != ServiceModeState::Ready
}

/// The service-mode section: the formatted platform/state line
/// plus the preparation button while the readback is not Ready.
fn service_mode_section() -> impl IntoElement {
    let line = computed(move || {
        store::snapshot()
            .map(|snapshot| service_mode_line(&store::locale(), &snapshot.service_mode))
    });
    let actionable = computed(move || {
        store::snapshot().is_some_and(|snapshot| service_mode_actionable(&snapshot.service_mode))
    });
    view()
        .flex_row()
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
                        .on_press(move || dispatch_intent(service_mode_intent()))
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
        Row {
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
