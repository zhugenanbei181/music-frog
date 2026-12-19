//! Runtime probe settings editor for the Settings page.
//!
//! The draft is seeded only from the owner's `probe_settings` readback. The
//! shared editor owns validation, pending state and readback fencing; this
//! surface only translates keystrokes into editor edits and the apply press
//! into the typed `SetRuntimeProbeSettings` intent.

use crate::components::field::styled_input;
use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_presentation::runtime_probe_settings_editor::RuntimeProbeSettingsEditor;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

pub(super) fn runtime_probe_settings() -> impl IntoElement {
    let editor = signal_with(RuntimeProbeSettingsEditor::default(), SignalEquals::Never);
    let observed = computed(|| store::read(|snapshot| snapshot.map(|s| s.probe_settings.clone())));
    effect(move || {
        if let Some(snapshot) = observed.get() {
            editor.update(|model| model.observe(&snapshot));
        }
    });
    let has_draft = computed(move || editor.with(|model| model.draft().is_some()));
    let can_apply = computed(move || editor.with(|model| model.can_apply()));
    let pending = computed(move || editor.with(|model| model.is_pending()));
    view()
        .flex_col()
        .gap_2()
        .p_3()
        .bg(|| theme().card)
        .rounded(|| theme().radius)
        .child(
            text(|| store::tr("proxy_probe_settings_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(
            text(|| store::tr("proxy_probe_settings_description"))
                .text_color(|| theme().muted_foreground),
        )
        .child(
            text(move || {
                editor.with(|model| {
                    if let Some(failure) = model.failure() {
                        if model.draft().is_none() {
                            format!(
                                "{}: {}",
                                store::tr("proxy_probe_settings_unavailable"),
                                failure.message
                            )
                        } else {
                            failure.message.clone()
                        }
                    } else if let Some(failure) = model.validation() {
                        failure.message.clone()
                    } else if model.is_pending() {
                        store::tr("proxy_probe_settings_pending")
                    } else {
                        store::tr("proxy_probe_settings_description")
                    }
                })
            })
            .test_id("settings-runtime-probe-status")
            .text_color(move || {
                if editor.with(|model| model.failure().is_some() || model.validation().is_some()) {
                    theme().destructive
                } else {
                    theme().muted_foreground
                }
            }),
        )
        .child(
            when(
                move || has_draft.get(),
                move || {
                    view()
                        .flex_col()
                        .gap_2()
                        .child(
                            text(|| store::tr("runtime_probe_url_label"))
                                .text_color(|| theme().foreground),
                        )
                        .child(
                            styled_input()
                                .test_id("settings-runtime-probe-url")
                                .value(move || {
                                    editor
                                        .with(|model| model.draft().map(|draft| draft.url.clone()))
                                        .unwrap_or_default()
                                })
                                .on_change(move |value: &str| {
                                    let value = value.to_owned();
                                    editor.update(move |model| model.edit_url(value));
                                })
                                .px_3()
                                .py_2(),
                        )
                        .child(
                            text(|| store::tr("runtime_probe_timeout_label"))
                                .text_color(|| theme().foreground),
                        )
                        .child(
                            styled_input()
                                .test_id("settings-runtime-probe-timeout")
                                .value(move || {
                                    editor
                                        .with(|model| {
                                            model.draft().map(|draft| draft.timeout_ms.clone())
                                        })
                                        .unwrap_or_default()
                                })
                                .on_change(move |value: &str| {
                                    let value = value.to_owned();
                                    editor.update(move |model| model.edit_timeout(value));
                                })
                                .px_3()
                                .py_2(),
                        )
                        .child(
                            button()
                                .test_id("settings-runtime-probe-apply")
                                .self_start()
                                .px_3()
                                .py_2()
                                .rounded(|| theme().radius)
                                .bg(|| theme().primary)
                                .disabled(move || pending.get() || !can_apply.get())
                                .on_press(move || save(editor))
                                .child(
                                    text(move || {
                                        store::tr(if pending.get() {
                                            "proxy_probe_settings_pending"
                                        } else {
                                            "proxy_probe_settings_apply"
                                        })
                                    })
                                    .text_color(move || theme().primary_foreground),
                                ),
                        )
                },
            )
            .otherwise(view),
        )
}

fn save(editor: Signal<RuntimeProbeSettingsEditor>) {
    let mut pending = None;
    editor.update(|model| pending = model.begin().ok());
    if let Some(pending) = pending {
        spawn(async move {
            let result = store::dispatch_output(CommandIntent::SetRuntimeProbeSettings {
                settings: pending.settings.clone(),
            })
            .await
            .map(|_| ());
            let observed = store::read(|snapshot| snapshot.map(|s| s.probe_settings.clone()));
            editor.update(|model| {
                let _ = model.finish(pending.token, result);
                if let Some(snapshot) = observed {
                    model.observe(&snapshot);
                }
            });
        });
    }
}
