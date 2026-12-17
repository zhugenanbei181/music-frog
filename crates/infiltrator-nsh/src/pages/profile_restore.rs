//! A row's .bak is consumable. Keep one attempt per profile even when search
//! unmounts that row. Only a live inactive row can authorise a write, and only
//! its owner can report that the backup is no longer available.

use super::{Row, RowAction, operation_failure};
use crate::store::{self, NshHost};
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::surface_snapshot::{ProfileSnapshot, SurfaceSnapshot};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageStatus;
use lurker_core_contract::profile_document_identity::ProfileWorkspaceIdentity;
use lurker_core_ports::error::PortError;
use lurker_ui_presentation::copy::interpolate;
use nsh_base::{button, theme};
use nsh_core::prelude::*;
use std::collections::BTreeMap;
use std::sync::Weak;

#[derive(Clone)]
struct Target {
    host: Weak<dyn NshHost>,
    scope: CoreScope,
    id: String,
    name: String,
    // In-memory comparisons only. Never render or persist subscription URLs.
    source: String,
    workspace: Option<ProfileWorkspaceIdentity>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Observation {
    Available,
    Consumed,
    Unobserved,
    Retired,
}

fn ready_row<'a>(snapshot: &'a SurfaceSnapshot, id: &str) -> Option<&'a ProfileSnapshot> {
    let page = &snapshot.pages.profiles;
    if snapshot.core.failure.is_some() || page.status != PageStatus::Ready {
        return None;
    }
    page.data.as_ref()?.profiles.iter().find(|p| p.id == id)
}

impl Target {
    fn capture(row: &Row) -> Option<Self> {
        let (host, Some(scope)) = store::observed_host_scope()? else {
            return None;
        };
        if row.scope.as_ref() != Some(&scope) || !row.has_backup || row.is_active {
            return None;
        }
        store::read(|snapshot| {
            let p = ready_row(snapshot?, &row.profile_id)?;
            (p.has_backup && !p.is_active && p.name == row.profile_name).then(|| Self {
                host,
                scope,
                id: p.id.clone(),
                name: p.name.clone(),
                source: p.url.clone(),
                workspace: p.filter_source.as_ref().ok().cloned(),
            })
        })
    }

    fn observation(&self) -> Observation {
        if !store::observed_host_scope().is_some_and(|(host, scope)| {
            Weak::ptr_eq(&host, &self.host) && scope.as_ref() == Some(&self.scope)
        }) {
            return Observation::Retired;
        }
        store::read(|snapshot| {
            let Some(snapshot) = snapshot else {
                return Observation::Unobserved;
            };
            if snapshot.core.failure.is_some()
                || snapshot.pages.profiles.status != PageStatus::Ready
                || snapshot.pages.profiles.data.is_none()
            {
                return Observation::Unobserved;
            }
            let Some(p) = ready_row(snapshot, &self.id) else {
                return Observation::Retired;
            };
            if p.name != self.name || p.url != self.source || p.is_active {
                return Observation::Retired;
            }
            if !p.has_backup {
                // A legitimate restore can advance the document revision. No
                // backup fingerprint exists: report loss of availability, not
                // verification that particular bytes were installed.
                return Observation::Consumed;
            }
            if self
                .workspace
                .as_ref()
                .is_some_and(|old| p.filter_source.as_ref().ok() != Some(old))
            {
                return Observation::Retired;
            }
            Observation::Available
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Phase {
    Review,
    Sending,
    AwaitingCatalog,
    Refused(Failure),
    Unconfirmed,
}

impl Phase {
    fn may_submit(&self) -> bool {
        matches!(self, Self::Review) || matches!(self, Self::Refused(f) if f.retryable)
    }
    fn pending(&self) -> bool {
        matches!(
            self,
            Self::Sending | Self::AwaitingCatalog | Self::Unconfirmed
        )
    }
}

#[derive(Clone)]
struct Review {
    target: Target,
    ticket: u64,
    phase: Phase,
}

// The target is immutable for a ticket; only the operation phase can change.
impl PartialEq for Review {
    fn eq(&self, other: &Self) -> bool {
        self.ticket == other.ticket && self.phase == other.phase
    }
}
impl Eq for Review {}

#[derive(Clone, Copy)]
pub(super) struct Restore {
    owner: Owner,
    selection: Signal<RowAction>,
    sequence: Signal<u64>,
    reviews: Signal<BTreeMap<String, Review>>,
}

impl Restore {
    pub(super) fn new(selection: Signal<RowAction>) -> Self {
        let this = Self {
            owner: Owner::current(),
            selection,
            sequence: signal(0),
            reviews: signal(BTreeMap::new()),
        };
        effect(move || {
            let shown = this.selection.get();
            let expired = this.reviews.with(|reviews| {
                reviews
                    .iter()
                    .filter_map(|(id, review)| {
                        let selected =
                            matches!(&shown, RowAction::RestoreBackup(open) if open == id);
                        let stale = match review.target.observation() {
                            Observation::Retired | Observation::Consumed => true,
                            Observation::Unobserved => !review.phase.pending(),
                            Observation::Available => !selected && !review.phase.pending(),
                        };
                        stale.then(|| id.clone())
                    })
                    .collect::<Vec<_>>()
            });
            if !expired.is_empty() {
                this.reviews.update(|reviews| {
                    for id in &expired {
                        reviews.remove(id);
                    }
                });
                if matches!(&shown, RowAction::RestoreBackup(id) if expired.contains(id)) {
                    this.selection.set(RowAction::Closed);
                }
            }
        });
        this
    }

    pub(super) fn trigger(self, row: ReadSignal<Row>) -> impl IntoElement {
        when(
            move || row.with(|r| r.has_backup && !r.is_active),
            move || {
                let id = row.with(|r| format!("profiles-restore-open-{}", r.profile_id));
                control(
                    id,
                    "profiles_restore_backup",
                    move || row.with(|r| Target::capture(r).is_none()),
                    move || {
                        let Some(target) = row.with(Target::capture) else {
                            return;
                        };
                        let id = target.id.clone();
                        let existing = self.reviews.with_untracked(|items| {
                            items
                                .get(&id)
                                .is_some_and(|r| r.target.observation() == Observation::Available)
                        });
                        self.selection.set(RowAction::RestoreBackup(id.clone()));
                        if !existing {
                            let ticket = self
                                .sequence
                                .get_untracked()
                                .checked_add(1)
                                .expect("restore ticket exhausted");
                            self.sequence.set(ticket);
                            self.reviews.update(|items| {
                                items.insert(
                                    id.clone(),
                                    Review {
                                        target,
                                        ticket,
                                        phase: Phase::Review,
                                    },
                                );
                            });
                        }
                    },
                )
            },
        )
        .otherwise(view)
    }

    fn shown(self, id: &str, ticket: u64) -> Option<Review> {
        if !self
            .selection
            .try_get()
            .is_some_and(|s| matches!(s, RowAction::RestoreBackup(target) if target == id))
        {
            return None;
        }
        self.reviews
            .with(|items| items.get(id).filter(|r| r.ticket == ticket).cloned())
    }

    fn submit(self, id: &str, ticket: u64) {
        let Some(review) = self
            .shown(id, ticket)
            .filter(|r| r.phase.may_submit() && r.target.observation() == Observation::Available)
        else {
            return;
        };
        let command = store::dispatch_local_receipt(
            review.target.scope.clone(),
            CommandIntent::RestoreSubscriptionBackup {
                profile_id: id.to_owned(),
            },
        );
        self.reviews.update(|items| {
            if let Some(r) = items.get_mut(id) {
                r.phase = Phase::Sending;
            }
        });
        let id = id.to_owned();
        self.owner.run(|| {
            spawn(async move {
                let result = command.await;
                // A different opening (even with the same profile id or repeated
                // request id) cannot inherit this delayed terminal or error.
                let Some(reviews) = self.reviews.try_get() else {
                    return;
                };
                let Some(r) = reviews
                    .get(&id)
                    .filter(|r| r.ticket == ticket && matches!(r.phase, Phase::Sending))
                else {
                    return;
                };
                if matches!(
                    r.target.observation(),
                    Observation::Retired | Observation::Consumed
                ) {
                    return;
                }
                let phase = match result {
                    Ok(CommandResult::Completed { .. } | CommandResult::Accepted { .. }) => {
                        Phase::AwaitingCatalog
                    }
                    Ok(CommandResult::Rejected { failure, .. })
                    | Err(PortError::Rejected(failure)) => Phase::Refused(failure),
                    Ok(CommandResult::Produced { .. }) | Err(_) => Phase::Unconfirmed,
                };
                self.reviews.update(|items| {
                    if let Some(r) = items.get_mut(&id) {
                        r.phase = phase;
                    }
                });
                let _ = store::refresh().await;
            })
        });
    }

    pub(super) fn panel(self, id: String) -> impl IntoElement {
        let selected = id.clone();
        each(
            move || {
                self.reviews.with(|items| {
                    items
                        .get(&selected)
                        .filter(|_| {
                            self.selection.with(
                                |s| matches!(s, RowAction::RestoreBackup(id) if *id == selected),
                            )
                        })
                        .map(|r| r.ticket)
                        .into_iter()
                        .collect::<Vec<_>>()
                })
            },
            |ticket: &u64| *ticket,
            move |ticket, _| self.form(id.clone(), ticket.get_untracked()),
        )
    }

    fn form(self, id: String, ticket: u64) -> impl IntoElement {
        let label = id.clone();
        let state = id.clone();
        let submit = id.clone();
        let can_submit = id.clone();
        let can_cancel = id.clone();
        let cancel = id.clone();
        let recheck = id.clone();
        view()
            .flex_col()
            .gap_2()
            .child(
                text(move || {
                    self.shown(&label, ticket)
                        .map(|r| {
                            interpolate(
                                &store::tr("profiles_backup_review"),
                                &[("name", &r.target.name)],
                            )
                        })
                        .unwrap_or_default()
                })
                .text_color(|| theme().foreground),
            )
            .child(
                text(move || {
                    self.shown(&state, ticket)
                        .map(|r| match r.phase {
                            Phase::Review => String::new(),
                            Phase::Sending => store::tr("profiles_backup_sending"),
                            Phase::AwaitingCatalog => store::tr("profiles_backup_awaiting"),
                            Phase::Refused(f) => interpolate(
                                &store::tr("profiles_backup_refused"),
                                &[("reason", &operation_failure(&f))],
                            ),
                            Phase::Unconfirmed => store::tr("profiles_backup_unconfirmed"),
                        })
                        .unwrap_or_default()
                })
                .text_color(|| theme().foreground),
            )
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(control(
                        format!("profiles-restore-confirm-{id}"),
                        "editor_restore_confirm",
                        move || {
                            self.shown(&can_submit, ticket).is_none_or(|r| {
                                !r.phase.may_submit()
                                    || r.target.observation() != Observation::Available
                            })
                        },
                        move || self.submit(&submit, ticket),
                    ))
                    .child(control(
                        format!("profiles-restore-cancel-{id}"),
                        "btn_cancel",
                        move || {
                            self.shown(&can_cancel, ticket)
                                .is_none_or(|r| r.phase.pending())
                        },
                        move || {
                            if self
                                .shown(&cancel, ticket)
                                .is_some_and(|r| !r.phase.pending())
                            {
                                self.selection.set(RowAction::Closed);
                            }
                        },
                    ))
                    .child(
                        when(
                            move || {
                                self.shown(&recheck, ticket).is_some_and(|r| {
                                    matches!(r.phase, Phase::AwaitingCatalog | Phase::Unconfirmed)
                                })
                            },
                            move || {
                                super::action("profiles_refresh_read_again", || {
                                    spawn(async {
                                        let _ = store::refresh().await;
                                    });
                                })
                            },
                        )
                        .otherwise(view),
                    ),
            )
    }
}

fn control(
    id: String,
    label: &'static str,
    disabled: impl Fn() -> bool + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(&id)
        .disabled(disabled)
        .on_press(press)
        .px_3()
        .py_2()
        .rounded(|| theme().radius)
        .bg(|| theme().sidebar_accent)
        .child(text(move || store::tr(label)).text_color(|| theme().foreground))
}
