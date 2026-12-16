//! Subscription metadata draft. Every write starts from the metadata
//! of the selected owner row, never from the active profile by accident.
use super::action;
use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::subscription_import::SubscriptionScheduleDraft;
use infiltrator_contract::surface_snapshot::ProfileSnapshot;
use infiltrator_presentation::editable_draft::EditableDraft;
use infiltrator_presentation::subscription_status_projection::{
    backup_status, conditional_request,
};
use infiltrator_shared::locales::Lang;
use nsh_base::{button, input, theme};
use nsh_core::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Fetch {
    agent: String,
    insecure: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Settings {
    id: String,
    schedule: SubscriptionScheduleDraft,
    fetch: Fetch,
    auto_reload: bool,
}

impl From<&ProfileSnapshot> for Settings {
    fn from(p: &ProfileSnapshot) -> Self {
        Self {
            id: p.id.clone(),
            schedule: SubscriptionScheduleDraft {
                url: p.url.clone(),
                auto_update_enabled: p.auto_update_enabled,
                update_interval_hours: p
                    .update_interval_hours
                    .map(|n| n.to_string())
                    .unwrap_or_default(),
                cron_expression: p.cron_expression.clone(),
            },
            fetch: Fetch {
                agent: p.user_agent.clone(),
                insecure: p.insecure_skip_verify,
            },
            auto_reload: p.auto_reload_core,
        }
    }
}

impl Settings {
    fn schedule_change(
        &self,
        draft: &EditableDraft<SubscriptionScheduleDraft>,
    ) -> Option<CommandIntent> {
        if !draft.is_modified() || draft.baseline() != Some(&self.schedule) {
            return None;
        }
        let mut next = draft.value().clone();
        next.url = next.url.trim().to_owned();
        next.cron_expression = next
            .cron_expression
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        next.update_interval_hours = next.update_interval_hours.trim().to_owned();
        (next != self.schedule).then(|| CommandIntent::UpdateSubscriptionSchedule {
            profile_id: self.id.clone(),
            draft: next,
        })
    }

    fn fetch_change(&self, draft: &EditableDraft<Fetch>) -> Option<CommandIntent> {
        if !draft.is_modified() || draft.baseline() != Some(&self.fetch) {
            return None;
        }
        let agent = draft.value().agent.trim();
        Some(CommandIntent::UpdateSubscriptionFetchSettings {
            profile_id: self.id.clone(),
            user_agent: (!agent.is_empty()).then(|| agent.to_owned()),
            insecure_skip_verify: draft.value().insecure,
        })
    }

    fn reload_change(&self, draft: &EditableDraft<bool>) -> Option<CommandIntent> {
        (draft.is_modified() && draft.baseline() == Some(&self.auto_reload)).then(|| {
            CommandIntent::SetSubscriptionAutoReload {
                profile_id: self.id.clone(),
                enabled: *draft.value(),
            }
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Submission {
    Ready,
    Saving,
}

fn save_button(
    label: &'static str,
    phase: Signal<Submission>,
    intent: Memo<Option<CommandIntent>>,
) -> impl IntoElement {
    let enabled = move || phase.get() == Submission::Ready && intent.with(Option::is_some);
    button()
        .disabled(move || !enabled())
        .on_press(move || {
            if !enabled() {
                return;
            }
            if let Some(request) = intent.get() {
                phase.set(Submission::Saving);
                spawn(async move {
                    let _ = store::dispatch(request).await;
                    if phase.try_get().is_some() {
                        phase.set(Submission::Ready);
                    }
                });
            }
        })
        .px_3()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || {
            if enabled() {
                theme().primary
            } else {
                theme().muted
            }
        })
        .child(text(move || store::tr(label)).text_color(move || {
            if enabled() {
                theme().primary_foreground
            } else {
                theme().muted_foreground
            }
        }))
}

fn toggle(
    label: &'static str,
    active: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .selected(active)
        .on_press(press)
        .px_3()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || {
            if active() {
                theme().primary
            } else {
                theme().sidebar_accent
            }
        })
        .child(
            text(move || format!("{} {}", if active() { "✓" } else { "○" }, store::tr(label)))
                .text_color(move || {
                    if active() {
                        theme().primary_foreground
                    } else {
                        theme().foreground
                    }
                }),
        )
}

fn field(
    label: &'static str,
    value: impl Fn() -> String + 'static,
    update: impl Fn(String) + 'static,
) -> impl IntoElement {
    view()
        .gap_1()
        .child(text(move || store::tr(label)).text_color(move || theme().muted_foreground))
        .child(
            input()
                .value(value)
                .on_change(move |s: &str| update(s.to_owned()))
                .px_3()
                .py_2(),
        )
}

pub(super) fn panel(id: String) -> impl IntoElement {
    let profile = computed(move || {
        store::read(|s| {
            s?.pages
                .profiles
                .data
                .as_ref()?
                .profiles
                .iter()
                .find(|p| p.id == id)
                .cloned()
        })
    });
    let current = computed(move || profile.with(|p| p.as_ref().map(Settings::from)));
    let Some(initial) = current.get_untracked() else {
        return view().into_element();
    };
    let schedule = signal(EditableDraft::committed(initial.schedule));
    let fetch = signal(EditableDraft::committed(initial.fetch));
    let reload = signal(EditableDraft::committed(initial.auto_reload));
    let submitting = signal(Submission::Ready);
    effect(move || {
        if let Some(settings) = current.get() {
            // Only follow owner updates when an edit is untouched or the
            // new value acknowledges it. A competing change keeps the
            // draft stale until an explicit discard.
            observe(schedule, settings.schedule);
            observe(fetch, settings.fetch);
            observe(reload, settings.auto_reload);
        }
    });
    let schedule_intent = computed(move || current.get()?.schedule_change(&schedule.get()));
    let fetch_intent = computed(move || current.get()?.fetch_change(&fetch.get()));
    let reload_intent = computed(move || current.get()?.reload_change(&reload.get()));
    let stale = computed(move || {
        current.get().is_none_or(|latest| {
            schedule.get().baseline() != Some(&latest.schedule)
                || fetch.get().baseline() != Some(&latest.fetch)
                || reload.get().baseline() != Some(&latest.auto_reload)
        })
    });
    view()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .child(
            text(move || store::tr("profiles_subscription_settings_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(field(
            "profiles_subscription_url",
            move || schedule.get().value().url.clone(),
            move |text| schedule.update(|d| d.edit_with(|s| s.url = text)),
        ))
        .child(field(
            "profiles_update_interval",
            move || schedule.get().value().update_interval_hours.clone(),
            move |text| schedule.update(|d| d.edit_with(|s| s.update_interval_hours = text)),
        ))
        .child(field(
            "profiles_cron_placeholder",
            move || {
                schedule
                    .get()
                    .value()
                    .cron_expression
                    .clone()
                    .unwrap_or_default()
            },
            move |text| {
                schedule.update(|d| {
                    d.edit_with(|s| s.cron_expression = (!text.is_empty()).then_some(text))
                })
            },
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(toggle(
                    "profiles_auto_update",
                    move || schedule.get().value().auto_update_enabled,
                    move || {
                        schedule.update(|d| {
                            d.edit_with(|s| s.auto_update_enabled = !s.auto_update_enabled)
                        })
                    },
                ))
                .child(save_button(
                    "profiles_update_policy_save",
                    submitting,
                    schedule_intent,
                )),
        )
        .child(field(
            "profiles_user_agent_placeholder",
            move || fetch.get().value().agent.clone(),
            move |text| fetch.update(|d| d.edit_with(|s| s.agent = text)),
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(toggle(
                    "profiles_insecure_skip_verify",
                    move || fetch.get().value().insecure,
                    move || fetch.update(|d| d.edit_with(|s| s.insecure = !s.insecure)),
                ))
                .child(save_button(
                    "profiles_request_settings_save",
                    submitting,
                    fetch_intent,
                )),
        )
        .child(
            when(
                move || fetch.get().value().insecure,
                move || {
                    text(move || store::tr("profiles_insecure_skip_verify_hint"))
                        .text_color(move || theme().destructive)
                },
            )
            .otherwise(view),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(toggle(
                    "profiles_auto_reload_core",
                    move || *reload.get().value(),
                    move || reload.update(|d| d.edit_with(|s| *s = !*s)),
                ))
                .child(save_button(
                    "profiles_reload_policy_save",
                    submitting,
                    reload_intent,
                )),
        )
        .child(
            text(move || {
                profile
                    .get()
                    .map(|p| {
                        let locale = store::locale();
                        let lang = Lang(&locale);
                        format!(
                            "{}\n{}",
                            conditional_request(p.etag.as_deref(), p.last_modified.as_deref())
                                .render(&lang),
                            backup_status(Some(p.has_backup)).render(&lang)
                        )
                    })
                    .unwrap_or_default()
            })
            .text_color(move || theme().muted_foreground),
        )
        .child(
            when(
                move || stale.get(),
                move || {
                    text(move || store::tr("editor_save_source_changed"))
                        .text_color(move || theme().destructive)
                },
            )
            .otherwise(view),
        )
        .child(action("filter_form_discard", move || {
            if let Some(latest) = current.get() {
                schedule.set(EditableDraft::committed(latest.schedule));
                fetch.set(EditableDraft::committed(latest.fetch));
                reload.set(EditableDraft::committed(latest.auto_reload));
            }
        }))
        .into_element()
}

fn observe<T: Clone + PartialEq + 'static>(state: Signal<EditableDraft<T>>, value: T) {
    if state.with_untracked(|d| !d.is_modified() || d.value() == &value) {
        state.set(EditableDraft::committed(value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings {
            id: "user-id".into(),
            schedule: SubscriptionScheduleDraft {
                url: "https://example.test/sub".into(),
                auto_update_enabled: true,
                update_interval_hours: "12".into(),
                cron_expression: Some("0 0 * * *".into()),
            },
            fetch: Fetch {
                agent: "Custom".into(),
                insecure: false,
            },
            auto_reload: true,
        }
    }

    #[test]
    fn changes_are_separate_and_fenced_to_the_displayed_profile() {
        let mut s = settings();
        let mut draft = EditableDraft::committed(s.schedule.clone());
        assert_eq!(s.schedule_change(&draft), None);
        draft.edit_with(|next| next.update_interval_hours = " 24 ".into());
        let Some(CommandIntent::UpdateSubscriptionSchedule {
            profile_id,
            draft: request,
        }) = s.schedule_change(&draft)
        else {
            panic!("expected schedule command")
        };
        assert_eq!(profile_id, "user-id");
        assert_eq!(request.update_interval_hours, "24");
        assert_eq!(request.cron_expression, s.schedule.cron_expression);
        assert_eq!(request.url, s.schedule.url);
        s.schedule.auto_update_enabled = false;
        assert_eq!(s.schedule_change(&draft), None);
        let mut fetch = EditableDraft::committed(s.fetch.clone());
        fetch.edit_with(|f| f.agent.clear());
        assert_eq!(
            s.fetch_change(&fetch),
            Some(CommandIntent::UpdateSubscriptionFetchSettings {
                profile_id: "user-id".into(),
                user_agent: None,
                insecure_skip_verify: false,
            })
        );
        let mut reload = EditableDraft::committed(s.auto_reload);
        reload.edit(false);
        assert_eq!(
            s.reload_change(&reload),
            Some(CommandIntent::SetSubscriptionAutoReload {
                profile_id: "user-id".into(),
                enabled: false,
            })
        );
    }
}
