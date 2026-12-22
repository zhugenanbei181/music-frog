//! Manual refresh gestures belong to the page, not to a filtered-out row.
//! The host still owns download, retry/backoff and the subscription facts.
use super::{Row, catalog, operation_failure, update_all_intent, update_intent};
use crate::components::ui_widgets;
use crate::store;
use crate::store::local;
use infiltrator_contract::command::CommandResult;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::CoreScope;
use nsh_base::{button, theme};
use nsh_core::prelude::*;
use std::collections::BTreeMap;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Target {
    One(String),
    All,
}

impl Target {
    fn restore_label(&self) -> &'static str {
        match self {
            Self::One(_) => "profiles_update_now",
            Self::All => "profiles_update_all",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Subscription {
    // This is only compared to the rendered owner's source. It is never
    // emitted in local feedback or used to fetch from this surface.
    url: String,
    version: (String, Option<String>, Option<String>),
}

#[derive(Clone, PartialEq, Eq)]
struct Observed {
    scope: Option<CoreScope>,
    subscriptions: Option<BTreeMap<String, Subscription>>,
    busy: bool,
}

fn observation() -> Observed {
    store::read(|snapshot| {
        let page = snapshot.and_then(catalog::observed);
        Observed {
            scope: snapshot.and_then(|s| s.core.scope()),
            subscriptions: page.map(|page| {
                page.profiles
                    .iter()
                    .filter(|p| !p.url.trim().is_empty())
                    .map(|p| {
                        (
                            p.id.clone(),
                            Subscription {
                                url: p.url.clone(),
                                version: (
                                    p.updated_at.clone(),
                                    p.etag.clone(),
                                    p.last_modified.clone(),
                                ),
                            },
                        )
                    })
                    .collect()
            }),
            busy: page.is_some_and(|page| page.updating),
        }
    })
}

#[derive(Clone, PartialEq, Eq)]
enum Receipt {
    Completed,
    NoTerminal,
    Refused(Failure),
}

#[derive(Clone, PartialEq, Eq)]
enum Phase {
    Submitting,
    Reading(Receipt),
    ReadFailed(Receipt),
    Read(Receipt),
}

impl Phase {
    fn busy(&self) -> bool {
        matches!(self, Self::Submitting | Self::Reading(_))
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Attempt {
    token: u64,
    scope: CoreScope,
    initial: Option<Subscription>,
    phase: Phase,
}

impl Attempt {
    fn belongs(&self, target: &Target, live: &Observed) -> bool {
        // UpdateProfile/All can legitimately reload the same owner, but a
        // reused profile id in a different owner is not this attempt.
        live.scope.as_ref().is_some_and(|scope| {
            scope == &self.scope
                || (scope.identity.engine == self.scope.identity.engine
                    && scope.identity.instance == self.scope.identity.instance
                    && scope.generation > self.scope.generation)
        }) && match (target, &self.initial, &live.subscriptions) {
            (Target::One(id), Some(before), Some(rows)) => {
                rows.get(id).is_some_and(|now| now.url == before.url)
            }
            // A missing page observation is not an observed removal.
            (_, _, None) | (Target::All, _, _) => true,
            _ => false,
        }
    }

    fn version_changed(&self, target: &Target, live: &Observed) -> bool {
        if let (Target::One(id), Some(before), Some(rows)) =
            (target, &self.initial, &live.subscriptions)
        {
            rows.get(id)
                .is_some_and(|now| now.version != before.version)
        } else {
            false
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Refresh {
    owner: Owner,
    seq: Signal<u64>,
    live: Memo<Observed>,
    attempts: Signal<BTreeMap<Target, Attempt>>,
}

impl Refresh {
    pub(super) fn new() -> Self {
        let this = Self {
            owner: Owner::current(),
            seq: signal(0),
            live: computed(observation),
            attempts: signal(BTreeMap::new()),
        };
        effect(move || {
            let live = this.live.get();
            if this.attempts.with_untracked(|attempts| {
                attempts
                    .iter()
                    .any(|(target, job)| !job.belongs(target, &live))
            }) {
                this.attempts.update(|attempts| {
                    attempts.retain(|target, job| job.belongs(target, &live));
                });
            }
        });
        this
    }

    fn enabled(self, target: &Target, shown: Option<&CoreScope>) -> bool {
        self.live.with(|live| {
            if shown.is_none() || live.scope.as_ref() != shown || live.busy {
                return false;
            }
            let Some(subscriptions) = &live.subscriptions else {
                return false;
            };
            let available = match target {
                Target::One(id) => subscriptions.contains_key(id),
                Target::All => !subscriptions.is_empty(),
            };
            available
                && !self.attempts.with(|attempts| {
                    attempts.iter().any(|(running, job)| {
                        job.belongs(running, live)
                            && job.phase.busy()
                            && (running == target
                                || *target == Target::All
                                || *running == Target::All)
                    })
                })
        })
    }

    fn request(self, target: Target, shown: Option<CoreScope>) {
        if !self.enabled(&target, shown.as_ref()) {
            return;
        }
        let Some(scope) = shown else {
            return;
        };
        if let Some((token, receipt)) = self.attempts.with_untracked(|attempts| {
            let job = attempts.get(&target)?;
            if !self.live.with_untracked(|live| job.belongs(&target, live)) {
                return None;
            }
            if let Phase::ReadFailed(receipt) = &job.phase {
                Some((job.token, receipt.clone()))
            } else {
                None
            }
        }) {
            // An unread result is not a failed subscription download. Retry
            // only the observation, with no new command to the fetch owner.
            if self.advance(&target, token, Phase::Reading(receipt.clone())) {
                self.owner.run(|| {
                    spawn(async move { self.finish_readback(target, token, receipt).await });
                });
            }
            return;
        }

        let initial = match &target {
            Target::One(id) => self
                .live
                .with_untracked(|live| live.subscriptions.as_ref()?.get(id).cloned()),
            Target::All => None,
        };
        let token = self.seq.get_untracked().wrapping_add(1);
        self.seq.set(token);
        self.attempts.update(|attempts| {
            attempts.insert(
                target.clone(),
                Attempt {
                    token,
                    scope: scope.clone(),
                    initial,
                    phase: Phase::Submitting,
                },
            );
        });

        let command = local::dispatch_local(
            scope,
            match &target {
                Target::One(id) => update_intent(id),
                Target::All => update_all_intent(),
            },
        );
        self.owner.run(|| {
            spawn(async move {
                let receipt = match command.await {
                    Ok(CommandResult::Completed { .. }) => Receipt::Completed,
                    Err(failure) | Ok(CommandResult::Rejected { failure, .. }) => {
                        Receipt::Refused(failure)
                    }
                    Ok(_) => Receipt::NoTerminal,
                };
                if self.advance(&target, token, Phase::Reading(receipt.clone())) {
                    self.finish_readback(target, token, receipt).await;
                }
            })
        });
    }

    fn advance(self, target: &Target, token: u64, phase: Phase) -> bool {
        let live = self.live.get_untracked();
        if !self.attempts.try_get().is_some_and(|attempts| {
            attempts
                .get(target)
                .is_some_and(|job| job.token == token && job.belongs(target, &live))
        }) {
            return false;
        }
        self.attempts.update(|attempts| {
            if let Some(job) = attempts.get_mut(target) {
                job.phase = phase;
            }
        });
        true
    }

    async fn finish_readback(self, target: Target, token: u64, receipt: Receipt) {
        let read = store::refresh().await.is_ok()
            && self
                .live
                .with_untracked(|live| live.subscriptions.is_some());
        self.advance(
            &target,
            token,
            if read {
                Phase::Read(receipt)
            } else {
                Phase::ReadFailed(receipt)
            },
        );
    }

    pub(super) fn row(self, row: ReadSignal<Row>) -> impl IntoElement {
        self.controls(
            move || Target::One(row.with(|r| r.profile_id.clone())),
            move || row.with(|r| r.scope.clone()),
            false,
        )
    }

    pub(super) fn all(self) -> impl IntoElement {
        self.controls(
            || Target::All,
            move || self.live.with(|live| live.scope.clone()),
            true,
        )
    }

    fn controls(
        self,
        target: impl Fn() -> Target + Copy + 'static,
        scope: impl Fn() -> Option<CoreScope> + Copy + 'static,
        batch: bool,
    ) -> impl IntoElement {
        let job = move || {
            self.live.with(|live| {
                self.attempts.with(|attempts| {
                    let target = target();
                    attempts
                        .get(&target)
                        .filter(|job| job.belongs(&target, live))
                        .cloned()
                })
            })
        };
        let label = move || match job().map(|job| job.phase) {
            Some(Phase::Submitting | Phase::Reading(_)) => "surface_loading",
            Some(Phase::ReadFailed(_)) => "profiles_refresh_read_again",
            Some(Phase::Read(Receipt::Refused(failure))) if failure.retryable => "common_retry",
            _ => target().restore_label(),
        };
        let caption = computed(move || {
            let target = target();
            let job = job()?;
            Some(match &job.phase {
                Phase::Submitting => return None,
                Phase::Reading(_) => store::tr("profiles_refresh_waiting_readback"),
                Phase::ReadFailed(_) => store::tr("profiles_refresh_readback_unconfirmed"),
                Phase::Read(Receipt::Refused(failure)) => operation_failure(failure),
                Phase::Read(Receipt::NoTerminal) => store::tr("profiles_refresh_terminal_unknown"),
                Phase::Read(Receipt::Completed) if batch => {
                    store::tr("profiles_refresh_batch_done")
                }
                Phase::Read(Receipt::Completed)
                    if self.live.with(|live| job.version_changed(&target, live)) =>
                {
                    store::tr("sub_update_success")
                }
                // HTTP 304 can leave all three version fields unchanged.
                // The completed command does not itself prove new content.
                Phase::Read(Receipt::Completed) => store::tr("profiles_refresh_no_observed_change"),
            })
        });
        view()
            .test_id(&match target() {
                Target::One(id) => format!("profile-refresh-entry-{id}"),
                Target::All => "profiles-refresh-batch".to_owned(),
            })
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                button()
                    .test_id(if batch {
                        "profiles-refresh-all"
                    } else {
                        "profile-refresh"
                    })
                    .disabled(move || !self.enabled(&target(), scope().as_ref()))
                    .busy(move || job().is_some_and(|job| job.phase.busy()))
                    .px_2()
                    .py(px(4.0))
                    .rounded(|| theme().radius)
                    .bg(|| theme().sidebar_accent)
                    .child(ui_widgets::action_label(
                        IconSemantic::Refresh,
                        TextRole::Caption,
                        || theme().foreground,
                        move || store::tr(label()),
                    ))
                    .on_press(move || self.request(target(), scope())),
            )
            .child(
                when(
                    move || caption.with(Option::is_some),
                    move || {
                        text(move || caption.get().unwrap_or_default())
                            .test_id(if batch {
                                "profiles-refresh-batch-result"
                            } else {
                                "profile-refresh-result"
                            })
                            .text_color(move || {
                                if job().is_some_and(|job| {
                                    matches!(
                                        job.phase,
                                        Phase::Read(Receipt::Refused(_)) | Phase::ReadFailed(_)
                                    )
                                }) {
                                    theme().destructive
                                } else {
                                    theme().foreground
                                }
                            })
                    },
                )
                .otherwise(view),
            )
    }
}
