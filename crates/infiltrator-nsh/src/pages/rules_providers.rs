//! One refresh lifecycle for the current rules-provider inventory. A
//! single-provider request carries both the rendered activation and the
//! controller revision. A terminal reply is not yet the page's readback.

use std::slice::from_ref;

use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::core_capabilities::{CapabilityAccess, CoreOperation, ProviderOperation};
use infiltrator_contract::rule_provider_snapshot::{
    RuleProviderControllerReference, RuleProviderSnapshot,
};
use infiltrator_contract::shared_copy::SharedCopyKey;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::rule_provider_projection::provider_cache_line;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageStatus;
use lurker_core_contract::redact::redact_line;
use lurker_ui_presentation::copy::interpolate;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

use super::{refresh_all_intent, refresh_one_intent};
use crate::store;
use crate::store::local;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Provider {
    scope: CoreScope,
    reference: RuleProviderControllerReference,
}

impl Provider {
    pub(super) fn rendered(scope: &CoreScope, row: &RuleProviderSnapshot) -> Option<Self> {
        let reference = row.controller.as_ref()?;
        (reference.id.name() == row.name && reference.id.engine_id() == &scope.identity.engine)
            .then(|| Self {
                scope: scope.clone(),
                reference: reference.clone(),
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Inventory {
    scope: CoreScope,
    targets: Vec<RuleProviderControllerReference>,
}

fn candidate(snapshot: Option<&SurfaceSnapshot>) -> Option<Inventory> {
    let s = snapshot?;
    if store::capability(s, CoreOperation::Provider(ProviderOperation::UpdateRule))
        != Some(CapabilityAccess::Supported)
    {
        return None;
    }
    observed_inventory(s)
}

fn observed_inventory(s: &SurfaceSnapshot) -> Option<Inventory> {
    if !matches!(
        s.core.lifecycle,
        CoreLifecycle::Ready | CoreLifecycle::Running
    ) || s.pages.rules.status != PageStatus::Ready
        || store::capability(s, CoreOperation::Provider(ProviderOperation::ListRule)).is_none()
    {
        return None;
    }
    let scope = s.core.scope()?;
    let mut targets: Vec<_> = s
        .pages
        .rules
        .data
        .as_ref()?
        .providers
        .iter()
        .filter_map(|provider| Provider::rendered(&scope, provider).map(|p| p.reference))
        .collect();
    targets.sort_by(|a, b| a.id.name().cmp(b.id.name()));
    if targets.is_empty() || targets.windows(2).any(|w| w[0].id == w[1].id) {
        return None;
    }
    Some(Inventory { scope, targets })
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    All(Inventory),
    One(Provider),
}

impl Target {
    fn scope(&self) -> &CoreScope {
        match self {
            Self::All(inventory) => &inventory.scope,
            Self::One(provider) => &provider.scope,
        }
    }

    fn provider_name(&self) -> Option<&str> {
        match self {
            Self::All(_) => None,
            Self::One(provider) => Some(provider.reference.id.name()),
        }
    }

    fn references(&self) -> &[RuleProviderControllerReference] {
        match self {
            Self::All(inventory) => &inventory.targets,
            Self::One(provider) => from_ref(&provider.reference),
        }
    }

    fn intent(&self) -> CommandIntent {
        match self {
            Self::All(_) => refresh_all_intent(),
            Self::One(provider) => refresh_one_intent(provider.reference.clone()),
        }
    }

    fn current(&self, inventory: Option<&Inventory>) -> bool {
        let Some(inventory) = inventory.filter(|inventory| &inventory.scope == self.scope()) else {
            return false;
        };
        match self {
            Self::All(reviewed) => reviewed == inventory,
            Self::One(provider) => inventory.targets.contains(&provider.reference),
        }
    }

    fn has_readback(&self, snapshot: &SurfaceSnapshot, acknowledged_at: u64) -> bool {
        let Some(inventory) = observed_inventory(snapshot).filter(|i| &i.scope == self.scope())
        else {
            return false;
        };
        // A successful refresh may leave facts unchanged (the controller can
        // report the same revision). In that case only a later published
        // snapshot is evidence that the page actually read the inventory.
        self.references().iter().all(|target| {
            inventory.targets.iter().any(|observed| {
                observed.id == target.id
                    && observed.inventory_revision >= target.inventory_revision
                    && (snapshot.revision > acknowledged_at
                        || observed.inventory_revision > target.inventory_revision)
            })
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Attempt {
    sequence: u64,
    target: Target,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Refresh {
    #[default]
    Idle,
    Review(Target),
    Running(Attempt),
    Awaiting {
        attempt: Attempt,
        acknowledged_at: u64,
    },
    Failed(Target, Failure),
    Completed(Target),
}

impl Refresh {
    fn target(&self) -> Option<&Target> {
        match self {
            Self::Idle => None,
            Self::Review(t) | Self::Failed(t, _) | Self::Completed(t) => Some(t),
            Self::Running(a) | Self::Awaiting { attempt: a, .. } => Some(&a.target),
        }
    }

    fn busy(&self) -> bool {
        matches!(
            self,
            Self::Review(_) | Self::Running(_) | Self::Awaiting { .. }
        )
    }
}

#[derive(Clone, Copy)]
pub(super) struct Flow {
    state: Signal<Refresh>,
    current: Memo<Option<Inventory>>,
    names: Memo<Vec<String>>,
    sequence: Signal<u64>,
    owner: Owner,
}

impl Flow {
    pub(super) fn new() -> Self {
        let flow = Self {
            state: signal(Refresh::Idle),
            current: computed(|| store::read(candidate)),
            names: computed(|| {
                store::read(|s| {
                    s.and_then(|s| s.pages.rules.data.as_ref())
                        .map(|page| page.providers.iter().map(|p| p.name.clone()).collect())
                        .unwrap_or_default()
                })
            }),
            sequence: signal(0_u64),
            owner: Owner::current(),
        };
        effect(move || store::read(|snapshot| flow.reconcile(snapshot)));
        flow
    }

    fn reconcile(self, snapshot: Option<&SurfaceSnapshot>) {
        let phase = self.state.get_untracked();
        let Some(target) = phase.target() else {
            return;
        };
        let scope = snapshot.and_then(|s| s.core.scope());
        if scope.as_ref() != Some(target.scope()) {
            self.state.set(Refresh::Idle);
        } else if let Refresh::Awaiting {
            acknowledged_at, ..
        } = &phase
            && snapshot.is_some_and(|s| target.has_readback(s, *acknowledged_at))
        {
            self.state.set(Refresh::Completed(target.clone()));
        }
    }

    fn is_current(target: &Target) -> bool {
        store::read(|s| target.current(candidate(s).as_ref()))
    }

    fn review(self, target: Target) {
        if !self.state.with_untracked(Refresh::busy) && Self::is_current(&target) {
            self.state.set(Refresh::Review(target));
        }
    }

    fn dismiss(self, target: &Target) {
        if self.state.with_untracked(|phase| {
            matches!(phase, Refresh::Review(_) | Refresh::Awaiting { .. })
                && phase.target() == Some(target)
        }) {
            self.state.set(Refresh::Idle);
        }
    }

    fn run(self, target: Target) {
        let reviewed = self.state.with_untracked(|phase| match phase {
            Refresh::Review(active) => active == &target,
            Refresh::Failed(active, failure) => active == &target && failure.retryable,
            _ => false,
        });
        if !reviewed || !Self::is_current(&target) {
            return;
        }
        let sequence = self.sequence.get_untracked().wrapping_add(1);
        self.sequence.set(sequence);
        let command = local::dispatch_local(target.scope().clone(), target.intent());
        let attempt = Attempt { sequence, target };
        self.state.set(Refresh::Running(attempt.clone()));
        self.owner.run(|| {
            spawn(async move {
                let still_running = || {
                    self.state.with_untracked(
                        |phase| matches!(phase, Refresh::Running(active) if active == &attempt),
                    )
                };
                if !still_running() {
                    return;
                }
                if !Self::is_current(&attempt.target) {
                    self.state.set(Refresh::Review(attempt.target));
                    return;
                }
                let reply = command.await;
                let acknowledged_at = store::read(|s| {
                    let s = s?;
                    (s.core.scope().as_ref() == Some(attempt.target.scope())).then_some(s.revision)
                });
                let Some(acknowledged_at) = acknowledged_at.filter(|_| still_running()) else {
                    return;
                };
                self.state.set(match reply {
                    Ok(CommandResult::Completed { .. }) => Refresh::Awaiting {
                        attempt,
                        acknowledged_at,
                    },
                    Err(failure) | Ok(CommandResult::Rejected { failure, .. }) => {
                        Refresh::Failed(attempt.target, failure)
                    }
                    _ => Refresh::Failed(
                        attempt.target,
                        Failure::new(
                            ErrorCode::NotReady,
                            store::tr("rules_provider_refresh_unconfirmed"),
                            false,
                        ),
                    ),
                });
                let _ = store::refresh().await;
                store::read(|s| self.reconcile(s));
            })
        });
    }

    pub(super) fn panel(self) -> impl IntoElement {
        view()
            .flex_col()
            .gap_2()
            .child(
                text(|| {
                    let locale = store::locale();
                    store::read(|s| {
                        s.and_then(|s| s.pages.rules.data.as_ref())
                            .map(|page| {
                                redact_line(
                                    &provider_cache_line(&page.provider_cache, &Lang(&locale)),
                                    &[],
                                )
                            })
                            .unwrap_or_default()
                    })
                })
                .text_color(|| theme().muted_foreground),
            )
            .child(
                button()
                    .test_id("rules-provider-refresh")
                    .self_start()
                    .disabled(move || {
                        self.state.with(Refresh::busy) || self.current.with(Option::is_none)
                    })
                    .on_press(move || {
                        if let Some(current) = store::read(candidate) {
                            self.review(Target::All(current));
                        }
                    })
                    .px_3()
                    .py_2()
                    .rounded(|| theme().radius)
                    .bg(|| theme().sidebar_accent)
                    .child(
                        text(|| store::tr("rules_refresh_providers_action"))
                            .text_color(|| theme().foreground),
                    ),
            )
            .child(dynamic(move || self.feedback(None)))
    }

    pub(super) fn one_button(self, provider: Provider) -> impl IntoElement {
        let target = Target::One(provider);
        let pressed = target.clone();
        button()
            .test_id(&format!(
                "rules-provider-one-{}",
                target.provider_name().unwrap_or_default()
            ))
            .disabled(move || {
                self.state.with(Refresh::busy)
                    || !self.current.with(|latest| target.current(latest.as_ref()))
            })
            .on_press(move || self.review(pressed.clone()))
            .px_2()
            .py_1()
            .rounded(|| theme().radius)
            .bg(|| theme().sidebar_accent)
            .child(text(|| store::tr("refresh")).text_color(|| theme().foreground))
    }

    pub(super) fn row_feedback(self, name: String) -> impl IntoElement {
        dynamic(move || self.feedback(Some(&name)))
    }

    fn feedback(self, row: Option<&str>) -> impl IntoElement + use<> {
        let phase = self.state.get();
        let target = phase.target();
        let visible = match (row, target.and_then(Target::provider_name)) {
            (None, Some(name)) => !self.names.with(|names| names.iter().any(|p| p == name)),
            (Some(row), Some(name)) => row == name,
            (None, None) => true,
            (Some(_), None) => false,
        };
        let mut card = view().flex_col().gap_2();
        if !visible {
            return card;
        }
        let id = target
            .and_then(Target::provider_name)
            .map(|name| format!("rules-provider-one-{name}"))
            .unwrap_or_else(|| "rules-provider-refresh".to_owned());
        let mut actions = view().flex_row().flex_wrap().gap_2();
        let line = match phase {
            Refresh::Idle if self.current.with(Option::is_none) => {
                store::tr("rules_provider_refresh_unavailable")
            }
            Refresh::Idle => return card,
            Refresh::Running(_) => store::tr("gesture_pull_refreshing"),
            Refresh::Completed(_) => store::tr("rules_provider_refresh_completed"),
            Refresh::Review(target) => {
                let valid = self.current.with(|latest| target.current(latest.as_ref()));
                let confirmed = target.clone();
                let cancelled = target.clone();
                actions = actions
                    .child(action(
                        &id,
                        "confirm",
                        "common_confirm",
                        !valid,
                        move || {
                            self.run(confirmed.clone());
                        },
                    ))
                    .child(action(&id, "cancel", "btn_cancel", false, move || {
                        self.dismiss(&cancelled)
                    }));
                if valid {
                    let names = target
                        .references()
                        .iter()
                        .map(|r| r.id.name())
                        .collect::<Vec<_>>()
                        .join(", ");
                    interpolate(
                        &store::tr("rules_provider_refresh_review"),
                        &[("providers", &names)],
                    )
                } else {
                    store::tr("rules_provider_refresh_stale")
                }
            }
            Refresh::Awaiting { attempt, .. } => {
                let cancelled = attempt.target;
                actions = actions.child(action(
                    &id,
                    "dismiss",
                    SharedCopyKey::CommonClose.key(),
                    false,
                    move || self.dismiss(&cancelled),
                ));
                store::tr("runtime_action_accepted")
            }
            Refresh::Failed(target, failure) => {
                if failure.retryable && self.current.with(|latest| target.current(latest.as_ref()))
                {
                    actions = actions.child(action(
                        &id,
                        "retry",
                        SharedCopyKey::CommonRetry.key(),
                        false,
                        move || {
                            self.run(target.clone());
                        },
                    ));
                }
                let reason = redact_line(&failure.message, &[])
                    .chars()
                    .take(300)
                    .collect::<String>();
                interpolate(
                    &store::tr("rules_provider_refresh_failed"),
                    &[("reason", &reason)],
                )
            }
        };
        card = card
            .child(
                text(line)
                    .test_id(&format!("{id}-status"))
                    .text_color(|| theme().foreground),
            )
            .child(actions);
        card
    }
}

fn action<F: Fn() + 'static>(
    id: &str,
    suffix: &str,
    copy: &'static str,
    disabled: bool,
    press: F,
) -> impl IntoElement + use<F> {
    button()
        .test_id(&format!("{id}-{suffix}"))
        .on_press(press)
        .disabled(disabled)
        .px_3()
        .py_2()
        .rounded(|| theme().radius)
        .bg(|| theme().sidebar_accent)
        .child(text(move || store::tr(copy)).text_color(|| theme().foreground))
}
