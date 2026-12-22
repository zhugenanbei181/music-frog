//! Subscription metadata draft. Every write starts from the metadata
//! of the selected owner row, never from the active profile by accident.
use super::action;
use crate::store;
use crate::store::local;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::design_resources::IconSemantic;
use infiltrator_contract::subscription_import::SubscriptionScheduleDraft;
use infiltrator_contract::surface_snapshot::ProfileSnapshot;
use infiltrator_domain::subscription::CheckedSubscriptionUrl;
use infiltrator_presentation::editable_draft::EditableDraft;
use infiltrator_presentation::subscription_status_projection::backup_status;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageStatus;
use nsh_base::{button, input, theme};
use nsh_core::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Fetch {
    agent: String,
    insecure: bool,
}

#[derive(Clone, PartialEq, Eq)]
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
        replacement: &str,
    ) -> Option<CommandIntent> {
        if draft.baseline() != Some(&self.schedule) {
            return None;
        }
        let mut next = draft.value().clone();
        next.url = if replacement.trim().is_empty() {
            // This contract carries the complete schedule. An empty URL
            // would delete the source; preserve the exact current readback.
            self.schedule.url.clone()
        } else {
            CheckedSubscriptionUrl::parse(replacement.trim())
                .ok()?
                .as_str()
                .to_owned()
        };
        if next.url.trim().is_empty() {
            return None;
        }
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
    Unconfirmed,
}

fn core_scope() -> Option<CoreScope> {
    store::read(|snapshot| snapshot?.core.scope())
}

fn save_button(
    label: &'static str,
    phase: Signal<Submission>,
    bound: Memo<Option<CoreScope>>,
    build_intent: impl Fn() -> Option<CommandIntent> + Copy + 'static,
) -> impl IntoElement {
    let intent = computed(build_intent);
    let enabled = move || {
        phase.get() != Submission::Saving
            && core_scope() == bound.get()
            && intent.with(Option::is_some)
    };
    button()
        .test_id(label)
        .disabled(move || !enabled())
        .on_press(move || {
            let Some(scope) = bound.get_untracked() else {
                return;
            };
            // Re-read the present Ready projection at the gesture. Never
            // send a URL from a retired form or a failed catalog read.
            if phase.get_untracked() == Submission::Saving || core_scope().as_ref() != Some(&scope)
            {
                return;
            }
            if let Some(request) = build_intent() {
                phase.set(Submission::Saving);
                let command = local::dispatch_local(scope.clone(), request);
                spawn(async move {
                    let result = command.await;
                    if phase.try_get().is_none() || core_scope().as_ref() != Some(&scope) {
                        return;
                    }
                    let _ = store::refresh().await;
                    if phase.try_get().is_some() && core_scope().as_ref() == Some(&scope) {
                        phase.set(if matches!(result, Ok(CommandResult::Completed { .. })) {
                            Submission::Ready
                        } else {
                            Submission::Unconfirmed
                        });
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
    editable: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .selected(active)
        .disabled(move || !editable())
        .on_press(move || {
            if editable() {
                press();
            }
        })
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
    masked: bool,
    editable: impl Fn() -> bool + Copy + 'static,
    value: impl Fn() -> String + 'static,
    update: impl Fn(String) + 'static,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap_1()
        .child(text(move || store::tr(label)).text_color(|| theme().card_foreground))
        .child(
            input()
                .test_id(label)
                .label(move || store::tr(label))
                .disabled(move || !editable())
                .masked(masked)
                .value(value)
                .on_change(move |s: &str| {
                    if editable() {
                        update(s.to_owned());
                    }
                })
                .bg(|| theme().card)
                .text_color(|| theme().card_foreground)
                .border_1()
                .border_color(|| theme().muted_foreground)
                .rounded(|| theme().radius)
                .focus_visible(|style| style.ring(px(2.0)).ring_color(|| theme().card_foreground))
                .min_w(px(0.0))
                .px_3()
                .py_2(),
        )
}

/// Use the same origin-only shape as Slint's safe source summary. For
/// malformed or ambiguous legacy values, show only that a source exists.
fn source_origin(raw: &str) -> Option<String> {
    let (scheme, rest) = raw.trim().split_once("://")?;
    let scheme = if scheme.eq_ignore_ascii_case("https") {
        "https"
    } else if scheme.eq_ignore_ascii_case("http") {
        "http"
    } else {
        return None;
    };
    if rest.contains('\\') {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    if host.len() > 260
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-:[]".contains(&b))
    {
        return None;
    }
    let clean = format!("{scheme}://{host}/");
    // Check the sanitized authority too. For example, a legacy
    // "name:password" without an @ must not look like a host and port.
    CheckedSubscriptionUrl::parse(&clean).ok()?;
    Some(format!("{clean}…"))
}

pub(super) fn panel(id: String) -> impl IntoElement {
    let scope = core_scope();
    let bound = computed(move || scope.clone());
    let profile = computed(move || {
        store::read(|snapshot| {
            let page = &snapshot?.pages.profiles;
            // Empty/Failed/Loading may retain older display data; it is
            // not an authority for retaining a credential in a new write.
            if page.status != PageStatus::Ready {
                return None;
            }
            page.data
                .as_ref()?
                .profiles
                .iter()
                .find(|p| p.id == id)
                .cloned()
        })
    });
    let retired = signal(false);
    let same_owner = move || bound.with(Option::is_some) && core_scope() == bound.get();
    effect(move || {
        if !same_owner() {
            retired.set(true);
        }
    });
    view().test_id("profile-subscription-settings").child(
        when(
            move || !retired.get() && same_owner() && profile.with(Option::is_some),
            move || form(profile, bound),
        )
        .otherwise(move || {
            let owner_changed = move || retired.get() || !same_owner();
            text(move || {
                store::tr(if owner_changed() {
                    "profiles_settings_owner_changed"
                } else {
                    "profiles_settings_source_unavailable"
                })
            })
            .test_id(if owner_changed() {
                "profiles-settings-owner-changed"
            } else {
                "profiles-settings-source-unavailable"
            })
            .text_color(|| theme().destructive)
        }),
    )
}

fn form(
    profile: Memo<Option<ProfileSnapshot>>,
    bound: Memo<Option<CoreScope>>,
) -> impl IntoElement {
    let current = computed(move || profile.with(|p| p.as_ref().map(Settings::from)));
    let Some(initial) = current.get_untracked() else {
        return view().into_element();
    };
    let schedule = signal(EditableDraft::committed(initial.schedule));
    // The native password field holds only a replacement typed here.
    // The committed credential never becomes its input value.
    let replacement = signal(String::new());
    let fetch = signal(EditableDraft::committed(initial.fetch));
    let reload = signal(EditableDraft::committed(initial.auto_reload));
    let submitting = signal(Submission::Ready);
    let editable = move || submitting.get() != Submission::Saving && core_scope() == bound.get();
    effect(move || {
        if let Some(settings) = current.get() {
            // Only follow owner updates when an edit is untouched or the
            // new value acknowledges it. A competing change keeps the
            // draft stale until an explicit discard.
            let next = replacement.get_untracked();
            if next.trim().is_empty() {
                observe(schedule, settings.schedule);
            } else if next.trim() == settings.schedule.url {
                schedule.update(|draft| {
                    let mut desired = draft.value().clone();
                    desired.url.clone_from(&settings.schedule.url);
                    let modified = draft.is_modified();
                    *draft = EditableDraft::committed(settings.schedule);
                    if modified {
                        draft.edit(desired);
                    }
                });
                replacement.set(String::new());
            }
            observe(fetch, settings.fetch);
            observe(reload, settings.auto_reload);
        }
    });
    let schedule_intent = move || {
        current
            .get()?
            .schedule_change(&schedule.get(), &replacement.get())
    };
    let fetch_intent = move || current.get()?.fetch_change(&fetch.get());
    let reload_intent = move || current.get()?.reload_change(&reload.get());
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
        .child(
            text(move || {
                profile.with(|profile| {
                    let source = profile.as_ref().map_or("", |profile| profile.url.trim());
                    if source.is_empty() {
                        store::tr("profiles_settings_source_none")
                    } else {
                        source_origin(source)
                            .unwrap_or_else(|| store::tr("profiles_settings_source_configured"))
                    }
                })
            })
            .test_id("profiles-settings-source-summary")
            .text_color(|| theme().card_foreground),
        )
        .child(field(
            "profiles_settings_replace_url",
            true,
            editable,
            move || replacement.get(),
            move |text| replacement.set(text),
        ))
        .child(
            when(
                move || {
                    replacement.with(|s| {
                        !s.trim().is_empty() && CheckedSubscriptionUrl::parse(s.trim()).is_err()
                    })
                },
                move || {
                    text(move || store::tr("profiles_settings_url_invalid"))
                        .text_color(|| theme().destructive)
                },
            )
            .otherwise(view),
        )
        .child(field(
            "profiles_update_interval",
            false,
            editable,
            move || schedule.get().value().update_interval_hours.clone(),
            move |text| schedule.update(|d| d.edit_with(|s| s.update_interval_hours = text)),
        ))
        .child(field(
            "profiles_cron_placeholder",
            false,
            editable,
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
                    editable,
                    move || {
                        schedule.update(|d| {
                            d.edit_with(|s| s.auto_update_enabled = !s.auto_update_enabled)
                        })
                    },
                ))
                .child(save_button(
                    "profiles_update_policy_save",
                    submitting,
                    bound,
                    schedule_intent,
                )),
        )
        .child(field(
            "profiles_user_agent_placeholder",
            false,
            editable,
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
                    editable,
                    move || fetch.update(|d| d.edit_with(|s| s.insecure = !s.insecure)),
                ))
                .child(save_button(
                    "profiles_request_settings_save",
                    submitting,
                    bound,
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
                    editable,
                    move || reload.update(|d| d.edit_with(|s| *s = !*s)),
                ))
                .child(save_button(
                    "profiles_reload_policy_save",
                    submitting,
                    bound,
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
                        let conditional = if p.etag.is_some() || p.last_modified.is_some() {
                            store::tr("profiles_settings_validators_present")
                        } else {
                            store::tr("profiles_conditional_request_empty")
                        };
                        format!(
                            "{conditional}\n{}",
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
        .child(
            when(
                move || submitting.get() == Submission::Unconfirmed,
                move || {
                    // Raw failures can echo a credential-bearing subscription
                    // URL, even in a path or nonstandard query parameter.
                    text(move || store::tr("profiles_settings_save_unconfirmed"))
                        .text_color(|| theme().destructive)
                },
            )
            .otherwise(view),
        )
        .child(action(
            IconSemantic::Close,
            "filter_form_discard",
            move || {
                if editable()
                    && let Some(latest) = current.get()
                {
                    schedule.set(EditableDraft::committed(latest.schedule));
                    replacement.set(String::new());
                    fetch.set(EditableDraft::committed(latest.fetch));
                    reload.set(EditableDraft::committed(latest.auto_reload));
                    submitting.set(Submission::Ready);
                }
            },
        ))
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
    fn source_summary_displays_only_a_validated_non_secret_authority() {
        assert_eq!(
            source_origin("HTTPS://test:dummy@their.example.test:8443/private?q=value#other"),
            Some("https://their.example.test:8443/…".into()),
        );
        assert_eq!(source_origin("https://name:dummy"), None);
        assert_eq!(
            source_origin("https://[2001:db8::1]/private"),
            Some("https://[2001:db8::1]/…".into())
        );
        assert_eq!(source_origin("legacy opaque content"), None);
    }

    #[test]
    fn changes_are_separate_and_fenced_to_the_displayed_profile() {
        let mut s = settings();
        let mut draft = EditableDraft::committed(s.schedule.clone());
        assert_eq!(s.schedule_change(&draft, ""), None);
        draft.edit_with(|next| next.update_interval_hours = " 24 ".into());
        let Some(CommandIntent::UpdateSubscriptionSchedule {
            profile_id,
            draft: request,
        }) = s.schedule_change(&draft, "")
        else {
            panic!("expected schedule command")
        };
        assert_eq!(profile_id, "user-id");
        assert_eq!(request.update_interval_hours, "24");
        assert_eq!(request.cron_expression, s.schedule.cron_expression);
        assert_eq!(request.url, s.schedule.url);
        s.schedule.auto_update_enabled = false;
        assert_eq!(s.schedule_change(&draft, ""), None);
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
