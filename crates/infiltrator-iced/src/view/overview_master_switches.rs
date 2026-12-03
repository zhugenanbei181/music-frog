//! Iced adapter for Overview's large system proxy/TUN master controls.

use crate::accessibility::labelled;
use crate::state::AppState;
use crate::types::message::bus::Message;
use crate::view::components::card_surface;
use crate::view::svg_icons::{Icon, icon_themed};
use crate::view::theme;
use crate::view::theme::tokens;
use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Element, Length, Theme};
use infiltrator_contract::a11y::ShellA11yNode;
use infiltrator_contract::system_toggle::{SystemToggle, SystemToggleSnapshot, SystemToggleState};
use infiltrator_presentation::system_toggle_projection::{action_label, status_label};
use infiltrator_shared::locales::{Lang, Localizer};

/// The same two primary controls as the sidebar, rendered as Overview cards
/// and driven by the shared SystemToggleSnapshot.
pub fn overview_master_switches<'a>(state: &'a AppState, lang: &Lang<'a>) -> Element<'a, Message> {
    // DUAL-15-10: these two cards are the shared master switches, and they are
    // now the only mount of the semantic switch nodes - the desktop sidebar
    // used to carry a second pair of toggle cards, which is how one fact ended
    // up with two affordances. Iced has no AccessKit tree, so the shared label
    // travels as a real hover tooltip.
    let card_proxy = labelled(
        ShellA11yNode::SystemProxySwitch,
        &state.shell.lang,
        switch_card(
            SystemToggle::SystemProxy,
            lang.tr("system_proxy").to_string(),
            lang.tr("overview_system_proxy_description").into_owned(),
            Icon::Wifi,
            &state.runtime.system_toggles,
            lang,
        ),
    );
    let card_tun = labelled(
        ShellA11yNode::TunSwitch,
        &state.shell.lang,
        switch_card(
            SystemToggle::Tun,
            lang.tr("tun_mode").to_string(),
            lang.tr("overview_tun_description").into_owned(),
            Icon::Zap,
            &state.runtime.system_toggles,
            lang,
        ),
    );

    if state.shell.viewport.tier.is_compact() {
        column![card_proxy, card_tun]
            .spacing(theme::SP_SM)
            .width(Length::Fill)
            .into()
    } else {
        row![card_proxy, card_tun]
            .spacing(theme::SP_MD)
            .width(Length::Fill)
            .into()
    }
}

fn switch_card<'a>(
    toggle: SystemToggle,
    title: String,
    description: String,
    icon: Icon,
    snapshot: &'a SystemToggleSnapshot,
    lang: &Lang<'a>,
) -> Element<'a, Message> {
    let state = snapshot.state(toggle);
    let enabled = state.is_enabled();
    let status = status_label(state, &Lang(lang.0));
    let action = action_label(state, &Lang(lang.0));
    let action_message = if state.can_toggle() {
        Some(match toggle {
            SystemToggle::SystemProxy => Message::SetSystemProxy(!enabled),
            SystemToggle::Tun => Message::SetTunEnabled(!enabled),
        })
    } else {
        None
    };
    let status_color: fn(&Theme) -> iced::Color = match state {
        SystemToggleState::Enabled => |t: &Theme| tokens(t).success,
        SystemToggleState::Pending { .. } => |t: &Theme| tokens(t).warning,
        SystemToggleState::Disabled => |t: &Theme| tokens(t).text_secondary,
        SystemToggleState::Unknown
        | SystemToggleState::Unsupported { .. }
        | SystemToggleState::Failed { .. } => |t: &Theme| tokens(t).danger,
    };

    let control = button(
        row![
            theme::role_body_text(action),
            Space::new().width(theme::SP_XS),
            icon_themed(Icon::ChevronRight, 12.0, status_color),
        ]
        .align_y(Alignment::Center),
    )
    .padding([5, 9])
    .on_press_maybe(action_message);

    container(
        column![
            row![
                row![
                    icon_themed(icon, 16.0, |t: &Theme| tokens(t).accent),
                    Space::new().width(theme::SP_SM),
                    theme::role_body_text(title).style(|t: &Theme| text::Style {
                        color: Some(tokens(t).text_primary),
                    }),
                ]
                .align_y(Alignment::Center),
                Space::new().width(Length::Fill),
                theme::role_body_text(status).style(move |t: &Theme| text::Style {
                    color: Some(status_color(t)),
                }),
            ]
            .align_y(Alignment::Center),
            row![
                theme::role_body_text(description).style(|t: &Theme| text::Style {
                    color: Some(tokens(t).text_tertiary),
                }),
                Space::new().width(Length::Fill),
                control,
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(theme::SP_SM),
    )
    .width(Length::FillPortion(1))
    .padding(theme::SP_LG)
    .style(card_surface)
    .into()
}

#[cfg(test)]
#[path = "../../tests/gui/overview_master_switches_tests.rs"]
mod overview_master_switches_tests;
