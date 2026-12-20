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
use infiltrator_contract::core_capabilities::{CoreOperation, GeoOperation};
use infiltrator_contract::rule_document::RuleListCommit;
use infiltrator_contract::rule_edit::RuleMoveDirection;
use infiltrator_contract::rule_provider_snapshot::RuleProviderControllerReference;
use infiltrator_contract::rule_source::RuleSourceIdentity;
use infiltrator_contract::rules_workspace::RulesTab;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::rule_form_binding::form_targets;
use infiltrator_presentation::rule_list_editor::RuleListEditor;
use infiltrator_presentation::rule_trace_actions::RuleTraceActions;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::components::field::{bare_input, styled_input};
use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::store;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use rows::{bounded_window, provider_rows_for, render_rows, rule_rows_for};

#[path = "rules_providers.rs"]
mod providers;
#[path = "rules_rows.rs"]
mod rows;
#[path = "rules_tracer.rs"]
mod tracer;

pub(crate) fn rules() -> NavPage {
    let heading = store::tr("nav_rules");
    let tab = signal(RulesTab::List);
    let search = signal(String::new());
    let refresh = providers::Flow::new();
    let editor = signal_with(RuleListEditor::default(), SignalEquals::Never);
    let draft_type = signal(String::new());
    let draft_payload = signal(String::new());
    let draft_target = signal(None::<RuleChoice>);
    let add_form_open = signal(false);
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
    let observed_doc =
        computed(|| store::read(|snapshot| snapshot.map(|snapshot| snapshot.pages.rules.clone())));
    effect(move || {
        if let Some(page) = observed_doc.get() {
            editor.update(|model| {
                model.observe_page(&page);
            });
        }
    });
    let rule_rows = computed(move || {
        let locale = store::locale();
        let query = search.get();
        store::read(|snapshot| rule_rows_for(&locale, snapshot, &query))
    });
    let geo_upgrade_available = computed(|| {
        store::read(|snapshot| {
            snapshot.is_some_and(|snapshot| {
                store::capability(snapshot, CoreOperation::Geo(GeoOperation::UpdateDatabases))
                    .is_some()
            })
        })
    });
    let provider_rows = computed(|| {
        let locale = store::locale();
        store::read(|snapshot| provider_rows_for(&locale, snapshot))
    });
    let has_data = computed(|| store::read(|s| s.is_some_and(|s| s.pages.rules.data.is_some())));
    let has_document = computed(|| {
        store::read(|s| s?.pages.rules.data.as_ref().map(|d| d.document.is_some())).unwrap_or(false)
    });
    nav_page().title(heading.clone()).child(
        view()
            .flex_col()
            .flex_1()
            .child(section_switcher(tab))
            .child(
                when(
                    move || tab.get() == RulesTab::List,
                    move || {
                        view()
                            .flex_col()
                            .flex_1()
                            .child(search_bar(search))
                            .child(pane(
                                "rules-viewport",
                                view()
                                    .flex_col()
                                    .gap_2()
                                    .p_4()
                                    .child(summary())
                                    .child(
                                        when(
                                            move || has_data.get(),
                                            move || {
                                                view()
                                                    .flex_col()
                                                    .gap_2()
                                                    .child(
                                                        when(
                                                            move || has_document.get(),
                                                            reset_hits_button,
                                                        )
                                                        .otherwise(view),
                                                    )
                                                    .child(commit_button(editor))
                                                    .child(ui_widgets::disclosure_header(
                                                        "rules-editor-toggle",
                                                        || store::tr("rules_editor_toggle"),
                                                        move || add_form_open.get(),
                                                        move || {
                                                            add_form_open.update(|open| {
                                                                *open = !*open;
                                                            })
                                                        },
                                                    ))
                                                    .child(
                                                        when(
                                                            move || add_form_open.get(),
                                                            move || {
                                                                add_form(
                                                                    draft_type,
                                                                    draft_payload,
                                                                    draft_target,
                                                                )
                                                            },
                                                        )
                                                        .otherwise(view),
                                                    )
                                            },
                                        )
                                        .otherwise(view),
                                    )
                                    .child(render_rows(rule_rows, refresh)),
                            ))
                    },
                )
                .otherwise(view),
            )
            .child(
                when(
                    move || tab.get() == RulesTab::Providers,
                    move || {
                        pane(
                            "rules-providers-viewport",
                            view()
                                .flex_col()
                                .gap_2()
                                .p_4()
                                .child(refresh.panel())
                                .child(
                                    when(move || has_data.get(), purge_cache_button)
                                        .otherwise(view),
                                )
                                .child(
                                    when(
                                        move || has_data.get() && geo_upgrade_available.get(),
                                        geo_upgrade_button,
                                    )
                                    .otherwise(view),
                                )
                                .child(render_rows(provider_rows, refresh)),
                        )
                    },
                )
                .otherwise(view),
            )
            .child(
                when(
                    move || tab.get() == RulesTab::Tracer,
                    move || {
                        pane(
                            "rules-tracer-viewport",
                            view().flex_col().gap_2().p_4().child(
                                when(
                                    move || has_data.get(),
                                    move || {
                                        tracer::tracer_panel(
                                            trace_actions,
                                            trace_query,
                                            override_target,
                                        )
                                    },
                                )
                                .otherwise(summary),
                            ),
                        )
                    },
                )
                .otherwise(view),
            ),
    )
}

fn pane(id: &str, content: impl IntoElement) -> impl IntoElement {
    scroll().test_id(id).flex_1().child(content)
}

fn section_switcher(tab: Signal<RulesTab>) -> impl IntoElement {
    let mut row = ui_widgets::segmented_track();
    for (section, id) in [
        (RulesTab::List, "rules-tab-list"),
        (RulesTab::Providers, "rules-tab-providers"),
        (RulesTab::Tracer, "rules-tab-tracer"),
    ] {
        row = row.child(
            ui_widgets::segmented_item(
                move || store::tr(section.i18n_key()),
                move || tab.get() == section,
                || false,
                move || {
                    if tab.get_untracked() != section {
                        tab.set(section);
                    }
                },
            )
            .test_id(id),
        );
    }
    view().px_4().py_2().child(row)
}

fn search_bar(search: Signal<String>) -> impl IntoElement {
    let field = element_ref();
    let label = || store::tr("field_rules_search");
    view()
        .flex_col()
        .gap_1()
        .px_4()
        .py_2()
        .child(
            text(label)
                .test_id("rules-search-label")
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(ui_widgets::search_capsule(
                    bare_input()
                        .test_id("rules-search")
                        .element_ref(&field)
                        .label(label)
                        .placeholder(|| store::tr("rules_filter_placeholder"))
                        .value(move || search.get())
                        .on_change(move |query: &str| search.set(query.to_owned()))
                        .py_2(),
                ))
                .child(
                    button()
                        .test_id("rules-search-clear")
                        .disabled(move || search.with(String::is_empty))
                        .on_press(move || {
                            search.set(String::new());
                            field.focus();
                        })
                        .px_3()
                        .py_2()
                        .rounded(|| theme().radius)
                        .bg(|| theme().sidebar_accent)
                        .focus_visible(|style| {
                            style.ring(px(2.0)).ring_color(|| theme().foreground)
                        })
                        .child(
                            text(|| store::tr("common_clear")).text_color(|| theme().foreground),
                        ),
                ),
        )
}

fn summary() -> impl IntoElement {
    view()
        .flex_col()
        .gap_1()
        .child(
            text(|| {
                let locale = store::locale();
                store::read(|s| summary_line(&locale, s))
            })
            .text_color(|| theme().muted_foreground),
        )
        .child(
            text(|| {
                let locale = store::locale();
                store::read(|s| bounded_window(&locale, s))
            })
            .text_color(|| theme().muted_foreground),
        )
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
    let dispatch = store::dispatch(intent);
    spawn(async move {
        if let Err(error) = dispatch.await {
            log::warn!("nsh rules: dispatch failed: {error}");
        }
    });
}

/// One rule's enable toggle; selected exactly while the snapshot
/// reports the rule enabled, and its word names the press's effect.
fn toggle_button(index: usize, enabled: bool) -> impl IntoElement {
    let key = if enabled {
        "overview_toggle_enabled"
    } else {
        "overview_toggle_disabled"
    };
    let tone = if enabled {
        Tone::Success
    } else {
        Tone::Neutral
    };
    button()
        .test_id(&format!("rules-toggle-{index}"))
        .selected(enabled)
        .on_press(move || dispatch_intent(toggle_intent(index)))
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .px_2()
        .py(px(3.0))
        .rounded(px(999.0))
        .bg(move || ui::tint(tone))
        .border_1()
        .border_color(move || ui::tone_border(tone))
        .child(ui::status_dot(move || tone))
        .child(
            text(move || store::tr(key))
                .text_size(ui::role_size(TextRole::Micro))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || ui::tone_ink(tone)),
        )
}

/// One rule's one-step move button in the given direction.
fn move_button(index: usize, direction: RuleMoveDirection) -> impl IntoElement {
    let icon = match direction {
        RuleMoveDirection::Up => IconSemantic::ArrowUp,
        RuleMoveDirection::Down => IconSemantic::ArrowDown,
    };
    button()
        .on_press(move || dispatch_intent(move_intent(index, direction)))
        .min_w(move || ui::scaled_pt(26.0))
        .min_h(move || ui::scaled_pt(26.0))
        .px(px(4.0))
        .py(px(4.0))
        .items_center()
        .justify_center()
        .rounded(|| theme().radius)
        .bg(|| theme().background)
        .border_1()
        .border_color(|| theme().border)
        .child(ui_widgets::icon_svg(icon, 13.0, || theme().foreground))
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

fn commit_button(editor: Signal<RuleListEditor>) -> impl IntoElement {
    let can_save = computed(move || editor.with(|model| model.can_save()));
    view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(
            button()
                .test_id("rules-list-stage-toggle")
                .disabled(move || !editor.with(|model| model.row_id(0).is_some()))
                .on_press(move || {
                    if let Some(id) = editor.with(|model| model.row_id(0)) {
                        editor.update(|model| {
                            model.toggle(id);
                        });
                    }
                })
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(
                    text(|| store::tr("overview_toggle_disable"))
                        .text_color(move || theme().foreground),
                ),
        )
        .child(
            button()
                .test_id("rules-list-commit")
                .disabled(move || !can_save.get())
                .on_press(move || {
                    let mut pending = None;
                    editor.update(|model| pending = model.begin().ok());
                    if let Some((operation, request)) = pending {
                        let command = store::dispatch(CommandIntent::CommitRuleList {
                            request: RuleListCommit {
                                expected_source: request.expected_source,
                                rules: request.rules,
                            },
                        });
                        spawn(async move {
                            let result = command.await.map(|_| ()).map_err(|error| error.into());
                            editor.update(|model| {
                                model.finish(operation, result);
                            });
                            let page = store::read(|snapshot| {
                                snapshot.map(|snapshot| snapshot.pages.rules.clone())
                            });
                            editor.update(|model| {
                                if let Some(page) = page {
                                    model.observe_page(&page);
                                }
                            });
                        });
                    }
                })
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(text(|| store::tr("rules_save_btn")).text_color(move || theme().foreground)),
        )
}

/// The typed Geo database upgrade intent. Acceptance is asynchronous:
/// this button never renders an installed state from the receipt.
fn geo_upgrade_intent() -> CommandIntent {
    CommandIntent::UpgradeGeoDatabases
}

/// The capability-gated Geo upgrade page-head button.
fn geo_upgrade_button() -> impl IntoElement {
    button()
        .test_id("rules-geo-upgrade")
        .on_press(|| dispatch_intent(geo_upgrade_intent()))
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(
            text(move || store::tr("rules_geo_databases_upgrade"))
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
    styled_input()
        .value(move || draft.get())
        .on_change(move |text: &str| draft.set(text.to_owned()))
        .placeholder(store::tr(placeholder_key))
        .flex_1()
        .min_w(move || ui::clamped_min_w_inset(180.0, 32.0))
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
        .p_3()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(
            text(|| store::tr("rules_add_custom_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(draft_input(draft_type, "rules_type"))
                .child(draft_input(draft_payload, "rules_payload")),
        )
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

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
