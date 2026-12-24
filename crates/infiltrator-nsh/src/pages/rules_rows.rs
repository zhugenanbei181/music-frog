//! Rule-list and provider rows. Only the shared rule model decides which
//! rules match; the original owner index still names their actions.

use super::providers::{Flow, Provider};
use super::{move_button, toggle_button, unpack_button};
use crate::components::ui;
use crate::components::ui_widgets;
use crate::store;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::rule_document::RuleRowId;
use infiltrator_contract::rule_edit::RuleMoveDirection;
use infiltrator_contract::surface_snapshot::{RulesPageSnapshot, SurfaceSnapshot};
use infiltrator_domain::rules::view::RuleView;
use infiltrator_presentation::rule_list_editor::RuleListEditor;
use infiltrator_presentation::rule_list_projection::draft_page;
use infiltrator_presentation::rules_page_model::RulesPageModel;
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::theme;
use nsh_core::prelude::*;
use std::ops::Range;

pub(super) fn bounded_window(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let Some(data) = snapshot
        .and_then(|s| s.pages.rules.data.as_ref())
        .filter(|data| data.is_truncated())
    else {
        return String::new();
    };
    let lang = Lang(locale);
    let copy = lang.tr("The shared owner publishes a bounded window: {shown} of {total} {items}.");
    interpolate(
        &copy,
        &[
            ("shown", &data.rules.len().to_string()),
            ("total", &data.total_rules.to_string()),
            ("items", &lang.tr("runtime rules")),
        ],
    )
}

pub(super) fn render_rows(
    rows: Memo<Vec<Row>>,
    refresh: Flow,
    editor: Signal<RuleListEditor>,
) -> impl IntoElement {
    each(
        move || rows.get(),
        |row: &Row| row.key(),
        move |row, _depth| {
            dynamic(move || match row.get() {
                Row::Section { title } => view().child(
                    text(title)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                ),
                Row::Notice { text: notice } => {
                    view().child(text(notice).text_color(move || theme().muted_foreground))
                }
                Row::Provider {
                    label,
                    detail,
                    target,
                } => {
                    let mut line = view().flex_row().flex_wrap().items_center().gap_2().child(
                        view()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .child(text(label.clone()).text_color(move || theme().foreground))
                            .child(text(detail).text_color(move || theme().muted_foreground)),
                    );
                    if let Some(target) = target {
                        line = line.child(refresh.one_button(target));
                    }
                    view()
                        .flex_col()
                        .gap_1()
                        .px_3()
                        .py_2()
                        .rounded(move || theme().radius)
                        .bg(move || theme().card)
                        .border_1()
                        .border_color(move || theme().border)
                        .child(line.child(unpack_button(label.clone())))
                        .child(refresh.row_feedback(label))
                }
                Row::Rule {
                    index,
                    edit_id,
                    label,
                    highlights,
                    hits,
                    disabled,
                    enabled,
                    can_move_up,
                    can_move_down,
                } => {
                    let mut facts = view().flex_row().flex_wrap().items_center().gap_2();
                    if let Some(hits) = hits {
                        facts = facts.child(ui_widgets::action_label(
                            IconSemantic::Activity,
                            TextRole::Micro,
                            || theme().muted_foreground,
                            move || hits.clone(),
                        ));
                    }
                    if disabled {
                        facts = facts.child(ui::badge(lang_disabled(), ui::Tone::Neutral));
                    }
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .rounded(move || theme().radius)
                        .bg(move || theme().card)
                        .border_1()
                        .border_color(move || theme().border)
                        .child(
                            view()
                                .flex_col()
                                .gap_1()
                                .flex_1()
                                .child(rule_label(label, highlights))
                                .child(facts),
                        )
                        .child(toggle_button(index, edit_id, enabled, editor))
                        .child(
                            when(
                                move || can_move_up,
                                move || move_button(index, edit_id, RuleMoveDirection::Up, editor),
                            )
                            .otherwise(view),
                        )
                        .child(
                            when(
                                move || can_move_down,
                                move || {
                                    move_button(index, edit_id, RuleMoveDirection::Down, editor)
                                },
                            )
                            .otherwise(view),
                        )
                }
            })
        },
    )
}

/// Keep one paragraph so a wrapped line, screen reader, or text copy
/// sees the original expression rather than independent layout fragments.
/// When no search highlight is active, color `TYPE` and `TARGET` with
/// semantic ink (no background fills) while preserving every byte verbatim.
fn rule_label(label: String, highlights: Vec<Range<usize>>) -> impl IntoElement {
    if highlights.is_empty() {
        return colored_rule_paragraph(label);
    }
    let mut spans = Vec::with_capacity(highlights.len() * 2 + 1);
    let mut offset = 0;
    for range in highlights {
        if offset < range.start {
            spans.push(text(label[offset..range.start].to_owned()));
        }
        offset = range.end;
        spans.push(
            text(label[range].to_owned())
                .bg(highlight_fill)
                .text_color(|| highlight_fill().map(|fill| fill.readable_text()))
                .underline(),
        );
    }
    if offset < label.len() {
        spans.push(text(label[offset..].to_owned()));
    }
    text("").text_color(|| theme().foreground).children(spans)
}

fn colored_rule_paragraph(label: String) -> Text {
    let Some(first) = label.find(',') else {
        return text(label).text_color(|| theme().foreground);
    };
    let kind_raw = &label[..first];
    let kind_tone = ui::rule_type_tone(kind_raw);
    let after_first = first + 1;
    let mut spans = Vec::with_capacity(6);
    if let Some(rel_second) = label[after_first..].find(',') {
        let second = after_first + rel_second;
        let after_second = second + 1;
        let (target_raw, tail) = match label[after_second..].find(',') {
            Some(rel_third) => {
                let third = after_second + rel_third;
                (&label[after_second..third], &label[third..])
            }
            None => (&label[after_second..], ""),
        };
        let target_tone = ui::rule_target_tone(target_raw);
        spans.push(
            text(kind_raw.to_owned())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || ui::tone_ink(kind_tone)),
        );
        spans.push(text(",").text_color(|| theme().muted_foreground));
        if second > after_first {
            spans.push(
                text(label[after_first..second].to_owned()).text_color(|| theme().foreground),
            );
        }
        spans.push(text(",").text_color(|| theme().muted_foreground));
        spans.push(
            text(target_raw.to_owned())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || ui::tone_ink(target_tone)),
        );
        if !tail.is_empty() {
            spans.push(text(tail.to_owned()).text_color(|| theme().muted_foreground));
        }
    } else if kind_raw.trim().eq_ignore_ascii_case("MATCH") {
        let target_raw = &label[after_first..];
        let target_tone = ui::rule_target_tone(target_raw);
        spans.push(
            text(kind_raw.to_owned())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || ui::tone_ink(kind_tone)),
        );
        spans.push(text(",").text_color(|| theme().muted_foreground));
        spans.push(
            text(target_raw.to_owned())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || ui::tone_ink(target_tone)),
        );
    } else {
        return text(label).text_color(|| theme().foreground);
    }
    text("").text_color(|| theme().foreground).children(spans)
}

// An opaque theme fill and the readable ink derived from that same
// color keep the result legible even when theme tokens are customized.
fn highlight_fill() -> AdaptiveColor {
    theme().primary.map(|color| color.alpha(1.0))
}

/// Only decorate rows selected by the shared filter. Its normalized literal
/// query uses ASCII case folding, which never changes the source's byte
/// length or character boundaries. NSH makes its own UTF-16 ranges from
/// these original slices, not from the folded text.
fn highlight_ranges(label: &str, needle: &str) -> Vec<Range<usize>> {
    if needle.is_empty() {
        return Vec::new();
    }
    label
        .to_ascii_lowercase()
        .match_indices(needle)
        .map(|(start, value)| start..start + value.len())
        .collect()
}

/// One rendered line: a section header, one rule with its row
/// actions' facts, one provider, or a notice. A rule's index is
/// its position in the published window, the same index the typed
/// toggle/move intents act on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Row {
    Section {
        title: String,
    },
    Rule {
        index: usize,
        edit_id: Option<RuleRowId>,
        label: String,
        highlights: Vec<Range<usize>>,
        /// The local hit count, when the owner published one.
        hits: Option<String>,
        /// The disabled word, when the rule is off.
        disabled: bool,
        enabled: bool,
        can_move_up: bool,
        can_move_down: bool,
    },
    Provider {
        label: String,
        detail: String,
        target: Option<Provider>,
    },
    Notice {
        text: String,
    },
}

impl Row {
    fn key(&self) -> String {
        match self {
            Self::Section { title } => format!("section:{title}"),
            // The keys carry the rows' own rendered facts: a rule or
            // provider whose hits, state or update changed must be
            // remade, or the list keeps the values it first rendered.
            Self::Rule {
                index,
                label,
                hits,
                disabled,
                ..
            } => format!(
                "rule:{index}:{label}:{}:{disabled}",
                hits.as_deref().unwrap_or_default()
            ),
            Self::Provider { label, detail, .. } => format!("provider:{label}:{detail}"),
            Self::Notice { text } => format!("notice:{text}"),
        }
    }
}

fn rules_data(snapshot: Option<&SurfaceSnapshot>) -> Option<&RulesPageSnapshot> {
    snapshot?.pages.rules.data.as_ref()
}

/// The shared model supplies indices into the original priority-ordered
/// list. Filtering never renumbers an action or changes its move boundaries.
pub(super) fn rule_rows_for(
    locale: &str,
    snapshot: Option<&SurfaceSnapshot>,
    query: &str,
    editor: &RuleListEditor,
) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(applied) = rules_data(snapshot) else {
        return Vec::new();
    };
    // One draft, one truth: while the shared editor holds the observed
    // document, rows come from its projection, never from the applied list.
    let projected = editor.base.as_ref().map(|_| draft_page(applied, editor));
    let data = projected.as_ref().unwrap_or(applied);
    if data.rules.is_empty() {
        return vec![Row::Notice {
            text: lang.text("rules_empty").into_owned(),
        }];
    }
    let mut model = RulesPageModel::default();
    model.edit_filter(query);
    let indices = model.filtered_indices(&data.rules);
    if indices.is_empty() {
        return vec![Row::Notice {
            text: format!("{} {}", lang.tr("没有匹配到规则："), query.trim()),
        }];
    }
    let mut rows = Vec::with_capacity(indices.len());
    let needle = model.filter_text();
    let last_index = data.rules.len() - 1;
    for index in indices {
        let rule = &data.rules[index];
        let hits = rule.hit_count.map(|hits| {
            interpolate(
                lang.text("rule_local_hits").as_ref(),
                &[("count", &hits.to_string())],
            )
        });
        let label = rule.view_rule_search();
        let highlights = highlight_ranges(&label, needle);
        rows.push(Row::Rule {
            index,
            edit_id: rule.edit_id,
            label,
            highlights,
            hits,
            disabled: !rule.is_enabled,
            enabled: rule.is_enabled,
            can_move_up: index > 0,
            can_move_down: index < last_index,
        });
    }
    rows
}

/// The disabled word for the current locale, as a badge label.
fn lang_disabled() -> String {
    Lang(&store::locale()).text("disabled").into_owned()
}

pub(super) fn provider_rows_for(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(data) = rules_data(snapshot) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    rows.push(Row::Section {
        title: lang.text("rules_rule_providers").into_owned(),
    });
    if data.providers.is_empty() {
        rows.push(Row::Notice {
            text: lang.text("rules_no_providers").into_owned(),
        });
    }
    let scope = snapshot.and_then(|s| s.core.scope());
    for provider in &data.providers {
        // The provider row owns its name and rule count; the update time is
        // a fact of its own and renders on its own line rather than being
        // glued to the count.
        rows.push(Row::Provider {
            label: provider.name.clone(),
            detail: provider.rule_count.to_string(),
            target: scope
                .as_ref()
                .and_then(|scope| Provider::rendered(scope, provider)),
        });
        let updated_at = provider.updated_at.trim();
        if !updated_at.is_empty() {
            rows.push(Row::Notice {
                text: interpolate(
                    lang.text("rules_provider_updated_copy").as_ref(),
                    &[("time", updated_at)],
                ),
            });
        }
    }
    rows
}
