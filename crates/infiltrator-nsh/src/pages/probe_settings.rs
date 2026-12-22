//! Shared runtime probe settings editor for the NSH Settings and Proxies pages.
//!
//! The draft is seeded only from the owner's `probe_settings` readback. The
//! shared `RuntimeProbeSettingsEditor` owns validation, pending state and
//! readback fencing; this module only renders that state, translates input
//! keystrokes into editor edits, and dispatches the typed
//! `SetRuntimeProbeSettings` intent. The Proxies page adds a typed local
//! review panel: Open reveals the editor, Cancel discards the draft and closes
//! the review without an owner write, and Refresh asks the installed host for
//! a fresh snapshot.

use crate::components::field::styled_input;
use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::runtime_settings::RuntimeProbeSettings;
use infiltrator_presentation::runtime_probe_settings_editor::{
    RuntimeProbeSettingsEditor, RuntimeProbeSettingsWriteOutcome,
};
use infiltrator_shared::locales::Lang;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, theme};
use nsh_core::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProbeSurface {
    Settings,
    Proxies,
}

#[derive(Clone, Copy)]
struct ProbeIds {
    editor: &'static str,
    status: &'static str,
    url: &'static str,
    timeout: &'static str,
    apply: &'static str,
    cancel: &'static str,
    refresh: &'static str,
    open: &'static str,
}

impl ProbeSurface {
    const fn ids(self) -> ProbeIds {
        match self {
            Self::Settings => ProbeIds {
                editor: "settings-runtime-probe-editor",
                status: "settings-runtime-probe-status",
                url: "settings-runtime-probe-url",
                timeout: "settings-runtime-probe-timeout",
                apply: "settings-runtime-probe-apply",
                cancel: "settings-runtime-probe-cancel",
                refresh: "settings-runtime-probe-refresh",
                open: "settings-runtime-probe-open",
            },
            Self::Proxies => ProbeIds {
                editor: "proxies-probe-settings-editor",
                status: "proxies-probe-settings-status",
                url: "proxies-probe-settings-url",
                timeout: "proxies-probe-settings-timeout",
                apply: "proxies-probe-settings-apply",
                cancel: "proxies-probe-settings-cancel",
                refresh: "proxies-probe-settings-refresh",
                open: "proxies-probe-settings-open",
            },
        }
    }
}

/// The typed local disclosure of the Proxies probe-settings review.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ProbePanel {
    #[default]
    Closed,
    Open,
}

/// The typed outcome message shown beside the shared editor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum ProbeNotice {
    #[default]
    Observed,
    Updated(RuntimeProbeSettings),
    Refreshed,
}

/// The local view state around the shared probe editor: whether the Proxies
/// review is open and which typed notice the last surface action produced.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ProbeReview {
    panel: ProbePanel,
    notice: ProbeNotice,
}

impl ProbeReview {
    fn is_open(&self) -> bool {
        matches!(self.panel, ProbePanel::Open)
    }

    fn open(&mut self) {
        self.panel = ProbePanel::Open;
        self.notice = ProbeNotice::Observed;
    }

    fn cancel(&mut self) {
        self.panel = ProbePanel::Closed;
        self.notice = ProbeNotice::Observed;
    }

    fn updated(&mut self, settings: RuntimeProbeSettings) {
        self.notice = ProbeNotice::Updated(settings);
    }

    fn refreshed(&mut self) {
        self.notice = ProbeNotice::Refreshed;
    }

    fn clear_notice(&mut self) {
        self.notice = ProbeNotice::Observed;
    }
}

fn probe_editor_signal() -> Signal<RuntimeProbeSettingsEditor> {
    let editor = signal_with(RuntimeProbeSettingsEditor::default(), SignalEquals::Never);
    let observed = computed(|| store::read(|snapshot| snapshot.map(|s| s.probe_settings.clone())));
    effect(move || {
        if let Some(observed) = observed.get() {
            editor.update(|model| model.observe(&observed));
        }
    });
    editor
}

fn status_text(locale: &str, editor: &RuntimeProbeSettingsEditor, notice: &ProbeNotice) -> String {
    let lang = Lang(locale);
    if let Some(failure) = editor.failure() {
        if editor.draft().is_some() && editor.can_apply() {
            return interpolate(
                lang.text("proxies_probe_settings_failed").as_ref(),
                &[("reason", failure.message.as_str())],
            );
        }
        return format!(
            "{}: {}",
            lang.text("proxy_probe_settings_unavailable"),
            failure.message
        );
    }
    if let Some(validation) = editor.validation() {
        return validation.message.clone();
    }
    if editor.is_pending() {
        return lang.text("proxy_probe_settings_pending").into_owned();
    }
    match notice {
        ProbeNotice::Observed => lang.text("proxies_probe_settings_observed").into_owned(),
        ProbeNotice::Refreshed => lang.text("proxies_probe_settings_refreshed").into_owned(),
        ProbeNotice::Updated(settings) => {
            let value = format!("{} · {} ms", settings.url(), settings.timeout_ms());
            interpolate(
                lang.text("proxies_probe_settings_applied").as_ref(),
                &[("value", value.as_str())],
            )
        }
    }
}

fn cancel(
    surface: ProbeSurface,
    editor: Signal<RuntimeProbeSettingsEditor>,
    review: Signal<ProbeReview>,
) {
    if editor.with(RuntimeProbeSettingsEditor::is_pending) {
        return;
    }
    editor.update(|model| model.cancel());
    review.update(|current| match surface {
        ProbeSurface::Proxies => current.cancel(),
        ProbeSurface::Settings => current.clear_notice(),
    });
}

fn refresh(editor: Signal<RuntimeProbeSettingsEditor>, review: Signal<ProbeReview>) {
    spawn(async move {
        if store::refresh().await.is_ok() {
            let observed = store::read(|snapshot| snapshot.map(|s| s.probe_settings.clone()));
            if let Some(observed) = observed {
                editor.update(|model| model.observe(&observed));
            }
            review.update(ProbeReview::refreshed);
        }
    });
}

fn save(editor: Signal<RuntimeProbeSettingsEditor>, review: Signal<ProbeReview>) {
    let mut pending = None;
    editor.update(|model| pending = model.begin().ok());
    let Some(pending) = pending else {
        return;
    };
    spawn(async move {
        let result = store::dispatch_output(CommandIntent::SetRuntimeProbeSettings {
            settings: pending.settings.clone(),
        })
        .await
        .map(|_| ());
        let observed = store::read(|snapshot| snapshot.map(|s| s.probe_settings.clone()));
        let mut outcome = None;
        editor.update(|model| {
            outcome = Some(model.finish(pending.token, result));
            if let Some(snapshot) = observed.as_ref() {
                model.observe(snapshot);
            }
        });
        review.update(|current| match outcome {
            Some(RuntimeProbeSettingsWriteOutcome::Saved) => {
                current.updated(pending.settings.clone());
            }
            Some(RuntimeProbeSettingsWriteOutcome::Failed) => current.clear_notice(),
            Some(RuntimeProbeSettingsWriteOutcome::Stale) | None => {}
        });
    });
}

fn card(
    surface: ProbeSurface,
    editor: Signal<RuntimeProbeSettingsEditor>,
    review: Signal<ProbeReview>,
) -> impl IntoElement {
    let ids = surface.ids();
    let has_draft = computed(move || editor.with(|model| model.draft().is_some()));
    let can_apply = computed(move || editor.with(|model| model.can_apply()));
    let pending = computed(move || editor.with(RuntimeProbeSettingsEditor::is_pending));
    let retrying =
        computed(move || editor.with(|model| model.failure().is_some() && model.can_apply()));
    view()
        .test_id(ids.editor)
        .flex_col()
        .gap_2()
        .p_3()
        .bg(|| theme().card)
        .rounded(|| theme().radius)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    text(|| store::tr("proxy_probe_settings_title"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(|| theme().foreground),
                )
                .child(
                    button()
                        .test_id(ids.refresh)
                        .disabled(move || pending.get())
                        .on_press(move || refresh(editor, review))
                        .px_3()
                        .py_1()
                        .rounded(|| theme().radius)
                        .bg(|| theme().sidebar_accent)
                        .child(text(|| store::tr("refresh")).text_color(|| theme().foreground)),
                )
                .child(
                    button()
                        .test_id(ids.cancel)
                        .disabled(move || pending.get())
                        .on_press(move || cancel(surface, editor, review))
                        .px_3()
                        .py_1()
                        .rounded(|| theme().radius)
                        .bg(|| theme().sidebar_accent)
                        .child(text(|| store::tr("btn_cancel")).text_color(|| theme().foreground)),
                ),
        )
        .child(
            text(|| store::tr("proxy_probe_settings_description"))
                .text_color(|| theme().muted_foreground),
        )
        .child(
            text(move || {
                let locale = store::locale();
                editor.with(|model| {
                    review.with(|current| status_text(&locale, model, &current.notice))
                })
            })
            .test_id(ids.status)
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
                                .test_id(ids.url)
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
                                .test_id(ids.timeout)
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
                                .test_id(ids.apply)
                                .self_start()
                                .px_3()
                                .py_2()
                                .rounded(|| theme().radius)
                                .bg(|| theme().primary)
                                .disabled(move || pending.get() || !can_apply.get())
                                .on_press(move || save(editor, review))
                                .child(
                                    text(move || {
                                        if pending.get() {
                                            store::tr("proxy_probe_settings_pending")
                                        } else if retrying.get() {
                                            store::tr("common_retry")
                                        } else {
                                            store::tr("proxy_probe_settings_apply")
                                        }
                                    })
                                    .text_color(|| theme().primary_foreground),
                                ),
                        )
                },
            )
            .otherwise(view),
        )
}

/// The always-visible probe editor mounted on the Settings page.
pub(crate) fn settings_panel() -> impl IntoElement {
    let editor = probe_editor_signal();
    let review = signal(ProbeReview::default());
    card(ProbeSurface::Settings, editor, review)
}

/// The Proxies page's probe-settings review: one open control plus the shared
/// editor card, mounted only while the typed panel is open.
#[derive(Clone, Copy)]
pub(crate) struct ProxiesProbeSettings {
    editor: Signal<RuntimeProbeSettingsEditor>,
    review: Signal<ProbeReview>,
}

impl ProxiesProbeSettings {
    pub(crate) fn new() -> Self {
        Self {
            editor: probe_editor_signal(),
            review: signal(ProbeReview::default()),
        }
    }

    pub(crate) fn open_button(self) -> impl IntoElement {
        let review = self.review;
        let ids = ProbeSurface::Proxies.ids();
        button()
            .test_id(ids.open)
            .disabled(move || review.with(ProbeReview::is_open))
            .on_press(move || {
                if review.with_untracked(|current| !current.is_open()) {
                    review.update(ProbeReview::open);
                }
            })
            .px_3()
            .py_1()
            .rounded(move || theme().radius)
            .bg(move || theme().sidebar_accent)
            .child(
                text(|| store::tr("proxy_probe_settings_title"))
                    .text_color(move || theme().foreground),
            )
    }

    pub(crate) fn view(self) -> impl IntoElement {
        let editor = self.editor;
        let review = self.review;
        when(
            move || review.with(ProbeReview::is_open),
            move || card(ProbeSurface::Proxies, editor, review),
        )
        .otherwise(view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::runtime_settings::RuntimeProbeSettingsState;
    use lurker_core_contract::error::{ErrorCode, Failure};

    #[test]
    fn review_open_cancel_and_notices_are_explicit_transitions() {
        let mut review = ProbeReview::default();
        assert!(!review.is_open());
        review.open();
        assert!(review.is_open());
        review.updated(RuntimeProbeSettings::default());
        assert!(matches!(review.notice, ProbeNotice::Updated(_)));
        review.refreshed();
        assert_eq!(review.notice, ProbeNotice::Refreshed);
        review.cancel();
        assert!(!review.is_open());
        assert_eq!(review.notice, ProbeNotice::Observed);
    }

    #[test]
    fn status_text_reports_pending_refusal_and_applied_notice() {
        let original = RuntimeProbeSettings::default();
        let mut editor = RuntimeProbeSettingsEditor::default();
        editor.observe(&RuntimeProbeSettingsState::Available { settings: original });
        assert_eq!(
            status_text("en-US", &editor, &ProbeNotice::Observed),
            "Probe settings observed from the host"
        );
        editor.edit_timeout("7500".into());
        let pending = editor.begin().expect("edited draft is applicable");
        assert_eq!(
            status_text("en-US", &editor, &ProbeNotice::Observed),
            "Saving…"
        );
        editor.finish(
            pending.token,
            Err(Failure::new(ErrorCode::Permission, "denied", false)),
        );
        assert_eq!(
            status_text("en-US", &editor, &ProbeNotice::Observed),
            "Probe settings were not updated: denied"
        );

        let applied =
            RuntimeProbeSettings::new("https://probe.example.test/updated", 7500).unwrap();
        let mut ready = RuntimeProbeSettingsEditor::default();
        ready.observe(&RuntimeProbeSettingsState::Available {
            settings: applied.clone(),
        });
        assert_eq!(
            status_text("en-US", &ready, &ProbeNotice::Updated(applied)),
            "Probe settings updated: https://probe.example.test/updated · 7500 ms"
        );
    }
}
