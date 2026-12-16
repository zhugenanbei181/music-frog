//! Bulk rules-provider refresh. The controller owns the operation and
//! inventory. Review and retry never outlive the observed target set.

use infiltrator_contract::command::CommandResult;
use infiltrator_contract::core_capabilities::{CapabilityAccess, CoreOperation, ProviderOperation};
use infiltrator_contract::rule_provider_snapshot::RuleProviderControllerReference;
use infiltrator_contract::shared_copy::SharedCopyKey;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::rule_provider_projection::provider_cache_line;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageStatus;
use lurker_core_contract::redact::redact_line;
use lurker_ui_presentation::copy::interpolate;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

use super::refresh_all_intent;
use crate::store;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Inventory {
    scope: CoreScope,
    targets: Vec<RuleProviderControllerReference>,
}

fn candidate(snapshot: Option<&SurfaceSnapshot>) -> Option<Inventory> {
    let s = snapshot?;
    if s.pages.rules.status != PageStatus::Ready
        || store::capability(s, CoreOperation::Provider(ProviderOperation::ListRule)).is_none()
        || store::capability(s, CoreOperation::Provider(ProviderOperation::UpdateRule))
            != Some(CapabilityAccess::Supported)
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
        .filter_map(|provider| provider.controller.as_ref())
        .filter(|reference| reference.id.engine_id() == &scope.identity.engine)
        .cloned()
        .collect();
    targets.sort_by(|a, b| a.id.name().cmp(b.id.name()));
    (!targets.is_empty()).then_some(Inventory { scope, targets })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Refresh {
    #[default]
    Idle,
    Review(Inventory),
    Running(Inventory),
    Failed {
        inventory: Inventory,
        failure: Failure,
    },
    Completed(CoreScope),
}

pub(super) fn panel() -> impl IntoElement {
    let state = signal(Refresh::Idle);
    let owner = Owner::current();
    let current = computed(|| store::read(candidate));
    let scope = computed(|| store::read(|s| s?.core.scope()));
    effect(move || {
        // A new owner cannot inherit feedback or a review of its predecessor.
        scope.get();
        state.set(Refresh::Idle);
    });
    view()
        .flex_col()
        .gap_2()
        .child(
            text(|| {
                store::read(|s| {
                    s.and_then(|s| s.pages.rules.data.as_ref())
                        .map(|page| {
                            redact_line(
                                &provider_cache_line(&page.provider_cache, &Lang(&store::locale())),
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
                .on_press(move || {
                    if !state
                        .with(|phase| matches!(phase, Refresh::Running(_) | Refresh::Review(_)))
                        && let Some(inventory) = store::read(candidate)
                    {
                        state.set(Refresh::Review(inventory));
                    }
                })
                .disabled(move || {
                    current.with(Option::is_none)
                        || state.with(|p| matches!(p, Refresh::Running(_) | Refresh::Review(_)))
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
        .child(dynamic(move || body(state, current, owner)))
}

fn body(
    state: Signal<Refresh>,
    current: Memo<Option<Inventory>>,
    owner: Owner,
) -> impl IntoElement {
    let phase = state.get();
    let mut card = view().flex_col().gap_2();
    let line = match phase {
        Refresh::Idle if current.with(Option::is_none) => {
            store::tr("rules_provider_refresh_unavailable")
        }
        Refresh::Idle => String::new(),
        Refresh::Running(_) => store::tr("gesture_pull_refreshing"),
        Refresh::Completed(_) => store::tr("rules_provider_refresh_completed"),
        Refresh::Review(inventory) => {
            let valid = current.with(|latest| latest.as_ref() == Some(&inventory));
            let names = inventory
                .targets
                .iter()
                .map(|r| r.id.name())
                .collect::<Vec<_>>()
                .join(", ");
            card = card.child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(action(
                        "rules-provider-refresh-confirm",
                        "common_confirm",
                        !valid,
                        move || run(state, owner),
                    ))
                    .child(action(
                        "rules-provider-refresh-cancel",
                        "btn_cancel",
                        false,
                        move || {
                            if state.with(|p| matches!(p, Refresh::Review(_))) {
                                state.set(Refresh::Idle);
                            }
                        },
                    )),
            );
            if valid {
                interpolate(
                    &store::tr("rules_provider_refresh_review"),
                    &[("providers", &names)],
                )
            } else {
                store::tr("rules_provider_refresh_stale")
            }
        }
        Refresh::Failed { inventory, failure } => {
            if failure.retryable && current.with(|latest| latest.as_ref() == Some(&inventory)) {
                card = card.child(action(
                    "rules-provider-refresh-retry",
                    SharedCopyKey::CommonRetry.key(),
                    false,
                    move || run(state, owner),
                ));
            }
            interpolate(
                &store::tr("rules_provider_refresh_failed"),
                &[("reason", &redact_line(&failure.message, &[]))],
            )
        }
    };
    // Feedback is placed directly under the action that generated it.
    view()
        .flex_col()
        .gap_2()
        .child(
            text(line)
                .test_id("rules-provider-refresh-status")
                .text_color(|| theme().foreground),
        )
        .child(card)
}

fn action<F: Fn() + 'static>(
    id: &str,
    copy: &'static str,
    disabled: bool,
    press: F,
) -> impl IntoElement + use<F> {
    button()
        .test_id(id)
        .on_press(press)
        .disabled(disabled)
        .px_3()
        .py_2()
        .rounded(|| theme().radius)
        .bg(|| theme().sidebar_accent)
        .child(text(move || store::tr(copy)).text_color(|| theme().foreground))
}

fn run(state: Signal<Refresh>, owner: Owner) {
    let inventory = match state.get_untracked() {
        Refresh::Review(inventory) => inventory,
        Refresh::Failed { inventory, failure } if failure.retryable => inventory,
        _ => return,
    };
    if store::read(candidate).as_ref() != Some(&inventory) {
        return;
    }
    state.set(Refresh::Running(inventory.clone()));
    let dispatch = store::dispatch(refresh_all_intent());
    owner.run(|| {
        spawn(async move {
            let reply = dispatch.await;
            if store::read(|s| s?.core.scope()).as_ref() != Some(&inventory.scope)
                || state.get_untracked() != Refresh::Running(inventory.clone())
            {
                return;
            }
            state.set(match reply {
                Ok(CommandResult::Completed { .. }) => Refresh::Completed(inventory.scope),
                outcome => {
                    let failure = match outcome {
                        Err(error) => Failure::from(error),
                        _ => Failure::new(
                            ErrorCode::NotReady,
                            store::tr("rules_provider_refresh_unconfirmed"),
                            false,
                        ),
                    };
                    Refresh::Failed { inventory, failure }
                }
            });
        })
    });
}
