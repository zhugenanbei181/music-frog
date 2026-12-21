//! The Proxies search input writes the owner's revision-fenced search
//! preference and displays the owner's published query. The local draft is
//! only presentation: rows always filter from observed owner preferences.

use std::mem;

use super::fence::observed_preferences;
use crate::components::ui_widgets;
use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::filter_query::FilterQuery;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::outbound::identity::SnapshotRevision;
use lurker_core_contract::outbound::preferences::{
    OutboundUiPreferenceIntent, OutboundUiPreferenceRequest,
};
use lurker_core_contract::redact::redact_line;
use lurker_ui_presentation::copy::interpolate;
use nsh_base::{button, input, theme};
use nsh_core::prelude::*;

/// The observed owner preferences facts relevant to a search write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Published {
    pub(super) scope: CoreScope,
    pub(super) revision: SnapshotRevision,
    pub(super) query: String,
}

/// One revision-fenced search write ready to dispatch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Outgoing {
    pub(super) ticket: u64,
    pub(super) scope: CoreScope,
    pub(super) request: OutboundUiPreferenceRequest,
}

/// Whether the owner's typed acknowledgement receipt has not yet arrived
/// or has been checked and the published readback is still awaited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Delivery {
    Sent,
    Accepted { readback_revision: SnapshotRevision },
}

/// The newest draft typed while one write is in flight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Queued {
    None,
    Latest(String),
}

/// The single in-flight search write, fenced to the owner scope and revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Attempt {
    pub(super) ticket: u64,
    pub(super) scope: CoreScope,
    pub(super) expected_revision: SnapshotRevision,
    pub(super) query: String,
    pub(super) delivery: Delivery,
    pub(super) queued: Queued,
}

/// A refusal or unconfirmed write retained for explicit retry, keyed to the
/// owner revision and scope against which it failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FailedAttempt {
    pub(super) scope: CoreScope,
    pub(super) revision: SnapshotRevision,
    pub(super) query: String,
    pub(super) failure: Failure,
}

/// The mutually exclusive search-write lifecycle. Idle also means no write
/// is needed for the currently published owner query.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum Phase {
    #[default]
    Idle,
    Pending(Attempt),
    Failed(FailedAttempt),
}

/// Draft plus the owner-fenced write state. Only `draft` is local
/// presentation; all filtering reads the owner's observed query separately.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct State {
    pub(super) next_ticket: u64,
    pub(super) draft: String,
    pub(super) observed: Option<Published>,
    pub(super) phase: Phase,
}

/// What the caller must do after a write settles: a queued latest write
/// and/or a fresh owner snapshot read for the readback.
#[derive(Default)]
pub(super) struct FinishOutcome {
    pub(super) outgoing: Option<Outgoing>,
    pub(super) refresh: bool,
}

/// Projects the observed owner preference snapshot for search.
pub(super) fn published(snapshot: Option<&SurfaceSnapshot>) -> Option<Published> {
    let preferences = observed_preferences(snapshot?)?;
    Some(Published {
        scope: preferences.scope().clone(),
        revision: preferences.revision(),
        query: preferences.search_query.clone(),
    })
}

/// The only filter the Proxies list consumes: parsed from the owner's
/// published search query. Unobserved preferences never fall back to a
/// local draft; the list shows the inventory unfiltered with the input off.
pub(super) fn observed_filter(snapshot: Option<&SurfaceSnapshot>) -> FilterQuery {
    published(snapshot)
        .map(|published| FilterQuery::parse(&published.query))
        .unwrap_or(FilterQuery::MatchAll)
}

/// Builds the revision-fenced typed search preference intent.
#[cfg(test)]
pub(super) fn search_intent(snapshot: &SurfaceSnapshot, query: &str) -> Option<CommandIntent> {
    let preferences = observed_preferences(snapshot)?;
    let request = OutboundUiPreferenceRequest::new(
        preferences.revision(),
        OutboundUiPreferenceIntent::SetSearchQuery(query.to_owned()),
    )
    .ok()?;
    Some(CommandIntent::ApplyOutboundUiPreference { request })
}

/// Accepts only this scope's `OutboundUiPreferencesApplied` receipt that
/// actually confirms the reviewed request (newer revision and same query).
pub(super) fn confirmed_revision(
    scope: &CoreScope,
    request: &OutboundUiPreferenceRequest,
    output: CommandOutput,
) -> Result<SnapshotRevision, Failure> {
    let CommandOutput::OutboundUiPreferencesApplied(receipt) = output else {
        return Err(Failure::new(
            ErrorCode::InvalidState,
            "the search command returned an unrelated output",
            true,
        ));
    };
    if receipt.scope() != scope || !request.is_confirmed_by(&receipt) {
        return Err(Failure::new(
            ErrorCode::InvalidState,
            "the search receipt does not confirm the rendered preference",
            true,
        ));
    }
    Ok(receipt.revision())
}

impl State {
    fn issue(&mut self, now: &Published, query: String) -> Option<Outgoing> {
        let request = match OutboundUiPreferenceRequest::new(
            now.revision,
            OutboundUiPreferenceIntent::SetSearchQuery(query.clone()),
        ) {
            Ok(request) => request,
            Err(error) => {
                self.phase = Phase::Failed(FailedAttempt {
                    scope: now.scope.clone(),
                    revision: now.revision,
                    query,
                    failure: Failure::new(ErrorCode::InvalidState, error.to_string(), false),
                });
                return None;
            }
        };
        self.next_ticket = self.next_ticket.wrapping_add(1);
        let ticket = self.next_ticket;
        self.phase = Phase::Pending(Attempt {
            ticket,
            scope: now.scope.clone(),
            expected_revision: now.revision,
            query,
            delivery: Delivery::Sent,
            queued: Queued::None,
        });
        Some(Outgoing {
            ticket,
            scope: now.scope.clone(),
            request,
        })
    }

    fn settle_success(&mut self, now: &Published, queued: Queued) -> Option<Outgoing> {
        self.phase = Phase::Idle;
        match queued {
            Queued::None => {
                self.draft = now.query.clone();
                None
            }
            Queued::Latest(next_query) => {
                if next_query == now.query {
                    self.draft = next_query;
                    None
                } else {
                    self.draft = next_query.clone();
                    self.issue(now, next_query)
                }
            }
        }
    }

    fn observe_pending(&mut self, attempt: Attempt, now: Published) -> Option<Outgoing> {
        let matching = now.query == attempt.query;
        let newer = now.revision > attempt.expected_revision;
        match attempt.delivery {
            Delivery::Sent => {
                if matching && newer {
                    // The owner's snapshot already shows the requested value;
                    // hold the pending ticket until its typed receipt arrives.
                    self.phase = Phase::Pending(attempt);
                    None
                } else if newer || !matching {
                    // An owner preference movement that is not this request's
                    // readback retires the old ticket and its queued draft.
                    self.draft = now.query;
                    None
                } else {
                    self.phase = Phase::Pending(attempt);
                    None
                }
            }
            Delivery::Accepted { readback_revision } => {
                if matching && now.revision >= readback_revision {
                    self.settle_success(&now, attempt.queued)
                } else if now.revision >= readback_revision && !matching {
                    self.draft = now.query;
                    None
                } else {
                    self.phase = Phase::Pending(attempt);
                    None
                }
            }
        }
    }

    /// Synchronizes with the latest observed owner preferences. Every
    /// change either confirms the pending query, keeps waiting for its
    /// receipt, or retires stale local pending/failed state in favor of the
    /// owner's published query.
    pub(super) fn observe(&mut self, next: Option<Published>) -> Option<Outgoing> {
        if self.observed == next {
            return None;
        }
        let previous = self.observed.take();
        self.observed = next.clone();
        let Some(now) = next else {
            self.phase = Phase::Idle;
            return None;
        };
        let same_owner = previous
            .as_ref()
            .is_some_and(|previous| previous.scope == now.scope);
        if !same_owner {
            self.phase = Phase::Idle;
            self.draft = now.query;
            return None;
        }
        let phase = mem::take(&mut self.phase);
        match phase {
            Phase::Idle | Phase::Failed(_) => {
                self.draft = now.query;
                None
            }
            Phase::Pending(attempt) => self.observe_pending(attempt, now),
        }
    }

    /// Applies a local draft change. While a write is pending only the latest
    /// draft is remembered; it is sent after the current reply with the new
    /// revision, never concurrently against the same old revision.
    pub(super) fn edit(&mut self, text: String) -> Option<Outgoing> {
        let Some(now) = self.observed.clone() else {
            return None;
        };
        self.draft = text.clone();
        let phase = mem::take(&mut self.phase);
        match phase {
            Phase::Idle | Phase::Failed(_) => {
                if text == now.query {
                    None
                } else {
                    self.issue(&now, text)
                }
            }
            Phase::Pending(mut attempt) => {
                attempt.queued = if text == attempt.query {
                    Queued::None
                } else {
                    Queued::Latest(text)
                };
                self.phase = Phase::Pending(attempt);
                None
            }
        }
    }

    /// Retries the failed query against the currently observed owner revision.
    /// A non-retryable failure stays failed and offers no new write.
    pub(super) fn retry(&mut self) -> Option<Outgoing> {
        let failed = match &self.phase {
            Phase::Failed(failed) if failed.failure.retryable => failed.clone(),
            _ => return None,
        };
        let Some(now) = self.observed.clone() else {
            return None;
        };
        if now.scope != failed.scope || now.revision != failed.revision {
            self.phase = Phase::Idle;
            self.draft = now.query;
            return None;
        }
        self.phase = Phase::Idle;
        self.draft = failed.query.clone();
        if failed.query == now.query {
            return None;
        }
        self.issue(&now, failed.query)
    }

    /// Handles one typed command outcome for the exact pending ticket/scope.
    /// A stale or replaced ticket is ignored without creating a receipt.
    pub(super) fn finish(
        &mut self,
        ticket: u64,
        scope: &CoreScope,
        outcome: Result<SnapshotRevision, Failure>,
        current: Option<Published>,
    ) -> FinishOutcome {
        let matches = matches!(
            &self.phase,
            Phase::Pending(attempt) if attempt.ticket == ticket && attempt.scope == *scope
        );
        if !matches {
            return FinishOutcome::default();
        }
        let Phase::Pending(mut attempt) = mem::take(&mut self.phase) else {
            return FinishOutcome::default();
        };
        let Some(now) = current else {
            self.observed = None;
            return FinishOutcome::default();
        };
        if now.scope != attempt.scope {
            self.observed = Some(now.clone());
            self.draft = now.query;
            return FinishOutcome::default();
        }
        self.observed = Some(now.clone());
        match outcome {
            Ok(readback_revision) => {
                if now.revision > attempt.expected_revision && now.query != attempt.query {
                    self.draft = now.query;
                    return FinishOutcome::default();
                }
                if now.query == attempt.query && now.revision >= readback_revision {
                    let outgoing = self.settle_success(&now, attempt.queued);
                    return FinishOutcome {
                        outgoing,
                        refresh: false,
                    };
                }
                attempt.delivery = Delivery::Accepted { readback_revision };
                self.phase = Phase::Pending(attempt);
                FinishOutcome {
                    outgoing: None,
                    refresh: true,
                }
            }
            Err(failure) => {
                if now.revision != attempt.expected_revision {
                    // The fenced request belonged to an older published
                    // revision. Retire it with its queued draft and never
                    // offer a retry against the moved owner state.
                    self.draft = now.query;
                    return FinishOutcome::default();
                }
                let outgoing = match attempt.queued {
                    Queued::Latest(next_query) if next_query != now.query => {
                        self.draft = next_query.clone();
                        self.issue(&now, next_query)
                    }
                    Queued::Latest(next_query) => {
                        self.phase = Phase::Idle;
                        self.draft = next_query;
                        None
                    }
                    Queued::None => {
                        self.draft = attempt.query.clone();
                        self.phase = Phase::Failed(FailedAttempt {
                            scope: attempt.scope.clone(),
                            revision: now.revision,
                            query: attempt.query,
                            failure,
                        });
                        None
                    }
                };
                FinishOutcome {
                    outgoing,
                    refresh: false,
                }
            }
        }
    }
}

impl Search {
    /// Mounts the owner observation effect for the Proxies page.
    pub(super) fn new() -> Self {
        let state = global::<State>();
        let search = Self { state };
        effect(move || {
            let observed = store::read(published);
            search.sync(observed);
        });
        search
    }

    fn sync(&self, observed: Option<Published>) {
        let mut outgoing = None;
        self.state.update(|state| {
            outgoing = state.observe(observed);
        });
        if let Some(outgoing) = outgoing {
            self.run(outgoing);
        }
    }

    fn sync_published(&self) {
        let observed = store::read(published);
        self.sync(observed);
    }

    fn changed(&self, text: &str) {
        let current = store::read(published);
        let mut outgoing = None;
        self.state.update(|state| {
            let observed = state.observe(current);
            let edited = state.edit(text.to_owned());
            outgoing = observed.or(edited);
        });
        if let Some(outgoing) = outgoing {
            self.run(outgoing);
        }
    }

    fn retry(&self) {
        let current = store::read(published);
        let mut outgoing = None;
        self.state.update(|state| {
            let observed = state.observe(current);
            let retried = state.retry();
            outgoing = observed.or(retried);
        });
        if let Some(outgoing) = outgoing {
            self.run(outgoing);
        }
    }

    fn run(self, outgoing: Outgoing) {
        let scope = outgoing.scope;
        let ticket = outgoing.ticket;
        let request = outgoing.request;
        let intent = CommandIntent::ApplyOutboundUiPreference {
            request: request.clone(),
        };
        let command = store::dispatch_local_output(scope.clone(), intent);
        let search = self;
        Owner::detached().run(move || {
            spawn(async move {
                let outcome = command
                    .await
                    .and_then(|output| confirmed_revision(&scope, &request, output));
                let current = store::read(published);
                let mut finished = None;
                search.state.update(|state| {
                    finished = Some(state.finish(ticket, &scope, outcome, current));
                });
                let Some(finished) = finished else {
                    return;
                };
                if let Some(outgoing) = finished.outgoing {
                    search.run(outgoing);
                }
                if finished.refresh {
                    let _ = store::refresh().await;
                    search.sync_published();
                }
            });
        });
    }

    /// The search capsule plus localized pending/failure status and retry.
    pub(super) fn controls(self) -> impl IntoElement {
        view()
            .flex_col()
            .gap_1()
            .child(ui_widgets::search_capsule(
                input()
                    .test_id("proxies-search")
                    .label(|| store::tr("proxies_search_placeholder"))
                    .value(move || self.state.with(|state| state.draft.clone()))
                    .disabled(move || !available())
                    .on_change(move |text: &str| self.changed(text))
                    .placeholder(|| store::tr("proxies_search_placeholder"))
                    .style_with(|style| style.placeholder_color(|| theme().muted_foreground))
                    .bg(|| theme().card)
                    .text_color(|| theme().foreground)
                    .focus_visible(|style| style.ring(px(2.0)).ring_color(|| theme().ring))
                    .py_2(),
            ))
            .child(self.feedback())
    }

    fn feedback(self) -> impl IntoElement {
        dynamic(move || {
            let line = feedback_line(self.state)?;
            let mut row = view()
                .test_id("proxies-search-feedback")
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(text(line).text_color(|| theme().muted_foreground));
            if self
                .state
                .with(|state| matches!(state.phase, Phase::Failed(_)))
            {
                row = row.child(
                    button()
                        .test_id("proxies-search-retry")
                        .disabled(move || {
                            !available()
                                || !self.state.with(|state| {
                                    matches!(
                                        &state.phase,
                                        Phase::Failed(failed) if failed.failure.retryable
                                    )
                                })
                        })
                        .on_press(move || self.retry())
                        .px(px(8.0))
                        .py(px(2.0))
                        .rounded(px(999.0))
                        .bg(|| theme().background)
                        .border_1()
                        .border_color(|| theme().border)
                        .focus_visible(|style| style.ring(px(2.0)).ring_color(|| theme().ring))
                        .child(
                            text(|| store::tr("proxies_search_retry"))
                                .text_color(|| theme().foreground),
                        ),
                );
            }
            Some(row)
        })
    }
}

fn available() -> bool {
    store::read(|snapshot| snapshot.and_then(observed_preferences).is_some())
}

fn failure_copy(reason: &str) -> String {
    let template = store::tr("proxies_search_failed");
    interpolate(template.as_str(), &[("reason", reason)])
}

fn feedback_line(state: Signal<State>) -> Option<String> {
    if !available() {
        let reason = store::tr("shell_readout_unknown");
        return Some(failure_copy(&reason));
    }
    state.with(|state| match &state.phase {
        Phase::Idle => None,
        Phase::Pending(attempt) => Some(match attempt.delivery {
            Delivery::Sent => store::tr("runtime_action_sending"),
            Delivery::Accepted { .. } => store::tr("runtime_action_accepted"),
        }),
        Phase::Failed(failed) => {
            let reason: String = redact_line(&failed.failure.message, &[])
                .chars()
                .take(240)
                .collect();
            Some(failure_copy(&reason))
        }
    })
}

/// The page-scoped controller handle. `Signal<State>` is Copy and all
/// mutation transitions live in `State`.
#[derive(Clone, Copy)]
pub(super) struct Search {
    state: Signal<State>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use lurker_core_contract::identity::{CoreGeneration, CoreIdentity, CoreInstanceId, EngineId};
    use lurker_core_contract::session::SessionToken;

    fn scope() -> CoreScope {
        CoreScope {
            identity: CoreIdentity::new(
                EngineId::new("mihomo").unwrap(),
                CoreInstanceId::new("search-test").unwrap(),
                None,
            ),
            generation: CoreGeneration::new(1),
            session_token: Some(SessionToken::new(42)),
        }
    }

    fn other_scope() -> CoreScope {
        let mut next = scope();
        next.session_token = Some(SessionToken::new(43));
        next
    }

    fn published(revision: u64, query: &str) -> Published {
        Published {
            scope: scope(),
            revision: SnapshotRevision::new(revision),
            query: query.to_owned(),
        }
    }

    fn query_of(request: &OutboundUiPreferenceRequest) -> &str {
        match request.intent() {
            OutboundUiPreferenceIntent::SetSearchQuery(query) => query.as_str(),
            other => panic!("expected a set search query intent: {other:?}"),
        }
    }

    #[test]
    fn state_is_single_flight_and_flushes_only_the_latest_queued_query() {
        let mut state = State::default();
        assert!(state.observe(Some(published(3, ""))).is_none());
        let first = state.edit("bi".to_owned()).expect("first query dispatches");
        assert_eq!(first.ticket, 1);
        assert_eq!(first.request.expected_revision(), SnapshotRevision::new(3));
        assert_eq!(query_of(&first.request), "bi");
        assert!(state.edit("bir".to_owned()).is_none());
        assert!(state.edit("bi".to_owned()).is_none());
        assert!(matches!(
            &state.phase,
            Phase::Pending(attempt) if attempt.queued == Queued::None
        ));
        assert!(state.edit("birch".to_owned()).is_none());
        assert_eq!(state.draft, "birch");
        let held = state.finish(
            first.ticket,
            &scope(),
            Ok(SnapshotRevision::new(4)),
            Some(published(3, "")),
        );
        assert!(held.outgoing.is_none() && held.refresh);
        let accepted = matches!(
            &state.phase,
            Phase::Pending(attempt)
                if matches!(
                    attempt.delivery,
                    Delivery::Accepted { readback_revision }
                        if readback_revision == SnapshotRevision::new(4)
                )
        );
        assert!(accepted);
        let next = state
            .observe(Some(published(4, "bi")))
            .expect("latest queued query flushes after readback");
        assert_eq!(next.ticket, 2);
        assert_eq!(next.request.expected_revision(), SnapshotRevision::new(4));
        assert_eq!(query_of(&next.request), "birch");
        let done = state.finish(
            next.ticket,
            &scope(),
            Ok(SnapshotRevision::new(5)),
            Some(published(5, "birch")),
        );
        assert!(done.outgoing.is_none() && !done.refresh);
        assert_eq!(state.phase, Phase::Idle);
        assert_eq!(state.draft, "birch");
    }

    #[test]
    fn failure_retains_the_owner_revision_and_retry_uses_the_current_query() {
        let failure = Failure::new(ErrorCode::Storage, "fixture search refused", true);
        let mut state = State::default();
        state.observe(Some(published(3, "")));
        let attempt = state.edit("birch".to_owned()).unwrap();
        state.finish(
            attempt.ticket,
            &scope(),
            Err(failure.clone()),
            Some(published(3, "")),
        );
        match &state.phase {
            Phase::Failed(failed) => {
                assert_eq!(failed.revision, SnapshotRevision::new(3));
                assert_eq!(failed.query, "birch");
                assert_eq!(failed.failure, failure);
            }
            other => panic!("expected failed phase: {other:?}"),
        }
        let retry = state
            .retry()
            .expect("retryable failure rebuilds the request");
        assert_eq!(retry.request.expected_revision(), SnapshotRevision::new(3));
        assert_eq!(query_of(&retry.request), "birch");
        let mut permanent = State::default();
        permanent.observe(Some(published(3, "")));
        let attempt = permanent.edit("permanent".to_owned()).unwrap();
        permanent.finish(
            attempt.ticket,
            &scope(),
            Err(Failure::new(ErrorCode::Unsupported, "refused", false)),
            Some(published(3, "")),
        );
        assert!(permanent.retry().is_none());
        assert!(matches!(&permanent.phase, Phase::Failed(_)));
        let mut stale = State::default();
        stale.observe(Some(published(3, "")));
        let attempt = stale.edit("birch".to_owned()).unwrap();
        stale.finish(
            attempt.ticket,
            &scope(),
            Err(failure),
            Some(published(3, "")),
        );
        assert!(stale.observe(Some(published(4, "owner"))).is_none());
        assert_eq!(stale.phase, Phase::Idle);
        assert_eq!(stale.draft, "owner");
        assert!(stale.retry().is_none());
    }

    #[test]
    fn owner_movement_retires_pending_and_discards_late_receipts() {
        let mut replaced = State::default();
        replaced.observe(Some(published(3, "")));
        let attempt = replaced.edit("old".to_owned()).unwrap();
        let replacement = Published {
            scope: other_scope(),
            revision: SnapshotRevision::new(1),
            query: "new".to_owned(),
        };
        assert!(replaced.observe(Some(replacement.clone())).is_none());
        assert_eq!(replaced.phase, Phase::Idle);
        assert_eq!(replaced.draft, "new");
        let late = replaced.finish(
            attempt.ticket,
            &scope(),
            Ok(SnapshotRevision::new(4)),
            Some(replacement),
        );
        assert!(late.outgoing.is_none());
        assert_eq!(replaced.phase, Phase::Idle);
        assert_eq!(replaced.draft, "new");
        let mut revised = State::default();
        revised.observe(Some(published(3, "")));
        let attempt = revised.edit("old".to_owned()).unwrap();
        assert!(revised.observe(Some(published(4, "owner"))).is_none());
        assert_eq!(revised.phase, Phase::Idle);
        assert_eq!(revised.draft, "owner");
        let late = revised.finish(
            attempt.ticket,
            &scope(),
            Ok(SnapshotRevision::new(4)),
            Some(published(4, "owner")),
        );
        assert!(late.outgoing.is_none());
        assert_eq!(revised.phase, Phase::Idle);
    }
}
