//! The same fixed directive-DSL workbench as Slint. No VM or file access
//! lives here; preview, confirmation and cancellation all use the host.
use super::super::profiles::{action, action_id};
use crate::store;
use infiltrator_contract::design_resources::IconSemantic;
use infiltrator_contract::script_export::ScriptExportKind;
use infiltrator_contract::script_export_review::{ScriptExportDraft, ScriptExportValidationScope};
use infiltrator_domain::script_engine::ScriptEngine;
use infiltrator_presentation::profile_preview::redact_profile_preview_bounded;
use infiltrator_presentation::script_console_projection::project_report;
use infiltrator_presentation::script_export_projection::project_script_export;
use infiltrator_presentation::script_workbench::{ScriptPending, ScriptWorkbench};
use infiltrator_shared::locales::Lang;
use lurker_ui_presentation::copy::TextCatalog;
use lurker_ui_presentation::failure_projection::failure_message;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

pub(super) fn model() -> Signal<ScriptWorkbench> {
    let model = global::<ScriptWorkbench>();
    effect(move || {
        // After the first local operation only that operation's correlated
        // result may replace its report or frozen export review.
        let mut state = model.get_untracked();
        if state.has_local_actions() {
            return;
        }
        store::read(|snapshot| {
            state.observe_snapshot(snapshot.and_then(|s| s.script_sandbox.clone()));
            state.observe_export(snapshot.and_then(|s| s.script_export.clone()));
        });
        model.set(state);
    });
    model
}

fn prepare(script: &mut ScriptWorkbench) -> Option<ScriptPending> {
    if script.script_code().trim().is_empty() {
        return None;
    }
    // Do not attach a profile or any input YAML to a script-only export.
    script.prepare_export(ScriptExportDraft {
        kind: ScriptExportKind::DirectiveDslScript,
        validation_scope: ScriptExportValidationScope::Unscoped,
        profile: None,
        base_yaml: String::new(),
        mixin_yaml: String::new(),
        script_code: script.script_code().to_owned(),
        preset: script.selected_preset().map(str::to_owned),
    })
}

fn step(
    state: Signal<ScriptWorkbench>,
    transition: fn(&mut ScriptWorkbench) -> Option<ScriptPending>,
) {
    let mut pending = None;
    state.update(|model| pending = transition(model));
    if let Some(pending) = pending {
        // Like the global reducer, terminal delivery outlives the pressed button.
        Owner::detached().run(|| {
            spawn(async move {
                let result = store::dispatch_output(pending.intent).await;
                state.update(|model| model.finish(pending.operation, result));
            })
        });
    }
}

fn report(model: &ScriptWorkbench, lang: &Lang<'_>) -> String {
    if let Some(failure) = model.failure() {
        return failure_message(failure, lang);
    }
    if model.is_running() {
        return lang.text("script_workbench_running").into_owned();
    }
    if model.is_export_visible() {
        let page = project_script_export(model, lang);
        return [page.status, page.details, page.content, page.path].join("\n");
    }
    let Some(snapshot) = model.snapshot() else {
        return lang.text("script_workbench_unobserved").into_owned();
    };
    let page = project_report(snapshot, lang);
    [
        page.engine,
        page.capabilities,
        page.hook,
        page.breaker,
        page.limits,
        snapshot.error_detail.clone().unwrap_or_default(),
        page.directives.join("\n"),
        lang.text("script_sandbox_logs").into_owned(),
        page.logs.join("\n"),
        lang.text("script_sandbox_output").into_owned(),
        redact_profile_preview_bounded(&page.output, 100),
    ]
    .into_iter()
    .filter(|line| !line.is_empty())
    .collect::<Vec<_>>()
    .join("\n")
}

fn commands(state: Signal<ScriptWorkbench>) -> impl IntoElement {
    let ready = move || state.with(|s| !s.busy() && !s.is_export_visible());
    let has_code = move || state.with(|s| !s.script_code().trim().is_empty());
    view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(
            when(
                move || ready() && has_code(),
                move || {
                    action_id(
                        IconSemantic::Start,
                        "script-sandbox-run",
                        "script_sandbox_run",
                        move || step(state, ScriptWorkbench::run),
                    )
                },
            )
            .otherwise(view),
        )
        .child(
            when(ready, move || {
                action(IconSemantic::Delete, "common_clear", move || {
                    step(state, ScriptWorkbench::clear)
                })
            })
            .otherwise(view),
        )
        .child(
            when(
                move || ready() && has_code(),
                move || {
                    action_id(
                        IconSemantic::ArrowUp,
                        "script-export-prepare",
                        "script_export_review_action",
                        move || step(state, prepare),
                    )
                },
            )
            .otherwise(view),
        )
        .child(
            when(
                move || state.with(ScriptWorkbench::can_retry),
                move || {
                    action(IconSemantic::Refresh, "script_workbench_retry", move || {
                        step(state, ScriptWorkbench::retry)
                    })
                },
            )
            .otherwise(view),
        )
        .child(
            when(
                move || {
                    state.with(|s| {
                        s.is_export_visible()
                            && project_script_export(s, &Lang(&store::locale())).confirm
                    })
                },
                move || {
                    action(IconSemantic::Check, "btn_save", move || {
                        step(state, ScriptWorkbench::confirm_export)
                    })
                },
            )
            .otherwise(view),
        )
        .child(
            when(
                move || state.with(|s| s.is_export_visible() && !s.is_exporting()),
                move || {
                    action(IconSemantic::Close, "modal_close", move || {
                        step(state, ScriptWorkbench::cancel_export)
                    })
                },
            )
            .otherwise(view),
        )
}

pub(super) fn panel(state: Signal<ScriptWorkbench>) -> impl IntoElement {
    let locked = move || state.with(|s| s.busy() || s.is_export_visible());
    let mut presets = view().flex_row().flex_wrap().gap_2();
    for preset in ScriptEngine::builtin_presets() {
        let id = preset.id;
        let selected = move || state.with(|s| s.selected_preset() == Some(id));
        presets = presets.child(
            button()
                .test_id(&format!("script-preset-{id}"))
                .disabled(locked)
                .selected(selected)
                .on_press(move || state.update(|s| s.select_preset(id)))
                .px_3()
                .py_2()
                .rounded(move || theme().radius)
                .bg(move || {
                    if selected() {
                        theme().primary
                    } else {
                        theme().sidebar_accent
                    }
                })
                .child(text(preset.name).text_color(move || {
                    if selected() {
                        theme().primary_foreground
                    } else {
                        theme().foreground
                    }
                })),
        );
    }
    view()
        .test_id("script-workbench-panel")
        .flex_col()
        .gap_2()
        .child(
            text(move || store::tr("script_sandbox_subtitle"))
                .text_color(move || theme().muted_foreground),
        )
        .child(presets)
        .child(
            text(move || store::tr("script_sandbox_code_input"))
                .text_color(move || theme().foreground),
        )
        .child(
            view().w_full().h(px(160.0)).child(
                nsh_base::editor()
                    .test_id("script-code-input")
                    .value(move || state.with(|s| SharedString::from(s.script_code().to_owned())))
                    .read_only(locked)
                    .on_change(move |value: &SharedString| {
                        state.update(|s| s.edit_script(value.to_string()))
                    })
                    .size_full(),
            ),
        )
        .child(
            text(move || store::tr("script_sandbox_input_preview"))
                .text_color(move || theme().foreground),
        )
        .child(
            view().w_full().h(px(140.0)).child(
                nsh_base::editor()
                    .test_id("script-input-input")
                    .value(move || state.with(|s| SharedString::from(s.input_yaml().to_owned())))
                    .read_only(locked)
                    .on_change(move |value: &SharedString| {
                        state.update(|s| s.edit_yaml(value.to_string()))
                    })
                    .language("yaml")
                    .size_full(),
            ),
        )
        .child(
            text(move || state.with(|s| report(s, &Lang(&store::locale()))))
                .test_id("script-workbench-report")
                .text_color(move || theme().foreground),
        )
        .child(commands(state))
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::command::CommandIntent;
    use lurker_core_contract::error::Failure;
    #[test]
    fn script_export_does_not_embed_yaml_or_save_without_review() {
        let mut state = ScriptWorkbench::default();
        assert!(prepare(&mut state).is_none());
        state.edit_yaml("password: private".into());
        state.select_preset("remove-ads");
        let request = prepare(&mut state).unwrap();
        let CommandIntent::PrepareScriptExport { draft } = request.intent else {
            panic!("expected an export review")
        };
        assert_eq!(draft.kind, ScriptExportKind::DirectiveDslScript);
        assert!(
            draft.base_yaml.is_empty() && draft.mixin_yaml.is_empty() && draft.profile.is_none()
        );
        assert_eq!(draft.script_code, state.script_code());
        assert!(state.confirm_export().is_none());
        state.finish(request.operation, Err(Failure::unsupported("test host")));
        assert!(state.confirm_export().is_none());
        assert!(state.cancel_export().is_none());
        assert!(!state.is_export_visible());
    }
}
