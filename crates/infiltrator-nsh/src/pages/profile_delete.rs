//! A destructive confirmation binds the original observed row and Core.
//! The page never substitutes the current row for that reviewed target.

use super::{Row, RowAction, delete_intent, operation_failure};
use crate::components::ui;
use crate::store;
use crate::store::local;
use infiltrator_contract::command::CommandResult;
use infiltrator_contract::design_resources::TextRole;
use infiltrator_contract::surface_snapshot::{ProfileSnapshot, SurfaceSnapshot};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageStatus;
use lurker_core_contract::profile_document_identity::ProfileWorkspaceIdentity;
use lurker_ui_presentation::copy::interpolate;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Target {
    id: String,
    name: String,
    scope: CoreScope,
    active: bool,
    observed_workspace: Option<ProfileWorkspaceIdentity>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Readback {
    Current,
    Missing,
    Unobserved,
    Retired,
}

impl Target {
    fn observe(row: &Row, snapshot: Option<&SurfaceSnapshot>) -> Option<Self> {
        let snapshot = snapshot?;
        let scope = published_scope(row, snapshot)?;
        let profile = find(snapshot, &row.profile_id)?;
        if profile.name != row.profile_name || profile.is_active != row.is_active {
            return None;
        }
        Some(Self {
            id: profile.id.clone(),
            name: profile.name.clone(),
            scope,
            active: profile.is_active,
            observed_workspace: profile.filter_source.as_ref().ok().cloned(),
        })
    }

    fn readback(&self, snapshot: Option<&SurfaceSnapshot>) -> Readback {
        let Some(snapshot) = snapshot else {
            return Readback::Retired;
        };
        if snapshot.core.scope().as_ref() != Some(&self.scope) {
            return Readback::Retired;
        }
        match snapshot.pages.profiles.status {
            PageStatus::Ready => match find(snapshot, &self.id) {
                None => Readback::Missing,
                Some(profile)
                    if profile.name == self.name
                        && profile.is_active == self.active
                        && self.observed_workspace.as_ref().is_none_or(|workspace| {
                            profile.filter_source.as_ref().ok() == Some(workspace)
                        }) =>
                {
                    Readback::Current
                }
                Some(_) => Readback::Retired,
            },
            PageStatus::Empty => Readback::Missing,
            _ => Readback::Unobserved,
        }
    }
}

// The catalog may display an Empty read with attached old data. A
// destructive affordance needs a current, explicitly Ready observation.
fn published_scope(row: &Row, snapshot: &SurfaceSnapshot) -> Option<CoreScope> {
    if snapshot.pages.profiles.status != PageStatus::Ready {
        return None;
    }
    let scope = snapshot.core.scope()?;
    (row.scope.as_ref() == Some(&scope)).then_some(scope)
}

fn find<'a>(snapshot: &'a SurfaceSnapshot, id: &str) -> Option<&'a ProfileSnapshot> {
    snapshot
        .pages
        .profiles
        .data
        .as_ref()?
        .profiles
        .iter()
        .find(|profile| profile.id == id)
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    Review,
    Sending,
    Waiting,
    Refused(Failure),
}

impl Phase {
    fn pending(&self) -> bool {
        matches!(self, Self::Sending | Self::Waiting)
    }

    fn may_submit(&self) -> bool {
        matches!(self, Self::Review) || matches!(self, Self::Refused(failure) if failure.retryable)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Confirmation {
    ticket: u64,
    target: Target,
    phase: Phase,
}

#[derive(Clone, Copy)]
pub(super) struct Delete {
    owner: Owner,
    selection: Signal<RowAction>,
    review: Signal<Option<Confirmation>>,
    sequence: Signal<u64>,
}

impl Delete {
    pub(super) fn new(selection: Signal<RowAction>) -> Self {
        let this = Self {
            owner: Owner::current(),
            selection,
            review: signal(None),
            sequence: signal(0),
        };
        effect(move || {
            let Some(review) = this.review.get() else {
                return;
            };
            let shown = this
                .selection
                .with(|selected| *selected == RowAction::Delete(review.target.id.clone()));
            let observed = store::read(|s| review.target.readback(s));
            if matches!(observed, Readback::Retired | Readback::Missing)
                || (!review.phase.pending() && (!shown || observed == Readback::Unobserved))
            {
                this.review.set(None);
                if shown {
                    this.selection.set(RowAction::Closed);
                }
            }
        });
        this
    }

    pub(super) fn trigger(self, row: ReadSignal<Row>) -> impl IntoElement {
        let id = format!(
            "profiles-delete-open-{}",
            row.with(|r| r.profile_id.clone())
        );
        review_button(
            id,
            "delete",
            move || {
                row.with(|r| {
                    store::read(|snapshot| snapshot.and_then(|s| published_scope(r, s)).is_none())
                })
            },
            move || self.open(&row.get()),
        )
    }

    fn open(self, row: &Row) {
        let Some(target) = store::read(|s| Target::observe(row, s)) else {
            return;
        };
        if let Some(old) = self.review.get_untracked()
            && old.phase.pending()
            && store::read(|s| {
                matches!(
                    old.target.readback(s),
                    Readback::Current | Readback::Unobserved
                )
            })
        {
            if old.target == target {
                self.selection.set(RowAction::Delete(target.id));
            }
            return;
        }
        let ticket = self.sequence.get_untracked().wrapping_add(1);
        self.sequence.set(ticket);
        self.selection.set(RowAction::Delete(target.id.clone()));
        self.review.set(Some(Confirmation {
            ticket,
            target,
            phase: Phase::Review,
        }));
    }

    fn matching(self, id: &str, ticket: u64) -> Option<Confirmation> {
        self.review.with(|review| {
            review
                .as_ref()
                .filter(|r| r.target.id == id && r.ticket == ticket)
                .cloned()
        })
    }

    fn submit(self, id: &str, ticket: u64) {
        if self.selection.get_untracked() != RowAction::Delete(id.to_owned()) {
            return;
        }
        let Some(mut review) = self.matching(id, ticket).filter(|review| {
            review.phase.may_submit()
                && store::read(|s| review.target.readback(s)) == Readback::Current
        }) else {
            return;
        };
        review.phase = Phase::Sending;
        let command = local::dispatch_local(review.target.scope.clone(), delete_intent(id));
        self.review.set(Some(review.clone()));
        self.owner.run(|| {
            spawn(async move {
                let result = command.await;
                let Some(current) = self.review.try_get().flatten() else {
                    return;
                };
                if current != review {
                    return;
                }
                review.phase = match result {
                    Ok(CommandResult::Completed { .. } | CommandResult::Accepted { .. }) => {
                        Phase::Waiting
                    }
                    Ok(CommandResult::Rejected { failure, .. }) | Err(failure) => {
                        Phase::Refused(failure)
                    }
                    Ok(CommandResult::Produced { .. }) => Phase::Refused(Failure::new(
                        ErrorCode::InvalidState,
                        "deletion returned an unrelated owner receipt",
                        false,
                    )),
                };
                self.review.set(Some(review));
                let _ = store::refresh().await;
            })
        });
    }

    pub(super) fn panel(self, id: String) -> impl IntoElement {
        let row = id.clone();
        each(
            move || {
                let selected = self.selection.get();
                self.review.with(|review| {
                    review
                        .as_ref()
                        .filter(|review| {
                            review.target.id == row && selected == RowAction::Delete(row.clone())
                        })
                        .map(|review| review.ticket)
                        .into_iter()
                        .collect::<Vec<_>>()
                })
            },
            |ticket: &u64| *ticket,
            move |ticket, _| self.form(id.clone(), ticket.get_untracked()),
        )
    }

    fn form(self, id: String, ticket: u64) -> impl IntoElement {
        let label_id = id.clone();
        let confirm_id = id.clone();
        let action_id = id.clone();
        let state_id = id.clone();
        let cancel_id = id.clone();
        let pending_id = id.clone();
        view()
            .flex_col()
            .gap_2()
            .child(
                text(move || {
                    self.matching(&label_id, ticket)
                        .map(|r| {
                            interpolate(
                                &store::tr("modal_confirm_del_profile_desc"),
                                &[("name", &r.target.name)],
                            )
                        })
                        .unwrap_or_default()
                })
                .text_color(|| theme().destructive),
            )
            .child(
                text(
                    move || match self.matching(&state_id, ticket).map(|r| r.phase) {
                        Some(Phase::Sending) => store::tr("profiles_delete_sending"),
                        Some(Phase::Waiting) => store::tr("profiles_delete_awaiting"),
                        Some(Phase::Refused(failure)) => interpolate(
                            &store::tr("profiles_delete_refused"),
                            &[("reason", &operation_failure(&failure))],
                        ),
                        _ => String::new(),
                    },
                )
                .test_id(&format!("profiles-delete-feedback-{id}"))
                .text_color(|| theme().foreground),
            )
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(review_button(
                        format!("profiles-delete-confirm-{id}"),
                        "profiles_delete_action",
                        move || {
                            self.matching(&confirm_id, ticket).is_none_or(|r| {
                                !r.phase.may_submit()
                                    || store::read(|s| r.target.readback(s)) != Readback::Current
                            })
                        },
                        move || self.submit(&action_id, ticket),
                    ))
                    .child(review_button(
                        format!("profiles-delete-cancel-{id}"),
                        "btn_cancel",
                        move || {
                            self.matching(&pending_id, ticket)
                                .is_none_or(|r| r.phase.pending())
                        },
                        move || {
                            if self
                                .matching(&cancel_id, ticket)
                                .is_some_and(|r| !r.phase.pending())
                                && self.selection.get_untracked()
                                    == RowAction::Delete(cancel_id.clone())
                            {
                                self.selection.set(RowAction::Closed);
                                self.review.set(None);
                            }
                        },
                    )),
            )
    }
}

fn review_button(
    id: String,
    label: &'static str,
    disabled: impl Fn() -> bool + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(&id)
        .disabled(disabled)
        .on_press(press)
        .px_2()
        .py(px(4.0))
        .rounded(|| theme().radius)
        .bg(|| theme().sidebar_accent)
        .child(
            text(move || store::tr(label))
                .text_size(ui::role_size(TextRole::Caption))
                .text_color(|| theme().foreground),
        )
}
