//! Rule-Provider Unpacker and Local Extraction component.

use crate::state::AppState;
use crate::types::message::bus::Message;
use crate::view::component_card::card;
use crate::view::component_forms::{style_accent, style_ghost};
use crate::view::components::{BadgeKind, badge};
use crate::view::svg_icons::Icon;
use crate::view::theme::tokens;
use crate::view::{svg_icons, theme};
use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Element, Length, Theme};
use infiltrator_presentation::rule_provider_projection::provider_cache_line;
use infiltrator_shared::locales::{Lang, Localizer};

pub fn provider_unpack_card<'a>(state: &'a AppState, lang: &Lang<'_>) -> Element<'a, Message> {
    let unp = &state.editor.provider_unpack;
    // DUAL-11-06: the unpack target is a real declaration from the loaded
    // profile (or a provider the running kernel reports); it is never a
    // hardcoded name, and with nothing declared the action stays disabled.
    let unpack_target = state
        .editor
        .rule_providers
        .first()
        .map(|provider| provider.name.clone());
    let unpack_label = unpack_target
        .as_ref()
        .map(|name| {
            lang.tr("provider_btn_unpack")
                .replace("{provider}", name)
                .to_string()
        })
        .unwrap_or_else(|| lang.tr("provider_btn_unpack_idle").to_string());

    let mut unpack_btn = button(
        row![
            svg_icons::icon_themed(Icon::Plus, 12.0, |t: &Theme| tokens(t).on_accent),
            Space::new().width(theme::SP_XS),
            theme::role_body_text(unpack_label),
        ]
        .align_y(Alignment::Center),
    )
    .padding([4, 12])
    .style(style_accent);
    if let Some(provider) = unpack_target {
        unpack_btn = unpack_btn.on_press(Message::UnpackRuleProviderToCustom(provider));
    }

    let purge_btn = button(
        row![
            svg_icons::icon_themed(Icon::Trash2, 12.0, |t: &Theme| tokens(t).text_secondary),
            Space::new().width(theme::SP_XS),
            theme::role_body_text(lang.tr("provider_btn_purge_cache").to_string()),
        ]
        .align_y(Alignment::Center),
    )
    .padding([4, 10])
    .style(style_ghost)
    .on_press(Message::PurgeRuleProviderCache);

    // DUAL-11-07: the observed cache fact published by the shared read model;
    // the surface never invents a directory, count or size.
    let cache = &state.editor.rule_provider_cache;
    let cache_line = provider_cache_line(cache, lang);

    let feedback: Element<'_, Message> = if let Some(msg) = &unp.status_message {
        let in_flight = unp.stage.is_busy();
        container(
            row![
                svg_icons::icon_themed(Icon::ListChecks, 14.0, move |t: &Theme| if in_flight {
                    tokens(t).warning
                } else {
                    tokens(t).success
                }),
                Space::new().width(theme::SP_XS),
                theme::role_body_text(msg.clone()).style(move |t: &Theme| text::Style {
                    color: Some(if in_flight {
                        tokens(t).warning
                    } else {
                        tokens(t).success
                    })
                }),
            ]
            .align_y(Alignment::Center),
        )
        .into()
    } else {
        Element::from(Space::new().height(0))
    };

    card(
        Some(lang.tr("provider_unpack_title").to_string()),
        column![
            theme::role_body_text(lang.tr("provider_unpack_desc").to_string()).style(
                |t: &Theme| text::Style {
                    color: Some(tokens(t).text_secondary)
                }
            ),
            Space::new().height(theme::SP_XS),
            row![
                theme::role_body_text(
                    lang.tr("provider_unpack_total")
                        .replace("{count}", &unp.unpacked_rules_count.to_string())
                )
                .width(Length::Fill),
                badge(
                    lang.tr("provider_unpack_active").to_string(),
                    BadgeKind::Neutral
                ),
            ]
            .align_y(Alignment::Center),
            feedback,
            theme::role_body_text(cache_line).style(|t: &Theme| text::Style {
                color: Some(tokens(t).text_secondary)
            }),
            Space::new().height(theme::SP_XS),
            row![
                Space::new().width(Length::Fill),
                purge_btn,
                Space::new().width(theme::SP_SM),
                unpack_btn,
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(theme::SP_SM),
    )
}
