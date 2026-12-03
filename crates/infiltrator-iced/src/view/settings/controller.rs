//! Controller policy projection and typed editor.

use crate::state::AppState;
use crate::state::controller_policy::ControllerEndpointWritePhase;
use crate::types::message::bus::Message;
use crate::types::message::controller_endpoint::ControllerEndpointAction;
use crate::view::component_forms::{form_input_style, form_pick_style, style_accent, text_btn};
use crate::view::theme;
use crate::view::theme::tokens;
use iced::widget::{Space, column, pick_list, row, text, text_input};
use iced::{Alignment, Element, Length, Theme};
use infiltrator_contract::controller_policy::ControllerSecretIntent;
use infiltrator_presentation::settings_status_projection::{format_controller_auth, optional_copy};
use infiltrator_shared::locales::{Lang, Localizer};
use std::fmt::{self, Display, Formatter};

#[derive(Clone, PartialEq, Eq)]
struct SecretChoice {
    intent: ControllerSecretIntent,
    label: String,
}

impl Display for SecretChoice {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.label)
    }
}

pub(super) fn controller_policy_rows<'a>(
    state: &'a AppState,
    lang: &Lang<'_>,
) -> Element<'a, Message> {
    let port = state
        .surface
        .latest()
        .and_then(|snapshot| snapshot.pages.settings.data.as_ref())
        .and_then(|settings| settings.controller_port);
    let port_value = optional_copy(port.as_ref(), &Lang(lang.0));
    let auth_value = format_controller_auth(&state.runtime.controller_auth, &Lang(lang.0));
    let editor = &state.runtime.controller_endpoint_editor;
    let port_text = editor.port_text(port);
    let choices = vec![
        SecretChoice {
            intent: ControllerSecretIntent::Preserve,
            label: lang.tr("settings_controller_secret_preserve").into_owned(),
        },
        SecretChoice {
            intent: ControllerSecretIntent::Managed,
            label: lang.tr("settings_controller_secret_managed").into_owned(),
        },
        SecretChoice {
            intent: ControllerSecretIntent::Clear,
            label: lang.tr("settings_controller_secret_clear").into_owned(),
        },
    ];
    let selected = choices
        .iter()
        .find(|choice| choice.intent == editor.secret())
        .cloned();
    let can_submit = state.is_product_command_ingress() && !editor.is_applying();
    let port_input = text_input("9090", &port_text)
        .on_input(|value| Message::ControllerPolicy(ControllerEndpointAction::PortEdited(value)))
        .padding([7, 10])
        .width(Length::Fill)
        .style(form_input_style);
    let secret_picker = pick_list(choices, selected, |choice: SecretChoice| {
        Message::ControllerPolicy(ControllerEndpointAction::SecretSelected(choice.intent))
    })
    .width(Length::Fill)
    .style(form_pick_style);
    let apply = text_btn(
        lang.tr("settings_controller_apply").into_owned(),
        style_accent,
        can_submit.then_some(Message::ControllerPolicy(ControllerEndpointAction::Apply)),
    );

    let mut content = column![
        value_row(
            lang.tr("settings_controller_port_label").into_owned(),
            port_value,
        ),
        value_row(
            lang.tr("settings_controller_auth_title").into_owned(),
            auth_value,
        ),
        Space::new().height(theme::SP_XS),
        row![
            text(lang.tr("settings_controller_policy_edit").into_owned()).style(|theme: &Theme| {
                text::Style {
                    color: Some(tokens(theme).text_secondary),
                }
            }),
            Space::new().width(Length::Fill),
            apply,
        ]
        .align_y(Alignment::Center),
        port_input,
        secret_picker,
        text(lang.tr("settings_controller_secret_hint").into_owned()).style(|theme: &Theme| {
            text::Style {
                color: Some(tokens(theme).text_tertiary),
            }
        }),
    ]
    .spacing(theme::SP_SM)
    .width(Length::Fill);
    if let ControllerEndpointWritePhase::Failed(message) = editor.phase() {
        content = content.push(text(message.clone()).style(|theme: &Theme| text::Style {
            color: Some(tokens(theme).danger),
        }));
    }
    content.into()
}

fn value_row(label: String, value: String) -> Element<'static, Message> {
    row![
        text(label).style(|theme: &Theme| text::Style {
            color: Some(tokens(theme).text_primary),
        }),
        Space::new().width(Length::Fill),
        text(value).style(|theme: &Theme| text::Style {
            color: Some(tokens(theme).text_secondary),
        }),
    ]
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .into()
}
