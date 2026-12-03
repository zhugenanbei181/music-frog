//! Inline rule edit/insert/delete confirmation panel.

use crate::state::AppState;
use crate::types::message::RuleListInteractionAction;
use crate::types::message::bus::Message;
use crate::view::component_card::card;
use crate::view::component_forms::{
    form_field_label, form_input_style, form_pick_style, style_accent, style_danger, style_ghost,
    text_btn,
};
use crate::view::theme;
use iced::widget::{Space, column, pick_list, row, text_input};
use iced::{Alignment, Element, Length};
use infiltrator_contract::rule_edit::RuleDraft;
use infiltrator_domain::rules::edit::CUSTOM_RULE_TYPE_CHOICES;
use infiltrator_presentation::rule_form_binding::form_targets;
use infiltrator_presentation::rule_list_editor::interaction::RuleListInteraction;
use infiltrator_shared::locales::{Lang, Localizer};

fn rule_draft_fields<'a>(
    draft: &'a RuleDraft,
    targets: Vec<String>,
    lang: &Lang<'_>,
) -> Element<'a, Message> {
    let rule_types = CUSTOM_RULE_TYPE_CHOICES
        .iter()
        .map(|choice| (*choice).to_string())
        .collect::<Vec<String>>();
    row![
        column![
            form_field_label(lang.tr("rules_type").to_string()),
            Space::new().height(theme::SP_XS),
            pick_list(rule_types, Some(draft.rule_type.clone()), |rule_type| {
                Message::RuleListInteraction(RuleListInteractionAction::SetRuleType(rule_type))
            })
            .width(Length::Fill)
            .style(form_pick_style),
        ]
        .width(Length::FillPortion(1)),
        Space::new().width(theme::SP_LG),
        column![
            form_field_label(lang.tr("rules_payload").to_string()),
            Space::new().height(theme::SP_XS),
            text_input("e.g. google.com", &draft.payload)
                .on_input(|payload| Message::RuleListInteraction(
                    RuleListInteractionAction::SetPayload(payload)
                ))
                .padding([8, 12])
                .style(form_input_style),
        ]
        .width(Length::FillPortion(2)),
        Space::new().width(theme::SP_LG),
        column![
            form_field_label(lang.tr("rules_target").to_string()),
            Space::new().height(theme::SP_XS),
            pick_list(targets, Some(draft.target.clone()), |target| {
                Message::RuleListInteraction(RuleListInteractionAction::SetTarget(target))
            })
            .width(Length::Fill)
            .style(form_pick_style),
        ]
        .width(Length::FillPortion(1)),
    ]
    .align_y(Alignment::Center)
    .into()
}

fn rule_draft_panel<'a>(
    title: &str,
    draft: &'a RuleDraft,
    targets: Vec<String>,
    apply_label: String,
    lang: &Lang<'_>,
) -> Element<'a, Message> {
    card(
        Some(title.to_owned()),
        column![
            rule_draft_fields(draft, targets, lang),
            row![
                text_btn(
                    apply_label,
                    style_accent,
                    Some(Message::RuleListInteraction(
                        RuleListInteractionAction::Apply
                    )),
                ),
                Space::new().width(theme::SP_SM),
                text_btn(
                    lang.tr("modal_cancel").to_string(),
                    style_ghost,
                    Some(Message::RuleListInteraction(
                        RuleListInteractionAction::Cancel
                    )),
                ),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(theme::SP_SM),
    )
}

pub(super) fn rule_interaction_panel<'a>(
    state: &'a AppState,
    lang: &Lang<'_>,
) -> Element<'a, Message> {
    let targets = form_targets(&state.editor.rule_list);
    match state.editor.rule_list.interaction() {
        RuleListInteraction::Idle => Space::new().width(0).height(0).into(),
        RuleListInteraction::Editing { draft, .. } => {
            rule_draft_panel("Edit rule", draft, targets, "Update".to_owned(), lang)
        }
        RuleListInteraction::InsertingAfter { draft, .. } => rule_draft_panel(
            "Insert rule after this row",
            draft,
            targets,
            "Insert".to_owned(),
            lang,
        ),
        RuleListInteraction::ConfirmingDelete { row_id } => {
            let rule = state
                .editor
                .rule_list
                .row_index(*row_id)
                .and_then(|index| state.editor.rule_list.draft.get(index))
                .map(|entry| entry.rule.clone())
                .unwrap_or_default();
            card(
                Some("Delete rule".to_owned()),
                column![
                    theme::role_body_text(rule),
                    row![
                        text_btn(
                            lang.tr("modal_delete").to_string(),
                            style_danger,
                            Some(Message::RuleListInteraction(
                                RuleListInteractionAction::ConfirmDelete
                            )),
                        ),
                        Space::new().width(theme::SP_SM),
                        text_btn(
                            lang.tr("modal_cancel").to_string(),
                            style_ghost,
                            Some(Message::RuleListInteraction(
                                RuleListInteractionAction::Cancel
                            )),
                        ),
                    ]
                    .align_y(Alignment::Center),
                ]
                .spacing(theme::SP_SM),
            )
        }
    }
}
