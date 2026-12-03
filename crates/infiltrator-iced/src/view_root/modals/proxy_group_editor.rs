//! The proxy-group editor: the owner publishes the groups a profile document
//! declares, and every edit leaves through the owner's typed command.
//!
//! The modal renders the owner's readback and nothing else. It never keeps
//! a second copy of the declared groups, never derives a group the owner did
//! not publish, and never decides on its own whether an edit is legal.

use super::card::{modal_backdrop, modal_card};
use crate::state::AppState;
use crate::state::proxy_group_editor::{
    ProxyGroupEditorDraft, ProxyGroupEditorPhase, ProxyGroupEditorSession,
};
use crate::types::message::bus::Message;
use crate::types::message::proxy_group_editor_intent::{
    ProxyGroupEditorIntent, ProxyGroupMemberMove,
};
use crate::view::component_forms::{form_input_style, form_pick_style, style_accent, style_ghost};
use crate::view::scrollbar::auto_hide_scrollable;
use crate::view::theme;
use crate::view::theme::tokens;
use crate::view_root::interaction_regions::InteractionRegion;
use iced::widget::{Space, button, column, container, pick_list, row, text, text_input};
use iced::{Alignment, Element, Length, Theme};
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::proxy_group::{
    ProxyGroupConfigurationState, ProxyGroupDefinition, ProxyGroupKind,
};
use std::fmt;
use std::fmt::{Display, Formatter};

/// One policy the owner can create a group with, in the product's own words.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PolicyOption {
    kind: ProxyGroupKind,
    label: String,
}

impl Display for PolicyOption {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.label)
    }
}

/// The product's own name for one policy.
fn policy_label(kind: &ProxyGroupKind, lang: &Lang<'_>) -> String {
    match kind {
        ProxyGroupKind::Select => lang.tr("proxies_group_kind_select").into_owned(),
        ProxyGroupKind::UrlTest => lang.tr("proxies_group_kind_url_test").into_owned(),
        ProxyGroupKind::Fallback => lang.tr("proxies_group_kind_fallback").into_owned(),
        ProxyGroupKind::LoadBalance => lang.tr("proxies_group_kind_load_balance").into_owned(),
        ProxyGroupKind::Relay => lang.tr("proxies_group_kind_relay").into_owned(),
        ProxyGroupKind::EngineSpecific { engine_value } => engine_value.clone(),
    }
}

/// The typed reason the owner published, in the modal's own voice.
fn failure_body<'a>(lang: &Lang<'_>, message: String) -> Element<'a, Message> {
    column![
        theme::role_body_text(lang.tr("proxies_group_editor_failed")).style(|theme: &Theme| {
            text::Style {
                color: Some(tokens(theme).danger),
            }
        }),
        theme::role_body_text(message).style(|theme: &Theme| text::Style {
            color: Some(tokens(theme).danger),
        }),
    ]
    .spacing(8)
    .into()
}

/// One plain line of text in the modal's own voice.
fn hint_body<'a>(text: String) -> Element<'a, Message> {
    column![theme::role_body_text(text)].spacing(8).into()
}

/// An empty body, for the phases that have nothing to show.
fn empty_body<'a>() -> Element<'a, Message> {
    column![].spacing(0).into()
}

pub fn proxy_group_editor_modal(state: &AppState) -> Element<'_, Message> {
    let lang = Lang(state.shell.lang.as_str());
    let phase = state.runtime.proxy_group_editor.phase();
    let pending = phase.is_pending();
    let body: Element<'_, Message> = match phase {
        ProxyGroupEditorPhase::Closed => empty_body(),
        ProxyGroupEditorPhase::Loading { .. } => {
            hint_body(lang.tr("proxies_group_editor_loading").into_owned())
        }
        ProxyGroupEditorPhase::Unreadable { failure } => {
            failure_body(&lang, failure.message.clone())
        }
        ProxyGroupEditorPhase::Observed(session)
        | ProxyGroupEditorPhase::Applying { session, .. }
        | ProxyGroupEditorPhase::Refused { session, .. } => match session.snapshot().state() {
            ProxyGroupConfigurationState::Ready { .. } => editor_body(state, pending),
            ProxyGroupConfigurationState::Unsupported => {
                hint_body(lang.tr("proxies_group_editor_unsupported").into_owned())
            }
            ProxyGroupConfigurationState::Failed { failure } => {
                failure_body(&lang, failure.message.clone())
            }
            ProxyGroupConfigurationState::Unknown => {
                hint_body(lang.tr("proxies_group_editor_loading").into_owned())
            }
        },
    };
    let content = column![
        theme::role_body_text(lang.tr("proxies_group_editor_title")),
        theme::role_body_text(lang.tr("proxies_group_editor_description")),
        body,
        row![
            button(theme::role_body_text(lang.tr("modal_close")))
                .style(style_ghost)
                .on_press_maybe(
                    (!pending)
                        .then(|| { Message::ProxyGroupEditor(ProxyGroupEditorIntent::Close) })
                ),
            Space::new().width(Length::Fill),
        ]
        .spacing(8),
    ]
    .spacing(12);
    let card =
        container(modal_card(content.into(), 760.0)).id(InteractionRegion::ProxyGroupEditor.id());
    modal_backdrop(card.into())
}

/// The two panes of the editor: the declared groups and the selected group.
fn editor_body<'a>(state: &'a AppState, pending: bool) -> Element<'a, Message> {
    let height = (state.shell.viewport.height_px - 300.0).clamp(120.0, 420.0);
    let groups = container(auto_hide_scrollable(group_list(state, pending)))
        .width(220.0)
        .height(height)
        .id(InteractionRegion::ProxyGroupEditorList.id());
    let detail = container(auto_hide_scrollable(group_detail(state, pending)))
        .width(Length::Fill)
        .height(height)
        .id(InteractionRegion::ProxyGroupEditorDetail.id());
    row![groups, detail].spacing(12).height(height).into()
}

/// The list of groups the owner published.
fn group_list<'a>(state: &'a AppState, pending: bool) -> Element<'a, Message> {
    let lang = Lang(state.shell.lang.as_str());
    let Some(session) = state.runtime.proxy_group_editor.phase().session() else {
        return column![].spacing(0).into();
    };
    let Some(configuration) = session.configuration() else {
        return column![].spacing(0).into();
    };
    let selected = session.selection().name();
    let mut groups = column![].spacing(4);
    for group in &configuration.groups {
        let is_selected = selected == Some(group.name.as_str());
        groups = groups.push(
            button(
                column![
                    theme::role_body_text(group.name.clone()),
                    theme::role_body_text(policy_label(&group.kind, &lang)).style(
                        |theme: &Theme| {
                            text::Style {
                                color: Some(tokens(theme).text_secondary),
                            }
                        }
                    ),
                ]
                .spacing(2),
            )
            .style(move |theme: &Theme, status| {
                if is_selected {
                    style_accent(theme, status)
                } else {
                    style_ghost(theme, status)
                }
            })
            .on_press_maybe((!pending).then(|| {
                Message::ProxyGroupEditor(ProxyGroupEditorIntent::SelectGroup(group.name.clone()))
            })),
        );
    }
    if configuration.groups.is_empty() {
        groups = groups.push(theme::role_body_text(lang.tr("proxies_group_editor_empty")));
    }
    groups = groups.push(
        button(theme::role_body_text(
            lang.tr("proxies_group_editor_new_group"),
        ))
        .style(style_ghost)
        .on_press_maybe(
            (!pending).then(|| Message::ProxyGroupEditor(ProxyGroupEditorIntent::BeginCreate)),
        ),
    );
    groups.into()
}

/// The policies the owner says it can create a group with.
fn policy_options(session: &ProxyGroupEditorSession, lang: &Lang<'_>) -> Vec<PolicyOption> {
    session
        .editable_kinds()
        .iter()
        .map(|kind| PolicyOption {
            kind: kind.clone(),
            label: policy_label(kind, lang),
        })
        .collect()
}

/// The detail of the selected group, plus the form that is open.
fn group_detail<'a>(state: &'a AppState, pending: bool) -> Element<'a, Message> {
    let lang = Lang(state.shell.lang.as_str());
    let Some(session) = state.runtime.proxy_group_editor.phase().session() else {
        return column![].spacing(0).into();
    };
    let mut detail = column![].spacing(8);
    match session.selected_group() {
        Some(group) => {
            detail = detail.push(theme::role_body_text(group.name.clone()).style(
                |theme: &Theme| text::Style {
                    color: Some(tokens(theme).text_primary),
                },
            ));
            detail = detail.push(policy_picker(state, group));
            detail = detail.push(member_list(state, group, pending));
            detail = detail.push(
                row![
                    button(theme::role_body_text(
                        lang.tr("proxies_group_editor_rename")
                    ))
                    .style(style_ghost)
                    .on_press_maybe((!pending).then(|| {
                        Message::ProxyGroupEditor(ProxyGroupEditorIntent::BeginRename)
                    })),
                    button(theme::role_body_text(
                        lang.tr("proxies_group_editor_add_member")
                    ))
                    .style(style_ghost)
                    .on_press_maybe((!pending).then(|| {
                        Message::ProxyGroupEditor(ProxyGroupEditorIntent::BeginAddMember)
                    })),
                    button(theme::role_body_text(
                        lang.tr("proxies_group_editor_delete_group"),
                    ))
                    .style(style_ghost)
                    .on_press_maybe((!pending).then(|| {
                        Message::ProxyGroupEditor(ProxyGroupEditorIntent::DeleteGroup)
                    }),),
                ]
                .spacing(8),
            );
        }
        None => {
            detail = detail.push(theme::role_body_text(
                lang.tr("proxies_group_editor_select_hint"),
            ));
        }
    }
    match session.draft() {
        ProxyGroupEditorDraft::Create { .. } => {
            detail = detail.push(create_form(state, pending));
        }
        ProxyGroupEditorDraft::Rename { .. } => {
            detail = detail.push(rename_form(state, pending));
        }
        ProxyGroupEditorDraft::AddMember { .. } => {
            detail = detail.push(add_member_form(state, pending));
        }
        ProxyGroupEditorDraft::Idle => {}
    }
    detail.into()
}

/// The policy picker for the selected group.
fn policy_picker<'a>(state: &'a AppState, group: &'a ProxyGroupDefinition) -> Element<'a, Message> {
    let lang = Lang(state.shell.lang.as_str());
    let Some(session) = state.runtime.proxy_group_editor.phase().session() else {
        return column![].spacing(0).into();
    };
    let options = policy_options(session, &lang);
    let selected = options
        .iter()
        .find(|option| option.kind == group.kind)
        .cloned();
    column![
        theme::role_body_text(lang.tr("proxies_group_editor_policy")),
        pick_list(options, selected, |option| {
            Message::ProxyGroupEditor(ProxyGroupEditorIntent::ChangeKind(option.kind.clone()))
        })
        .width(Length::Fill)
        .style(form_pick_style),
    ]
    .spacing(4)
    .into()
}

/// The members the owner published for one group.
fn member_list<'a>(
    state: &'a AppState,
    group: &'a ProxyGroupDefinition,
    pending: bool,
) -> Element<'a, Message> {
    let lang = Lang(state.shell.lang.as_str());
    let mut members = column![].spacing(4);
    for (index, member) in group.members.iter().enumerate() {
        members = members.push(
            row![
                theme::role_body_text(member.name().to_owned()).width(Length::Fill),
                button(theme::role_body_text(lang.tr("proxies_reorder_up")))
                    .style(style_ghost)
                    .on_press_maybe((!pending && index > 0).then(|| {
                        Message::ProxyGroupEditor(ProxyGroupEditorIntent::MoveMember {
                            member: member.name().to_owned(),
                            direction: ProxyGroupMemberMove::Up,
                        })
                    })),
                button(theme::role_body_text(lang.tr("proxies_reorder_down")))
                    .style(style_ghost)
                    .on_press_maybe((!pending && index + 1 < group.members.len()).then(|| {
                        Message::ProxyGroupEditor(ProxyGroupEditorIntent::MoveMember {
                            member: member.name().to_owned(),
                            direction: ProxyGroupMemberMove::Down,
                        })
                    })),
                button(theme::role_body_text(
                    lang.tr("proxies_group_editor_remove_member")
                ))
                .style(style_ghost)
                .on_press_maybe((!pending).then(|| {
                    Message::ProxyGroupEditor(ProxyGroupEditorIntent::RemoveMember(
                        member.name().to_owned(),
                    ))
                })),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    if group.members.is_empty() {
        members = members.push(theme::role_body_text(
            lang.tr("proxies_group_editor_no_members"),
        ));
    }
    column![
        theme::role_body_text(lang.tr("proxies_group_editor_members")),
        members,
    ]
    .spacing(4)
    .into()
}

/// The form that creates a new group.
fn create_form<'a>(state: &'a AppState, pending: bool) -> Element<'a, Message> {
    let lang = Lang(state.shell.lang.as_str());
    let Some(session) = state.runtime.proxy_group_editor.phase().session() else {
        return column![].spacing(0).into();
    };
    let ProxyGroupEditorDraft::Create { name, kind, member } = session.draft() else {
        return column![].spacing(0).into();
    };
    let options = policy_options(session, &lang);
    let selected = options.iter().find(|option| &option.kind == kind).cloned();
    column![
        theme::role_body_text(lang.tr("proxies_group_editor_new_group")),
        theme::role_body_text(lang.tr("proxies_group_editor_group_name")),
        text_input(lang.tr("proxies_group_editor_group_name").as_ref(), name)
            .on_input_maybe((!pending).then_some(|value| {
                Message::ProxyGroupEditor(ProxyGroupEditorIntent::SetCreateName(value))
            }),)
            .padding([8, 12])
            .width(Length::Fill)
            .style(form_input_style),
        theme::role_body_text(lang.tr("proxies_group_editor_policy")),
        pick_list(options, selected, |option| {
            Message::ProxyGroupEditor(ProxyGroupEditorIntent::SetCreateKind(option.kind.clone()))
        })
        .width(Length::Fill)
        .style(form_pick_style),
        theme::role_body_text(lang.tr("proxies_group_editor_member_name")),
        text_input(lang.tr("proxies_group_editor_member_name").as_ref(), member)
            .on_input_maybe((!pending).then_some(|value| {
                Message::ProxyGroupEditor(ProxyGroupEditorIntent::SetCreateMember(value))
            }),)
            .padding([8, 12])
            .width(Length::Fill)
            .style(form_input_style),
        row![
            button(theme::role_body_text(
                lang.tr("proxies_group_editor_create")
            ))
            .style(style_accent)
            .on_press_maybe(
                (!pending)
                    .then(|| { Message::ProxyGroupEditor(ProxyGroupEditorIntent::SubmitCreate) })
            ),
            button(theme::role_body_text(lang.tr("modal_cancel")))
                .style(style_ghost)
                .on_press_maybe(
                    (!pending).then(|| {
                        Message::ProxyGroupEditor(ProxyGroupEditorIntent::CancelDraft)
                    })
                ),
        ]
        .spacing(8),
    ]
    .spacing(4)
    .into()
}

/// The form that renames the selected group.
fn rename_form<'a>(state: &'a AppState, pending: bool) -> Element<'a, Message> {
    let lang = Lang(state.shell.lang.as_str());
    let Some(session) = state.runtime.proxy_group_editor.phase().session() else {
        return column![].spacing(0).into();
    };
    let ProxyGroupEditorDraft::Rename { name, .. } = session.draft() else {
        return column![].spacing(0).into();
    };
    column![
        theme::role_body_text(lang.tr("proxies_group_editor_rename")),
        text_input(lang.tr("proxies_group_editor_group_name").as_ref(), name)
            .on_input_maybe((!pending).then_some(|value| {
                Message::ProxyGroupEditor(ProxyGroupEditorIntent::SetRename(value))
            }))
            .padding([8, 12])
            .width(Length::Fill)
            .style(form_input_style),
        row![
            button(theme::role_body_text(
                lang.tr("proxies_group_editor_confirm")
            ))
            .style(style_accent)
            .on_press_maybe(
                (!pending)
                    .then(|| { Message::ProxyGroupEditor(ProxyGroupEditorIntent::SubmitRename) })
            ),
            button(theme::role_body_text(lang.tr("modal_cancel")))
                .style(style_ghost)
                .on_press_maybe(
                    (!pending).then(|| {
                        Message::ProxyGroupEditor(ProxyGroupEditorIntent::CancelDraft)
                    })
                ),
        ]
        .spacing(8),
    ]
    .spacing(4)
    .into()
}

/// The form that adds a member to the selected group.
fn add_member_form<'a>(state: &'a AppState, pending: bool) -> Element<'a, Message> {
    let lang = Lang(state.shell.lang.as_str());
    let Some(session) = state.runtime.proxy_group_editor.phase().session() else {
        return column![].spacing(0).into();
    };
    let ProxyGroupEditorDraft::AddMember { name, .. } = session.draft() else {
        return column![].spacing(0).into();
    };
    column![
        theme::role_body_text(lang.tr("proxies_group_editor_add_member")),
        text_input(lang.tr("proxies_group_editor_member_name").as_ref(), name)
            .on_input_maybe((!pending).then_some(|value| {
                Message::ProxyGroupEditor(ProxyGroupEditorIntent::SetMemberName(value))
            }),)
            .padding([8, 12])
            .width(Length::Fill)
            .style(form_input_style),
        row![
            button(theme::role_body_text(
                lang.tr("proxies_group_editor_confirm")
            ))
            .style(style_accent)
            .on_press_maybe(
                (!pending).then(|| {
                    Message::ProxyGroupEditor(ProxyGroupEditorIntent::SubmitAddMember)
                })
            ),
            button(theme::role_body_text(lang.tr("modal_cancel")))
                .style(style_ghost)
                .on_press_maybe(
                    (!pending).then(|| {
                        Message::ProxyGroupEditor(ProxyGroupEditorIntent::CancelDraft)
                    })
                ),
        ]
        .spacing(8),
    ]
    .spacing(4)
    .into()
}
