//! Transient presentation state. The only mode readbacks come from the
//! rendered owner's snapshot or from that owner's validated typed receipt.

use infiltrator_contract::command_output::CommandOutput;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::routing_intent::{
    RoutingIntent, RoutingIntentSnapshot, RoutingIntentStatus,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Observed {
    pub(super) scope: Option<CoreScope>,
    pub(super) value: RoutingIntentSnapshot,
    pub(super) read: bool,
    pub(super) write: bool,
    pub(super) unsupported: bool,
    pub(super) revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Request {
    Read,
    Write(RoutingIntent),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Attempt {
    pub(super) scope: CoreScope,
    pub(super) request: Request,
    based_on: RoutingIntentSnapshot,
}

impl Attempt {
    fn create(
        observed: &Observed,
        based_on: RoutingIntentSnapshot,
        request: Request,
    ) -> Option<Self> {
        let attempt = Self {
            scope: observed.scope.clone()?,
            request,
            based_on,
        };
        attempt
            .allowed(observed, &attempt.based_on)
            .then_some(attempt)
    }

    fn owner_matches(&self, observed: &Observed) -> bool {
        observed
            .scope
            .as_ref()
            .is_some_and(|scope| same_activation(scope, &self.scope))
    }

    fn allowed(&self, observed: &Observed, current: &RoutingIntentSnapshot) -> bool {
        self.owner_matches(observed)
            && match &self.request {
                Request::Read => observed.read,
                Request::Write(target) => {
                    observed.write
                        && current.is_intent_selectable(target)
                        && current.current.as_ref() != Some(target)
                        && current.current == self.based_on.current
                }
            }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Review(Attempt),
    Pending(Attempt),
    Failed(Attempt, Failure),
    Stale,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Panel {
    Idle,
    Review(RoutingIntent),
    Pending,
    Failed {
        request: Option<Request>,
        failure: Failure,
        retry: bool,
    },
    Stale,
}

/// A receipt can bridge the delay to the next authoritative surface sample.
/// It never overrides a different (even same-Core) subsequent sample.
#[derive(Clone, PartialEq, Eq)]
struct Receipt {
    stamp: Observed,
    value: RoutingIntentSnapshot,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Workbench {
    phase: Phase,
    receipt: Option<Receipt>,
    dismissed_auth: Option<CoreScope>,
}

impl Workbench {
    fn effective(&self, observed: &Observed) -> RoutingIntentSnapshot {
        self.receipt
            .as_ref()
            .filter(|receipt| &receipt.stamp == observed)
            .map(|receipt| receipt.value.clone())
            .unwrap_or_else(|| observed.value.clone())
    }

    pub(super) fn readback(&self, observed: &Observed) -> RoutingIntentSnapshot {
        let mut current = self.effective(observed);
        match &self.phase {
            Phase::Pending(attempt) if attempt.owner_matches(observed) => {
                current.status = RoutingIntentStatus::Pending;
            }
            Phase::Failed(attempt, failure)
                if attempt.request == Request::Read && attempt.owner_matches(observed) =>
            {
                current.status = RoutingIntentStatus::Failed;
                current.failure = Some(failure.clone());
            }
            _ => {}
        }
        current
    }

    pub(super) fn panel(&self, observed: &Observed) -> Panel {
        match &self.phase {
            Phase::Idle => {
                self.auth_failure(observed)
                    .map_or(Panel::Idle, |failure| Panel::Failed {
                        request: None,
                        failure,
                        retry: false,
                    })
            }
            Phase::Review(attempt) if attempt.allowed(observed, &self.effective(observed)) => {
                match &attempt.request {
                    Request::Write(target) => Panel::Review(target.clone()),
                    Request::Read => Panel::Stale,
                }
            }
            Phase::Pending(_) => Panel::Pending,
            Phase::Failed(attempt, failure) if attempt.owner_matches(observed) => Panel::Failed {
                request: Some(attempt.request.clone()),
                failure: failure.clone(),
                retry: self.retry(observed).is_some(),
            },
            Phase::Review(_) | Phase::Failed(_, _) | Phase::Stale => Panel::Stale,
        }
    }

    pub(super) fn review(&mut self, observed: &Observed, target: RoutingIntent) {
        if self.panel(observed) == Panel::Idle
            && let Some(attempt) =
                Attempt::create(observed, self.effective(observed), Request::Write(target))
        {
            self.phase = Phase::Review(attempt);
        }
    }

    pub(super) fn confirm(&self, observed: &Observed) -> Option<Attempt> {
        match &self.phase {
            Phase::Review(attempt) if attempt.allowed(observed, &self.effective(observed)) => {
                Some(attempt.clone())
            }
            _ => None,
        }
    }

    pub(super) fn refresh(&self, observed: &Observed) -> Option<Attempt> {
        (self.panel(observed) == Panel::Idle)
            .then(|| Attempt::create(observed, self.effective(observed), Request::Read))
            .flatten()
    }

    pub(super) fn retry(&self, observed: &Observed) -> Option<Attempt> {
        match &self.phase {
            Phase::Failed(attempt, failure)
                if failure.retryable
                    && !needs_controller_settings(failure)
                    && attempt.allowed(observed, &self.effective(observed)) =>
            {
                Some(attempt.clone())
            }
            _ => None,
        }
    }

    pub(super) fn begin(&mut self, attempt: Attempt) {
        self.phase = Phase::Pending(attempt);
    }

    pub(super) fn finish(&mut self, observed: &Observed, result: Result<CommandOutput, Failure>) {
        let Phase::Pending(attempt) = &self.phase else {
            return;
        };
        if !attempt.owner_matches(observed) {
            self.phase = Phase::Stale;
            self.receipt = None;
            return;
        }
        match result.and_then(verified_readback) {
            Ok(value) => {
                // If a newer owner sample already differs from the basis,
                // use that sample rather than overwriting it with a delayed
                // earlier receipt. A receipt also cannot restore a disabled
                // operation, e.g. if the core stopped while it was running.
                let supported = match &attempt.request {
                    Request::Read => observed.read,
                    Request::Write(_) => observed.write,
                };
                self.receipt =
                    (supported && self.effective(observed) == attempt.based_on).then(|| Receipt {
                        stamp: observed.clone(),
                        value,
                    });
                self.phase = Phase::Idle;
                self.dismissed_auth = None;
            }
            Err(failure) => self.phase = Phase::Failed(attempt.clone(), failure),
        }
    }

    pub(super) fn dismiss(&mut self, observed: &Observed) {
        if !matches!(self.phase, Phase::Pending(_)) {
            if observed
                .value
                .failure
                .as_ref()
                .is_some_and(needs_controller_settings)
            {
                self.dismissed_auth = observed.scope.clone();
            }
            self.phase = Phase::Idle;
        }
    }

    pub(super) fn auth_has_recovered(&self, observed: &Observed) -> bool {
        self.dismissed_auth.as_ref().is_some_and(|dismissed| {
            !observed
                .scope
                .as_ref()
                .is_some_and(|scope| same_activation(scope, dismissed))
                || !observed
                    .value
                    .failure
                    .as_ref()
                    .is_some_and(needs_controller_settings)
        })
    }

    pub(super) fn forget_dismissed_auth(&mut self) {
        self.dismissed_auth = None;
    }

    fn auth_failure(&self, observed: &Observed) -> Option<Failure> {
        let scope = observed.scope.as_ref()?;
        if self
            .dismissed_auth
            .as_ref()
            .is_some_and(|old| same_activation(old, scope))
        {
            return None;
        }
        self.effective(observed)
            .failure
            .filter(needs_controller_settings)
    }
}

pub(super) fn needs_controller_settings(failure: &Failure) -> bool {
    matches!(
        failure.code,
        ErrorCode::Authentication | ErrorCode::Permission
    )
}

fn same_activation(a: &CoreScope, b: &CoreScope) -> bool {
    a.identity.same_instance(&b.identity)
        && a.generation == b.generation
        && a.session_token == b.session_token
}

fn verified_readback(output: CommandOutput) -> Result<RoutingIntentSnapshot, Failure> {
    match output {
        CommandOutput::RoutingIntentApplied { observed } => Ok(RoutingIntentSnapshot {
            current: Some(observed),
            status: RoutingIntentStatus::Ready,
            failure: None,
        }),
        CommandOutput::RoutingIntentObserved { snapshot }
            if snapshot.status == RoutingIntentStatus::Ready
                && snapshot.current.is_some()
                && snapshot.failure.is_none() =>
        {
            Ok(snapshot)
        }
        CommandOutput::RoutingIntentObserved { snapshot } => {
            Err(snapshot.failure.unwrap_or_else(|| {
                if snapshot.status == RoutingIntentStatus::Unsupported {
                    Failure::unsupported("The core does not support routing intent observation")
                } else {
                    Failure::new(ErrorCode::NotReady, "No routing mode was observed", true)
                }
            }))
        }
        _ => Err(Failure::new(
            ErrorCode::InvalidState,
            "The owner did not return a routing intent readback",
            false,
        )),
    }
}
