//! The Rules page's tracer panel: the query draft and run button
//! driving the shared trace actions model, the snapshot presets,
//! the decision-chain facts from the shared projection, and the
//! reverse-apply override section (prepare, confirm, apply,
//! cancel) over the same model. Nothing here holds a second copy
//! of any trace fact; every phase answer comes from the model.

use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::rule_trace_run::{RuleTraceOperationId, RuleTraceRequest};
use infiltrator_contract::rule_tracer::{RuleTracerSnapshot, TracerRuleOverride};
use infiltrator_presentation::rule_trace_actions::RuleTraceActions;
use infiltrator_presentation::rule_trace_projection::{
    present_chain, stage_text, trace_headline, trace_provenance, trace_status,
};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_ports::error::PortError;
use lurker_ui_presentation::copy::interpolate;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::components::field::styled_input;
use crate::store;

/// Fold one dispatch result into the unit result the shared trace
/// actions machine finishes with: any produced/accepted completion
/// is success, a typed rejection travels through, other host
/// failures become an honest not-ready failure.
pub(super) fn trace_result(result: Result<CommandResult, PortError>) -> Result<(), Failure> {
    match result {
        Ok(_) => Ok(()),
        Err(PortError::Rejected(failure)) => Err(failure),
        Err(other) => Err(Failure::new(ErrorCode::NotReady, other.to_string(), true)),
    }
}

/// Dispatch one begun trace operation and fold its completion back
/// into the shared actions model.
fn run_trace(
    trace_actions: Signal<RuleTraceActions>,
    operation: RuleTraceOperationId,
    request: RuleTraceRequest,
) {
    spawn(async move {
        let intent = CommandIntent::SimulateRuleTrace { operation, request };
        let result = trace_result(store::dispatch(intent).await);
        trace_actions.update(|actions| {
            actions.finish(operation, result);
        });
    });
}

/// The effective override target: the typed draft trimmed wins;
/// an empty draft falls back to the snapshot's suggested target.
pub(super) fn override_target_value(typed: &str, suggested: Option<&str>) -> Option<String> {
    let typed = typed.trim();
    if !typed.is_empty() {
        return Some(typed.to_owned());
    }
    suggested
        .map(str::trim)
        .filter(|candidate| !candidate.is_empty())
        .map(str::to_owned)
}

/// Dispatch one begun override operation and fold its completion
/// back into the shared actions model.
fn run_override(
    trace_actions: Signal<RuleTraceActions>,
    operation: RuleTraceOperationId,
    request: TracerRuleOverride,
) {
    spawn(async move {
        let intent = CommandIntent::ApplyTracerRuleOverride { request };
        let result = trace_result(store::dispatch(intent).await);
        trace_actions.update(|actions| {
            actions.finish_override(operation, result);
        });
    });
}

/// The tracer panel: query draft plus run button driving the
/// shared actions model, preset shortcuts from the snapshot, the
/// shared status/provenance lines, and the decision chain facts.
pub(super) fn tracer_panel(
    trace_actions: Signal<RuleTraceActions>,
    trace_query: Signal<String>,
    override_target: Signal<String>,
) -> impl IntoElement {
    let presets: Vec<(String, String)> = store::snapshot()
        .and_then(|snapshot| snapshot.pages.rules.data)
        .map(|data| {
            data.tracer
                .presets
                .iter()
                .map(|preset| (preset.label.clone(), preset.query.clone()))
                .collect()
        })
        .unwrap_or_default();
    let mut preset_row = view().flex_row().flex_wrap().gap_2();
    for (label, preset_query) in presets {
        preset_row = preset_row.child(
            button()
                .on_press(move || trace_query.set(preset_query.clone()))
                .px_2()
                .py_1()
                .rounded(move || theme().radius)
                .child(text(label).text_color(move || theme().foreground)),
        );
    }
    let panel = view()
        .test_id("rules-tracer-panel")
        .flex_col()
        .gap_2()
        .child(
            text(move || store::tr("rule_tracer_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    styled_input()
                        .test_id("rules-tracer-query")
                        .value(move || trace_query.get())
                        .on_change(move |text: &str| trace_query.set(text.to_owned()))
                        .placeholder(store::tr("rule_tracer_placeholder"))
                        .px_3()
                        .py_2(),
                )
                .child(
                    button()
                        .test_id("rules-tracer-run")
                        .on_press(move || {
                            let mut pending = None;
                            trace_actions.update(|actions| {
                                actions.set_query(trace_query.get());
                                pending = actions.begin().ok();
                            });
                            if let Some((operation, request)) = pending {
                                run_trace(trace_actions, operation, request);
                            }
                        })
                        .px_3()
                        .py_2()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(move || store::tr("rule_tracer_btn"))
                                .text_color(move || theme().foreground),
                        ),
                ),
        )
        .child(preset_row)
        .child(
            text(move || {
                let actions = trace_actions.get();
                trace_status(&actions, &Lang(&store::locale()))
            })
            .text_color(move || theme().foreground),
        )
        .child(
            text(move || {
                let actions = trace_actions.get();
                trace_provenance(&actions, &Lang(&store::locale()))
            })
            .text_color(move || theme().muted_foreground),
        );
    let result =
        computed(|| store::read(|s| s?.pages.rules.data.as_ref().map(|d| d.tracer.clone())));
    panel.child(dynamic(move || {
        let mut panel = view().flex_col().gap_2();
        let report = result.get();
        let chain = report
            .as_ref()
            .and_then(|report| report.decision_chain.clone());
        if let Some(chain) = chain {
            panel = panel.child(
                text(trace_headline(Some(&chain), &Lang(&store::locale())))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || theme().foreground),
            );
            let presented = present_chain(&chain, &Lang(&store::locale()));
            for node in &presented.nodes {
                panel = panel.child(
                    text(stage_text(node, &Lang(&store::locale())))
                        .text_color(move || theme().muted_foreground),
                );
            }
            if chain.is_fallback {
                panel = panel.child(
                    text(move || store::tr("rule_tracer_fallback_desc"))
                        .text_color(move || theme().muted_foreground),
                );
            }
        }
        if let Some(report) = report {
            panel = panel.child(override_section(report, trace_actions, override_target));
        }
        panel
    }))
}

/// The override section under the decision chain: the prepare row
/// (target draft plus button) only while the snapshot publishes a
/// concrete hit that can be reverse-applied, and the confirmation
/// row whenever the shared model holds a pending confirmation or
/// a failed override attempt. Every gate still belongs to the
/// shared model; the row merely stops offering what the snapshot
/// already rules out.
fn override_section(
    report: RuleTracerSnapshot,
    trace_actions: Signal<RuleTraceActions>,
    override_target: Signal<String>,
) -> impl IntoElement {
    let mut section = view().flex_col().gap_2();
    let can_prepare = report.can_reverse_apply
        && report
            .decision_chain
            .as_ref()
            .is_some_and(|chain| chain.hit_rule_index.is_some() && !chain.is_fallback);
    if can_prepare {
        let report_for_prepare = report.clone();
        section = section.child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    styled_input()
                        .test_id("rules-override-target")
                        .value(move || override_target.get())
                        .on_change(move |text: &str| override_target.set(text.to_owned()))
                        .placeholder(store::tr("tracer_override_placeholder"))
                        .px_3()
                        .py_2(),
                )
                .child(
                    button()
                        .test_id("rules-override-prepare")
                        .on_press(move || {
                            let Some(target) = override_target_value(
                                &override_target.get(),
                                report_for_prepare.suggested_override_target.as_deref(),
                            ) else {
                                return;
                            };
                            let Some(index) = report_for_prepare
                                .decision_chain
                                .as_ref()
                                .and_then(|chain| chain.hit_rule_index)
                            else {
                                return;
                            };
                            trace_actions.update(|actions| {
                                actions.prepare_override(&report_for_prepare, index, target);
                            });
                        })
                        .px_3()
                        .py_2()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(move || store::tr("tracer_override_label"))
                                .text_color(move || theme().foreground),
                        ),
                ),
        );
    }
    section = section.child(
        when(
            move || {
                let actions = trace_actions.get();
                actions.confirmation().is_some() || actions.override_failure().is_some()
            },
            move || override_confirm(trace_actions),
        )
        .otherwise(view),
    );
    section
}

/// The confirmation row for a prepared (or failed) override: the
/// shared detail line naming profile, rule and new target, the
/// running or failure line, and apply/cancel over the shared
/// model. Apply begins the override (retry included) and folds
/// the dispatch completion back through `finish_override`.
fn override_confirm(trace_actions: Signal<RuleTraceActions>) -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .child(
            text(move || store::tr("rule_trace_confirm_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(
            text(move || {
                let actions = trace_actions.get();
                match actions.confirmation() {
                    Some(request) => interpolate(
                        &store::tr("rule_trace_confirm_detail"),
                        &[
                            ("profile", request.expected_source.profile.as_str()),
                            ("rule", request.expected_rule.as_str()),
                            ("target", request.new_target.as_str()),
                        ],
                    ),
                    None => String::new(),
                }
            })
            .text_color(move || theme().muted_foreground),
        )
        .child(
            text(move || {
                let actions = trace_actions.get();
                if actions.override_pending_operation().is_some() {
                    store::tr("rule_trace_apply_running")
                } else {
                    actions
                        .override_failure()
                        .map(|failure| failure.message.clone())
                        .unwrap_or_default()
                }
            })
            .text_color(move || theme().muted_foreground),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    button()
                        .test_id("rules-override-apply")
                        .on_press(move || {
                            let mut pending = None;
                            trace_actions.update(|actions| {
                                pending = actions.begin_override();
                            });
                            if let Some((operation, request)) = pending {
                                run_override(trace_actions, operation, request);
                            }
                        })
                        .px_3()
                        .py_2()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(move || store::tr("rule_trace_confirm_apply"))
                                .text_color(move || theme().foreground),
                        ),
                )
                .child(
                    button()
                        .on_press(move || {
                            trace_actions.update(|actions| {
                                actions.cancel_override();
                            });
                        })
                        .px_3()
                        .py_2()
                        .rounded(move || theme().radius)
                        .child(
                            text(move || store::tr("modal_cancel"))
                                .text_color(move || theme().foreground),
                        ),
                ),
        )
}
