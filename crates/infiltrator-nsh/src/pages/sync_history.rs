//! Local snapshot history reload. A terminal is not the published inventory.

use super::ready_page;
use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::snapshot_history::SNAPSHOT_DEFAULT_KEEP;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageStatus;
use lurker_core_contract::redact::redact_line;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

#[derive(Clone, PartialEq, Eq)]
struct Binding {
    scope: CoreScope,
    profile: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
struct Observation {
    binding: Binding,
    status: PageStatus,
}

impl Observation {
    fn read(snapshot: Option<&SurfaceSnapshot>) -> Option<Self> {
        let snapshot = snapshot?;
        let page = ready_page(Some(snapshot))?;
        Some(Self {
            binding: Binding {
                scope: snapshot.core.scope()?,
                profile: snapshot
                    .shell_readout
                    .profile
                    .current_value()
                    .map(|profile| profile.id.clone()),
            },
            status: page.history_status.clone(),
        })
    }

    fn can_load(&self) -> bool {
        match &self.status {
            PageStatus::Unavailable { .. } => false,
            PageStatus::Failed { failure } => failure.retryable,
            _ => true,
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
struct Reloads {
    pending: Vec<Binding>,
    failure: Option<(Binding, Failure)>,
}

impl Reloads {
    fn error(&self, binding: &Binding) -> Option<&Failure> {
        self.failure
            .as_ref()
            .filter(|(source, _)| source == binding)
            .map(|(_, failure)| failure)
    }
}

#[derive(Clone, Copy)]
pub(super) struct HistoryReload {
    observed: Memo<Option<Observation>>,
    state: Signal<Reloads>,
}

impl HistoryReload {
    pub(super) fn new() -> Self {
        Self {
            // Navigating away and back must not permit a second local read
            // for the same rendered binding while the first is still pending.
            state: global::<Reloads>(),
            observed: computed(|| store::read(Observation::read)),
        }
    }

    fn can_load(self) -> bool {
        self.observed.with(|observed| {
            observed.as_ref().is_some_and(|live| {
                live.can_load()
                    && self.state.with(|state| {
                        state
                            .error(&live.binding)
                            .is_none_or(|error| error.retryable)
                    })
            })
        })
    }

    fn busy(self) -> bool {
        self.observed.with(|live| {
            live.as_ref().is_some_and(|live| {
                self.state
                    .with(|state| state.pending.contains(&live.binding))
            })
        })
    }

    fn error(self) -> Option<Failure> {
        self.observed.with(|live| {
            self.state
                .with(|state| state.error(&live.as_ref()?.binding).cloned())
        })
    }

    pub(super) fn allows_actions(self) -> bool {
        self.observed.with(|live| {
            live.as_ref().is_some_and(|live| {
                live.status == PageStatus::Ready
                    && self.state.with(|state| {
                        !state.pending.contains(&live.binding)
                            && state.error(&live.binding).is_none()
                    })
            })
        })
    }

    fn load(self) {
        let Some(live) = store::read(Observation::read).filter(Observation::can_load) else {
            return;
        };
        let binding = live.binding;
        let mut started = false;
        self.state.update(|state| {
            if state.pending.contains(&binding)
                || state.error(&binding).is_some_and(|error| !error.retryable)
            {
                return;
            }
            state.pending.push(binding.clone());
            if state.error(&binding).is_some() {
                state.failure = None;
            }
            started = true;
        });
        if !started {
            return;
        }
        let command = store::dispatch_local_output(
            binding.scope.clone(),
            CommandIntent::LoadSnapshotHistory {
                profile: binding.profile.clone(),
                keep: SNAPSHOT_DEFAULT_KEEP,
            },
        );
        let state = self.state;
        Owner::detached().run(|| {
            spawn(async move {
                let still_current =
                    || store::read(Observation::read).is_some_and(|live| live.binding == binding);
                let mut result = command.await.map(|_| ());
                if result.is_ok() && still_current() {
                    // Only the owner projection supplies the history rows.
                    result = store::refresh().await.map_err(Failure::from);
                }
                state.update(|state| {
                    state.pending.retain(|pending| pending != &binding);
                    if still_current()
                        && let Err(failure) = result
                    {
                        state.failure = Some((binding.clone(), failure));
                    }
                });
            });
        });
    }

    pub(super) fn controls(self) -> impl IntoElement {
        view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                button()
                    .test_id("sync-history-reload")
                    .busy(move || self.busy())
                    .disabled(move || !self.can_load())
                    .on_press(move || self.load())
                    .px_3()
                    .py_1()
                    .rounded(|| theme().radius)
                    .bg(|| theme().sidebar_accent)
                    .focus_visible(|style| style.ring(px(2.)).ring_color(|| theme().ring))
                    .child(
                        text(move || {
                            store::tr(if self.busy() {
                                "page_controls_loading"
                            } else if self.error().is_some_and(|failure| failure.retryable) {
                                "common_retry"
                            } else {
                                "editor_history_refresh"
                            })
                        })
                        .text_color(|| theme().foreground),
                    ),
            )
            .child(when(
                move || self.error().is_some(),
                move || {
                    view().test_id("sync-history-feedback").child(
                        text(move || {
                            self.error().map_or_else(String::new, |failure| {
                                redact_line(&failure.message, &[])
                                    .chars()
                                    .take(240)
                                    .collect()
                            })
                        })
                        .text_color(|| theme().muted_foreground),
                    )
                },
            ))
    }
}
