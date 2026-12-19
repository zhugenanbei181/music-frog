//! One manual sync gesture over the current owner's observation. An owner
//! receipt is not proof of a connection, a transfer count or a timestamp.

use super::ready_page;
use crate::store;
use crate::store::local;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::sync::SyncStatus;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::redact::redact_line;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

/// Identity of the *observed* account and Core scope. A terminal from an
/// older account isn't a failure the current account should retry.
#[derive(Clone, PartialEq, Eq)]
struct Account {
    scope: CoreScope,
    server: String,
    username: String,
}

#[derive(Clone, PartialEq, Eq)]
struct Observation {
    account: Account,
    status: SyncStatus,
    last_sync: Option<String>,
}

impl Observation {
    fn read(snapshot: Option<&SurfaceSnapshot>) -> Option<Self> {
        let snapshot = snapshot?;
        let page = ready_page(Some(snapshot))?;
        Some(Self {
            account: Account {
                scope: snapshot.core.scope()?,
                server: page.server_url.clone(),
                username: page.username.clone(),
            },
            status: page.status,
            last_sync: page.last_sync.clone(),
        })
    }

    fn admits_sync(&self) -> bool {
        !self.account.server.trim().is_empty()
            && matches!(
                self.status,
                SyncStatus::Configured | SyncStatus::Connected | SyncStatus::Error
            )
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Attempt {
    token: u64,
    observation: Observation,
}

#[derive(Clone, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Sending(Attempt),
    AwaitingReadback(Attempt),
    Failed(Attempt, Failure),
}

impl Phase {
    fn busy(&self) -> bool {
        matches!(self, Self::Sending(_) | Self::AwaitingReadback(_))
    }

    fn present(&self, live: Option<&Observation>) -> bool {
        let attempt = match self {
            Self::Idle => return false,
            Self::Sending(attempt) | Self::AwaitingReadback(attempt) | Self::Failed(attempt, _) => {
                attempt
            }
        };
        live.is_some_and(|live| live.account == attempt.observation.account)
    }

    fn can_retry(&self, live: Option<&Observation>) -> bool {
        self.present(live) && matches!(self, Self::Failed(_, failure) if failure.retryable)
    }

    fn permits(&self, live: &Observation) -> bool {
        live.admits_sync()
            && !self.busy()
            && (!self.present(Some(live)) || self.can_retry(Some(live)))
    }

    fn should_clear(&self, live: Option<&Observation>) -> bool {
        match self {
            Self::AwaitingReadback(attempt) => live.is_some_and(|live| {
                live.account != attempt.observation.account
                    || (live.last_sync.is_some() && live.last_sync != attempt.observation.last_sync)
            }),
            Self::Failed(_, _) => live.is_some_and(|live| !self.present(Some(live))),
            Self::Sending(_) | Self::Idle => false,
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
struct State {
    next: u64,
    phase: Phase,
}

#[derive(Clone, Copy)]
pub(super) struct ManualSync {
    state: Signal<State>,
    observed: Memo<Option<Observation>>,
}

impl ManualSync {
    pub(super) fn new() -> Self {
        // Leaving the page does not cancel an in-flight owner transfer, and
        // coming back must not make a second transfer possible.
        let state = global::<State>();
        let observed = computed(|| store::read(Observation::read));
        effect(move || {
            if observed
                .with(|live| state.with_untracked(|state| state.phase.should_clear(live.as_ref())))
            {
                state.update(|state| state.phase = Phase::Idle);
            }
        });
        Self { state, observed }
    }

    fn start(self) {
        // Do not authorize a stale enabled button or cache work across scope
        // changes. Acquire the latch before the request's first async poll.
        let Some(live) = store::read(Observation::read) else {
            return;
        };
        let mut request = None;
        self.state.update(|state| {
            if state.phase.permits(&live) {
                state.next = state.next.wrapping_add(1);
                let attempt = Attempt {
                    token: state.next,
                    observation: live,
                };
                state.phase = Phase::Sending(attempt.clone());
                request = Some(attempt);
            }
        });
        let Some(attempt) = request else {
            return;
        };
        let command = local::dispatch_local(
            attempt.observation.account.scope.clone(),
            CommandIntent::SyncNow,
        );
        let state = self.state;
        Owner::detached().run(|| {
            spawn(async move {
                let result = command.await;
                // A receipt is distinct from a fresh observation. Do not
                // mark the account connected or invent its last-sync time.
                let _ = store::refresh().await;
                let token = attempt.token;
                state.update(|state| {
                    if !matches!(&state.phase, Phase::Sending(current) if current.token == token) {
                        return;
                    }
                    let current = store::read(Observation::read);
                    if !state.phase.present(current.as_ref()) {
                        state.phase = Phase::Idle;
                        return;
                    }
                    state.phase = match result {
                        Ok(CommandResult::Completed { .. }) => Phase::Idle,
                        Ok(CommandResult::Accepted { .. }) => {
                            if Phase::AwaitingReadback(attempt.clone())
                                .should_clear(current.as_ref())
                            {
                                Phase::Idle
                            } else {
                                Phase::AwaitingReadback(attempt)
                            }
                        }
                        Ok(CommandResult::Rejected { failure, .. }) | Err(failure) => {
                            Phase::Failed(attempt, failure)
                        }
                        Ok(CommandResult::Produced { .. }) => Phase::Failed(
                            attempt,
                            Failure::new(
                                ErrorCode::InvalidState,
                                "the sync command returned an unrelated owner receipt",
                                false,
                            ),
                        ),
                    };
                });
            });
        });
    }

    pub(super) fn button(self) -> impl IntoElement {
        button()
            .test_id("sync-command")
            // A pending control stays mounted and focusable; start() refuses
            // additional gestures. A non-retryable failure is not an
            // invitation to retry; its notice can be dismissed locally.
            .busy(move || self.state.with(|state| state.phase.busy()))
            .disabled(move || {
                self.observed.with(|live| {
                    live.as_ref().is_none_or(|live| {
                        !live.admits_sync()
                            || self
                                .state
                                .with(|state| !state.phase.busy() && !state.phase.permits(live))
                    })
                })
            })
            .on_press(move || self.start())
            .px_3()
            .py_1()
            .rounded(|| theme().radius)
            .bg(|| theme().sidebar_accent)
            .focus_visible(|style| style.ring(px(2.)).ring_color(|| theme().ring))
            .child(
                text(move || {
                    self.observed.with(|live| {
                        self.state.with(|state| {
                            store::tr(if state.phase.can_retry(live.as_ref()) {
                                "common_retry"
                            } else {
                                "sync_now"
                            })
                        })
                    })
                })
                .text_color(|| theme().foreground),
            )
    }

    pub(super) fn feedback(self) -> impl IntoElement {
        let visible = move || {
            self.observed
                .with(|live| self.state.with(|s| s.phase.present(live.as_ref())))
        };
        let failed = move || self.state.with(|s| matches!(s.phase, Phase::Failed(..)));
        when(visible, move || {
            view()
                .test_id("sync-command-feedback")
                .flex_col()
                .gap_1()
                .child(
                    text(move || {
                        self.state.with(|s| match &s.phase {
                            Phase::Idle => String::new(),
                            Phase::Sending(_) => store::tr("runtime_action_sending"),
                            Phase::AwaitingReadback(_) => store::tr("runtime_action_accepted"),
                            Phase::Failed(..) => store::tr("sync_now_failed"),
                        })
                    })
                    .text_color(|| theme().foreground),
                )
                .child(
                    when(failed, move || {
                        view()
                            .flex_row()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                text(move || {
                                    self.state.with(|s| {
                                        if let Phase::Failed(_, failure) = &s.phase {
                                            redact_line(&failure.message, &[])
                                                .chars()
                                                .take(300)
                                                .collect()
                                        } else {
                                            String::new()
                                        }
                                    })
                                })
                                .text_color(|| theme().muted_foreground),
                            )
                            .child(
                                button()
                                    .test_id("sync-command-dismiss")
                                    .on_press(move || {
                                        self.state.update(|s| {
                                            if let Phase::Failed(..) = s.phase {
                                                s.phase = Phase::Idle;
                                            }
                                        });
                                    })
                                    .px_2()
                                    .py_1()
                                    .child(
                                        text(|| store::tr("common_close"))
                                            .text_color(|| theme().foreground),
                                    ),
                            )
                    })
                    .otherwise(view),
                )
        })
        .otherwise(view)
    }
}
