//! Explicit, owner-fenced history actions shared by the editor and Sync.
//! Never reuse an unrelated global diff or a prior review to authorize a write.

use crate::components::{ui, ui_widgets};
use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::{FontFamilyToken, IconSemantic, TextRole};
use infiltrator_contract::snapshot_restore::SnapshotRestoreTarget;
use infiltrator_contract::yaml_ast_diff::{DiffKind, YamlAstDiffSnapshot};
use infiltrator_presentation::diff::project_diff_chunks;
use infiltrator_presentation::profile_preview::redact_profile_preview_bounded;
use infiltrator_presentation::snapshot_restore_projection::project_restore;
use infiltrator_presentation::snapshot_restore_workbench::SnapshotRestoreWorkbench;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::Failure;
use lurker_ui_presentation::copy::TextCatalog;
use lurker_ui_presentation::failure_projection::failure_message;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

#[path = "sync_review_authority.rs"]
pub(crate) mod authority;
use authority::{Action, HistorySource, Visibility};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Comparison {
    #[default]
    Closed,
    Loading(SnapshotRestoreTarget),
    Loaded(SnapshotRestoreTarget, Option<Box<YamlAstDiffSnapshot>>),
    Failed(Failure),
}

fn diff_intent(target: &SnapshotRestoreTarget) -> CommandIntent {
    CommandIntent::LoadSnapshotDiff {
        profile: Some(target.profile.clone()),
        snapshot_id: Some(target.snapshot_id.clone()),
    }
}

fn kind_label(kind: DiffKind) -> &'static str {
    match kind {
        DiffKind::Insert => "diff_kind_added",
        DiffKind::Delete => "diff_kind_removed",
        DiffKind::Modify => "diff_kind_modified",
        DiffKind::Equal => "snapshot_diff_identical",
    }
}

fn kind_icon(kind: DiffKind) -> IconSemantic {
    match kind {
        DiffKind::Insert => IconSemantic::Plus,
        DiffKind::Delete => IconSemantic::Minus,
        DiffKind::Modify => IconSemantic::Edit,
        DiffKind::Equal => IconSemantic::Check,
    }
}

fn kind_tone(kind: DiffKind) -> ui::Tone {
    match kind {
        DiffKind::Insert => ui::Tone::Success,
        DiffKind::Delete => ui::Tone::Danger,
        DiffKind::Modify => ui::Tone::Warning,
        DiffKind::Equal => ui::Tone::Neutral,
    }
}

/// One labelled change count from the diff statistics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DiffCount {
    kind: DiffKind,
    count: usize,
}

impl DiffCount {
    /// The one-line form for the review disclosure: a labelled figure.
    fn line(self) -> String {
        format!(
            "{} {}{}",
            store::tr(kind_label(self.kind)),
            self.kind.symbol(),
            self.count
        )
    }
}

/// One changed block of a diff: an opaque payload descriptor with its own
/// line ranges and span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DiffBlock {
    kind: DiffKind,
    old_line: Option<usize>,
    new_line: Option<usize>,
    lines: usize,
}

fn range(line: Option<usize>) -> String {
    line.map(|line| line.to_string())
        .unwrap_or_else(|| "—".into())
}

impl DiffBlock {
    /// The one-line payload form: kind, source range, target range, span.
    fn line(self) -> String {
        format!(
            "{}  {} → {}  ({} ×)",
            self.kind.symbol(),
            range(self.old_line),
            range(self.new_line),
            self.lines
        )
    }
}

/// The diff body split into the facts it publishes: the no-changes word,
/// one labelled count per change kind, and one payload line per block.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct DiffBody {
    identical: Option<String>,
    counts: Vec<DiffCount>,
    blocks: Vec<DiffBlock>,
}

fn diff_body(diff: &YamlAstDiffSnapshot, lang: &Lang<'_>) -> DiffBody {
    let stats = diff.stats;
    if stats.is_identical() {
        return DiffBody {
            identical: Some(lang.text("snapshot_diff_no_changes").into_owned()),
            ..DiffBody::default()
        };
    }
    // Raw, partial YAML lines do not retain nesting, so redacting each
    // changed line alone can expose a secret nested under an unchanged
    // parent. Publish precise source/target line ranges; the approved
    // review shows the two independently masked complete documents.
    DiffBody {
        identical: None,
        counts: vec![
            DiffCount {
                kind: DiffKind::Insert,
                count: stats.additions,
            },
            DiffCount {
                kind: DiffKind::Delete,
                count: stats.deletions,
            },
            DiffCount {
                kind: DiffKind::Modify,
                count: stats.modifications,
            },
        ],
        blocks: project_diff_chunks(&diff.unified_lines)
            .into_iter()
            .map(|chunk| DiffBlock {
                kind: chunk.kind,
                old_line: chunk.old_line,
                new_line: chunk.new_line,
                lines: chunk.lines,
            })
            .collect(),
    }
}

/// One comparison disclosure split into fields: the target identity, the
/// status word, the diff body and whether it can be dismissed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ComparisonView {
    profile: String,
    snapshot: String,
    notice: String,
    body: DiffBody,
    close: bool,
}

fn comparison_view(comparison: &Comparison, lang: &Lang<'_>) -> ComparisonView {
    match comparison {
        Comparison::Closed => ComparisonView::default(),
        Comparison::Loading(_) => ComparisonView {
            notice: lang.text("snapshot_diff_loading").into_owned(),
            ..ComparisonView::default()
        },
        Comparison::Failed(failure) => ComparisonView {
            notice: failure_message(failure, lang),
            close: true,
            ..ComparisonView::default()
        },
        Comparison::Loaded(target, diff) => ComparisonView {
            profile: target.profile.clone(),
            snapshot: target.snapshot_id.clone(),
            notice: if diff.is_none() {
                lang.text("snapshot_diff_empty").into_owned()
            } else {
                String::new()
            },
            body: diff
                .as_ref()
                .map(|diff| diff_body(diff, lang))
                .unwrap_or_default(),
            close: true,
        },
    }
}

fn diff_count_chip(count: DiffCount) -> impl IntoElement {
    let tone = kind_tone(count.kind);
    view()
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .px_2()
        .py(px(2.0))
        .rounded(px(999.0))
        .bg(move || ui::tint(tone))
        .border_1()
        .border_color(move || ui::tone_border(tone))
        .child(ui_widgets::icon_svg(
            kind_icon(count.kind),
            12.0,
            move || ui::tone_ink(tone),
        ))
        .child(
            text(move || store::tr(kind_label(count.kind)))
                .text_size(ui::role_size(TextRole::Micro))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || ui::tone_ink(tone)),
        )
        .child(
            text(count.count.to_string())
                .text_size(ui::role_size(TextRole::NumericSmall))
                .font_weight(FontWeight::SEMIBOLD)
                .tabular_nums()
                .text_color(move || ui::tone_ink(tone)),
        )
}

/// One changed block as its own monospaced payload row: the line ranges and
/// span are opaque positions, so they stay one verbatim line with no label
/// glued beside them.
fn diff_block_row(block: DiffBlock) -> impl IntoElement {
    view()
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().background)
        .border_l(px(2.0))
        .border_l_color(move || ui::tone_ink(kind_tone(block.kind)))
        .child(
            text(block.line())
                .font_family(FontFamilyToken::Mono.as_str())
                .text_size(ui::role_size(TextRole::MonoMicro))
                .text_color(move || theme().muted_foreground),
        )
}

fn comparison_panel(shown: ComparisonView, comparison: Signal<Comparison>) -> impl IntoElement {
    let ComparisonView {
        profile,
        snapshot,
        notice,
        body,
        close,
    } = shown;
    let mut panel = view().test_id("snapshot-diff-panel").flex_col().gap_2();
    if !profile.is_empty() || !snapshot.is_empty() {
        panel = panel.child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    text(profile)
                        .text_size(ui::role_size(TextRole::Caption))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || theme().foreground),
                )
                .child(ui_widgets::action_label(
                    IconSemantic::Target,
                    TextRole::Micro,
                    || theme().muted_foreground,
                    move || snapshot.clone(),
                )),
        );
    }
    if !notice.is_empty() {
        panel = panel.child(text(notice).text_color(move || theme().muted_foreground));
    }
    if let Some(identical) = body.identical {
        panel = panel.child(text(identical).text_color(move || theme().muted_foreground));
    }
    if !body.counts.is_empty() {
        let mut counts = view().flex_row().flex_wrap().items_center().gap_2();
        for count in body.counts {
            counts = counts.child(diff_count_chip(count));
        }
        panel = panel.child(counts);
    }
    if !body.blocks.is_empty() {
        let mut blocks = view().flex_col().gap_1();
        for block in body.blocks {
            blocks = blocks.child(diff_block_row(block));
        }
        panel = panel.child(blocks);
    }
    if close {
        panel = panel.child(action("sync_diff_close", move || {
            comparison.set(Comparison::Closed)
        }));
    }
    panel
}

#[derive(Clone, Copy)]
pub(in crate::pages) struct ReviewPanel {
    source: HistorySource,
    comparison: Signal<Comparison>,
}

impl ReviewPanel {
    pub(in crate::pages) fn new(source: HistorySource) -> Self {
        Self {
            source,
            comparison: signal(Comparison::Closed),
        }
    }

    fn load(self, target: SnapshotRestoreTarget) {
        if authority::current_opening().is_some()
            || self
                .comparison
                .with(|v| matches!(v, Comparison::Loading(_)))
        {
            return;
        }
        self.comparison.set(Comparison::Loading(target.clone()));
        spawn(async move {
            let result = store::dispatch_output(diff_intent(&target))
                .await
                .and_then(|out| out.into_snapshot_diff());
            if self.comparison.try_get().is_none() {
                return;
            }
            self.comparison.update(|comparison| {
                if !matches!(comparison, Comparison::Loading(current) if *current == target) {
                    return;
                }
                *comparison = match result {
                    Ok(diff) => Comparison::Loaded(target, diff.map(Box::new)),
                    Err(error) => Comparison::Failed(error),
                }
            });
        });
    }

    pub(in crate::pages) fn actions(self, target: SnapshotRestoreTarget) -> impl IntoElement {
        let source = target.clone();
        let busy = move || {
            authority::current_opening().is_some()
                || self
                    .comparison
                    .with(|v| matches!(v, Comparison::Loading(_)))
        };
        let row = target.clone();
        let ids = snapshot_test_id(&row, "diff");
        let restore_id = snapshot_test_id(&row, "restore");
        let rendered = computed(move || self.source.bind(&row));
        view()
            .flex_row()
            .flex_wrap()
            .gap_2()
            .child(
                button()
                    .test_id(&ids)
                    .disabled(busy)
                    .on_press(move || self.load(source.clone()))
                    .px_3()
                    .py_2()
                    .rounded(move || theme().radius)
                    .bg(move || theme().sidebar_accent)
                    .child(
                        text(move || store::tr("snapshot_diff_open"))
                            .text_color(move || theme().foreground),
                    ),
            )
            .child(dynamic(move || {
                let origin = rendered.get();
                let target = target.clone();
                let unavailable = origin.is_none();
                button()
                    .test_id(&restore_id)
                    .disabled(move || unavailable || busy())
                    .on_press(move || {
                        if let Some(origin) = origin.clone() {
                            self.comparison.set(Comparison::Closed);
                            authority::open(self.source, target.clone(), origin);
                        }
                    })
                    .px_3()
                    .py_2()
                    .rounded(move || theme().radius)
                    .bg(move || theme().sidebar_accent)
                    .child(
                        text(move || store::tr("snapshot_restore_review_action"))
                            .text_color(move || theme().foreground),
                    )
            }))
    }

    pub(in crate::pages) fn panel(self) -> impl IntoElement {
        let opening = computed(authority::current_opening);
        view()
            .flex_col()
            .gap_2()
            .child(dynamic(move || {
                comparison_panel(
                    comparison_view(&self.comparison.get(), &Lang(&store::locale())),
                    self.comparison,
                )
                .into_element()
            }))
            .child(dynamic(move || {
                Some(review_body(opening.get()?, self.source))
            }))
    }
}

fn action(key: &'static str, press: impl Fn() + 'static) -> impl IntoElement {
    action_with_id(None, key, press)
}

/// The same labelled action, with the stable capture identity the real
/// widget exposes to the native receipt driver.
fn action_with_id(
    test_id: Option<&'static str>,
    key: &'static str,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    let mut button = button();
    if let Some(test_id) = test_id {
        button = button.test_id(test_id);
    }
    button
        .px_3()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .on_press(press)
        .child(text(move || store::tr(key)).text_color(move || theme().foreground))
}

fn snapshot_test_id(target: &SnapshotRestoreTarget, action: &str) -> String {
    format!(
        "snapshot-{action}-{}-{}",
        target.profile, target.snapshot_id
    )
}

/// One row of the restore review disclosure: exactly one fact per row.
enum ReviewLine {
    Status(String),
    Detail(String),
    Identical(String),
    Count(DiffCount),
    Block(DiffBlock),
    Heading(&'static str),
    Payload(String),
}

fn review_lines(model: &SnapshotRestoreWorkbench, lang: &Lang<'_>) -> Vec<ReviewLine> {
    let projection = project_restore(model, lang);
    let mut lines = vec![ReviewLine::Status(projection.status)];
    let Some(review) = model.review() else {
        return lines;
    };
    lines.push(ReviewLine::Detail(projection.details));
    let body = diff_body(&review.difference, lang);
    if let Some(identical) = body.identical {
        lines.push(ReviewLine::Identical(identical));
    }
    lines.extend(body.counts.into_iter().map(ReviewLine::Count));
    lines.extend(body.blocks.into_iter().map(ReviewLine::Block));
    lines.push(ReviewLine::Heading("snapshot_restore_before"));
    lines.push(ReviewLine::Payload(redact_profile_preview_bounded(
        &review.before_yaml,
        100,
    )));
    lines.push(ReviewLine::Heading("snapshot_restore_after"));
    lines.push(ReviewLine::Payload(redact_profile_preview_bounded(
        &review.restored_yaml,
        100,
    )));
    lines
}

fn review_line(line: ReviewLine) -> impl IntoElement {
    match line {
        ReviewLine::Status(value) => text(value).text_color(move || theme().foreground),
        ReviewLine::Detail(value) => text(value)
            .text_size(ui::role_size(TextRole::Micro))
            .text_color(move || theme().muted_foreground),
        ReviewLine::Identical(value) => text(value).text_color(move || theme().muted_foreground),
        ReviewLine::Count(count) => text(count.line())
            .text_size(ui::role_size(TextRole::MonoMicro))
            .tabular_nums()
            .text_color(move || ui::tone_ink(kind_tone(count.kind))),
        ReviewLine::Block(block) => text(block.line())
            .font_family(FontFamilyToken::Mono.as_str())
            .text_size(ui::role_size(TextRole::MonoMicro))
            .text_color(move || theme().muted_foreground),
        ReviewLine::Heading(key) => text(move || store::tr(key))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(move || theme().foreground),
        ReviewLine::Payload(value) => text(value)
            .font_family(FontFamilyToken::Mono.as_str())
            .text_size(ui::role_size(TextRole::MonoMicro))
            .text_color(move || theme().muted_foreground),
    }
}

fn review_body(opening: u64, viewing: HistorySource) -> impl IntoElement {
    view()
        .test_id("snapshot-restore-review")
        .flex_col()
        .gap_2()
        .child(
            text(move || store::tr("snapshot_restore_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(scroll().h(px(216.0)).child(dynamic(move || {
            let lines = match authority::visibility(opening, viewing) {
                Some(Visibility::Verified) => authority::with_model(opening, |model| {
                    review_lines(model, &Lang(&store::locale()))
                })
                .unwrap_or_default(),
                Some(Visibility::Committed) => {
                    vec![ReviewLine::Status(store::tr("snapshot_restore_committed"))]
                }
                Some(Visibility::AwaitingHistory) => vec![ReviewLine::Status(store::tr(
                    "snapshot_restore_history_unverified",
                ))],
                Some(Visibility::EditorWorkspaceChanged) => vec![ReviewLine::Status(store::tr(
                    "snapshot_restore_editor_workspace_changed",
                ))],
                Some(Visibility::Retired) => {
                    vec![ReviewLine::Status(store::tr(
                        "snapshot_restore_scope_retired",
                    ))]
                }
                None => Vec::new(),
            };
            let mut column = view().flex_col().gap_1();
            for line in lines {
                column = column.child(review_line(line));
            }
            column
        })))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(review_action(
                    opening,
                    viewing,
                    Action::Confirm,
                    "snapshot_restore_confirm",
                    true,
                ))
                .child(review_action(
                    opening,
                    viewing,
                    Action::Retry,
                    "snapshot_restore_retry",
                    false,
                ))
                .child(review_action(
                    opening,
                    viewing,
                    Action::Cancel,
                    "snapshot_restore_cancel",
                    false,
                )),
        )
}

fn review_action(
    opening: u64,
    viewing: HistorySource,
    step: Action,
    label: &'static str,
    confirm: bool,
) -> impl IntoElement {
    when(
        move || authority::allows(opening, viewing, step),
        move || {
            let test_id = confirm.then_some("snapshot-restore-confirm");
            action_with_id(test_id, label, move || {
                authority::act(opening, viewing, step)
            })
        },
    )
    .otherwise(view)
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::command_output::CommandOutput;
    use infiltrator_contract::yaml_ast_diff::{DiffKind, DiffLine};

    #[test]
    fn comparison_requests_the_exact_history_item_and_masks_changed_values() {
        let target = SnapshotRestoreTarget {
            profile: "alpha".into(),
            snapshot_id: "opaque".into(),
        };
        let mut diff = YamlAstDiffSnapshot {
            target_id: "alpha".into(),
            source_path: Some("opaque".into()),
            ..Default::default()
        };
        diff.stats.additions = 1;
        diff.unified_lines.push(DiffLine::new(
            None,
            Some(3),
            DiffKind::Insert,
            "password: secret",
        ));
        let intent = diff_intent(&target);
        assert!(
            CommandOutput::SnapshotDiffLoaded(Some(Box::new(diff.clone())))
                .validate_for(&intent)
                .is_ok()
        );
        let body = diff_body(&diff, &Lang("zh-CN"));
        assert!(
            body.counts
                .iter()
                .any(|count| count.kind == DiffKind::Insert && count.count == 1),
            "{body:?}"
        );
        assert!(
            body.blocks
                .iter()
                .any(|block| block.kind == DiffKind::Insert
                    && block.old_line.is_none()
                    && block.new_line == Some(3)),
            "{body:?}"
        );
        assert!(
            !format!("{body:?}").contains("secret"),
            "changed content is never published in the block payload"
        );
        diff.source_path = Some("different".into());
        assert!(
            CommandOutput::SnapshotDiffLoaded(Some(Box::new(diff)))
                .validate_for(&intent)
                .is_err()
        );
    }

    #[test]
    fn a_rejected_review_never_reaches_confirm_and_can_be_dismissed() {
        let target = SnapshotRestoreTarget {
            profile: "alpha".into(),
            snapshot_id: "opaque".into(),
        };
        let mut model = SnapshotRestoreWorkbench::default();
        let pending = model.open(target.clone()).unwrap();
        assert_eq!(
            pending.intent,
            CommandIntent::PrepareSnapshotRestore { target }
        );
        assert!(model.confirm().is_none());
        model.finish(pending.operation, Err(Failure::unsupported("unsupported")));
        assert!(model.confirm().is_none());
        model.cancel();
        assert!(!model.is_visible());
    }
}
