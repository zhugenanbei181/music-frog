//! NSH routing controls project owner observations and validate typed
//! receipts. Only a reviewed, still-current activation can accept a write.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::core_capabilities::{
    CapabilityAccess, CoreOperation, ProxyControlOperation,
};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::routing_intent_projection::{
    from_surface, routing_intent_copy, routing_intent_copy_key,
};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::redact::redact_line;
use lurker_core_contract::routing_intent::{RoutingIntent, RoutingIntentStatus};
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, theme};
use nsh_core::prelude::*;

use super::routing_line;
use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::{nav, route::Route, store};
use infiltrator_contract::design_resources::{IconSemantic, TextRole};

#[path = "routing_intent_state.rs"]
mod state;
use state::{Attempt, Observed, Panel, Request, Workbench};

pub(super) fn card() -> impl IntoElement {
    let owner = Owner::current();
    let observed = computed(|| store::read(observation));
    let state = signal(Workbench::default());
    let readback = computed(move || state.with(|s| s.readback(&observed.get())));
    let panel = computed(move || state.with(|s| s.panel(&observed.get())));
    let idle = move || panel.with(|p| p == &Panel::Idle);
    let mut choices = ui_widgets::segmented_track();
    for (id, target) in [
        ("routing-mode-rules", RoutingIntent::FollowRules),
        ("routing-mode-global", RoutingIntent::RouteAllThroughProxy),
        ("routing-mode-direct", RoutingIntent::BypassProxy),
    ] {
        let label = routing_intent_copy_key(&target);
        let selected = computed({
            let target = target.clone();
            move || readback.with(|s| s.is_drawable() && s.current.as_ref() == Some(&target))
        });
        let blocked = computed({
            let intent = target.clone();
            move || {
                !idle()
                    || !observed.with(|o| o.write)
                    || !readback.with(|s| s.is_intent_selectable(&intent))
                    || selected.get()
            }
        });
        choices = choices.child(
            ui_widgets::segmented_item(
                move || store::tr(label),
                move || selected.get(),
                move || blocked.get(),
                move || {
                    state.update(|s| s.review(&observed.get(), target.clone()));
                },
            )
            .test_id(id),
        );
    }

    // Forget a dismissed ambient auth error when a different controller
    // becomes active or the owner publishes a recovered readback.
    effect(move || {
        let current = observed.get();
        if state.with_untracked(|s| s.auth_has_recovered(&current)) {
            state.update(Workbench::forget_dismissed_auth);
        }
    });

    ui::surface_card()
        .px_4()
        .py_2()
        .gap_2()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .child(ui_widgets::icon_tile(
                            IconSemantic::Target,
                            Tone::Accent,
                            32.0,
                        ))
                        // The card's title and its current mode are two facts,
                        // each in its own text node: the mode also appears in
                        // the segmented choices, so only the titled pair names
                        // the readback unambiguously.
                        .child(
                            text(|| store::tr("overview_routing_intent_title"))
                                .text_size(ui::role_size(TextRole::Caption))
                                .text_color(|| theme().muted_foreground),
                        )
                        .child(
                            text(move || {
                                readback.with(|readback| routing_line(&store::locale(), readback))
                            })
                            .test_id("routing-current")
                            .text_size(ui::role_size(TextRole::BodyStrong))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(|| theme().foreground),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(choices)
                        .child(action_when(
                            "routing-refresh",
                            "refresh",
                            move || !idle() || !observed.with(|s| s.read),
                            move || {
                                let attempt = state.with_untracked(|s| s.refresh(&observed.get()));
                                if let Some(attempt) = attempt {
                                    submit(owner, state, observed, attempt);
                                }
                            },
                        )),
                ),
        )
        .child(when(
            move || idle() && observed.with(|o| o.unsupported),
            || {
                text(|| store::tr("routing_intent_unsupported"))
                    .test_id("routing-unsupported")
                    .text_color(|| theme().muted_foreground)
            },
        ))
        .child(dynamic(move || {
            panel_contents(panel.get(), owner, state, observed)
        }))
}

fn observation(snapshot: Option<&SurfaceSnapshot>) -> Observed {
    let Some(snapshot) = snapshot else {
        return Observed::default();
    };
    let scope = snapshot.core.scope();
    let active = matches!(
        snapshot.core.lifecycle,
        CoreLifecycle::Ready | CoreLifecycle::Running
    ) && scope.is_some();
    let read = active
        && store::capability(
            snapshot,
            CoreOperation::ProxyControl(ProxyControlOperation::GetRoutingIntent),
        )
        .is_some();
    let write = active
        && store::capability(
            snapshot,
            CoreOperation::ProxyControl(ProxyControlOperation::SetRoutingIntent),
        ) == Some(CapabilityAccess::Supported);
    let value = from_surface(snapshot);
    Observed {
        scope,
        read,
        write,
        unsupported: value.status == RoutingIntentStatus::Unsupported
            || (active && !write && snapshot.core_capability_snapshot.data.is_some()),
        value,
        revision: snapshot.revision,
    }
}

#[cfg(test)]
pub(super) fn observed_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    routing_line(locale, &observation(snapshot).value)
}

fn panel_contents(
    panel: Panel,
    owner: Owner,
    state: Signal<Workbench>,
    observed: Memo<Observed>,
) -> impl IntoElement {
    let dismiss = move || state.update(|s| s.dismiss(&observed.get()));
    let guide = move || nav::push(Route::Settings);
    let panel_body = view().flex_col().gap_2();
    match panel {
        Panel::Idle => panel_body,
        Panel::Review(target) => panel_body
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        text(|| store::tr("routing_intent_change_action"))
                            .test_id("routing-review")
                            .text_color(|| theme().foreground),
                    )
                    .child(ui::reactive_badge(
                        move || {
                            let locale = store::locale();
                            routing_intent_copy(&target, &Lang(&locale))
                        },
                        || Tone::Accent,
                    )),
            )
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(action("routing-confirm", "common_confirm", move || {
                        let attempt = state.with_untracked(|s| s.confirm(&observed.get()));
                        if let Some(attempt) = attempt {
                            submit(owner, state, observed, attempt);
                        }
                    }))
                    .child(action("routing-cancel", "cancel", dismiss))
                    .child(action("routing-settings", "routing_intent_settings", guide)),
            ),
        Panel::Pending => panel_body.child(
            text(|| store::tr("routing_intent_updating"))
                .test_id("routing-pending")
                .text_color(|| theme().muted_foreground),
        ),
        Panel::Stale => panel_body
            .child(
                text(|| store::tr("routing_intent_review_stale"))
                    .test_id("routing-stale")
                    .text_color(|| theme().destructive),
            )
            .child(action("routing-dismiss", "routing_intent_dismiss", dismiss)),
        Panel::Failed {
            request,
            failure,
            retry,
        } => {
            let authentication = state::needs_controller_settings(&failure);
            let retry_key = match request {
                Some(Request::Write(_)) => "routing_intent_retry",
                _ => "common_retry",
            };
            let mut buttons = view().flex_row().flex_wrap().gap_2();
            if retry {
                buttons = buttons.child(action("routing-retry", retry_key, move || {
                    let attempt = state.with_untracked(|s| s.retry(&observed.get()));
                    if let Some(attempt) = attempt {
                        submit(owner, state, observed, attempt);
                    }
                }));
            }
            if authentication {
                buttons =
                    buttons.child(action("routing-settings", "routing_intent_settings", guide));
            }
            panel_body
                .child(
                    text(move || failure_line(&store::locale(), request.as_ref(), &failure))
                        .test_id("routing-error")
                        .text_color(|| theme().destructive),
                )
                .child(buttons.child(action("routing-dismiss", "routing_intent_dismiss", dismiss)))
        }
    }
}

fn action(id: &'static str, label: &'static str, press: impl Fn() + 'static) -> impl IntoElement {
    action_when(id, label, || false, press)
}

fn action_when(
    id: &'static str,
    label: &'static str,
    disabled: impl Fn() -> bool + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(id)
        .disabled(disabled)
        .px_3()
        .py_2()
        .rounded(|| theme().radius)
        .bg(|| theme().sidebar_accent)
        .on_press(press)
        .child(text(move || store::tr(label)).text_color(|| theme().foreground))
}

fn submit(owner: Owner, state: Signal<Workbench>, observed: Memo<Observed>, attempt: Attempt) {
    let intent = match &attempt.request {
        Request::Read => CommandIntent::GetRoutingIntent,
        Request::Write(intent) => CommandIntent::SetRoutingIntent {
            intent: intent.clone(),
        },
    };
    let command = store::dispatch_local_output(attempt.scope.clone(), intent);
    state.update(|s| s.begin(attempt));
    // Confirm/retry are in a panel that disappears on Pending. Bind the
    // job to the always-mounted Overview, not the disappearing button.
    owner.run(|| {
        spawn(async move {
            let outcome = command.await;
            state.update(|s| s.finish(&observed.get(), outcome));
            // An exact typed receipt may arrive before the owner mirror's
            // next sample. Do not manufacture a receipt from that sample.
            let _ = store::refresh().await;
        });
    });
}

fn failure_line(locale: &str, request: Option<&Request>, failure: &Failure) -> String {
    let lang = Lang(locale);
    let reason = match failure.code {
        ErrorCode::Authentication => lang.text("routing_intent_token_rejected").into_owned(),
        ErrorCode::Permission => lang.text("routing_intent_unavailable").into_owned(),
        ErrorCode::Unsupported => lang.text("routing_intent_unsupported").into_owned(),
        _ => redact_line(&failure.message, &[])
            .chars()
            .take(256)
            .collect(),
    };
    if let Some(Request::Write(target)) = request {
        let target = routing_intent_copy(target, &lang);
        return interpolate(
            &lang.text("routing_intent_change_failed"),
            &[("target", &target), ("reason", &reason)],
        );
    }
    interpolate(
        &lang.text("routing_intent_read_failed"),
        &[("reason", &reason)],
    )
}
