//! PCAP Packet Capture & Sniffer Inspector card.

use crate::state::AppState;
use crate::types::message::bus::Message;
use infiltrator_shared::byte_units::format_bytes;

use crate::view::component_card::card;
use crate::view::component_forms::{style_accent, style_danger, style_ghost};
use crate::view::components::{BadgeKind, badge};
use crate::view::svg_icons::Icon;
use crate::view::theme::tokens;
use crate::view::{svg_icons, theme};
use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Element, Length, Theme};
use infiltrator_shared::locales::{Lang, Localizer};

pub fn pcap_card<'a>(state: &'a AppState, lang: &Lang<'_>) -> Element<'a, Message> {
    let pcap = &state.diag.pcap_state;

    let toggle_btn = if pcap.is_capturing {
        button(
            row![
                svg_icons::icon_themed(Icon::X, 14.0, |t: &Theme| tokens(t).on_accent),
                Space::new().width(theme::SP_SM),
                theme::role_body_text(lang.tr("pcap_btn_stop").to_string()),
            ]
            .align_y(Alignment::Center),
        )
        .padding([6, 12])
        .style(style_danger)
        .on_press(Message::TogglePcapCapture)
    } else {
        button(
            row![
                svg_icons::icon_themed(Icon::Activity, 14.0, |t: &Theme| tokens(t).on_accent),
                Space::new().width(theme::SP_SM),
                theme::role_body_text(lang.tr("pcap_btn_start").to_string()),
            ]
            .align_y(Alignment::Center),
        )
        .padding([6, 12])
        .style(style_accent)
        .on_press(Message::TogglePcapCapture)
    };

    let export_btn = button(
        row![
            svg_icons::icon_themed(Icon::FileText, 14.0, |t: &Theme| tokens(t).text_secondary),
            Space::new().width(theme::SP_SM),
            theme::role_body_text(lang.tr("pcap_btn_export").to_string()),
        ]
        .align_y(Alignment::Center),
    )
    .padding([6, 12])
    .style(style_ghost)
    .on_press_maybe((!pcap.is_capturing).then_some(Message::ExportPcapBuffer));

    let status_row = if pcap.is_capturing {
        row![
            badge(
                lang.tr("pcap_status_capturing").to_string(),
                BadgeKind::Success
            ),
            Space::new().width(theme::SP_SM),
            theme::role_body_text(format!(
                "Packets: {} | Bytes: {}",
                pcap.packet_count,
                format_bytes(pcap.total_bytes as u64)
            ))
            .style(|t: &Theme| text::Style {
                color: Some(tokens(t).text_primary)
            }),
        ]
        .align_y(Alignment::Center)
    } else {
        row![
            badge(lang.tr("pcap_status_idle").to_string(), BadgeKind::Neutral),
            Space::new().width(theme::SP_SM),
            theme::role_body_text(lang.tr("pcap_idle").to_string()).style(|t: &Theme| {
                text::Style {
                    color: Some(tokens(t).text_secondary),
                }
            }),
        ]
        .align_y(Alignment::Center)
    };

    let export_feedback: Element<'_, Message> = if let Some(path) = &pcap.exported_path {
        container(
            row![
                theme::role_body_text(format!("Exported to: {path}")).style(|t: &Theme| {
                    text::Style {
                        color: Some(tokens(t).success),
                    }
                }),
            ]
            .align_y(Alignment::Center),
        )
        .into()
    } else {
        Element::from(Space::new().height(0))
    };

    card(
        Some(lang.tr("pcap_title").to_string()),
        column![
            row![
                status_row,
                Space::new().width(Length::Fill),
                toggle_btn,
                Space::new().width(theme::SP_SM),
                export_btn,
            ]
            .align_y(Alignment::Center),
            export_feedback,
        ]
        .spacing(theme::SP_SM),
    )
}
