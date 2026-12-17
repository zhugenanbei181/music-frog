//! Toggle only the owner's published layout. Keep a single press pending
//! through both the typed terminal and the subsequent read-model projection.

use super::fence::observed_preferences;
use super::layout_intent;
use crate::store;
use infiltrator_contract::command_output::CommandOutput;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::outbound::identity::SnapshotRevision;
use lurker_core_contract::outbound::preferences::OutboundLayout;
use lurker_core_contract::redact::redact_line;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

#[derive(Clone, PartialEq, Eq)]
struct Attempt {
    ticket: u64,
    scope: CoreScope,
    // The typed receipt may arrive while the surface still has an older
    // preference revision. Do not toggle that older value a second time.
    readback_revision: Option<SnapshotRevision>,
}

impl Attempt {
    fn blocks(&self, scope: &CoreScope, published_revision: SnapshotRevision) -> bool {
        self.scope == *scope
            && self
                .readback_revision
                .is_none_or(|applied| published_revision < applied)
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
struct State {
    next_ticket: u64,
    pending: Option<Attempt>,
    failure: Option<(CoreScope, SnapshotRevision, Failure)>,
}

fn current_scope() -> Option<CoreScope> {
    store::read(|snapshot| snapshot?.core.scope())
}

fn published() -> Option<(CoreScope, SnapshotRevision)> {
    store::read(|snapshot| {
        let preference = observed_preferences(snapshot?)?;
        Some((preference.scope().clone(), preference.revision()))
    })
}

fn start(state: Signal<State>) {
    let snapshot = store::snapshot();
    let Some(snapshot) = snapshot.as_ref() else {
        return;
    };
    let (Some(preferences), Some(intent)) =
        (observed_preferences(snapshot), layout_intent(snapshot))
    else {
        return;
    };
    let scope = preferences.scope().clone();
    let revision = preferences.revision();
    let mut ticket = None;
    // This is deliberately at the gesture, before dispatch can yield.
    state.update(|state| {
        if state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.blocks(&scope, revision))
            || state
                .failure
                .as_ref()
                .is_some_and(|(owner, failed_at, failure)| {
                    owner == &scope && *failed_at == revision && !failure.retryable
                })
        {
            return;
        }
        state.next_ticket = state.next_ticket.wrapping_add(1);
        ticket = Some(state.next_ticket);
        state.pending = Some(Attempt {
            ticket: state.next_ticket,
            scope: scope.clone(),
            readback_revision: None,
        });
        state.failure = None;
    });
    let Some(ticket) = ticket else {
        return;
    };
    let command = store::dispatch_local_output(scope.clone(), intent);
    Owner::detached().run(|| {
        spawn(async move {
            let result = command.await.and_then(|output| match output {
                CommandOutput::OutboundUiPreferencesApplied(receipt)
                    if receipt.scope() == &scope =>
                {
                    Ok(receipt.revision())
                }
                _ => Err(Failure::new(
                    ErrorCode::InvalidState,
                    "The layout receipt does not belong to the current Core",
                    true,
                )),
            });
            let same_owner = current_scope().as_ref() == Some(&scope);
            let mut read = false;
            state.update(|state| {
                let Some(pending) = state
                    .pending
                    .as_mut()
                    .filter(|pending| pending.ticket == ticket)
                else {
                    return;
                };
                if !same_owner {
                    state.pending = None;
                    return;
                }
                match result {
                    Ok(revision) => {
                        pending.readback_revision = Some(revision);
                        read = true;
                    }
                    Err(failure) => {
                        state.pending = None;
                        state.failure = Some((scope, revision, failure));
                    }
                }
            });
            if read {
                // A mirror read is not an optimistic write into the layout
                // model. The surface pump still owns the published value.
                let _ = store::refresh().await;
            }
        });
    });
}

enum Progress {
    Sending,
    AwaitingReadback,
}

fn progress(state: Signal<State>) -> Option<Progress> {
    let (scope, revision) = published()?;
    state.with(|state| {
        let pending = state
            .pending
            .as_ref()
            .filter(|pending| pending.blocks(&scope, revision))?;
        if pending.readback_revision.is_some() {
            Some(Progress::AwaitingReadback)
        } else {
            Some(Progress::Sending)
        }
    })
}

fn failure(state: Signal<State>) -> Option<Failure> {
    let (scope, revision) = published()?;
    state.with(|state| {
        state
            .failure
            .as_ref()
            .filter(|(owner, failed_at, _)| *owner == scope && *failed_at == revision)
            .map(|(_, _, failure)| failure.clone())
    })
}

pub(super) fn toggle(current_layout: Memo<Option<OutboundLayout>>) -> impl IntoElement {
    // Leaving the page while a write is pending does not rearm it.
    let state = global::<State>();
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            button()
                .test_id("proxies-layout-toggle")
                .selected(move || current_layout.get() == Some(OutboundLayout::Grid))
                .disabled(move || {
                    current_layout.get().is_none()
                        || failure(state).is_some_and(|failure| !failure.retryable)
                })
                .busy(move || progress(state).is_some())
                .on_press(move || start(state))
                .px_3()
                .py_1()
                .rounded(|| theme().radius)
                .bg(|| theme().sidebar_accent)
                .focus_visible(|style| style.ring(px(2.)).ring_color(|| theme().ring))
                .child(
                    text(move || {
                        if current_layout.get() == Some(OutboundLayout::Grid) {
                            store::tr("proxies_grid_view")
                        } else {
                            store::tr("proxies_compact_view")
                        }
                    })
                    .text_color(|| theme().foreground),
                ),
        )
        .child(when(
            move || progress(state).is_some() || failure(state).is_some(),
            move || {
                view().test_id("proxies-layout-feedback").child(
                    text(move || {
                        if let Some(failure) = failure(state) {
                            redact_line(&failure.message, &[])
                                .chars()
                                .take(240)
                                .collect()
                        } else {
                            match progress(state) {
                                Some(Progress::Sending) => {
                                    store::tr("runtime_action_sending").to_string()
                                }
                                Some(Progress::AwaitingReadback) => {
                                    store::tr("runtime_action_accepted").to_string()
                                }
                                None => String::new(),
                            }
                        }
                    })
                    .text_color(|| theme().muted_foreground),
                )
            },
        ))
}
