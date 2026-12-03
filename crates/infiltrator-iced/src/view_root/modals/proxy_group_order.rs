//! Independent native order editor replays the shared draft without changing live groups.
use super::card::{modal_backdrop, modal_card};
use crate::state::AppState;
use crate::types::message::bus::Message;
use crate::view::component_forms::{style_accent, style_ghost};
use crate::view::scrollbar::auto_hide_scrollable;
use crate::view::theme;
use crate::view::theme::tokens;
use crate::view_root::interaction_regions::InteractionRegion;
use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Element, Length, Theme};
use infiltrator_shared::locales::{Lang, Localizer};

pub fn group_order_modal(state: &AppState) -> Element<'_, Message> {
    let lang = Lang(&state.shell.lang);
    let editor = &state.runtime.group_order_editor;
    let pending = editor.is_pending();
    let mut groups = column![].spacing(8);
    for (index, group_id) in editor.draft().iter().enumerate() {
        let name = state
            .runtime
            .proxy_groups
            .iter()
            .find(|group| group.id.as_ref() == Some(group_id))
            .map_or_else(|| group_id.value().to_owned(), |group| group.name.clone());
        groups = groups.push(
            row![
                theme::role_body_text(name).width(Length::Fill),
                button(theme::role_body_text("▲"))
                    .style(style_ghost)
                    .on_press_maybe(
                        (!pending && index > 0)
                            .then(|| Message::MoveProxyGroupUp(group_id.clone()))
                    ),
                button(theme::role_body_text("▼"))
                    .style(style_ghost)
                    .on_press_maybe(
                        (!pending && index + 1 < editor.draft().len())
                            .then(|| Message::MoveProxyGroupDown(group_id.clone()))
                    ),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    let failure = editor
        .failure()
        .or(editor.observation_failure())
        .map(|failure| failure.message.as_str())
        .unwrap_or_default();
    let body = container(
        auto_hide_scrollable(groups)
            .height((state.shell.viewport.height_px - 270.0).clamp(90.0, 360.0)),
    )
    .id(InteractionRegion::ProxyGroupOrderList.id());
    let content = column![
        theme::role_body_text(lang.tr("proxies_reorder_title")),
        theme::role_body_text(lang.tr("proxies_reorder_description")),
        body,
        theme::role_body_text(failure).style(|theme: &Theme| text::Style {
            color: Some(tokens(theme).danger)
        }),
        row![
            button(theme::role_body_text(lang.tr("modal_cancel")))
                .style(style_ghost)
                .on_press_maybe((!pending).then_some(Message::CancelProxyGroupOrder)),
            button(theme::role_body_text(lang.tr("proxies_reorder_reset")))
                .style(style_ghost)
                .on_press_maybe((!pending).then_some(Message::ResetProxyGroupOrder)),
            Space::new().width(Length::Fill),
            button(theme::role_body_text(lang.tr(if pending {
                "core_control_pending"
            } else {
                "proxies_reorder_apply"
            })))
            .style(style_accent)
            .on_press_maybe(editor.can_apply().then_some(Message::ApplyProxyGroupOrder)),
        ]
        .spacing(8)
    ]
    .spacing(12);
    let card =
        container(modal_card(content.into(), 520.0)).id(InteractionRegion::ProxyGroupOrder.id());
    modal_backdrop(card.into())
}
