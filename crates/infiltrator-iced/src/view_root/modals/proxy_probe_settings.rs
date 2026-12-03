//! Native parameter editor renders the neutral draft and exact durable write state.
use super::card::{modal_backdrop, modal_card};
use crate::state::AppState;
use crate::types::message::bus::Message;
use crate::view::component_forms::{style_accent, style_ghost};
use crate::view::theme;
use crate::view::theme::tokens;
use crate::view_root::interaction_regions::InteractionRegion;
use iced::widget::{Space, button, column, container, row, text, text_input};
use iced::{Element, Length, Theme};
use infiltrator_shared::locales::{Lang, Localizer};

pub fn probe_settings_modal(state: &AppState) -> Element<'_, Message> {
    let lang = Lang(&state.shell.lang);
    let editor = &state.runtime.runtime_probe_settings_editor;
    let pending = editor.is_pending();
    let validation = editor.validation();
    let failure = editor
        .failure()
        .or(validation.as_ref())
        .map(|failure| failure.message.clone())
        .unwrap_or_default();
    let editable = editor.applied().is_some() && !pending;
    let content = column![
        theme::role_body_text(lang.tr("proxy_probe_settings_title")),
        theme::role_body_text(lang.tr("proxy_probe_settings_description")),
        theme::role_body_text(lang.tr("runtime_probe_url_label")),
        text_input(
            "https://example.test/204",
            &state.runtime.runtime_probe_url_draft
        )
        .on_input_maybe(editable.then_some(Message::UpdateRuntimeProbeUrlDraft))
        .padding(10)
        .width(Length::Fill),
        theme::role_body_text(lang.tr("runtime_probe_timeout_label")),
        container(
            text_input("5000 ms", &state.runtime.runtime_probe_timeout_draft)
                .on_input_maybe(editable.then_some(Message::UpdateRuntimeProbeTimeoutDraft))
                .padding(10)
                .width(Length::Fill)
        )
        .id(InteractionRegion::ProxyProbeTimeout.id()),
        theme::role_body_text(failure).style(|theme: &Theme| text::Style {
            color: Some(tokens(theme).danger)
        }),
        row![
            button(theme::role_body_text(lang.tr("modal_cancel")))
                .style(style_ghost)
                .on_press_maybe((!pending).then_some(Message::CancelRuntimeProbeSettings)),
            Space::new().width(Length::Fill),
            button(theme::role_body_text(lang.tr(if pending {
                "proxy_probe_settings_pending"
            } else {
                "proxy_probe_settings_apply"
            })))
            .style(style_accent)
            .on_press_maybe(
                editor
                    .can_apply()
                    .then_some(Message::ApplyRuntimeProbeSettings)
            ),
        ]
        .spacing(12),
    ]
    .spacing(12);
    let card =
        container(modal_card(content.into(), 520.0)).id(InteractionRegion::ProxyProbeSettings.id());
    modal_backdrop(card.into())
}
