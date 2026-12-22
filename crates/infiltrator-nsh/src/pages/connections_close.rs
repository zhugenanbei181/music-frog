//! Single-connection command state. A close receipt cannot remove a row:
//! only a matching owner's observed live list can do that.

use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::connection::ConnectionId;
use infiltrator_contract::core_capabilities::{
    CapabilityAccess, ConnectionOperation, CoreOperation,
};
use infiltrator_contract::shared_copy::SharedCopyKey;
use infiltrator_contract::surface_snapshot::{ConnectionSnapshot, SurfaceSnapshot};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageStatus;
use lurker_core_contract::redact::redact_line;
use nsh_base::{button, theme};
use nsh_core::prelude::*;
use std::collections::HashMap;

use super::FeedPhase;
use crate::components::ui_widgets;
use crate::store;
use crate::store::local;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CloseTarget {
    scope: CoreScope,
    id: ConnectionId,
    start: String,
}

impl CloseTarget {
    pub(super) fn rendered(scope: &CoreScope, row: &ConnectionSnapshot) -> Option<Self> {
        if row.start.trim().is_empty() {
            return None;
        }
        Some(Self {
            scope: scope.clone(),
            id: ConnectionId::new(scope.identity.engine.clone(), &row.id).ok()?,
            start: row.start.clone(),
        })
    }

    fn matches_row(&self, row: &ConnectionSnapshot) -> bool {
        self.id.value() == row.id && self.start == row.start
    }

    pub(super) fn admitted(&self, snapshot: &SurfaceSnapshot) -> bool {
        if !can_close(snapshot) || snapshot.core.scope().as_ref() != Some(&self.scope) {
            return false;
        }
        let Some(rows) = observed_rows(snapshot) else {
            return false;
        };
        // The shared command accepts only an ID. If a malformed observation
        // repeats it, even one instance with the expected start is ambiguous.
        let mut matches = rows.iter().filter(|row| row.id == self.id.value());
        matches.next().is_some_and(|row| self.matches_row(row)) && matches.next().is_none()
    }

    pub(super) fn intent(&self) -> CommandIntent {
        CommandIntent::CloseConnection {
            id: self.id.value().to_owned(),
        }
    }
}

pub(super) fn can_close(snapshot: &SurfaceSnapshot) -> bool {
    matches!(
        snapshot.core.lifecycle,
        CoreLifecycle::Ready | CoreLifecycle::Running
    ) && matches!(snapshot.pages.connections.status, PageStatus::Ready)
        && store::capability(
            snapshot,
            CoreOperation::Connection(ConnectionOperation::Close),
        ) == Some(CapabilityAccess::Supported)
}

pub(super) fn observed_rows(snapshot: &SurfaceSnapshot) -> Option<&[ConnectionSnapshot]> {
    let page = &snapshot.pages.connections;
    if !matches!(page.status, PageStatus::Ready | PageStatus::Empty) {
        return None;
    }
    Some(page.data.as_ref()?.connections.as_slice())
}

pub(super) fn same_activation(left: &CoreScope, right: &CoreScope) -> bool {
    left.identity.same_instance(&right.identity)
        && left.generation == right.generation
        && left.session_token == right.session_token
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    Sending,
    AwaitingReadback,
    Failed(Failure),
}

impl Phase {
    pub(super) fn blocks(&self) -> bool {
        match self {
            Self::Sending | Self::AwaitingReadback => true,
            Self::Failed(failure) => !failure.retryable,
        }
    }

    pub(super) fn message(&self) -> String {
        match self {
            Self::Sending => store::tr("runtime_action_sending"),
            Self::AwaitingReadback => store::tr("runtime_action_accepted"),
            Self::Failed(failure) if failure.message.trim().is_empty() => {
                store::tr("failure_invalid_state")
            }
            Self::Failed(failure) => redact_line(&failure.message, &[])
                .chars()
                .take(300)
                .collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Attempt {
    target: CloseTarget,
    token: u64,
    phase: Phase,
}

impl Attempt {
    fn blocks_target(&self, target: &CloseTarget) -> bool {
        same_activation(&self.target.scope, &target.scope)
            && (self.phase == Phase::Sending
                || (self.target.start == target.start && self.phase.blocks()))
    }

    fn retain(&self, scope: Option<&CoreScope>, rows: Option<&[ConnectionSnapshot]>) -> bool {
        scope.is_some_and(|scope| same_activation(&self.target.scope, scope))
            // A read can race the actual submission. Do not start another
            // operation on this ID until the first owner request returns.
            && (self.phase == Phase::Sending
                || rows.is_none_or(|rows| rows.iter().any(|row| self.target.matches_row(row))))
    }
}

/// Owned by the page, so a live refresh, sort or search cannot re-arm a row
/// while an outstanding operation still belongs to that connection.
#[derive(Clone, Copy)]
pub(super) struct CloseActions {
    owner: Owner,
    feed: Signal<FeedPhase>,
    paused: Memo<bool>,
    available: Memo<bool>,
    sequence: Signal<u64>,
    attempts: Signal<HashMap<ConnectionId, Attempt>>,
}

impl CloseActions {
    pub(super) fn new(feed: Signal<FeedPhase>, paused: Memo<bool>) -> Self {
        let actions = Self {
            owner: Owner::current(),
            feed,
            paused,
            available: computed(|| store::read(|snapshot| snapshot.is_some_and(can_close))),
            sequence: signal(0),
            attempts: signal(HashMap::new()),
        };
        effect(move || {
            store::read(|snapshot| actions.reconcile(snapshot));
        });
        actions
    }

    pub(super) fn paused(self) -> bool {
        self.paused.get()
    }

    fn reconcile(self, snapshot: Option<&SurfaceSnapshot>) {
        let scope = snapshot.and_then(|snapshot| snapshot.core.scope());
        let rows = snapshot.and_then(observed_rows);
        if self.attempts.with_untracked(|attempts| {
            attempts
                .values()
                .any(|attempt| !attempt.retain(scope.as_ref(), rows))
        }) {
            self.attempts.update(|attempts| {
                attempts.retain(|_, attempt| attempt.retain(scope.as_ref(), rows));
            });
        }
    }

    fn eligible(self, target: &CloseTarget) -> bool {
        !self.feed.with_untracked(FeedPhase::is_paused)
            && store::read(|snapshot| snapshot.is_some_and(|snapshot| target.admitted(snapshot)))
    }

    fn launch(self, target: CloseTarget) {
        if !self.eligible(&target)
            || self.attempts.with_untracked(|attempts| {
                attempts
                    .get(&target.id)
                    .is_some_and(|attempt| attempt.blocks_target(&target))
            })
        {
            return;
        }

        let token = self.sequence.get_untracked().wrapping_add(1);
        self.sequence.set(token);
        self.attempts.update(|attempts| {
            attempts.insert(
                target.id.clone(),
                Attempt {
                    target: target.clone(),
                    token,
                    phase: Phase::Sending,
                },
            );
        });
        let command = local::dispatch_local(target.scope.clone(), target.intent());
        self.owner.run(|| {
            spawn(async move {
                // Recheck the last published row after scheduling, before
                // polling the owner command. This never retargets its scope.
                if !self.eligible(&target) {
                    self.settle(&target.id, token, None);
                    return;
                }
                let phase = match command.await {
                    Ok(CommandResult::Completed { .. } | CommandResult::Accepted { .. }) => {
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
                if self.settle(&target.id, token, Some(phase)) {
                    let _ = store::refresh().await;
                }
            });
        });
    }

    fn settle(self, id: &ConnectionId, token: u64, phase: Option<Phase>) -> bool {
        if !self.attempts.try_get().is_some_and(|attempts| {
            attempts
                .get(id)
                .is_some_and(|attempt| attempt.token == token)
        }) {
            return false;
        }
        self.attempts.update(|attempts| match phase {
            Some(phase) => {
                attempts
                    .get_mut(id)
                    .expect("same attempt on the UI thread")
                    .phase = phase
            }
            None => {
                attempts.remove(id);
            }
        });
        store::read(|snapshot| self.reconcile(snapshot));
        true
    }

    pub(super) fn control(self, row_id: String, target: Option<CloseTarget>) -> impl IntoElement {
        when(
            move || !self.paused(),
            move || {
                let rendered = target.clone();
                let scoped = rendered.is_some();
                let state = computed(move || {
                    let Some(target) = rendered.as_ref() else {
                        return (false, None);
                    };
                    self.attempts.with(|attempts| {
                        let Some(attempt) = attempts.get(&target.id) else {
                            return (false, None);
                        };
                        let feedback = (same_activation(&attempt.target.scope, &target.scope)
                            && attempt.target.start == target.start)
                            .then(|| attempt.phase.clone());
                        (attempt.blocks_target(target), feedback)
                    })
                });
                let allowed = move || scoped && self.available.get();
                let clicked = target.clone();
                let feedback_id = format!("connections-close-feedback-{row_id}");
                // Long feedback must not turn Retry into a control under the scrollbar.
                view()
                    .flex_col()
                    .items_start()
                    .min_w(px(0.))
                    .max_w(relative(1.0))
                    .gap_1()
                    .child(
                        button()
                            .test_id(&format!("connections-disconnect-{row_id}"))
                            .max_w(relative(1.0))
                            .disabled(move || !allowed() || state.with(|state| state.0))
                            .on_press(move || {
                                if let Some(target) = clicked.clone() {
                                    self.launch(target);
                                }
                            })
                            .px_3()
                            .py_1()
                            .rounded(move || theme().radius)
                            .bg(move || theme().sidebar_accent)
                            .border_1()
                            .border_color(move || theme().border)
                            .child(ui_widgets::action_label(
                                IconSemantic::Plug,
                                TextRole::Body,
                                || theme().foreground,
                                move || {
                                    store::tr(if !allowed() {
                                        "common_unavailable"
                                    } else if state.with(|state| matches!(&state.1, Some(Phase::Failed(error)) if error.retryable)) {
                                        SharedCopyKey::CommonRetry.key()
                                    } else {
                                        "connections_disconnect_action"
                                    })
                                },
                            )),
                    )
                    .child(
                        when(
                            move || state.with(|state| state.1.is_some()),
                            move || {
                                text(move || state.with(|state| state.1.as_ref().map_or_else(String::new, Phase::message)))
                                    .test_id(&feedback_id)
                                    .min_w(px(0.))
                                    .max_w(relative(1.0))
                                    .text_color(move || {
                                        if state.with(|state| matches!(&state.1, Some(Phase::Failed(_)))) {
                                            theme().destructive
                                        } else {
                                            theme().muted_foreground
                                        }
                                    })
                            },
                        ),
                    )
            },
        )
    }
}
