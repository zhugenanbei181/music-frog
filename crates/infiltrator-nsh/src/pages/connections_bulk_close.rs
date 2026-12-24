//! Deliberate, owner-scoped bulk close. Only owner readback retires a
//! confirmed request; the dialog by itself never submits a command.

use super::close::{Phase, can_close, observed_rows, same_activation};
use super::{FeedPhase, close_all_intent};
use crate::components::ui;
use crate::components::ui_widgets;
use crate::store;
use crate::store::local;
use infiltrator_contract::command::CommandResult;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::surface_snapshot::{ConnectionSnapshot, SurfaceSnapshot};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use nsh_base::{button, dialog, theme};
use nsh_core::element::AccessibilityRole;
use nsh_core::prelude::*;
use std::collections::{HashMap, HashSet};

type ObservedConnections = HashMap<String, HashSet<String>>;

fn live(snapshot: &SurfaceSnapshot) -> Option<(CoreScope, &[ConnectionSnapshot])> {
    if !can_close(snapshot) {
        return None;
    }
    let rows = observed_rows(snapshot)?;
    (!rows.is_empty()).then_some((snapshot.core.scope()?, rows))
}

fn scope_for(snapshot: Option<&SurfaceSnapshot>) -> Option<CoreScope> {
    snapshot?.core.scope()
}

#[derive(Clone, PartialEq, Eq)]
struct Attempt {
    scope: CoreScope,
    token: u64,
    originally_observed: ObservedConnections,
    phase: Phase,
}

impl Attempt {
    fn retain(&self, scope: Option<&CoreScope>, rows: Option<&[ConnectionSnapshot]>) -> bool {
        scope.is_none_or(|scope| same_activation(scope, &self.scope))
            && (self.phase == Phase::Sending
                // An unavailable observation cannot stand in for an empty list.
                || rows.is_none_or(|rows| {
                    rows.iter().any(|row| {
                        let start = row.start.trim();
                        self.originally_observed.get(&row.id).is_some_and(|starts| {
                            start.is_empty() || starts.contains("") || starts.contains(start)
                        })
                    })
                }))
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
struct State {
    next_token: u64,
    attempt: Option<Attempt>,
}

impl State {
    fn blocks(&self, scope: &CoreScope) -> bool {
        self.attempt
            .as_ref()
            .is_some_and(|attempt| same_activation(&attempt.scope, scope) && attempt.phase.blocks())
    }
}

fn reconcile(state: Signal<State>, observation: Option<&SurfaceSnapshot>) {
    let scope = scope_for(observation);
    let rows = observation.and_then(observed_rows);
    if state.with_untracked(|state| {
        state
            .attempt
            .as_ref()
            .is_some_and(|attempt| !attempt.retain(scope.as_ref(), rows))
    }) {
        state.update(|state| state.attempt = None);
    }
}

fn settle(state: Signal<State>, token: u64, phase: Option<Phase>) -> bool {
    if !state.with_untracked(|state| {
        state
            .attempt
            .as_ref()
            .is_some_and(|attempt| attempt.token == token)
    }) {
        return false;
    }
    state.update(|state| {
        if let Some(phase) = phase {
            state.attempt.as_mut().expect("same pending token").phase = phase;
        } else {
            state.attempt = None;
        }
    });
    store::read(|snapshot| reconcile(state, snapshot));
    true
}

#[derive(Clone, Copy)]
pub(super) struct CloseAll {
    feed: Signal<FeedPhase>,
    paused: Memo<bool>,
    review: Signal<Option<CoreScope>>,
    state: Signal<State>,
}

impl CloseAll {
    pub(super) fn new(feed: Signal<FeedPhase>, paused: Memo<bool>) -> Self {
        let actions = Self {
            feed,
            paused,
            review: signal(None),
            // Returning to the page does not grant a second request while
            // the previous current-owner operation is still unresolved.
            state: global::<State>(),
        };
        effect(move || {
            store::read(|snapshot| reconcile(actions.state, snapshot));
            let now = actions.reviewable_scope();
            if actions.review.with(|review| {
                review
                    .as_ref()
                    .is_some_and(|scope| now.as_ref() != Some(scope))
            }) {
                actions.review.set(None);
            }
        });
        actions
    }

    fn reviewable_scope(self) -> Option<CoreScope> {
        if self.paused.get() {
            return None;
        }
        let scope = store::read(|snapshot| live(snapshot?).map(|(scope, _)| scope))?;
        self.state
            .with(|state| !state.blocks(&scope))
            .then_some(scope)
    }

    fn feedback_phase(self) -> Option<Phase> {
        if self.paused.get() {
            return None;
        }
        let current = store::read(scope_for)?;
        self.state.with(|state| {
            state
                .attempt
                .as_ref()
                .filter(|attempt| same_activation(&attempt.scope, &current))
                .map(|attempt| attempt.phase.clone())
        })
    }

    fn confirm(self) {
        let Some(scope) = self.review.get_untracked() else {
            return;
        };
        let original = store::read(|snapshot| {
            let (current, rows) = live(snapshot?)?;
            if current != scope || self.feed.with_untracked(FeedPhase::is_paused) {
                return None;
            }
            let mut original = ObservedConnections::new();
            for row in rows {
                original
                    .entry(row.id.clone())
                    .or_default()
                    .insert(row.start.trim().to_owned());
            }
            Some(original)
        });
        self.review.set(None);
        let Some(originally_observed) = original else {
            return;
        };
        let mut token = None;
        self.state.update(|state| {
            if state.blocks(&scope) {
                return;
            }
            state.next_token = state.next_token.wrapping_add(1);
            token = Some(state.next_token);
            state.attempt = Some(Attempt {
                scope: scope.clone(),
                token: state.next_token,
                originally_observed,
                phase: Phase::Sending,
            });
        });
        let Some(token) = token else {
            return;
        };

        let command = local::dispatch_local(scope.clone(), close_all_intent());
        let state = self.state;
        let feed = self.feed;
        Owner::detached().run(|| {
            spawn(async move {
                let still_live = store::read(|snapshot| {
                    snapshot
                        .and_then(live)
                        .is_some_and(|(current, _)| current == scope)
                });
                if !still_live || feed.try_get().is_some_and(|phase| phase.is_paused()) {
                    settle(state, token, None);
                    return;
                }
                let phase = match command.await {
                    Ok(CommandResult::Accepted { .. } | CommandResult::Completed { .. }) => {
                        Phase::AwaitingReadback
                    }
                    Err(failure) | Ok(CommandResult::Rejected { failure, .. }) => {
                        Phase::Failed(failure)
                    }
                    Ok(CommandResult::Produced { .. }) => Phase::Failed(Failure::new(
                        ErrorCode::InvalidState,
                        store::tr("failure_invalid_state"),
                        false,
                    )),
                };
                if settle(state, token, Some(phase))
                    && store::read(scope_for)
                        .as_ref()
                        .is_some_and(|current| same_activation(current, &scope))
                {
                    let _ = store::refresh().await;
                    store::read(|snapshot| reconcile(state, snapshot));
                }
            });
        });
    }

    pub(super) fn control(self) -> impl IntoElement {
        when(
            move || !self.paused.get() && store::read(|snapshot| snapshot.and_then(live).is_some()),
            move || {
                button()
                    .test_id("connections-close-all")
                    .disabled(move || {
                        self.reviewable_scope().is_none() || self.review.get().is_some()
                    })
                    .on_press(move || {
                        if self.review.get_untracked().is_none() {
                            self.review.set(self.reviewable_scope());
                        }
                    })
                    .px_3()
                    .py_1()
                    .rounded(|| theme().radius)
                    .bg(|| theme().sidebar_accent)
                    .border_1()
                    .border_color(|| theme().border)
                    .focus_visible(|style| style.ring(px(2.)).ring_color(|| theme().ring))
                    .child(ui_widgets::action_label(
                        IconSemantic::Plug,
                        TextRole::Body,
                        || theme().foreground,
                        move || {
                            store::tr(
                                if matches!(
                                    self.feedback_phase(),
                                    Some(Phase::Failed(failure)) if failure.retryable
                                ) {
                                    "common_retry"
                                } else {
                                    "connections_close_all_action"
                                },
                            )
                        },
                    ))
            },
        )
    }

    pub(super) fn feedback(self) -> impl IntoElement {
        when(
            move || self.feedback_phase().is_some(),
            move || {
                text(move || {
                    self.feedback_phase()
                        .map_or_else(String::new, |phase| phase.message())
                })
                .test_id("connections-close-all-feedback")
                .text_color(move || {
                    if matches!(self.feedback_phase(), Some(Phase::Failed(_))) {
                        theme().destructive
                    } else {
                        theme().muted_foreground
                    }
                })
            },
        )
    }

    pub(super) fn dialog(self) -> impl IntoElement {
        when(
            move || self.review.get().is_some(),
            move || {
                let cancel = move || self.review.set(None);
                dialog()
                    .test_id("connections-close-all-dialog")
                    .role(AccessibilityRole::AlertDialog)
                    .label(|| store::tr("modal_confirm_disconnect_all_title"))
                    .auto_focus(true)
                    .close_on_escape(true)
                    .close_on_backdrop_press(false)
                    .close_on_swipe(false)
                    .on_cancel(cancel)
                    .child(
                        view()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .p_4()
                            .bg(ui::modal_scrim)
                            .child(
                                view()
                                    .w_full()
                                    .max_w(px(440.))
                                    .flex_col()
                                    .gap_3()
                                    .p_4()
                                    .rounded(|| theme().radius)
                                    .bg(|| theme().card)
                                    .child(
                                        text(|| store::tr("modal_confirm_disconnect_all_title"))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(|| theme().foreground),
                                    )
                                    .child(
                                        text(|| store::tr("modal_confirm_disconnect_all_desc"))
                                            .text_color(|| theme().muted_foreground),
                                    )
                                    .child(
                                        view()
                                            .flex_row()
                                            .flex_wrap()
                                            .gap_2()
                                            // Native autofocus takes the first focusable control.
                                            .child(
                                                button()
                                                    .test_id("connections-close-all-cancel")
                                                    .on_press(cancel)
                                                    .px_3()
                                                    .py_2()
                                                    .rounded(|| theme().radius)
                                                    .bg(|| theme().sidebar_accent)
                                                    .focus_visible(|style| {
                                                        style
                                                            .ring(px(2.))
                                                            .ring_color(|| theme().ring)
                                                    })
                                                    .child(
                                                        text(|| store::tr("btn_cancel"))
                                                            .text_color(|| theme().foreground),
                                                    ),
                                            )
                                            .child(
                                                button()
                                                    .test_id("connections-close-all-confirm")
                                                    .disabled(move || {
                                                        self.review.with(|review| {
                                                            review.as_ref().is_none_or(|scope| {
                                                                self.reviewable_scope().as_ref()
                                                                    != Some(scope)
                                                            })
                                                        })
                                                    })
                                                    .on_press(move || self.confirm())
                                                    .px_3()
                                                    .py_2()
                                                    .rounded(|| theme().radius)
                                                    .focus_visible(|style| {
                                                        style
                                                            .ring(px(2.))
                                                            .ring_color(|| theme().ring)
                                                    })
                                                    .child(
                                                        text(|| {
                                                            store::tr(
                                                                "modal_confirm_disconnect_all_btn",
                                                            )
                                                        })
                                                        .text_color(|| theme().destructive),
                                                    ),
                                            ),
                                    ),
                            ),
                    )
            },
        )
    }
}
