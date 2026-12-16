//! Explicit, owner-fenced history actions shared by the editor and Sync.
//! Never reuse an unrelated global diff or a prior review to authorize a write.

use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::snapshot_restore::SnapshotRestoreTarget;
use infiltrator_contract::yaml_ast_diff::YamlAstDiffSnapshot;
use infiltrator_presentation::diff::project_diff_chunks;
use infiltrator_presentation::profile_preview::redact_profile_preview_bounded;
use infiltrator_presentation::snapshot_restore_projection::project_restore;
use infiltrator_presentation::snapshot_restore_workbench::{
    RestorePending, SnapshotRestoreWorkbench,
};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::Failure;
use lurker_ui_presentation::copy::TextCatalog;
use lurker_ui_presentation::failure_projection::failure_message;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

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

fn diff_body(diff: &YamlAstDiffSnapshot, lang: &Lang<'_>) -> String {
    let stats = diff.stats;
    if stats.is_identical() {
        return lang.text("snapshot_diff_no_changes").into_owned();
    }
    // Raw, partial YAML lines do not retain nesting, so redacting each
    // changed line alone can expose a secret nested under an unchanged
    // parent. Display precise source/target line ranges; the approved
    // review shows the two independently masked complete documents.
    let mut summary = format!(
        "{} +{} · {} −{} · {} ~{}",
        lang.text("diff_kind_added"),
        stats.additions,
        lang.text("diff_kind_removed"),
        stats.deletions,
        lang.text("diff_kind_modified"),
        stats.modifications
    );
    for chunk in project_diff_chunks(&diff.unified_lines) {
        let line = |n: Option<usize>| n.map(|n| n.to_string()).unwrap_or_else(|| "—".into());
        summary.push_str(&format!(
            "\n{}  {} → {}  ({} ×)",
            chunk.kind.symbol(),
            line(chunk.old_line),
            line(chunk.new_line),
            chunk.lines
        ));
    }
    summary
}

fn comparison_text(comparison: &Comparison, lang: &Lang<'_>) -> String {
    match comparison {
        Comparison::Closed => String::new(),
        Comparison::Loading(_) => lang.text("snapshot_diff_loading").into_owned(),
        Comparison::Failed(failure) => failure_message(failure, lang),
        Comparison::Loaded(target, diff) => {
            let body = diff
                .as_ref()
                .map(|diff| diff_body(diff, lang))
                .unwrap_or_else(|| lang.text("snapshot_diff_empty").into_owned());
            format!("{} · {}\n{body}", target.profile, target.snapshot_id)
        }
    }
}

fn run_review(
    state: Signal<SnapshotRestoreWorkbench>,
    step: impl FnOnce(&mut SnapshotRestoreWorkbench) -> Option<RestorePending>,
) {
    let mut pending = None;
    state.update(|model| pending = step(model));
    if let Some(pending) = pending {
        // A global review can be opened in Editor and finished in Sync.
        Owner::detached().run(|| {
            spawn(async move {
                let result = store::dispatch_output(pending.intent).await;
                state.update(|model| model.finish(pending.operation, result));
            })
        });
    }
}

#[derive(Clone, Copy)]
pub(in crate::pages) struct ReviewPanel {
    restore: Signal<SnapshotRestoreWorkbench>,
    comparison: Signal<Comparison>,
}

impl ReviewPanel {
    pub(in crate::pages) fn new() -> Self {
        Self {
            // The application owns a single active review. Navigating from
            // Editor to Sync must not strand the frozen identity.
            restore: global::<SnapshotRestoreWorkbench>(),
            comparison: signal(Comparison::Closed),
        }
    }

    fn load(self, target: SnapshotRestoreTarget) {
        if self.restore.with(SnapshotRestoreWorkbench::is_visible)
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
            self.restore.with(SnapshotRestoreWorkbench::is_visible)
                || self
                    .comparison
                    .with(|v| matches!(v, Comparison::Loading(_)))
        };
        view()
            .flex_row()
            .flex_wrap()
            .gap_2()
            .child(
                button()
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
            .child(
                button()
                    .disabled(busy)
                    .on_press(move || {
                        self.comparison.set(Comparison::Closed);
                        run_review(self.restore, |model| model.open(target.clone()));
                    })
                    .px_3()
                    .py_2()
                    .rounded(move || theme().radius)
                    .bg(move || theme().sidebar_accent)
                    .child(
                        text(move || store::tr("snapshot_restore_review_action"))
                            .text_color(move || theme().foreground),
                    ),
            )
    }

    pub(in crate::pages) fn panel(self) -> impl IntoElement {
        let state = self.restore;
        view()
            .flex_col()
            .gap_2()
            .child(
                when(
                    move || self.comparison.with(|s| !matches!(s, Comparison::Closed)),
                    move || {
                        view()
                            .gap_2()
                            .child(
                                text(move || {
                                    self.comparison
                                        .with(|v| comparison_text(v, &Lang(&store::locale())))
                                })
                                .text_color(move || theme().foreground),
                            )
                            .child(
                                when(
                                    move || {
                                        !self
                                            .comparison
                                            .with(|v| matches!(v, Comparison::Loading(_)))
                                    },
                                    move || {
                                        action("sync_diff_close", move || {
                                            self.comparison.set(Comparison::Closed)
                                        })
                                    },
                                )
                                .otherwise(view),
                            )
                    },
                )
                .otherwise(view),
            )
            .child(
                when(
                    move || state.with(SnapshotRestoreWorkbench::is_visible),
                    move || review_body(state),
                )
                .otherwise(view),
            )
    }
}

fn action(key: &'static str, press: impl Fn() + 'static) -> impl IntoElement {
    button()
        .px_3()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .on_press(press)
        .child(text(move || store::tr(key)).text_color(move || theme().foreground))
}

fn review_text(model: &SnapshotRestoreWorkbench, lang: &Lang<'_>) -> String {
    let projection = project_restore(model, lang);
    let mut text = projection.status;
    if let Some(review) = model.review() {
        text.push_str(&format!(
            "\n{}\n{}\n{}\n{}\n{}\n{}",
            projection.details,
            diff_body(&review.difference, lang),
            lang.text("snapshot_restore_before"),
            redact_profile_preview_bounded(&review.before_yaml, 100),
            lang.text("snapshot_restore_after"),
            redact_profile_preview_bounded(&review.restored_yaml, 100)
        ));
    }
    text
}

fn review_body(state: Signal<SnapshotRestoreWorkbench>) -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .child(
            text(move || store::tr("snapshot_restore_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(
            scroll().h(px(216.0)).child(
                text(move || state.with(|model| review_text(model, &Lang(&store::locale()))))
                    .text_color(move || theme().foreground),
            ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    when(
                        move || state.with(SnapshotRestoreWorkbench::can_confirm),
                        move || {
                            action("snapshot_restore_confirm", move || {
                                run_review(state, SnapshotRestoreWorkbench::confirm)
                            })
                        },
                    )
                    .otherwise(view),
                )
                .child(
                    when(
                        move || state.with(SnapshotRestoreWorkbench::can_retry),
                        move || {
                            action("snapshot_restore_retry", move || {
                                run_review(state, SnapshotRestoreWorkbench::retry)
                            })
                        },
                    )
                    .otherwise(view),
                )
                .child(
                    when(
                        move || state.with(SnapshotRestoreWorkbench::can_cancel),
                        move || {
                            action("snapshot_restore_cancel", move || {
                                run_review(state, SnapshotRestoreWorkbench::cancel)
                            })
                        },
                    )
                    .otherwise(view),
                ),
        )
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
        let text = diff_body(&diff, &Lang("zh-CN"));
        assert!(text.contains("+1") && text.contains("→ 3") && !text.contains("secret"));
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
