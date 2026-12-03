//! Subscription handlers: per-profile subscription settings, manual and
//! scheduled (tick) updates, plus the subscription-editor sync helper.

use crate::host::runtime::{application_runtime, subscription_notifier};
use crate::host::storage::subscription_source;
use crate::notify::NotifyUrgency;
use crate::state::AppState;
use crate::types::app::ToastStatus;
use crate::types::message::bus::Message;
use crate::types::message::profile_page_intent::ProfilePageIntent;
use chrono::Utc;
use iced::Task;
use infiltrator_application::subscription_refresh_application::SubscriptionRefreshApplication;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::subscription_import::{
    SubscriptionBatchReport, SubscriptionContentEffectOutcome, SubscriptionScheduleDraft,
    SubscriptionUpdateOutcome, SubscriptionUpdateReport,
};
use infiltrator_domain::subscription_scheduler_policy::CronSchedule;
use infiltrator_ports::host_runtime::HostRuntime;
use infiltrator_presentation::profiles_page_model::ProfilesOperation;
use infiltrator_shared::i18n_interpolator::localize;
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::error::{Failure, InfiltratorError};
use std::sync::Arc;

/// Install this surface's active profile applier for exact selected-workspace
/// transactions. Offline refreshes retain an explicit unowned access path.
fn with_profile_reference_applier(
    refresh: SubscriptionRefreshApplication,
    core_owner: Option<Arc<dyn HostRuntime>>,
) -> SubscriptionRefreshApplication {
    match core_owner {
        Some(runtime) => refresh.with_profile_reference_applier(runtime),
        None => refresh,
    }
}

impl AppState {
    /// Keep the subscription editor fields in sync with the selected profile
    /// (falls back to the active or first profile when the selection is
    /// empty or stale).
    pub(super) fn sync_subscription_editor(&mut self) {
        if self.profile.profiles.is_empty() {
            self.profile.subscription_profile_name.clear();
            self.profile.subscription_url.clear();
            self.profile.subscription_auto_update_enabled = false;
            self.profile.subscription_update_interval_hours.clear();
            self.profile.subscription_cron_expression.clear();
            self.profile.subscription_user_agent.clear();
            self.profile.subscription_insecure_skip_verify = false;
            self.profile.subscription_auto_reload_core = false;
            return;
        }

        let selected_name = if !self.profile.subscription_profile_name.is_empty()
            && self
                .profile
                .profiles
                .iter()
                .any(|p| p.name == self.profile.subscription_profile_name)
        {
            self.profile.subscription_profile_name.clone()
        } else if let Some(active) = self.profile.profiles.iter().find(|p| p.active) {
            active.name.clone()
        } else {
            self.profile.profiles[0].name.clone()
        };

        self.profile.subscription_profile_name = selected_name.clone();
        if let Some(profile) = self
            .profile
            .profiles
            .iter()
            .find(|p| p.name == selected_name)
        {
            self.profile.subscription_url = profile.subscription_url.clone().unwrap_or_default();
            self.profile.subscription_auto_update_enabled = profile.auto_update_enabled;
            self.profile.subscription_update_interval_hours = profile
                .update_interval_hours
                .map(|hours| hours.to_string())
                .unwrap_or_else(|| "24".to_string());
            self.profile.subscription_cron_expression =
                profile.cron_expression.clone().unwrap_or_default();
            self.profile.subscription_user_agent = profile.user_agent.clone().unwrap_or_default();
            self.profile.subscription_insecure_skip_verify = profile.insecure_skip_verify;
            self.profile.subscription_auto_reload_core = profile.auto_reload_core;
        }
    }

    pub(super) fn update_subscription(&mut self, message: Message) -> Task<Message> {
        let copy_locale = self.shell.lang.clone();
        match message {
            Message::SelectSubscriptionProfile(name) => {
                self.profile.subscription_profile_name = name;
                self.sync_subscription_editor();
                // Prefill the per-profile filter editor for the new selection.
                Task::done(Message::LoadProfileFilter)
            }
            Message::UpdateSubscriptionUrl(url) => {
                self.profile.subscription_url = url;
                Task::none()
            }
            Message::UpdateSubscriptionAutoUpdate(enabled) => {
                self.profile.subscription_auto_update_enabled = enabled;
                Task::none()
            }
            Message::UpdateSubscriptionInterval(interval) => {
                self.profile.subscription_update_interval_hours = interval;
                Task::none()
            }
            Message::UpdateSubscriptionCron(cron) => {
                self.profile.subscription_cron_expression = cron;
                Task::none()
            }
            Message::UpdateSubscriptionUserAgent(user_agent) => {
                self.profile.subscription_user_agent = user_agent;
                Task::none()
            }
            Message::UpdateSubscriptionInsecureSkipVerify(enabled) => {
                self.profile.subscription_insecure_skip_verify = enabled;
                Task::none()
            }
            Message::UpdateSubscriptionAutoReload(enabled) => {
                self.profile.subscription_auto_reload_core = enabled;
                Task::none()
            }
            Message::SaveSubscriptionSettings => {
                let profile_name = self.profile.subscription_profile_name.clone();
                let url = self.profile.subscription_url.trim().to_string();
                let auto_update = self.profile.subscription_auto_update_enabled;
                let user_agent = self.profile.subscription_user_agent.trim().to_string();
                let insecure_skip_verify = self.profile.subscription_insecure_skip_verify;
                let auto_reload_core = self.profile.subscription_auto_reload_core;
                let interval_raw = self
                    .profile
                    .subscription_update_interval_hours
                    .trim()
                    .to_string();
                let cron_raw = self.profile.subscription_cron_expression.trim().to_string();
                let has_profile_reference_applier = self.runtime.runtime.is_some();
                let auto_reload_was_enabled = self
                    .profile
                    .profiles
                    .iter()
                    .find(|profile| profile.name == profile_name)
                    .is_some_and(|profile| profile.auto_reload_core);

                if profile_name.is_empty() {
                    return Task::done(Message::ShowToast(
                        "Please select a profile".to_string(),
                        ToastStatus::Error,
                    ));
                }
                if auto_update && url.is_empty() {
                    return Task::done(Message::ShowToast(
                        "Subscription URL is required when auto update is enabled".to_string(),
                        ToastStatus::Error,
                    ));
                }
                // The interval field is free text; this synchronous gate is a
                // UX pre-check only — the shared application re-parses and
                // rejects the same input with a typed failure.
                if auto_update {
                    let normalized = if interval_raw.is_empty() {
                        "24".to_string()
                    } else {
                        interval_raw.clone()
                    };
                    match normalized.parse::<u32>() {
                        Ok(v) if v > 0 => {}
                        _ => {
                            return Task::done(Message::ShowToast(
                                "Update interval must be a positive number".to_string(),
                                ToastStatus::Error,
                            ));
                        }
                    }
                }
                // DUAL-07-03: a non-empty cron expression must parse before it
                // is stored; a malformed one surfaces as an actionable toast.
                let cron_expression = if cron_raw.is_empty() {
                    None
                } else {
                    match CronSchedule::parse(&cron_raw) {
                        Ok(cron) => Some(cron.raw),
                        Err(error) => {
                            return Task::done(Message::ShowToast(
                                localize(
                                    &copy_locale,
                                    "subscription_cron_invalid",
                                    &[("reason", error.to_string())],
                                ),
                                ToastStatus::Error,
                            ));
                        }
                    }
                };
                // DUAL-07-09: enabling a reload this host cannot perform is a
                // typed unsupported action, not a stored no-op. A preference
                // that is already persisted stays a no-op-free pass-through.
                if auto_reload_core && !auto_reload_was_enabled && !has_profile_reference_applier {
                    let lang = Lang(&self.shell.lang);
                    return Task::done(Message::ShowToast(
                        lang.tr("sub_content_effect_unsupported").into_owned(),
                        ToastStatus::Error,
                    ));
                }

                self.profile
                    .begin_operation(ProfilesOperation::SaveSubscription);
                let draft = SubscriptionScheduleDraft {
                    url,
                    auto_update_enabled: auto_update,
                    update_interval_hours: interval_raw,
                    cron_expression,
                };
                let profiles = self.profiles();
                Task::perform(
                    async move {
                        let application = profiles
                            .into_result()
                            .map_err(|failure| InfiltratorError::Config(failure.message))?;

                        // DUAL-07-14: the schedule draft and the reload
                        // preference are validated and persisted by the shared
                        // application, never assembled in the surface.
                        application
                            .update_subscription_schedule(&profile_name, &draft)
                            .await
                            .map_err(|failure| InfiltratorError::Config(failure.message))?;
                        application
                            .update_subscription_auto_reload(&profile_name, auto_reload_core)
                            .await
                            .map_err(|failure| InfiltratorError::Config(failure.message))?;
                        application
                            .update_subscription_fetch_settings(
                                &profile_name,
                                (!user_agent.is_empty()).then_some(user_agent),
                                insecure_skip_verify,
                            )
                            .await
                            .map_err(|failure| InfiltratorError::Config(failure.message))?;
                        Ok(())
                    },
                    Message::SubscriptionSettingsSaved,
                )
            }
            Message::SubscriptionSettingsSaved(result) => {
                self.profile
                    .reset_operation(ProfilesOperation::SaveSubscription);
                match result {
                    Ok(_) => Task::batch(vec![
                        Task::done(Message::LoadProfiles),
                        Task::done(Message::ShowToast(
                            "Subscription settings saved".to_string(),
                            ToastStatus::Success,
                        )),
                    ]),
                    Err(e) => {
                        self.set_error(&e);
                        Task::done(Message::ShowToast(e.to_string(), ToastStatus::Error))
                    }
                }
            }
            Message::TickSubUpdate => {
                let core_owner = self.runtime.runtime.clone();
                let profiles = self.profiles();
                Task::perform(
                    async move {
                        let application = profiles
                            .into_result()
                            .map_err(|failure| InfiltratorError::Config(failure.message))?;
                        let profiles = application
                            .list_profiles()
                            .await
                            .map_err(|failure| InfiltratorError::Config(failure.message))?;
                        let source = subscription_source();
                        // DUAL-07-05/06/09: the scheduled path rides the same
                        // shared refresh orchestration as the manual entry
                        // points — retry/backoff, single-flight, notifications,
                        // and the stored auto-reload preference all live in the
                        // application instead of this loop.
                        let refresh = SubscriptionRefreshApplication::with_default_policy(
                            application.clone(),
                            application_runtime(),
                        )
                        .with_notifier(subscription_notifier());
                        let refresh = with_profile_reference_applier(refresh, core_owner);
                        let now = Utc::now();
                        let mut updated_names = Vec::new();
                        let mut applied_to_core = false;

                        for profile in profiles {
                            if !profile.auto_update_enabled {
                                continue;
                            }
                            let Some(url) = profile.subscription_url.as_deref() else {
                                continue;
                            };
                            if url.trim().is_empty() {
                                continue;
                            }

                            let due = profile.next_update.is_none_or(|next| next <= now);
                            if !due {
                                continue;
                            }

                            let report = refresh
                                .refresh_profile(&source, &profile.name)
                                .await
                                .map_err(|failure| InfiltratorError::Config(failure.message))?;
                            applied_to_core |= report.applied_to_core();
                            if !report.applied_to_core() {
                                application
                                    .clear_backup(&profile.name)
                                    .await
                                    .map_err(|failure| InfiltratorError::Config(failure.message))?;
                            }
                            updated_names.push(profile.name);
                        }

                        Ok((updated_names, applied_to_core))
                    },
                    Message::SubscriptionAutoUpdated,
                )
            }
            Message::SubscriptionAutoUpdated(result) => match result {
                Ok((updated_profiles, active_updated)) => {
                    if updated_profiles.is_empty() {
                        return Task::none();
                    }
                    self.refresh_tray();
                    // 0.20: 自动更新可能发生在窗口不可见时，同时发系统通知
                    // （正文=更新的 profile 名列表，urgency Low）。
                    let tasks = vec![
                        Task::done(Message::LoadProfiles),
                        Task::done(Message::ShowToast(
                            format!("Auto-updated: {}", updated_profiles.join(", ")),
                            ToastStatus::Success,
                        )),
                        self.system_notify(
                            "notify_sub_auto_updated",
                            &updated_profiles.join(", "),
                            NotifyUrgency::Low,
                        ),
                    ];
                    if active_updated && let Some(runtime) = self.runtime.runtime.clone() {
                        self.sync_runtime_slot(Some(runtime));
                    }
                    Task::batch(tasks)
                }
                Err(e) => {
                    self.set_error(&e);
                    Task::batch(vec![
                        Task::done(Message::ShowToast(
                            format!("Auto update failed: {}", e),
                            ToastStatus::Warning,
                        )),
                        // 0.20: 失败走 Critical 系统通知（正文=错误串，先脱敏）。
                        self.system_notify(
                            "notify_sub_update_failed",
                            &e.to_string(),
                            NotifyUrgency::Critical,
                        ),
                    ])
                }
            },
            Message::UpdateAllSubscriptionsNow => {
                // Tray + toolbar "update all" entry: refresh every profile
                // carrying a subscription URL right away, regardless of its
                // schedule, through the shared bounded-concurrency batch path.
                if self
                    .profile
                    .operation_running(ProfilesOperation::UpdateSubscription)
                {
                    return Task::none();
                }
                self.profile
                    .begin_operation(ProfilesOperation::UpdateSubscription);
                let core_owner = self.runtime.runtime.clone();
                let profiles = self.profiles();
                Task::perform(
                    async move {
                        let application = profiles
                            .into_result()
                            .map_err(|failure| InfiltratorError::Config(failure.message))?;
                        let source = subscription_source();
                        // DUAL-07-05/06: the batch shares the retry/backoff and
                        // single-flight orchestration with the single-profile
                        // refresh instead of re-implementing it.
                        // DUAL-07-09: the batch reloads the core at most once,
                        // for the active profile's own update, and records the
                        // decision on that report.
                        let refresh = SubscriptionRefreshApplication::with_default_policy(
                            application.clone(),
                            application_runtime(),
                        )
                        .with_notifier(subscription_notifier());
                        let refresh = with_profile_reference_applier(refresh, core_owner);
                        refresh
                            .refresh_all(&source, BATCH_UPDATE_CONCURRENCY)
                            .await
                            .map_err(|failure| InfiltratorError::Config(failure.message))
                    },
                    Message::AllSubscriptionsUpdated,
                )
            }
            Message::AllSubscriptionsUpdated(result) => {
                self.profile
                    .reset_operation(ProfilesOperation::UpdateSubscription);
                match result {
                    Ok(report) => {
                        let applied_to_core = report
                            .outcomes
                            .iter()
                            .any(|outcome| outcome.applied_to_core());
                        if applied_to_core && let Some(runtime) = self.runtime.runtime.clone() {
                            self.sync_runtime_slot(Some(runtime));
                        }
                        self.refresh_tray();
                        let lang = Lang(&self.shell.lang);
                        let (toast, status) = batch_update_toast(&lang, &report);
                        Task::batch(vec![
                            Task::done(Message::LoadProfiles),
                            Task::done(Message::ShowToast(toast, status)),
                        ])
                    }
                    Err(e) => {
                        self.set_error(&e);
                        Task::done(Message::ShowToast(e.to_string(), ToastStatus::Error))
                    }
                }
            }
            Message::SetProfileAutoUpdate { name, enabled } => {
                // Tray checkmark entry: flip one profile's auto-update flag
                // directly, without routing through the editor form state.
                if enabled {
                    let has_url = self
                        .profile
                        .profiles
                        .iter()
                        .find(|p| p.name == name)
                        .and_then(|p| p.subscription_url.as_deref())
                        .is_some_and(|url| !url.trim().is_empty());
                    if !has_url {
                        let lang = Lang(&self.shell.lang);
                        return Task::done(Message::ShowToast(
                            lang.tr("tray_auto_update_no_url").into_owned(),
                            ToastStatus::Error,
                        ));
                    }
                }
                let profiles = self.profiles();
                Task::perform(
                    async move {
                        let application = profiles
                            .into_result()
                            .map_err(|failure| InfiltratorError::Config(failure.message))?;
                        let mut metadata = application
                            .load_metadata(&name)
                            .await
                            .map_err(|failure| InfiltratorError::Config(failure.message))?;
                        metadata.auto_update_enabled = enabled;
                        application
                            .update_metadata(&name, &metadata)
                            .await
                            .map_err(|failure| InfiltratorError::Config(failure.message))?;
                        Ok(name)
                    },
                    Message::ProfileAutoUpdateSet,
                )
            }
            Message::ProfileAutoUpdateSet(result) => {
                self.refresh_tray();
                match result {
                    Ok(_) => {
                        let lang = Lang(&self.shell.lang);
                        Task::batch(vec![
                            Task::done(Message::LoadProfiles),
                            Task::done(Message::ShowToast(
                                lang.tr("tray_auto_update_toggled").into_owned(),
                                ToastStatus::Success,
                            )),
                        ])
                    }
                    Err(e) => {
                        self.set_error(&e);
                        Task::done(Message::ShowToast(e.to_string(), ToastStatus::Error))
                    }
                }
            }
            _ => Task::none(),
        }
    }

    pub(super) fn refresh_selected_subscription(&mut self) -> Task<Message> {
        let profile_name = self.profile.subscription_profile_name.clone();
        if profile_name.is_empty() {
            return Task::done(Message::ShowToast(
                "Please select a profile".to_string(),
                ToastStatus::Error,
            ));
        }
        self.profile
            .begin_operation(ProfilesOperation::UpdateSubscription);
        let core_owner = self.runtime.runtime.clone();
        let profiles = self.profiles();
        Task::perform(
            async move {
                let application = profiles
                    .into_result()
                    .map_err(|failure| InfiltratorError::Config(failure.message))?;
                let source = subscription_source();
                // DUAL-07-05/06: retry with exponential backoff through the
                // injected runtime, guarded by the shared single-flight slot
                // so a scheduled tick cannot race this manual refresh.
                // DUAL-07-09: the shared path also consumes the stored
                // `auto_reload_core` preference through the host reload seam,
                // so the surface no longer restarts the core unconditionally.
                let refresh = SubscriptionRefreshApplication::with_default_policy(
                    application.clone(),
                    application_runtime(),
                )
                .with_notifier(subscription_notifier());
                let refresh = with_profile_reference_applier(refresh, core_owner);
                let report = refresh
                    .refresh_profile(&source, &profile_name)
                    .await
                    .map_err(|failure| InfiltratorError::Config(failure.message))?;
                if !report.applied_to_core() {
                    // No live apply happened: the transient pre-save backup of
                    // an unapplied update is cleared.
                    application
                        .clear_backup(&profile_name)
                        .await
                        .map_err(|failure| InfiltratorError::Config(failure.message))?;
                }
                Ok(report)
            },
            |result| Message::ProfilePage(ProfilePageIntent::SelectedSubscriptionRefreshed(result)),
        )
    }

    pub(super) fn selected_subscription_refreshed(
        &mut self,
        result: Result<SubscriptionUpdateReport, InfiltratorError>,
    ) -> Task<Message> {
        self.profile
            .reset_operation(ProfilesOperation::UpdateSubscription);
        self.refresh_tray();
        match result {
            Ok(report) => {
                if report.applied_to_core()
                    && let Some(runtime) = self.runtime.runtime.clone()
                {
                    self.sync_runtime_slot(Some(runtime));
                }
                let lang = Lang(&self.shell.lang);
                let (text, status) = subscription_update_toast(&lang, &report);
                Task::batch(vec![
                    Task::done(Message::LoadProfiles),
                    Task::done(Message::ShowToast(text, status)),
                ])
            }
            Err(e) => {
                self.set_error(&e);
                Task::done(Message::ShowToast(e.to_string(), ToastStatus::Error))
            }
        }
    }

    pub(super) fn restore_selected_subscription_backup(&mut self) -> Task<Message> {
        // DUAL-07-13: restore the selected profile's transient pre-save `.bak`
        // copy through the shared application.
        let profile_name = self.profile.subscription_profile_name.clone();
        if profile_name.is_empty() {
            return Task::done(Message::ShowToast(
                "Please select a profile".to_string(),
                ToastStatus::Error,
            ));
        }
        let profiles = self.profiles();
        Task::perform(
            async move {
                let application = profiles
                    .into_result()
                    .map_err(|failure| InfiltratorError::Config(failure.message))?;
                application
                    .restore_inactive_profile_backup(&profile_name)
                    .await
                    .map_err(|failure| InfiltratorError::Config(failure.message))
            },
            |result| {
                Message::ProfilePage(ProfilePageIntent::SelectedSubscriptionBackupRestored(
                    result,
                ))
            },
        )
    }

    pub(super) fn selected_subscription_backup_restored(
        &mut self,
        result: Result<bool, InfiltratorError>,
    ) -> Task<Message> {
        let lang = Lang(&self.shell.lang);
        match result {
            Ok(restored) => {
                let (key, status) = if restored {
                    ("profiles_backup_restored", ToastStatus::Success)
                } else {
                    ("profiles_backup_missing", ToastStatus::Info)
                };
                Task::batch(vec![
                    Task::done(Message::LoadProfiles),
                    Task::done(Message::ShowToast(lang.tr(key).into_owned(), status)),
                ])
            }
            Err(e) => {
                self.set_error(&e);
                Task::done(Message::ShowToast(e.to_string(), ToastStatus::Error))
            }
        }
    }

    pub(super) fn refresh_subscription_card(&mut self, profile_name: String) -> Task<Message> {
        let Some(profile) = self
            .profile
            .profiles
            .iter()
            .find(|profile| profile.name.as_str() == profile_name.as_str())
        else {
            return Task::none();
        };
        if profile
            .subscription_url
            .as_deref()
            .is_none_or(|url| url.trim().is_empty())
        {
            self.profile
                .subscription_card_refreshes
                .fail(&profile_name, "Profile is not a subscription");
            return Task::none();
        }
        if !self
            .profile
            .subscription_card_refreshes
            .begin(&profile_name)
        {
            return Task::none();
        }
        let Some(ingress) = self.command_ingress() else {
            self.profile
                .subscription_card_refreshes
                .fail(&profile_name, "The profile command service is unavailable");
            return Task::none();
        };
        let result_profile_name = profile_name.clone();
        Task::perform(
            async move {
                ingress
                    .execute(CommandIntent::UpdateProfile {
                        profile_id: profile_name.clone(),
                    })
                    .await
                    .into_unit()
            },
            move |result| {
                Message::ProfilePage(ProfilePageIntent::SubscriptionCardRefreshed {
                    profile_name: result_profile_name,
                    result,
                })
            },
        )
    }

    pub(super) fn subscription_card_refreshed(
        &mut self,
        profile_name: String,
        result: Result<(), Failure>,
    ) -> Task<Message> {
        match result {
            Ok(()) => {
                self.profile
                    .subscription_card_refreshes
                    .succeed(&profile_name);
                self.refresh_tray();
                Task::done(Message::LoadProfiles)
            }
            Err(failure) => {
                self.profile
                    .subscription_card_refreshes
                    .fail(&profile_name, failure.message);
                Task::none()
            }
        }
    }
}

/// Bounded concurrency for the shared "update all subscriptions" batch.
const BATCH_UPDATE_CONCURRENCY: usize = 5;

/// Summarize a shared batch report into user-facing toast text. An empty or
/// all-skipped batch is informational; any failure downgrades to warning, and
/// a batch where nothing changed is reported as not-modified rather than a
/// fabricated success. DUAL-07-09: a failed core reload also downgrades to a
/// warning, because the new content is stored but not live.
pub(crate) fn batch_update_toast(
    lang: &Lang<'_>,
    report: &SubscriptionBatchReport,
) -> (String, ToastStatus) {
    let attempted = report.updated + report.not_modified + report.failed;
    if attempted == 0 {
        return (lang.tr("update_all_none").into_owned(), ToastStatus::Info);
    }
    let content_effect_incomplete = report.outcomes.iter().any(|outcome| {
        matches!(
            outcome.content_effect,
            SubscriptionContentEffectOutcome::Failed { .. }
                | SubscriptionContentEffectOutcome::StoredForNextStart { .. }
                | SubscriptionContentEffectOutcome::Unsupported
        )
    });
    if report.failed > 0 || content_effect_incomplete {
        return (
            format!(
                "{} (✓{} ⟳{} ✗{})",
                lang.tr("sub_update_done"),
                report.updated,
                report.not_modified,
                report.failed
            ),
            ToastStatus::Warning,
        );
    }
    if report.updated == 0 {
        return (
            lang.tr("sub_update_not_modified").into_owned(),
            ToastStatus::Info,
        );
    }
    (
        lang.tr("sub_update_done").into_owned(),
        ToastStatus::Success,
    )
}

/// Map a shared subscription update report to the user-facing toast text and
/// status. A `304 Not Modified` is reported as informational, never as a
/// fabricated success; quota/expiry warnings downgrade a success to warning.
/// Stored-for-next-start, unsupported, and failed effects remain visible so a
/// not-live update never looks like a live apply.
pub(crate) fn subscription_update_toast(
    lang: &Lang<'_>,
    report: &SubscriptionUpdateReport,
) -> (String, ToastStatus) {
    match &report.content_effect {
        SubscriptionContentEffectOutcome::StoredForNextStart { .. } => (
            format!(
                "{} · {}",
                lang.tr("sub_update_done"),
                lang.tr("sub_profile_stored_for_next_start")
            ),
            ToastStatus::Warning,
        ),
        SubscriptionContentEffectOutcome::Unsupported => (
            format!(
                "{} · {}",
                lang.tr("sub_update_done"),
                lang.tr("sub_content_effect_unsupported")
            ),
            ToastStatus::Warning,
        ),
        SubscriptionContentEffectOutcome::Failed { error } => (
            format!(
                "{} · {}: {}",
                lang.tr("sub_update_done"),
                lang.tr("sub_content_apply_failed"),
                error
            ),
            ToastStatus::Warning,
        ),
        _ => match &report.outcome {
            SubscriptionUpdateOutcome::NotModified { .. } => (
                lang.tr("sub_update_not_modified").into_owned(),
                ToastStatus::Info,
            ),
            _ if report.usage_warning || report.expiry_warning => (
                format!(
                    "{} · {}",
                    lang.tr("sub_update_done"),
                    lang.tr("sub_update_quota_warning")
                ),
                ToastStatus::Warning,
            ),
            _ => (
                lang.tr("sub_update_done").into_owned(),
                ToastStatus::Success,
            ),
        },
    }
}
