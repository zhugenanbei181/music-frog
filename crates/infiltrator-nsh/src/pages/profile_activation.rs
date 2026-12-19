//! One switch in flight per Profiles page, even if search unmounts the
//! initiating row. The selected badge always reads the owner, not this
//! transient status or a command acknowledgment.
use super::{catalog, operation_failure};
use crate::store;
use crate::store::local;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::CoreScope;
use lurker_ui_presentation::copy::interpolate;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Attempt {
    token: u64,
    id: String,
    name: String,
    scope: CoreScope,
}

impl Attempt {
    fn owner_matches(&self, live: Option<&CoreScope>) -> bool {
        // SwitchProfile may reload/restart the same instance. Mirror the
        // shared SameInstanceMayAdvance terminal fence, not a different
        // session reusing a profile ID or an earlier observed generation.
        live.is_some_and(|live| {
            live == &self.scope
                || (live.identity.engine == self.scope.identity.engine
                    && live.identity.instance == self.scope.identity.instance
                    && live.generation > self.scope.generation)
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Submitting(Attempt),
    AwaitingReadback(Attempt),
    Refused(Attempt, Failure),
    Retired,
}

impl Phase {
    fn attempt(&self) -> Option<&Attempt> {
        match self {
            Self::Submitting(attempt)
            | Self::AwaitingReadback(attempt)
            | Self::Refused(attempt, _) => Some(attempt),
            Self::Idle | Self::Retired => None,
        }
    }

    fn blocks(&self, id: &str) -> bool {
        match self {
            Self::Submitting(_) => true,
            Self::AwaitingReadback(attempt) => attempt.id == id,
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Observation {
    scope: Option<CoreScope>,
    current_id: Option<String>,
}

fn observation() -> Observation {
    store::read(|snapshot| Observation {
        scope: snapshot.and_then(|s| s.core.scope()),
        current_id: snapshot
            .and_then(catalog::observed)
            .and_then(|page| page.profiles.iter().find(|profile| profile.is_active))
            .map(|profile| profile.id.clone()),
    })
}

#[derive(Clone, Copy)]
pub(super) struct Activation {
    owner: Owner,
    seq: Signal<u64>,
    phase: Signal<Phase>,
}

impl Activation {
    pub(super) fn new() -> Self {
        let phase = signal(Phase::Idle);
        let owner = Owner::current();
        let readback = computed(observation);
        effect(move || {
            let live = readback.get();
            let next = phase.with(|status| {
                let attempt = status.attempt()?;
                if !attempt.owner_matches(live.scope.as_ref()) {
                    Some(Phase::Retired)
                } else if !matches!(status, Phase::Submitting(_))
                    && live.current_id.as_deref() == Some(attempt.id.as_str())
                {
                    Some(Phase::Idle)
                } else {
                    None
                }
            });
            if let Some(next) = next {
                phase.set(next);
            }
        });
        Self {
            owner,
            seq: signal(0),
            phase,
        }
    }

    pub(super) fn blocked(self, id: &str) -> bool {
        self.phase.with(|status| status.blocks(id))
    }

    pub(super) fn request(self, id: &str, shown_scope: Option<&CoreScope>) {
        if self.phase.with_untracked(|status| status.blocks(id)) {
            return;
        }
        let token = self.seq.get_untracked().wrapping_add(1);
        let attempt = store::read(|snapshot| {
            let snapshot = snapshot?;
            let scope = snapshot.core.scope()?;
            if shown_scope != Some(&scope) {
                return None;
            }
            let profile = catalog::observed(snapshot)?
                .profiles
                .iter()
                .find(|p| p.id == id && !p.is_active)?;
            Some(Attempt {
                token,
                id: profile.id.clone(),
                name: profile.name.clone(),
                scope,
            })
        });
        let Some(attempt) = attempt else {
            return;
        };
        self.seq.set(token);
        let pending = Phase::Submitting(attempt.clone());
        self.phase.set(pending.clone());
        let command = local::dispatch_local(
            attempt.scope.clone(),
            CommandIntent::SwitchProfile {
                profile_id: attempt.id.clone(),
            },
        );
        self.owner.run(|| {
            spawn(async move {
                let result = command.await;
                if self.phase.try_get().as_ref() != Some(&pending) {
                    return;
                }
                let readback = observation();
                let next = if !attempt.owner_matches(readback.scope.as_ref()) {
                    Phase::Retired
                } else {
                    match result {
                        Err(failure) => Phase::Refused(attempt, failure),
                        Ok(CommandResult::Rejected { failure, .. }) => {
                            Phase::Refused(attempt, failure)
                        }
                        Ok(_) if readback.current_id.as_deref() == Some(attempt.id.as_str()) => {
                            Phase::Idle
                        }
                        Ok(_) => Phase::AwaitingReadback(attempt),
                    }
                };
                self.phase.set(next);
                // The command terminal is not the current-profile observation.
                // Reconcile against the owner's fresh snapshot when it arrives.
                let _ = store::refresh().await;
            })
        });
    }

    pub(super) fn status(self) -> impl IntoElement {
        when(
            move || self.phase.with(|status| *status != Phase::Idle),
            move || {
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        text(move || self.phase.with(caption))
                            .test_id("profiles-switch-status")
                            .text_color(move || {
                                if self
                                    .phase
                                    .with(|status| matches!(status, Phase::Refused(..)))
                                {
                                    theme().destructive
                                } else {
                                    theme().foreground
                                }
                            }),
                    )
                    .child(
                        when(
                            move || self.retry_target().is_some(),
                            move || {
                                status_button("profiles-switch-retry", "common_retry", move || {
                                    if let Some((id, scope)) = self.retry_target() {
                                        self.request(&id, Some(&scope));
                                    }
                                })
                            },
                        )
                        .otherwise(view),
                    )
                    .child(
                        when(
                            move || {
                                self.phase
                                    .with(|status| !matches!(status, Phase::Submitting(_)))
                            },
                            move || {
                                status_button(
                                    "profiles-switch-dismiss",
                                    "common_close",
                                    move || {
                                        if self.phase.with_untracked(|status| {
                                            !matches!(status, Phase::Submitting(_))
                                        }) {
                                            self.phase.set(Phase::Idle);
                                        }
                                    },
                                )
                            },
                        )
                        .otherwise(view),
                    )
            },
        )
        .otherwise(view)
    }

    fn retry_target(self) -> Option<(String, CoreScope)> {
        let (attempt, retry) = self.phase.with(|status| match status {
            Phase::Refused(attempt, failure) => (Some(attempt.clone()), failure.retryable),
            _ => (None, false),
        });
        let attempt = attempt.filter(|_| retry)?;
        store::read(|snapshot| {
            let snapshot = snapshot?;
            let scope = snapshot.core.scope()?;
            if !attempt.owner_matches(Some(&scope))
                || !catalog::observed(snapshot)?
                    .profiles
                    .iter()
                    .any(|profile| profile.id == attempt.id && !profile.is_active)
            {
                return None;
            }
            Some((attempt.id, scope))
        })
    }
}

fn caption(phase: &Phase) -> String {
    match phase {
        Phase::Idle => String::new(),
        Phase::Submitting(attempt) => interpolate(
            &store::tr("profiles_switch_pending"),
            &[("name", &attempt.name)],
        ),
        Phase::AwaitingReadback(attempt) => interpolate(
            &store::tr("profiles_switch_waiting_readback"),
            &[("name", &attempt.name)],
        ),
        Phase::Refused(attempt, failure) => interpolate(
            &store::tr("profiles_switch_failed"),
            &[
                ("name", &attempt.name),
                ("reason", &operation_failure(failure)),
            ],
        ),
        Phase::Retired => store::tr("profiles_switch_owner_changed"),
    }
}

fn status_button(id: &str, label: &'static str, press: impl Fn() + 'static) -> impl IntoElement {
    button()
        .test_id(id)
        .on_press(press)
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .px_3()
        .py_2()
        .child(text(move || store::tr(label)).text_color(move || theme().foreground))
}
