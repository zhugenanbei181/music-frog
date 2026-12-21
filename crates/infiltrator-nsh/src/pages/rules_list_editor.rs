//! The Rules whole-list draft review on the shared typed editor.
//!
//! `RuleListEditor` owns the draft, row identities, source fence and save
//! phase; this module only adapts the published owner snapshot onto it and
//! dispatches the source-fenced `CommitRuleList` intent once the operator
//! confirms. The status and preview copy come from the shared projection,
//! never from a second local table.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::rule_document::RuleListCommit;
use infiltrator_presentation::rule_list_editor::RuleListEditor;
use infiltrator_presentation::rule_list_projection::{editor_preview, editor_status};
use infiltrator_shared::locales::Lang;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::store;

/// Render the draft review bar while an owner document is observed.
pub(super) fn review(editor: Signal<RuleListEditor>) -> impl IntoElement {
    let status = computed(move || {
        let locale = store::locale();
        let lang = Lang(&locale);
        editor.with(|model| editor_status(model, &lang))
    });
    let preview = computed(move || {
        let locale = store::locale();
        let lang = Lang(&locale);
        editor.with(|model| editor_preview(model, &lang))
    });
    let can_save = computed(move || editor.with(|model| model.can_save()));
    let can_stage =
        computed(move || editor.with(|model| model.editable() && model.row_id(0).is_some()));
    let can_discard = computed(move || {
        editor.with(|model| {
            !model.is_pending()
                && !model.is_awaiting_readback()
                && (model.dirty() || model.source_changed())
        })
    });
    let has_failure = computed(move || editor.with(|model| model.failure().is_some()));
    when(
        move || editor.with(|model| model.base.is_some()),
        move || {
            view()
                .test_id("rules-list-editor")
                .flex_col()
                .gap_2()
                .p_3()
                .rounded(move || theme().radius)
                .bg(move || theme().card)
                .border_1()
                .border_color(move || theme().border)
                .child(
                    text(move || status.get())
                        .test_id("rules-list-status")
                        .text_color(move || theme().foreground),
                )
                .child(
                    when(
                        move || !preview.with(Vec::is_empty),
                        move || {
                            view()
                                .test_id("rules-list-preview")
                                .flex_col()
                                .gap_1()
                                .child(each(
                                    move || preview.get(),
                                    |line: &String| line.clone(),
                                    move |line, _| {
                                        text(move || line.get())
                                            .text_color(move || theme().muted_foreground)
                                    },
                                ))
                        },
                    )
                    .otherwise(view),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            button()
                                .test_id("rules-list-stage-toggle")
                                .disabled(move || !can_stage.get())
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
                                .on_press(move || commit(editor))
                                .px_3()
                                .py_1()
                                .rounded(move || theme().radius)
                                .bg(move || theme().sidebar_accent)
                                .child(
                                    text(move || {
                                        if has_failure.get() {
                                            store::tr("common_retry")
                                        } else {
                                            store::tr("rules_save_btn")
                                        }
                                    })
                                    .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            button()
                                .test_id("rules-list-discard")
                                .disabled(move || !can_discard.get())
                                .on_press(move || {
                                    editor.update(|model| {
                                        model.discard();
                                    });
                                })
                                .px_3()
                                .py_1()
                                .rounded(move || theme().radius)
                                .bg(move || theme().sidebar_accent)
                                .child(
                                    text(|| store::tr("rules_draft_discard"))
                                        .text_color(move || theme().foreground),
                                ),
                        ),
                )
        },
    )
    .otherwise(view)
}

fn commit(editor: Signal<RuleListEditor>) {
    let mut pending = None;
    editor.update(|model| pending = model.begin().ok());
    let Some((operation, request)) = pending else {
        return;
    };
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
        let page = store::read(|snapshot| snapshot.map(|snapshot| snapshot.pages.rules.clone()));
        editor.update(|model| {
            if let Some(page) = page {
                model.observe_page(&page);
            }
        });
    });
}
