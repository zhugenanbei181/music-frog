//! Settings page: shell exports, system proxy, TUN, kernel management,
//! hotkeys and admin surfaces.

use crate::state::AppState;
use crate::types::app::Route;
use crate::types::message::bus::Message;
use crate::view::apply_guard_card::apply_guard_card;
use crate::view::component_card::card;
use crate::view::component_forms::{
    banner_alert, form_input_style, form_toggle_row, responsive_form_row,
    responsive_form_toggle_row, style_accent, style_ghost, text_btn,
};
use crate::view::components::{BadgeKind, modern_scrollable, segmented_control, status_dot};
use crate::view::doctor::section;
use crate::view::geodata_card::geodata_card;
use crate::view::lan_security_card::lan_security_card;
use crate::view::lan_sharing_card::lan_sharing_card;
use crate::view::net_roam_card::net_roam_card;
use crate::view::pac_card::pac_card;
use crate::view::privileged_network_card::privileged_network_card;
use crate::view::svg_icons::{Icon, icon_themed};
use crate::view::theme;
use crate::view::theme::tokens;
use crate::view::uwp_card::uwp_card;
use crate::view::vpn_card::vpn_card;
use crate::view::web_dash_card::web_dash_card;
use crate::view_root::interaction_regions::InteractionRegion;
use iced::widget::{Space, button, column, container, row, text, text_input};
use iced::{Alignment, Element, Length, Theme};
use infiltrator_contract::command_catalogue::ShellPage;
use infiltrator_contract::shell_navigation::pages_folded_under;
use infiltrator_ports::host_runtime::TunServiceStatus;
use infiltrator_presentation::profiles_page_model::ProfilesOperation;
use infiltrator_presentation::settings_status_projection::format_runtime_status;

use infiltrator_shared::locales::{Lang, Localizer};
use integration::{CORE_CHANNEL_OPTIONS, secondary_text};

mod controller;
mod hotkeys;
mod integration;
mod kernel;
pub mod language;
mod startup;
mod tun;

pub fn view(state: &AppState) -> Element<'_, Message> {
    let lang = Lang(&state.shell.lang);
    let is_en = state.shell.lang.starts_with("en");
    let selected_core_channel = CORE_CHANNEL_OPTIONS
        .iter()
        .find(|option| option.value == state.runtime.core_channel)
        .copied();
    let tun_service_ready = state.shell.is_admin
        || matches!(
            state.runtime.tun_service_status,
            Some(TunServiceStatus::InstalledAndRunning)
        );

    let header =
        theme::role_body_text(lang.tr("nav_settings").to_string()).style(|t: &Theme| text::Style {
            color: Some(tokens(t).text_primary),
        });

    let uac_banner = if !tun_service_ready {
        let uac_title = lang.tr("admin_status").to_string();
        let uac_desc = if cfg!(windows) {
            lang.tr("settings_uac_desc").to_string()
        } else {
            lang.tr("settings_tun_permission_hint").to_string()
        };
        let uac_btn_label = if cfg!(windows) {
            lang.tr("settings_uac_request").to_string()
        } else {
            lang.tr("settings_tun_prepare_perm_btn").to_string()
        };
        let action_btn = text_btn(
            uac_btn_label,
            style_accent,
            Some(Message::RequestAdminPrivilege),
        );
        Some(banner_alert(
            BadgeKind::Warning,
            uac_title,
            uac_desc,
            Some(
                container(action_btn)
                    .id(InteractionRegion::TunPermissionAction.id())
                    .into(),
            ),
        ))
    } else {
        None
    };

    let theme_labels = vec![
        lang.tr("theme_light").to_string(),
        lang.tr("theme_dark").to_string(),
        lang.tr("theme_forest").to_string(),
        "AMOLED".to_string(),
    ];
    let current_theme_index = if theme::is_amoled(&state.shell.theme) {
        3
    } else if theme::is_forest(&state.shell.theme) {
        2
    } else if state.shell.theme == Theme::Light {
        0
    } else {
        1
    };
    let theme_selector = segmented_control(&theme_labels, current_theme_index, |index| {
        let name = match index {
            0 => "light",
            2 => "forest",
            3 => "amoled",
            _ => "dark",
        };
        Message::SetTheme(name.to_string())
    });

    let system_proxy_section = integration::system_proxy_card(state, &lang, is_en);
    let system_section = integration::system_integration_card(state, &lang, is_en, theme_selector);
    let tun_section = tun::tun_card(state, &lang, is_en);

    let sniffer_section = card(
        Some(lang.tr("settings_sniffer").to_string()),
        column![
            secondary_text(lang.tr("settings_sniffer_desc")),
            form_toggle_row(
                lang.tr("settings_sniffer").to_string(),
                state.editor.sniffer_enabled,
                Message::SetSnifferEnabled
            ),
        ]
        .spacing(theme::SP_SM),
    );

    let editor_section = card(
        Some("External Editor".to_string()),
        column![
            secondary_text(lang.tr("settings_editor_path_hint").into_owned()),
            text_input(
                "e.g. C:\\Program Files\\Sublime Text\\subl.exe",
                &state.editor.editor_path_setting
            )
            .on_input(Message::UpdateEditorPathSetting)
            .padding([8, 12])
            .style(form_input_style),
            row![
                if state
                    .profile
                    .operation_running(ProfilesOperation::SaveAppSettings)
                {
                    text_btn("Saving...", style_ghost, None)
                } else {
                    text_btn(
                        "Save Editor Path",
                        style_ghost,
                        Some(Message::SaveAppSettings),
                    )
                },
                Space::new().width(theme::SP_SM),
                text_btn(
                    "Reset",
                    style_ghost,
                    Some(Message::UpdateEditorPathSetting(String::new()))
                ),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(theme::SP_SM),
    );

    let admin_running = state.shell.admin_server.is_running();
    let admin_section = card(
        Some(lang.tr("settings_admin_web").to_string()),
        column![
            secondary_text(lang.tr("settings_admin_desc")),
            responsive_form_toggle_row(
                state.shell.viewport.tier,
                lang.tr("settings_admin_enable").to_string(),
                None::<&str>,
                state.shell.admin_enabled,
                Message::SetAdminEnabled,
            ),
            responsive_form_row(
                state.shell.viewport.tier,
                lang.tr("settings_admin_port").to_string(),
                None::<&str>,
                row![
                    text_input("25210", &state.shell.admin_port_input)
                        .on_input(Message::UpdateAdminPort)
                        .width(if state.shell.viewport.tier.is_compact() {
                            Length::FillPortion(2)
                        } else {
                            Length::Fixed(120.0)
                        })
                        .padding([8, 12])
                        .style(form_input_style),
                    Space::new().width(theme::SP_MD),
                    text_btn(
                        lang.tr("settings_admin_apply"),
                        style_ghost,
                        Some(Message::ApplyAdminSettings),
                    ),
                ]
                .align_y(Alignment::Center),
            ),
            row![
                status_dot(admin_running),
                Space::new().width(theme::SP_SM),
                theme::role_body_text(if admin_running {
                    lang.tr("settings_admin_running")
                } else {
                    lang.tr("settings_admin_stopped")
                })
                .style(move |t: &Theme| text::Style {
                    color: Some(if admin_running {
                        tokens(t).success
                    } else {
                        tokens(t).text_secondary
                    })
                }),
                Space::new().width(theme::SP_MD),
                if admin_running {
                    theme::role_body_text(state.shell.admin_server.url().unwrap_or_default())
                        .style(|t: &Theme| text::Style {
                            color: Some(tokens(t).text_secondary),
                        })
                        .into()
                } else {
                    Element::from(Space::new().width(Length::Shrink))
                },
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(theme::SP_SM),
    );

    let font_attribution = container(card(
        Some(lang.tr("settings_font_attribution_title").into_owned()),
        column![
            secondary_text(lang.tr("settings_font_attribution_copy").into_owned()),
            button(theme::role_body_text(lang.tr("nav_licenses").into_owned()),)
                .padding([6, 12])
                .on_press(Message::Navigate(Route::Licenses)),
        ]
        .spacing(theme::SP_SM),
    ))
    .id(InteractionRegion::SettingsAbout.id());
    let language_card = language::language_card(state);
    let folded_pages = folded_pages_card(&lang);
    let mut content = column![
        header,
        folded_pages,
        font_attribution,
        language_card,
        theme::role_body_text(format_runtime_status(
            &state.runtime.runtime_control.status,
            &Lang(lang.0)
        )),
        Space::new().height(theme::SP_LG)
    ]
    .spacing(10);
    if let Some(banner) = uac_banner {
        content = content.push(banner).push(Space::new().height(10));
    }

    content = content
        .push(container(system_proxy_section).id(InteractionRegion::SettingsPortConflict.id()))
        .push(Space::new().height(10))
        .push(pac_card(state, &lang))
        .push(Space::new().height(10))
        .push(system_section)
        .push(Space::new().height(10))
        .push(integration::inbounds_card(state, &lang))
        .push(Space::new().height(10))
        .push(lan_sharing_card(state, &lang))
        .push(Space::new().height(10))
        .push(
            container(lan_security_card(state, &lang))
                .id(InteractionRegion::SettingsLanSecurity.id()),
        )
        .push(Space::new().height(10))
        .push(integration::shell_export_card(&lang))
        .push(Space::new().height(10))
        .push(container(tun_section).id(InteractionRegion::SettingsTunPermission.id()))
        .push(Space::new().height(10))
        .push(net_roam_card(state, &lang))
        .push(Space::new().height(10))
        .push(vpn_card(state, &lang))
        .push(Space::new().height(10))
        .push(
            container(privileged_network_card(state, &lang))
                .id(InteractionRegion::SettingsPermissionPanel.id()),
        )
        .push(Space::new().height(10))
        .push(sniffer_section)
        .push(Space::new().height(10))
        .push(editor_section)
        .push(Space::new().height(10))
        .push(admin_section)
        .push(Space::new().height(10))
        .push(web_dash_card(state, &lang))
        .push(Space::new().height(10))
        .push(apply_guard_card(state, &lang))
        .push(Space::new().height(10))
        .push(section(state))
        .push(Space::new().height(10))
        .push(hotkeys::hotkeys_card(state, &lang))
        .push(Space::new().height(10))
        .push(geodata_card(state, &lang))
        .push(Space::new().height(10))
        .push(uwp_card(state, &lang))
        .push(Space::new().height(10))
        .push(kernel::kernel_management_card(
            state,
            &lang,
            is_en,
            selected_core_channel,
        ))
        .push(Space::new().height(40));

    modern_scrollable(content)
        .id(SETTINGS_SCROLL_ID)
        .height(Length::Fill)
        .into()
}

/// The Settings index: one row per page the registry folds under `Settings`.
///
/// The navigation registry gives a desktop surface one row per *destination*,
/// and `destination_for` folds DNS, Doctor, App Routing, Sync, Tools, About,
/// Disclaimer and Licenses under `Settings`. That is the contract's decision
/// and the rail obeys it, which means those pages need a second door: without
/// this index a navigation-only sidebar silently makes eight pages unreachable
/// by pointer. **The list is not this file's decision** - it comes from
/// `pages_folded_under`, the declared inverse of `destination_for`, so a page
/// added to the contract appears here on every surface at once. Bevy states
/// the same fact as its settings chips and Slint as its `SettingRow` sections.
///
/// A row sends the typed `Navigate` intent and nothing else: the destination
/// page remains the owner of what it renders, and the rail's active row keeps
/// following `destination_for`, so the index never needs to know which row is
/// current.
fn folded_pages_card<'a>(lang: &Lang<'a>) -> Element<'a, Message> {
    let mut rows = column![].spacing(theme::SP_XS).width(Length::Fill);
    for page in pages_folded_under(ShellPage::Settings) {
        let route = Route::from_shell_page(page);
        rows = rows.push(
            button(
                row![
                    theme::role_body_text(lang.tr(page.sidebar_key()).into_owned()),
                    Space::new().width(Length::Fill),
                    icon_themed(Icon::ChevronRight, 14.0, |t| theme::tokens(t).text_tertiary),
                ]
                .width(Length::Fill)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([10, 12])
            .style(style_ghost)
            .on_press(Message::Navigate(route)),
        );
    }
    card(None, rows)
}

/// Stable identity of the Settings page scrollable.
///
/// The capture scrolls this element to bring a card that lives below the fold
/// into the measured region, so the identity is part of the capture contract.
pub const SETTINGS_SCROLL_ID: &str = "settings-scroll";

#[cfg(test)]
#[path = "../../tests/gui/view_settings_tests.rs"]
mod tests;
