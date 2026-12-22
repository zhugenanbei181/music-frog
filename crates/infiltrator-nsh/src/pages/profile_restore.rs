//! A retaining file store writes the restored document without deleting its .bak.
//! Bind a typed outcome and a fresh catalog observation to one reviewed attempt.

use super::{Row, RowAction, operation_failure};
use crate::components::ui;
use crate::store::local;
use crate::store::{self, NshHost};
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::{CommandOutput, SubscriptionBackupRestoreOutcome};
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::surface_snapshot::{ProfileSnapshot, SurfaceSnapshot};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::{PageStatus, SurfaceOrigin};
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
    Revised,
    NoBackup,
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
        if !self.current() {
            return Observation::Retired;
        }
        store::read(|snapshot| snapshot.map_or(Observation::Unobserved, |s| self.classify(s)))
    }

    fn current(&self) -> bool {
        store::observed_host_scope().is_some_and(|(host, scope)| {
            Weak::ptr_eq(&host, &self.host) && scope.as_ref() == Some(&self.scope)
        })
    }

    fn classify(&self, snapshot: &SurfaceSnapshot) -> Observation {
        if snapshot.surface != crate::SURFACE
            || snapshot.origin != SurfaceOrigin::Live
            || snapshot.core.scope().as_ref() != Some(&self.scope)
        {
            return Observation::Retired;
        }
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
        // Restoring may legitimately advance the document/sidecar revision.
        // A different source is not the reviewed profile workspace, though.
        if let Some(before) = &self.workspace {
            let Ok(after) = &p.filter_source else {
                return Observation::Unobserved;
            };
            if after.document.profile_id != before.document.profile_id
                || after.document.engine_id != before.document.engine_id
                || after.document.source != before.document.source
            {
                return Observation::Retired;
            }
            if p.has_backup && after != before {
                return Observation::Revised;
            }
        }
        if p.has_backup {
            Observation::Available
        } else {
            Observation::NoBackup
        }
    }

    // A failed poll leaves the old Ready snapshot cached. Read the actual
    // captured host again after its typed receipt; a cache hit is not proof.
    async fn fresh_catalog(&self) -> bool {
        if !self.current() {
            return false;
        }
        let Some(host) = self.host.upgrade() else {
            return false;
        };
        let Ok(fresh) = host.read_snapshot().await else {
            return false;
        };
        self.current()
            && matches!(
                self.classify(&fresh),
                Observation::Available | Observation::Revised | Observation::NoBackup
            )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ResultKind {
    Restored,
    NoBackup,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Receipt {
    request: RequestId,
    result: ResultKind,
}

#[derive(Clone, PartialEq, Eq)]
enum Phase {
    Review,
    Sending,
    Reading(Receipt),
    NeedsRead(Receipt),
    Settled(ResultKind),
    Refused(Failure),
    Unconfirmed,
}

impl Phase {
    fn may_submit(&self) -> bool {
        matches!(self, Self::Review) || matches!(self, Self::Refused(f) if f.retryable)
    }
    fn unresolved(&self) -> bool {
        matches!(
            self,
            Self::Sending | Self::Reading(_) | Self::NeedsRead(_) | Self::Unconfirmed
        )
    }
    fn can_close(&self) -> bool {
        !matches!(self, Self::Sending | Self::Reading(_))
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
                        let fact = review.target.observation();
                        let stale = fact == Observation::Retired
                            || match review.phase {
                                Phase::Review | Phase::Refused(_) => {
                                    !selected || fact != Observation::Available
                                }
                                Phase::Settled(_) => !selected,
                                _ => false,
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
                            items.get(&id).is_some_and(|r| {
                                r.target.observation() != Observation::Retired
                                    && (r.phase.unresolved()
                                        || !matches!(r.phase, Phase::Settled(_))
                                            && r.target.observation() == Observation::Available)
                            })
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
        let intent = CommandIntent::RestoreSubscriptionBackupWithReceipt {
            profile_id: id.to_owned(),
        };
        let command = local::dispatch_local_receipt(review.target.scope.clone(), intent.clone());
        self.update(id, ticket, Phase::Sending);
        let id = id.to_owned();
        self.owner.run(|| {
            spawn(async move {
                let result = command.await;
                let Some(active) = self.review(&id, ticket).filter(|r| {
                    r.phase == Phase::Sending && r.target.observation() != Observation::Retired
                }) else {
                    return;
                };
                let phase = match result {
                    Ok(CommandResult::Produced { request_id, output })
                        if output.validate_for(&intent).is_ok() =>
                    {
                        match *output {
                            CommandOutput::SubscriptionBackupRestore {
                                profile_id,
                                scope,
                                outcome,
                            } if profile_id == id
                                && scope.as_ref() == Some(&active.target.scope) =>
                            {
                                let result = match outcome {
                                    SubscriptionBackupRestoreOutcome::Restored => {
                                        ResultKind::Restored
                                    }
                                    SubscriptionBackupRestoreOutcome::NoBackup => {
                                        ResultKind::NoBackup
                                    }
                                };
                                self.read_receipt(
                                    id,
                                    ticket,
                                    Receipt {
                                        request: request_id,
                                        result,
                                    },
                                );
                                return;
                            }
                            _ => Phase::Unconfirmed,
                        }
                    }
                    Ok(CommandResult::Rejected { failure, .. })
                    | Err(PortError::Rejected(failure)) => Phase::Refused(failure),
                    // Old/generic acknowledgments cannot reveal whether the
                    // lower store returned true or false. Never retry a lost reply.
                    Ok(_) | Err(_) => Phase::Unconfirmed,
                };
                self.update(&id, ticket, phase);
                let _ = store::refresh().await;
            })
        });
    }

    fn review(self, id: &str, ticket: u64) -> Option<Review> {
        self.reviews
            .try_get()?
            .remove(id)
            .filter(|r| r.ticket == ticket)
    }

    fn update(self, id: &str, ticket: u64, phase: Phase) {
        self.reviews.update(|items| {
            if let Some(r) = items.get_mut(id).filter(|r| r.ticket == ticket) {
                r.phase = phase;
            }
        });
    }

    fn read_receipt(self, id: String, ticket: u64, receipt: Receipt) {
        let Some(review) = self.review(&id, ticket) else {
            return;
        };
        self.update(&id, ticket, Phase::Reading(receipt));
        self.owner.run(|| {
            spawn(async move {
                let observed = review.target.fresh_catalog().await;
                if !self.review(&id, ticket).is_some_and(|r| {
                    r.phase == Phase::Reading(receipt)
                        && r.target.observation() != Observation::Retired
                }) {
                    return;
                }
                self.update(
                    &id,
                    ticket,
                    if observed {
                        Phase::Settled(receipt.result)
                    } else {
                        Phase::NeedsRead(receipt)
                    },
                );
                let _ = store::refresh().await;
            })
        });
    }

    fn recheck(self, id: &str, ticket: u64) {
        if let Some(review) = self.shown(id, ticket) {
            match review.phase {
                Phase::NeedsRead(receipt) => self.read_receipt(id.to_owned(), ticket, receipt),
                Phase::Unconfirmed => self.owner.run(|| {
                    spawn(async {
                        let _ = store::refresh().await;
                    });
                }),
                _ => {}
            }
        }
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
        let offered = id.clone();
        let submit_id = id.clone();
        let can_submit = id.clone();
        let close_label = id.clone();
        let can_close = id.clone();
        let close_action = id.clone();
        let can_read = id.clone();
        let read_id = id.clone();
        view()
            .flex_col()
            .gap_2()
            .child(
                text(move || {
                    self.shown(&label, ticket)
                        .filter(|r| !matches!(r.phase, Phase::Settled(_)))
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
                            Phase::Reading(_) => store::tr("profiles_backup_awaiting"),
                            Phase::NeedsRead(_) => store::tr("profiles_backup_read_failed"),
                            Phase::Settled(ResultKind::Restored) => {
                                store::tr("profiles_backup_restored")
                            }
                            Phase::Settled(ResultKind::NoBackup) => {
                                store::tr("profiles_backup_missing_at_attempt")
                            }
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
                    .child(
                        when(
                            move || {
                                self.shown(&offered, ticket)
                                    .is_some_and(|r| !matches!(r.phase, Phase::Settled(_)))
                            },
                            move || {
                                let submit = submit_id.clone();
                                let checks = can_submit.clone();
                                control(
                                    format!("profiles-restore-confirm-{submit}"),
                                    "editor_restore_confirm",
                                    move || {
                                        self.shown(&checks, ticket).is_none_or(|r| {
                                            !r.phase.may_submit()
                                                || r.target.observation() != Observation::Available
                                        })
                                    },
                                    move || self.submit(&submit, ticket),
                                )
                            },
                        )
                        .otherwise(view),
                    )
                    .child(
                        button()
                            .test_id(&format!("profiles-restore-close-{id}"))
                            .disabled(move || {
                                self.shown(&can_close, ticket)
                                    .is_none_or(|r| !r.phase.can_close())
                            })
                            .on_press(move || {
                                if self
                                    .shown(&close_action, ticket)
                                    .is_some_and(|r| r.phase.can_close())
                                {
                                    self.selection.set(RowAction::Closed);
                                }
                            })
                            .px_3()
                            .py_2()
                            .rounded(|| theme().radius)
                            .bg(|| theme().sidebar_accent)
                            .child(
                                text(move || {
                                    self.shown(&close_label, ticket)
                                        .map_or_else(String::new, |r| {
                                            store::tr(match r.phase {
                                                Phase::Review | Phase::Refused(_) => "btn_cancel",
                                                _ => "profiles_backup_close",
                                            })
                                        })
                                })
                                .text_color(|| theme().foreground),
                            ),
                    )
                    .child(
                        when(
                            move || {
                                self.shown(&can_read, ticket).is_some_and(|r| {
                                    matches!(r.phase, Phase::NeedsRead(_) | Phase::Unconfirmed)
                                })
                            },
                            move || {
                                let id = read_id.clone();
                                super::action(
                                    IconSemantic::Refresh,
                                    "profiles_refresh_read_again",
                                    move || self.recheck(&id, ticket),
                                )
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
        .px_2()
        .py(px(3.0))
        .rounded(|| theme().radius)
        .bg(|| theme().sidebar_accent)
        .child(
            text(move || store::tr(label))
                .text_size(ui::role_size(TextRole::Micro))
                .text_color(|| theme().foreground),
        )
}
