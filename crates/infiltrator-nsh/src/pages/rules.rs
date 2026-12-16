//! The Rules page: the active profile's rule rows and rule providers
//! from the host's rules snapshot. Each rule row carries its own
//! enable toggle and move buttons as typed intents over its index
//! in the published window. Provider rows carry their own refresh
//! (only when the owner published a controller reference) and
//! unpack actions, and the page head carries refresh-all and
//! purge-cache actions. The head also carries the hit-counter
//! reset (only when the snapshot publishes a rule document to
//! fence it) and the add-custom-rule form. The tracer panel runs
//! the shared trace actions model over its own query draft and
//! renders the snapshot's decision chain. The summary reports the pre-cap total from the
//! snapshot, never the published window length as if it were the
//! whole document.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::rule_edit::RuleMoveDirection;
use infiltrator_contract::rule_provider_snapshot::RuleProviderControllerReference;
use infiltrator_contract::rule_source::RuleSourceIdentity;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::rule_form_binding::form_targets;
use infiltrator_presentation::rule_list_editor::RuleListEditor;
use infiltrator_presentation::rule_trace_actions::RuleTraceActions;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, input, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::store;

#[path = "rules_tracer.rs"]
mod tracer;

pub(crate) fn rules() -> NavPage {
    let heading = store::tr("nav_rules");
    let draft_type = signal(String::new());
    let draft_payload = signal(String::new());
    let draft_target = signal(None::<RuleChoice>);
    let trace_actions = signal(RuleTraceActions::default());
    let trace_query = signal(String::new());
    let override_target = signal(String::new());
    // Fold every published trace execution into the shared actions
    // model so its phase answers (pending/readback/failure) always
    // describe the newest owner readback.
    effect(move || {
        let Some(snapshot) = store::snapshot() else {
            return;
        };
        let execution = snapshot.rule_trace.clone();
        trace_actions.update(|actions| {
            actions.observe(execution);
        });
    });
    let rows = computed(move || {
        let snapshot = store::snapshot();
        rows_for(&store::locale(), snapshot.as_ref())
    });
    let has_data = computed(move || {
        store::snapshot().is_some_and(|snapshot| snapshot.pages.rules.data.is_some())
    });
    let has_document = computed(move || {
        store::snapshot().is_some_and(|snapshot| {
            snapshot
                .pages
                .rules
                .data
                .as_ref()
                .is_some_and(|data| data.document.is_some())
        })
    });
    nav_page()
        .title(heading.clone())
        .header(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_3()
                .p_3()
                .border_b_1()
                .border_b_color(move || theme().border)
                .child(
                    text(move || store::tr("nav_rules"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                ),
        )
        .child(
            scroll().test_id("rules-viewport").flex_1().child(
                view()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .child(
                        text(move || {
                            let snapshot = store::snapshot();
                            summary_line(&store::locale(), snapshot.as_ref())
                        })
                        .text_color(move || theme().muted_foreground),
                    )
                    .child(
                        when(
                            move || has_data.get(),
                            move || {
                                view()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        view()
                                            .flex_row()
                                            .flex_wrap()
                                            .gap_2()
                                            .child(refresh_all_button())
                                            .child(purge_cache_button())
                                            .child(
                                                when(move || has_document.get(), reset_hits_button)
                                                    .otherwise(view),
                                            ),
                                    )
                                    .child(add_form(draft_type, draft_payload, draft_target))
                            },
                        )
                        .otherwise(view),
                    )
                    .child(each(
                        move || rows.get(),
                        |row: &Row| row.key(),
                        |row, _depth| {
                            dynamic(move || match row.get() {
                                Row::Section { title } => view().child(
                                    text(title)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(move || theme().foreground),
                                ),
                                Row::Notice { text: notice } => view().child(
                                    text(notice).text_color(move || theme().muted_foreground),
                                ),
                                Row::Provider {
                                    label,
                                    detail,
                                    reference,
                                } => {
                                    let mut line =
                                        view()
                                            .flex_row()
                                            .flex_wrap()
                                            .items_center()
                                            .gap_2()
                                            .px_3()
                                            .py_2()
                                            .child(
                                                view()
                                                    .flex_col()
                                                    .gap_1()
                                                    .flex_1()
                                                    .child(
                                                        text(label.clone())
                                                            .text_color(move || theme().foreground),
                                                    )
                                                    .child(text(detail).text_color(move || {
                                                        theme().muted_foreground
                                                    })),
                                            );
                                    if let Some(reference) = reference {
                                        line = line.child(refresh_button(reference));
                                    }
                                    line.child(unpack_button(label))
                                }
                                Row::Rule {
                                    index,
                                    label,
                                    detail,
                                    enabled,
                                    can_move_up,
                                    can_move_down,
                                } => view()
                                    .flex_row()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_2()
                                    .px_3()
                                    .py_2()
                                    .child(
                                        view()
                                            .flex_col()
                                            .gap_1()
                                            .flex_1()
                                            .child(
                                                text(label).text_color(move || theme().foreground),
                                            )
                                            .child(
                                                text(detail)
                                                    .text_color(move || theme().muted_foreground),
                                            ),
                                    )
                                    .child(toggle_button(index, enabled))
                                    .child(
                                        when(
                                            move || can_move_up,
                                            move || move_button(index, RuleMoveDirection::Up),
                                        )
                                        .otherwise(view),
                                    )
                                    .child(
                                        when(
                                            move || can_move_down,
                                            move || move_button(index, RuleMoveDirection::Down),
                                        )
                                        .otherwise(view),
                                    ),
                            })
                        },
                    ))
                    .child(
                        when(
                            move || has_data.get(),
                            move || {
                                tracer::tracer_panel(trace_actions, trace_query, override_target)
                            },
                        )
                        .otherwise(view),
                    ),
            ),
        )
}

/// One rendered line: a section header, one rule with its row
/// actions' facts, one provider, or a notice. A rule's index is
/// its position in the published window, the same index the typed
/// toggle/move intents act on.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Section {
        title: String,
    },
    Rule {
        index: usize,
        label: String,
        detail: String,
        enabled: bool,
        can_move_up: bool,
        can_move_down: bool,
    },
    Provider {
        label: String,
        detail: String,
        reference: Option<RuleProviderControllerReference>,
    },
    Notice {
        text: String,
    },
}

impl Row {
    fn key(&self) -> String {
        match self {
            Self::Section { title } => format!("section:{title}"),
            Self::Rule { index, label, .. } => format!("rule:{index}:{label}"),
            Self::Provider { label, .. } => format!("provider:{label}"),
            Self::Notice { text } => format!("notice:{text}"),
        }
    }
}

/// The typed enable-toggle intent for one rule row.
fn toggle_intent(index: usize) -> CommandIntent {
    CommandIntent::ToggleRuleEnabled { index }
}

/// The typed move intent for one rule row in one direction.
fn move_intent(index: usize, direction: RuleMoveDirection) -> CommandIntent {
    CommandIntent::MoveRule { index, direction }
}

fn dispatch_intent(intent: CommandIntent) {
    spawn(async move {
        if let Err(error) = store::dispatch(intent).await {
            log::warn!("nsh rules: dispatch failed: {error}");
        }
    });
}

/// One rule's enable toggle; selected exactly while the snapshot
/// reports the rule enabled, and its word names the press's effect.
fn toggle_button(index: usize, enabled: bool) -> impl IntoElement {
    let key = if enabled {
        "overview_toggle_disable"
    } else {
        "overview_toggle_enable"
    };
    button()
        .selected(enabled)
        .on_press(move || dispatch_intent(toggle_intent(index)))
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(text(move || store::tr(key)).text_color(move || theme().foreground))
}

/// One rule's one-step move button in the given direction.
fn move_button(index: usize, direction: RuleMoveDirection) -> impl IntoElement {
    let glyph = match direction {
        RuleMoveDirection::Up => "↑",
        RuleMoveDirection::Down => "↓",
    };
    button()
        .on_press(move || dispatch_intent(move_intent(index, direction)))
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(text(glyph).text_color(move || theme().foreground))
}

/// The typed refresh-all intent for the page head.
fn refresh_all_intent() -> CommandIntent {
    CommandIntent::RefreshRuleProviders
}

/// The typed refresh intent for one provider row, carrying the
/// exact controller reference the snapshot published for it.
fn refresh_one_intent(reference: RuleProviderControllerReference) -> CommandIntent {
    CommandIntent::RefreshRuleProvider { reference }
}

/// The typed unpack intent for one provider row, by its name.
fn unpack_intent(name: &str) -> CommandIntent {
    CommandIntent::UnpackRuleProvider {
        provider_name: name.to_owned(),
    }
}

/// The typed purge-cache intent for the page head.
fn purge_cache_intent() -> CommandIntent {
    CommandIntent::PurgeRuleProviderCache
}

/// The refresh-all page-head button.
fn refresh_all_button() -> impl IntoElement {
    button()
        .on_press(|| dispatch_intent(refresh_all_intent()))
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(
            text(move || store::tr("rules_refresh_providers_action"))
                .text_color(move || theme().foreground),
        )
}

/// The purge-cache page-head button.
fn purge_cache_button() -> impl IntoElement {
    button()
        .on_press(|| dispatch_intent(purge_cache_intent()))
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(
            text(move || store::tr("provider_btn_purge_cache"))
                .text_color(move || theme().foreground),
        )
}

/// The typed hit-counter reset intent, fenced to the exact rule
/// document source the snapshot published. Without a published
/// document there is nothing honest to fence, so no intent.
fn reset_hits_intent(snapshot: &SurfaceSnapshot) -> Option<CommandIntent> {
    let document = snapshot.pages.rules.data.as_ref()?.document.as_ref()?;
    Some(CommandIntent::ResetRuleHitCounters {
        expected_source: document.source.clone(),
    })
}

/// The typed add-custom-rule intent from the three draft fields.
/// Every field must be non-empty after trimming; the owner applies
/// the shared logical-rule validation to what remains.
fn add_rule_intent(rule_type: &str, payload: &str, target: &str) -> Option<CommandIntent> {
    let rule_type = rule_type.trim();
    let payload = payload.trim();
    let target = target.trim();
    if rule_type.is_empty() || payload.is_empty() || target.is_empty() {
        return None;
    }
    Some(CommandIntent::AddCustomRule {
        rule_type: rule_type.to_owned(),
        payload: payload.to_owned(),
        target: target.to_owned(),
    })
}

/// The hit-counter reset button, present only while the snapshot
/// publishes a rule document to fence the reset.
fn reset_hits_button() -> impl IntoElement {
    button()
        .on_press(|| {
            let snapshot = store::snapshot();
            let Some(intent) = snapshot.as_ref().and_then(reset_hits_intent) else {
                return;
            };
            dispatch_intent(intent);
        })
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(
            text(move || store::tr("rules_reset_hit_counters"))
                .text_color(move || theme().foreground),
        )
}

/// One draft text field bound to its signal.
fn draft_input(draft: Signal<String>, placeholder_key: &'static str) -> impl IntoElement {
    input()
        .value(move || draft.get())
        .on_change(move |text: &str| draft.set(text.to_owned()))
        .placeholder(store::tr(placeholder_key))
        .px_3()
        .py_2()
}

/// The document's source hash binds a choice to a specific profile
/// revision. A recycled target name does not authorize an old selection.
#[derive(Clone, Debug, PartialEq, Eq)]
struct RuleChoice {
    source: RuleSourceIdentity,
    target: String,
}

fn target_choices(snapshot: Option<&SurfaceSnapshot>) -> Vec<RuleChoice> {
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let mut editor = RuleListEditor::default();
    editor.observe_page(&snapshot.pages.rules);
    if !editor.editable() {
        return Vec::new();
    }
    let Some(base) = editor.base.as_ref() else {
        return Vec::new();
    };
    form_targets(&editor)
        .into_iter()
        .map(|target| RuleChoice {
            source: base.source.clone(),
            target,
        })
        .collect()
}

fn checked_target<'a>(choices: &'a [RuleChoice], chosen: Option<&RuleChoice>) -> Option<&'a str> {
    let chosen = chosen?;
    choices
        .iter()
        .find(|choice| *choice == chosen && choice.target == choice.target.trim())
        .map(|choice| choice.target.as_str())
}

/// An explicit choice is required for both actions. Never guess an
/// outbound from the runtime proxy inventory or the observed default.
fn add_form(
    draft_type: Signal<String>,
    draft_payload: Signal<String>,
    draft_target: Signal<Option<RuleChoice>>,
) -> impl IntoElement {
    let choices = computed(|| store::read(target_choices));
    let busy = signal(false);
    let target = computed(move || {
        choices.with(|rows| {
            draft_target
                .with(|selection| checked_target(rows, selection.as_ref()).map(str::to_owned))
        })
    });
    let add =
        computed(move || add_rule_intent(&draft_type.get(), &draft_payload.get(), &target.get()?));
    let presets = computed(move || game_presets_intent(&target.get()?));
    view()
        .flex_col()
        .gap_2()
        .child(
            text(|| store::tr("rules_add_custom_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(draft_input(draft_type, "rules_type"))
        .child(draft_input(draft_payload, "rules_payload"))
        .child(text(|| store::tr("rules_target")).text_color(|| theme().muted_foreground))
        .child(
            when(
                move || choices.with(Vec::is_empty),
                || {
                    text(|| store::tr("shell_readout_unknown"))
                        .text_color(|| theme().muted_foreground)
                },
            )
            .otherwise(move || {
                view().flex_row().flex_wrap().gap_2().child(each(
                    move || choices.get(),
                    |choice: &RuleChoice| choice.target.clone(),
                    move |choice, _| {
                        let active =
                            computed(move || draft_target.get().as_ref() == Some(&choice.get()));
                        button()
                            .selected(move || active.get())
                            .disabled(move || busy.get())
                            .on_press(move || draft_target.set(Some(choice.get())))
                            .px_3()
                            .py_2()
                            .rounded(|| theme().radius)
                            .bg(move || {
                                if active.get() {
                                    theme().primary
                                } else {
                                    theme().sidebar_accent
                                }
                            })
                            .child(text(move || choice.with(|v| v.target.clone())).text_color(
                                move || {
                                    if active.get() {
                                        theme().primary_foreground
                                    } else {
                                        theme().foreground
                                    }
                                },
                            ))
                    },
                ))
            }),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    button()
                        .disabled(move || busy.get() || add.with(Option::is_none))
                        .on_press(move || {
                            let Some(intent) = add.get() else {
                                return;
                            };
                            if busy.get() {
                                return;
                            }
                            let original =
                                (draft_type.get(), draft_payload.get(), draft_target.get());
                            let command = store::dispatch(intent);
                            busy.set(true);
                            spawn(async move {
                                let accepted = command.await.is_ok();
                                busy.set(false);
                                if accepted
                                    && original
                                        == (
                                            draft_type.get(),
                                            draft_payload.get(),
                                            draft_target.get(),
                                        )
                                {
                                    draft_type.set(String::new());
                                    draft_payload.set(String::new());
                                    draft_target.set(None);
                                }
                            });
                        })
                        .px_3()
                        .py_2()
                        .rounded(|| theme().radius)
                        .bg(|| theme().sidebar_accent)
                        .child(
                            text(|| store::tr("rules_add_btn")).text_color(|| theme().foreground),
                        ),
                )
                .child(
                    button()
                        .disabled(move || busy.get() || presets.with(Option::is_none))
                        .on_press(move || {
                            if let Some(intent) = presets.get() {
                                store::run_once(busy, intent);
                            }
                        })
                        .px_3()
                        .py_2()
                        .rounded(|| theme().radius)
                        .child(
                            text(|| store::tr("rules_inject_game_presets"))
                                .text_color(|| theme().foreground),
                        ),
                ),
        )
}

/// The typed game-presets intent for the form's target draft: the
/// trimmed target must be non-empty, exactly the outbound the
/// presets prepend rules for.
fn game_presets_intent(target: &str) -> Option<CommandIntent> {
    let target = target.trim();
    if target.is_empty() {
        return None;
    }
    Some(CommandIntent::ApplyGameRoutingPresets {
        target: target.to_owned(),
    })
}

/// One provider's refresh button, present only when the owner
/// published a controller reference for that provider.
fn refresh_button(reference: RuleProviderControllerReference) -> impl IntoElement {
    button()
        .on_press(move || dispatch_intent(refresh_one_intent(reference.clone())))
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(text(move || store::tr("refresh")).text_color(move || theme().foreground))
}

/// One provider's unpack button, naming the provider it unpacks.
fn unpack_button(name: String) -> impl IntoElement {
    let button_name = name.clone();
    button()
        .on_press(move || dispatch_intent(unpack_intent(&button_name)))
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(
            text(move || interpolate(&store::tr("provider_btn_unpack"), &[("provider", &name)]))
                .text_color(move || theme().foreground),
        )
}

/// The summary line: the snapshot's own total (before the publish cap)
/// and its declared default action. No snapshot reads as unobserved.
fn summary_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let page = &snapshot.pages.rules;
    let Some(data) = page.data.as_ref() else {
        return match &page.status {
            PageStatus::Failed { failure } => {
                format!(
                    "{}: {}",
                    lang.text("shell_readout_unknown"),
                    failure.message
                )
            }
            _ => lang.text("shell_readout_unknown").into_owned(),
        };
    };
    let default_action = if data.default_action.trim().is_empty() {
        "—"
    } else {
        data.default_action.trim()
    };
    interpolate(
        lang.text("rules_summary").as_ref(),
        &[
            ("count", &data.total_rules.to_string()),
            ("default_action", default_action),
        ],
    )
}

/// Rule entries in snapshot order, then the providers section.
/// An empty rule list says so with the shared empty copy instead of
/// rendering a blank page body.
fn rows_for(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let Some(data) = snapshot.pages.rules.data.as_ref() else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    if data.rules.is_empty() {
        rows.push(Row::Notice {
            text: lang.text("rules_empty").into_owned(),
        });
    }
    let last_index = data.rules.len().saturating_sub(1);
    for (index, rule) in data.rules.iter().enumerate() {
        let mut detail_parts: Vec<String> = Vec::new();
        if let Some(hits) = rule.hit_count {
            detail_parts.push(interpolate(
                lang.text("rule_local_hits").as_ref(),
                &[("count", &hits.to_string())],
            ));
        }
        if !rule.is_enabled {
            detail_parts.push(lang.text("disabled").into_owned());
        }
        rows.push(Row::Rule {
            index,
            label: format!("{} {} → {}", rule.rule_type, rule.payload, rule.proxy),
            detail: detail_parts.join(" · "),
            enabled: rule.is_enabled,
            can_move_up: index > 0,
            can_move_down: index < last_index,
        });
    }
    rows.push(Row::Section {
        title: lang.text("rules_rule_providers").into_owned(),
    });
    if data.providers.is_empty() {
        rows.push(Row::Notice {
            text: lang.text("rules_no_providers").into_owned(),
        });
    }
    for provider in &data.providers {
        rows.push(Row::Provider {
            label: provider.name.clone(),
            detail: provider.rule_count.to_string(),
            reference: provider.controller.clone(),
        });
    }
    rows
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
