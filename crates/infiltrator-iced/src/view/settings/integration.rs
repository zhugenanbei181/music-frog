//! System integration cards: shell exports, inbounds, system proxy and
//! appearance/autostart settings.

use super::startup;
use crate::state::AppState;
use crate::types::app::{ConfirmAction, ToastStatus};
use crate::types::message::bus::Message;
use crate::types::runtime::RuntimeStatus;
use crate::view::component_card::card;
use crate::view::component_forms::{
    form_field_label, form_input_style, form_toggle_row, responsive_form_row,
    responsive_form_toggle_row, row_card_surface, style_accent, style_danger, style_ghost,
    text_btn,
};
use crate::view::components::{BadgeKind, badge, kbd_badge, status_dot};
use crate::view::svg_icons::{Icon, icon_themed};
use crate::view::theme;
use crate::view::theme::tokens;
use iced::widget::{Space, button, column, container, row, text, text_input};
use iced::{Alignment, Element, Length, Theme};
use infiltrator_contract::optional_integration::{
    OptionalIntegration, OptionalIntegrationDecision,
};
use infiltrator_presentation::network_status_projection::system_proxy_status;
use infiltrator_presentation::profiles_page_model::ProfilesOperation;
use infiltrator_presentation::settings_status_projection::format_port_conflicts;
use infiltrator_shared::i18n_interpolator::interpolate;
use infiltrator_shared::locales::{Lang, Localizer};
use std::fmt;
use std::fmt::{Display, Formatter};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SettingsChoice {
    pub(super) value: &'static str,
}

impl Display for SettingsChoice {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(self.value)
    }
}

pub(super) const CORE_CHANNEL_OPTIONS: &[SettingsChoice] = &[
    SettingsChoice { value: "stable" },
    SettingsChoice { value: "alpha" },
    SettingsChoice { value: "meta-core" },
];
pub(super) fn secondary_text(value: impl Into<String>) -> Element<'static, Message> {
    theme::role_body_text(value.into())
        .style(|t: &Theme| text::Style {
            color: Some(tokens(t).text_secondary),
        })
        .into()
}

pub(super) fn shell_export_row<'a>(
    shell_name: &'static str,
    command: &'static str,
    lang: &Lang<'_>,
) -> Element<'a, Message> {
    let copy_msg = Message::ShowToast(
        interpolate(
            &lang.tr("settings_copied_env"),
            &[("shell_name", shell_name)],
        ),
        ToastStatus::Success,
    );
    let copy_btn = button(
        row![
            icon_themed(Icon::Copy, 12.0, |t| tokens(t).text_secondary),
            Space::new().width(theme::SP_XS),
            theme::role_body_text(lang.tr("settings_copy").to_string()),
        ]
        .align_y(Alignment::Center),
    )
    .padding([4, 10])
    .style(style_ghost)
    .on_press(copy_msg);

    container(
        row![
            kbd_badge(shell_name),
            Space::new().width(theme::SP_SM),
            theme::role_body_text(command)
                .width(Length::Fill)
                .style(|t: &Theme| text::Style {
                    color: Some(tokens(t).text_primary)
                }),
            Space::new().width(theme::SP_SM),
            copy_btn,
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .padding([theme::SP_SM, theme::SP_MD])
    .width(Length::Fill)
    .style(row_card_surface)
    .into()
}

pub(super) fn shell_export_card<'a>(lang: &Lang<'_>) -> Element<'a, Message> {
    let bash_cmd = "export http_proxy=http://127.0.0.1:7890 https_proxy=http://127.0.0.1:7890 all_proxy=socks5://127.0.0.1:7891";
    let fish_cmd = "set -gx http_proxy http://127.0.0.1:7890; set -gx https_proxy http://127.0.0.1:7890; set -gx all_proxy socks5://127.0.0.1:7891";
    let pwsh_cmd = "$env:http_proxy=\"http://127.0.0.1:7890\"; $env:https_proxy=\"http://127.0.0.1:7890\"; $env:all_proxy=\"socks5://127.0.0.1:7891\"";
    let cmd_cmd = "set http_proxy=http://127.0.0.1:7890 & set https_proxy=http://127.0.0.1:7890 & set all_proxy=socks5://127.0.0.1:7891";

    card(
        Some(lang.tr("settings_term_env_title").to_string()),
        column![
            secondary_text(lang.tr("settings_term_env_desc").to_string()),
            Space::new().height(theme::SP_XS),
            shell_export_row("Bash / Zsh", bash_cmd, lang),
            shell_export_row("Fish", fish_cmd, lang),
            shell_export_row("PowerShell", pwsh_cmd, lang),
            shell_export_row("Windows CMD", cmd_cmd, lang),
        ]
        .spacing(theme::SP_SM),
    )
}

fn inbound_port_tile<'a>(
    running: bool,
    title: String,
    badge_label: String,
    badge_kind: BadgeKind,
    proto_tag: &'static str,
    endpoint: &'static str,
) -> Element<'a, Message> {
    container(
        column![
            row![
                status_dot(running),
                Space::new().width(theme::SP_SM),
                theme::role_body_text(title).style(|t: &Theme| text::Style {
                    color: Some(tokens(t).text_primary)
                }),
                Space::new().width(Length::Fill),
                badge(badge_label, badge_kind),
            ]
            .align_y(Alignment::Center),
            Space::new().height(theme::SP_XS),
            row![
                kbd_badge(proto_tag),
                Space::new().width(theme::SP_SM),
                theme::role_body_text(endpoint).style(|t: &Theme| text::Style {
                    color: Some(tokens(t).text_primary)
                }),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(theme::SP_XS),
    )
    .width(Length::FillPortion(1))
    .padding(theme::SP_MD)
    .style(row_card_surface)
    .into()
}

pub(super) fn inbounds_card<'a>(state: &AppState, lang: &Lang<'_>) -> Element<'a, Message> {
    let running = matches!(state.runtime.status, RuntimeStatus::Running);
    let (status_str, badge_kind) = if running {
        (
            lang.tr("settings_listening").to_string(),
            BadgeKind::Success,
        )
    } else {
        (lang.tr("settings_ready").to_string(), BadgeKind::Neutral)
    };

    let mixed_tile = inbound_port_tile(
        running,
        lang.tr("settings_mixed_port").to_string(),
        status_str.clone(),
        badge_kind,
        "HTTP / SOCKS5",
        "127.0.0.1:7890",
    );
    let socks_tile = inbound_port_tile(
        running,
        lang.tr("settings_socks_port").to_string(),
        status_str,
        badge_kind,
        "SOCKS5",
        "127.0.0.1:7891",
    );

    card(
        Some(lang.tr("settings_inbound_title").to_string()),
        column![
            secondary_text(lang.tr("settings_inbound_desc").to_string()),
            Space::new().height(theme::SP_XS),
            row![mixed_tile, socks_tile].spacing(theme::SP_MD),
        ]
        .spacing(theme::SP_SM),
    )
}

pub(super) fn system_proxy_card<'a>(
    state: &AppState,
    lang: &Lang<'a>,
    _is_en: bool,
) -> Element<'a, Message> {
    const DEFAULT_BYPASS: &str = "localhost;127.*;10.*;192.168.*;*.lan";
    let port_status = format_port_conflicts(&state.runtime.port_conflicts, &Lang(lang.0));

    card(
        Some(lang.tr("system_proxy").to_string()),
        column![
            secondary_text(system_proxy_status(
                &state.runtime.system_proxy,
                &state.runtime.system_proxy_recovery,
                &Lang(lang.0),
            )),
            form_toggle_row(
                lang.tr("settings_sys_proxy").to_string(),
                state.runtime.system_toggles.system_proxy.is_enabled(),
                Message::SetSystemProxy,
            ),
            row![
                theme::role_body_text(lang.tr("settings_proxy_host").to_string()).style(
                    |t: &Theme| text::Style {
                        color: Some(tokens(t).text_primary)
                    }
                ),
                Space::new().width(Length::Fill),
                theme::role_body_text("127.0.0.1").style(|t: &Theme| text::Style {
                    color: Some(tokens(t).text_primary)
                }),
            ]
            .align_y(Alignment::Center),
            row![
                theme::role_body_text(lang.tr("settings_port_conflict_title").into_owned()).style(
                    |t: &Theme| text::Style {
                        color: Some(tokens(t).text_primary)
                    }
                ),
                Space::new().width(Length::Fill),
                secondary_text(port_status),
                Space::new().width(theme::SP_SM),
                text_btn(
                    "Check & repair",
                    style_ghost,
                    Some(Message::RepairPortConflicts)
                ),
            ]
            .align_y(Alignment::Center),
            column![
                row![
                    form_field_label(lang.tr("settings_proxy_bypass").to_string()),
                    Space::new().width(Length::Fill),
                    text_btn(
                        lang.tr("settings_add_default_bypass").to_string(),
                        style_ghost,
                        Some(Message::UpdateSystemProxyBypass(DEFAULT_BYPASS.to_string()))
                    ),
                ]
                .align_y(Alignment::Center),
                Space::new().height(theme::SP_XS),
                text_input(DEFAULT_BYPASS, &state.shell.system_proxy_bypass)
                    .on_input(Message::UpdateSystemProxyBypass)
                    .padding([7, 11])
                    .style(form_input_style),
            ]
            .spacing(theme::SP_XS),
        ]
        .spacing(theme::SP_SM),
    )
}

pub(super) fn system_integration_card<'a>(
    state: &'a AppState,
    lang: &Lang<'a>,
    _is_en: bool,
    theme_selector: Element<'a, Message>,
) -> Element<'a, Message> {
    let startup_controls = startup::startup_policy_controls(state, lang);
    let optional_integrations = optional_integration_rows(lang);
    card(
        Some(lang.tr("settings_system_integration").to_string()),
        column![
            responsive_form_toggle_row(
                state.shell.viewport.tier,
                lang.tr("autostart").to_string(),
                None::<&str>,
                state.runtime.autostart_enabled,
                Message::SetAutostart,
            ),
            responsive_form_toggle_row(
                state.shell.viewport.tier,
                lang.tr("settings_close_to_tray").to_string(),
                None::<&str>,
                state.shell.close_to_tray,
                Message::UpdateCloseToTray,
            ),
            responsive_form_toggle_row(
                state.shell.viewport.tier,
                lang.tr("settings_notifications").to_string(),
                None::<&str>,
                state.shell.notifications_enabled,
                Message::UpdateNotificationsEnabled,
            ),
            Space::new().height(theme::SP_XS),
            responsive_form_row(
                state.shell.viewport.tier,
                lang.tr("theme").to_string(),
                None::<&str>,
                theme_selector,
            ),
            Space::new().height(theme::SP_XS),
            startup_controls,
            Space::new().height(theme::SP_XS),
            optional_integrations,
            Space::new().height(theme::SP_SM),
            row![
                text_btn(
                    if state
                        .profile
                        .operation_running(ProfilesOperation::SaveAppSettings)
                    {
                        lang.tr("settings_saving").to_string()
                    } else {
                        lang.tr("settings_save_btn").to_string()
                    },
                    style_accent,
                    (!state
                        .profile
                        .operation_running(ProfilesOperation::SaveAppSettings))
                    .then_some(Message::SaveAppSettings)
                ),
                Space::new().width(theme::SP_MD),
                text_btn(
                    if state.shell.is_factory_resetting {
                        lang.tr("settings_reverting").to_string()
                    } else {
                        lang.tr("settings_factory_reset").to_string()
                    },
                    style_danger,
                    (!state.shell.is_factory_resetting)
                        .then_some(Message::RequestConfirmation(ConfirmAction::FactoryReset))
                ),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(theme::SP_SM),
    )
}

fn optional_integration_rows<'a>(lang: &Lang<'a>) -> Element<'a, Message> {
    let mut rows = column![].spacing(theme::SP_XS);
    for integration in OptionalIntegration::ALL {
        let status = match integration.decision() {
            OptionalIntegrationDecision::Unsupported { .. } => {
                lang.tr("settings_status_unsupported").into_owned()
            }
        };
        rows = rows.push(
            row![
                theme::role_body_text(integration.display_name().to_owned()).style(|t: &Theme| {
                    text::Style {
                        color: Some(tokens(t).text_primary),
                    }
                },),
                Space::new().width(Length::Fill),
                badge(status, BadgeKind::Neutral),
            ]
            .align_y(Alignment::Center)
            .width(Length::Fill),
        );
    }
    rows.into()
}
