//! The Rules local-trace statistics inspector.
//!
//! `RuleStatisticsWorkbench` owns the observed audit, tab/page state, cleanup
//! confirmation and reset-readback phase; `project_inspector` owns every
//! sentence and action gate this panel renders. The surface only forwards
//! typed workbench actions and the source-fenced reset intent, and shares the
//! same `RuleListEditor` draft with the rule list review.

use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_presentation::rule_list_editor::RuleListEditor;
use infiltrator_presentation::rule_statistics_inspector_projection::{
    StatisticsInspectorProjection, StatisticsRowKey, project_inspector,
};
use infiltrator_presentation::rule_statistics_workbench::{RuleStatisticsWorkbench, StatisticsTab};
use infiltrator_shared::locales::Lang;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, theme};
use nsh_core::prelude::*;

fn projection<R>(
    stats: Signal<RuleStatisticsWorkbench>,
    editor: Signal<RuleListEditor>,
    f: impl FnOnce(&StatisticsInspectorProjection, &Lang<'_>) -> R,
) -> R {
    let locale = store::locale();
    let lang = Lang(&locale);
    stats.with(|model| editor.with(|editor| f(&project_inspector(model, editor, &lang), &lang)))
}

fn inspect(editor: Signal<RuleListEditor>, stats: Signal<RuleStatisticsWorkbench>) {
    let mut model = stats.get_untracked();
    if model.inspect(&editor.get_untracked()) {
        stats.set(model);
    }
}

fn prepare_cleanup(editor: Signal<RuleListEditor>, stats: Signal<RuleStatisticsWorkbench>) {
    let mut model = stats.get_untracked();
    if model.prepare_cleanup(&editor.get_untracked()) {
        stats.set(model);
    }
}

fn cancel_cleanup(stats: Signal<RuleStatisticsWorkbench>) {
    stats.update(|model| {
        model.cancel_cleanup();
    });
}

fn confirm_cleanup(editor: Signal<RuleListEditor>, stats: Signal<RuleStatisticsWorkbench>) {
    let mut model = stats.get_untracked();
    let mut draft = editor.get_untracked();
    if model.confirm_cleanup(&mut draft).is_some() {
        editor.set(draft);
        stats.set(model);
    }
}

fn reset(stats: Signal<RuleStatisticsWorkbench>) {
    let mut request = None;
    stats.update(|model| {
        request = model.begin_reset();
    });
    let Some(request) = request else {
        return;
    };
    spawn(async move {
        let result = store::dispatch_output(CommandIntent::ResetRuleHitCounters {
            expected_source: request.source.clone(),
        })
        .await
        .and_then(|output| output.into_statistics_reset());
        stats.update(|model| {
            let _ = model.finish_reset(&request, result);
        });
    });
}

fn refresh() {
    spawn(async move {
        let _ = store::refresh().await;
    });
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RowView {
    key: String,
    ordinal: String,
    raw: String,
    count: String,
    detail: String,
}

fn row_key(key: &StatisticsRowKey) -> String {
    format!("{key:?}")
}

fn tab_id(tab: StatisticsTab) -> &'static str {
    match tab {
        StatisticsTab::Summary => "rules-stats-tab-summary",
        StatisticsTab::TopHits => "rules-stats-tab-top",
        StatisticsTab::Inactive => "rules-stats-tab-inactive",
    }
}

fn action_button(
    id: &'static str,
    icon: IconSemantic,
    label_key: &'static str,
    enabled: impl Fn() -> bool + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(id)
        .disabled(move || !enabled())
        .on_press(press)
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(ui_widgets::action_label(
            icon,
            TextRole::Body,
            || theme().foreground,
            move || store::tr(label_key),
        ))
}

/// The shared statistics inspector for one observed Rules page.
pub(super) fn panel(
    editor: Signal<RuleListEditor>,
    stats: Signal<RuleStatisticsWorkbench>,
) -> impl IntoElement {
    view()
        .test_id("rules-stats-panel")
        .flex_col()
        .gap_2()
        .p_3()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(ui_widgets::icon_tile(
                            IconSemantic::ListChecks,
                            Tone::Accent,
                            30.0,
                        ))
                        .child(
                            view()
                                .flex_col()
                                .gap(px(1.0))
                                .child(
                                    text(move || store::tr("rule_hit_title"))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(move || theme().foreground),
                                )
                                .child(
                                    text(move || {
                                        projection(stats, editor, |p, _| p.status.clone())
                                    })
                                    .test_id("rules-stats-status")
                                    .text_size(ui::role_size(TextRole::Caption))
                                    .text_color(move || theme().muted_foreground),
                                ),
                        ),
                )
                .child(
                    button()
                        .test_id("rules-stats-refresh")
                        .on_press(refresh)
                        .px_3()
                        .py_1()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(ui_widgets::action_label(
                            IconSemantic::Refresh,
                            TextRole::Body,
                            || theme().foreground,
                            || store::tr("refresh"),
                        )),
                ),
        )
        .child(
            when(
                move || !projection(stats, editor, |p, _| p.feedback.is_empty()),
                move || {
                    text(move || projection(stats, editor, |p, _| p.feedback.clone()))
                        .test_id("rules-stats-feedback")
                        .text_color(move || theme().foreground)
                },
            )
            .otherwise(view),
        )
        .child(
            view()
                .test_id("rules-stats-actions")
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(action_button(
                    "rules-stats-inspect",
                    IconSemantic::ListChecks,
                    "rule_hit_btn_audit",
                    move || projection(stats, editor, |p, _| p.can_inspect),
                    move || inspect(editor, stats),
                ))
                .child(action_button(
                    "rules-stats-prepare",
                    IconSemantic::Square,
                    "rule_hit_btn_clean",
                    move || projection(stats, editor, |p, _| p.can_prepare_cleanup),
                    move || prepare_cleanup(editor, stats),
                ))
                .child(action_button(
                    "rules-stats-reset",
                    IconSemantic::Delete,
                    "rule_hit_btn_clear",
                    move || projection(stats, editor, |p, _| p.can_reset),
                    move || reset(stats),
                )),
        )
        .child(
            view()
                .test_id("rules-stats-summary")
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(ui_widgets::metric_card(
                    IconSemantic::Activity,
                    Tone::Accent,
                    "rule_hit_total_hits",
                    move || projection(stats, editor, |p, _| p.metrics.total_hits.clone()),
                ))
                .child(ui_widgets::metric_card(
                    IconSemantic::FileText,
                    Tone::Warning,
                    "rule_hit_dead_count",
                    move || projection(stats, editor, |p, _| p.metrics.dead_rules.clone()),
                ))
                .child(ui_widgets::metric_card(
                    IconSemantic::Network,
                    Tone::Neutral,
                    "rule_hit_cidr_conflicts",
                    move || projection(stats, editor, |p, _| p.metrics.cidr_overlaps.clone()),
                ))
                .child(ui_widgets::metric_card(
                    IconSemantic::Zap,
                    Tone::Success,
                    "rule_hit_match_latency",
                    move || projection(stats, editor, |p, _| p.metrics.latency.clone()),
                )),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_4()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .child(ui_widgets::icon_svg(IconSemantic::FileText, 13.0, || {
                            theme().muted_foreground
                        }))
                        .child(
                            text(move || {
                                projection(stats, editor, |p, lang| {
                                    interpolate(
                                        lang.text("rules_stats_source").as_ref(),
                                        &[("profile", &p.source)],
                                    )
                                })
                            })
                            .test_id("rules-stats-source")
                            .text_size(ui::role_size(TextRole::Caption))
                            .text_color(move || theme().muted_foreground),
                        ),
                )
                .child(
                    view()
                        .test_id("rules-stats-last-hit")
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(5.0))
                        .child(ui_widgets::icon_svg(IconSemantic::Activity, 13.0, || {
                            theme().muted_foreground
                        }))
                        .child(
                            text(move || store::tr("rule_hit_last_hit"))
                                .text_size(ui::role_size(TextRole::Caption))
                                .text_color(move || theme().muted_foreground),
                        )
                        .child(
                            text(move || projection(stats, editor, |p, _| p.last_hit.clone()))
                                .text_size(ui::role_size(TextRole::Caption))
                                .text_color(move || theme().muted_foreground),
                        ),
                ),
        )
        .child(tabs_row(stats))
        .child(
            view()
                .test_id("rules-stats-rows")
                .flex_col()
                .gap_1()
                .child(each(
                    move || {
                        projection(stats, editor, |p, _| {
                            p.rows
                                .iter()
                                .map(|row| RowView {
                                    key: row_key(&row.key),
                                    ordinal: row.ordinal.clone(),
                                    raw: row.raw.clone(),
                                    count: row.count.clone(),
                                    detail: row.detail.clone(),
                                })
                                .collect::<Vec<_>>()
                        })
                    },
                    |row: &RowView| row.key.clone(),
                    // The key names the row (the domain key); every rendered
                    // fact is read inside `dynamic`, so a changed count,
                    // detail or raw line re-renders under the same key.
                    |row, _| {
                        dynamic(move || {
                            let row = row.get();
                            ui::row_card()
                                .flex_col()
                                .gap_1()
                                .px_3()
                                .py_2()
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            view()
                                                .px_2()
                                                .py(px(2.0))
                                                .rounded(px(6.0))
                                                .bg(move || ui::tint(Tone::Accent))
                                                .border_1()
                                                .border_color(move || ui::tone_border(Tone::Accent))
                                                .child(
                                                    text(row.ordinal.clone())
                                                        .text_size(ui::role_size(TextRole::Micro))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(move || {
                                                            ui::tone_ink(Tone::Accent)
                                                        }),
                                                ),
                                        )
                                        .child(
                                            text(row.raw.clone())
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .text_size(ui::role_size(TextRole::Mono))
                                                .tabular_nums()
                                                .text_color(move || theme().foreground),
                                        )
                                        .child(ui::badge(row.count.clone(), Tone::Neutral)),
                                )
                                .child(
                                    text(row.detail.clone())
                                        .text_size(ui::role_size(TextRole::Caption))
                                        .text_color(move || theme().muted_foreground),
                                )
                        })
                    },
                ))
                .child(
                    text(move || projection(stats, editor, |p, _| p.empty_rows.clone()))
                        .test_id("rules-stats-empty")
                        .text_color(move || theme().muted_foreground),
                ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    button()
                        .test_id("rules-stats-prev")
                        .disabled(move || !projection(stats, editor, |p, _| p.can_previous))
                        .on_press(move || stats.update(|model| model.previous_page()))
                        .px_2()
                        .py_1()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(text("‹").text_color(move || theme().foreground)),
                )
                .child(
                    text(move || projection(stats, editor, |p, _| p.page.clone()))
                        .test_id("rules-stats-page")
                        .text_color(move || theme().muted_foreground),
                )
                .child(
                    button()
                        .test_id("rules-stats-next")
                        .disabled(move || !projection(stats, editor, |p, _| p.can_next))
                        .on_press(move || stats.update(|model| model.next_page()))
                        .px_2()
                        .py_1()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(text("›").text_color(move || theme().foreground)),
                ),
        )
        .child(cleanup_panel(editor, stats))
        .child(
            text(move || store::tr("rule_hit_desc")).text_color(move || theme().muted_foreground),
        )
}

fn tabs_row(stats: Signal<RuleStatisticsWorkbench>) -> impl IntoElement {
    let mut tabs = view()
        .test_id("rules-stats-tabs")
        .flex_row()
        .flex_wrap()
        .gap_2();
    for tab in StatisticsTab::ALL {
        tabs = tabs.child(
            button()
                .test_id(tab_id(tab))
                .selected(move || stats.with(|model| model.tab == tab))
                .on_press(move || stats.update(|model| model.select_tab(tab)))
                .px_2()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || {
                    if stats.with(|model| model.tab == tab) {
                        theme().primary
                    } else {
                        theme().sidebar_accent
                    }
                })
                .child(ui_widgets::action_label(
                    match tab {
                        StatisticsTab::Summary => IconSemantic::LayoutGrid,
                        StatisticsTab::TopHits => IconSemantic::Activity,
                        StatisticsTab::Inactive => IconSemantic::FileText,
                    },
                    TextRole::Body,
                    move || {
                        if stats.with(|model| model.tab == tab) {
                            theme().primary_foreground
                        } else {
                            theme().foreground
                        }
                    },
                    move || store::tr(tab.label_key()),
                )),
        );
    }
    tabs
}

fn cleanup_panel(
    editor: Signal<RuleListEditor>,
    stats: Signal<RuleStatisticsWorkbench>,
) -> impl IntoElement {
    when(
        move || stats.with(|model| model.confirmation().is_some()),
        move || {
            view()
                .test_id("rules-stats-cleanup")
                .flex_col()
                .gap_2()
                .p_3()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .border_1()
                .border_color(move || theme().border)
                .child(
                    text(move || store::tr("rules_stats_cleanup_title"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(move || store::tr("rules_stats_cleanup_description"))
                        .text_color(move || theme().muted_foreground),
                )
                .child(
                    text(move || projection(stats, editor, |p, _| p.confirmation_summary.clone()))
                        .test_id("rules-stats-cleanup-preview")
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(move || projection(stats, editor, |p, _| p.confirmation_status.clone()))
                        .test_id("rules-stats-confirmation-status")
                        .text_color(move || theme().destructive),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            button()
                                .test_id("rules-stats-cleanup-confirm")
                                .disabled(move || {
                                    !projection(stats, editor, |p, _| p.can_confirm_cleanup)
                                })
                                .on_press(move || confirm_cleanup(editor, stats))
                                .px_3()
                                .py_1()
                                .rounded(move || theme().radius)
                                .bg(move || theme().primary)
                                .child(
                                    text(move || store::tr("rules_stats_cleanup_confirm"))
                                        .text_color(move || theme().primary_foreground),
                                ),
                        )
                        .child(
                            button()
                                .test_id("rules-stats-cleanup-cancel")
                                .on_press(move || cancel_cleanup(stats))
                                .px_3()
                                .py_1()
                                .rounded(move || theme().radius)
                                .bg(move || theme().card)
                                .child(
                                    text(move || store::tr("btn_cancel"))
                                        .text_color(move || theme().foreground),
                                ),
                        ),
                )
        },
    )
    .otherwise(view)
}
