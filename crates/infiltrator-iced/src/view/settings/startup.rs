//! Startup-path policy: the owner readback and its typed transitions.

use crate::state::AppState;
use crate::state::startup_policy::{StartupPolicyPhase, StartupPolicyWritePhase};
use crate::types::message::bus::Message;
use crate::types::message::startup_policy::StartupPolicyAction;
use crate::view::component_forms::{
    responsive_form_toggle_row_with_actions, style_ghost, text_btn,
};
use crate::view::theme;
use crate::view::theme::tokens;
use iced::widget::{column, text};
use iced::{Element, Theme};
use infiltrator_contract::startup_policy::{
    ExitSemantics, StartupCoreBehavior, StartupPresentation,
};
use infiltrator_shared::i18n_interpolator::localize;
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::error::Failure;

pub(super) fn startup_policy_controls<'a>(
    state: &'a AppState,
    lang: &Lang<'_>,
) -> Element<'a, Message> {
    let body = match state.startup_policy.phase() {
        StartupPolicyPhase::Unobserved | StartupPolicyPhase::Loading { .. } => {
            column![secondary(lang.tr("shell_readout_unknown").into_owned())].spacing(theme::SP_SM)
        }
        StartupPolicyPhase::Failed(failure) => column![
            secondary(localize(
                lang.0,
                "settings_runtime_unavailable",
                &[("reason", failure.message.clone())],
            )),
            retry(lang),
        ]
        .spacing(theme::SP_SM),
        StartupPolicyPhase::Observed { readback, write } => {
            let policy = readback.policy;
            let editable = state.startup_policy.can_edit();
            let presentation = policy.path.presentation;
            let show_window = presentation == StartupPresentation::ShowWindow;
            let connect_active = policy.path.core == StartupCoreBehavior::ConnectActiveProfile;
            let stay_resident = policy.exit == ExitSemantics::StayResident;

            let controls = column![
                responsive_form_toggle_row_with_actions(
                    state.shell.viewport.tier,
                    lang.tr("tray_show_window").into_owned(),
                    None::<&str>,
                    show_window,
                    move |show| {
                        editable.then_some(Message::StartupPolicy(
                            StartupPolicyAction::SelectPresentation(if show {
                                StartupPresentation::ShowWindow
                            } else {
                                StartupPresentation::HideWindow
                            }),
                        ))
                    },
                ),
                responsive_form_toggle_row_with_actions(
                    state.shell.viewport.tier,
                    lang.tr("proxy_start").into_owned(),
                    None::<&str>,
                    connect_active,
                    move |connect| {
                        (editable && presentation == StartupPresentation::ShowWindow).then_some(
                            Message::StartupPolicy(StartupPolicyAction::SelectCoreBehavior(
                                if connect {
                                    StartupCoreBehavior::ConnectActiveProfile
                                } else {
                                    StartupCoreBehavior::WaitForUser
                                },
                            )),
                        )
                    },
                ),
                responsive_form_toggle_row_with_actions(
                    state.shell.viewport.tier,
                    lang.tr("settings_close_to_tray").into_owned(),
                    None::<&str>,
                    stay_resident,
                    move |resident| {
                        editable.then_some(Message::StartupPolicy(
                            StartupPolicyAction::SelectExitSemantics(if resident {
                                ExitSemantics::StayResident
                            } else {
                                ExitSemantics::ExitWithCore
                            }),
                        ))
                    },
                ),
            ]
            .spacing(theme::SP_SM);

            let status = match write {
                StartupPolicyWritePhase::Idle => None,
                StartupPolicyWritePhase::Submitting { .. } => {
                    Some(secondary(lang.tr("settings_saving").into_owned()))
                }
                StartupPolicyWritePhase::Failed(failure) => Some(failure_line(lang, failure)),
            };
            match status {
                Some(status) => column![controls, status].spacing(theme::SP_SM),
                None => controls,
            }
        }
    };

    column![
        text(lang.tr("sync_startup_behavior").into_owned()).style(|theme: &Theme| text::Style {
            color: Some(tokens(theme).text_primary),
        }),
        body,
    ]
    .spacing(theme::SP_SM)
    .into()
}

fn retry<'a>(lang: &Lang<'_>) -> Element<'a, Message> {
    text_btn(
        lang.tr("common_retry").into_owned(),
        style_ghost,
        Some(Message::StartupPolicy(StartupPolicyAction::Reload)),
    )
}

fn failure_line<'a>(lang: &Lang<'_>, failure: &Failure) -> Element<'a, Message> {
    text(localize(
        lang.0,
        "editor_save_failed",
        &[("reason", failure.message.clone())],
    ))
    .style(|theme: &Theme| text::Style {
        color: Some(tokens(theme).danger),
    })
    .into()
}

fn secondary(value: String) -> Element<'static, Message> {
    text(value)
        .style(|theme: &Theme| text::Style {
            color: Some(tokens(theme).text_secondary),
        })
        .into()
}
