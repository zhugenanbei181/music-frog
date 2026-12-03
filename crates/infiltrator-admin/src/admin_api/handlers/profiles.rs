//! Profile / subscription management endpoints (`/admin/api/profiles*`).

use super::schedule_core_owner_action;
use crate::admin_api::events::{AdminEvent, EVENT_PROFILES_CHANGED};
use crate::admin_api::models::*;
use crate::admin_api::state::{AdminApiContext, AdminApiState, CoreOwnerAction, RebuildStatus};
use crate::scheduler::subscription::update_all_subscriptions;
use crate::scheduler::{cancel_all_profile_jobs, cancel_profile_update_job, sync_profile_job};
use anyhow::anyhow;
use axum::http::StatusCode;
use axum::{Json, extract};
use chrono::Utc;
use infiltrator_contract::profile_import::ProfileImportNetworkPolicy;
use infiltrator_domain::config::validate_yaml;
use infiltrator_domain::profiles::{ProfileDetail, ProfileInfo, sanitize_profile_name};
use infiltrator_domain::subscription::mask_subscription_url;
use infiltrator_domain::subscription_scheduler_policy::{CronSchedule, SubscriptionSchedule};
use log::info;
use lurker_core_contract::error::ErrorCode;
use std::sync::Arc;

pub async fn list_profiles_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
) -> Result<Json<Vec<ProfileInfo>>, ApiError> {
    let application = state
        .ctx
        .profile_application()
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;
    let profiles = application
        .list_profiles()
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    Ok(Json(profiles))
}

pub async fn get_profile_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
    extract::Path(name): extract::Path<String>,
) -> Result<Json<ProfileDetail>, ApiError> {
    let application = state
        .ctx
        .profile_application()
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;
    let profile = application
        .load_profile_detail(&name)
        .await
        .map_err(|failure| ApiError::bad_request(failure.message))?;
    Ok(Json(profile))
}

pub async fn switch_profile_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
    Json(payload): Json<SwitchProfilePayload>,
) -> Result<Json<ProfileActionResponse>, ApiError> {
    let name = ensure_valid_profile_name(&payload.name)?;
    let profile = switch_profile_internal(&state.ctx, &state.rebuild_status, &name).await?;
    state
        .events
        .publish(AdminEvent::new(EVENT_PROFILES_CHANGED));
    Ok(Json(ProfileActionResponse {
        profile,
        rebuild_scheduled: true,
    }))
}

pub async fn import_profile_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
    Json(payload): Json<ImportProfilePayload>,
) -> Result<Json<ProfileActionResponse>, ApiError> {
    let profile_name = ensure_valid_profile_name(&payload.name)?;
    if payload.url.trim().is_empty() {
        return Err(ApiError::bad_request("订阅链接不能为空"));
    }
    let (profile, rebuild_scheduled) = import_profile_from_url_internal(
        &state.ctx,
        &state.rebuild_status,
        &profile_name,
        &payload.url,
        payload.activate.unwrap_or(false),
    )
    .await?;
    state
        .events
        .publish(AdminEvent::new(EVENT_PROFILES_CHANGED));
    Ok(Json(ProfileActionResponse {
        profile,
        rebuild_scheduled,
    }))
}

pub async fn save_profile_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
    Json(payload): Json<SaveProfilePayload>,
) -> Result<Json<ProfileActionResponse>, ApiError> {
    let name = ensure_valid_profile_name(&payload.name)?;
    if let Err(err) = validate_yaml(&payload.content) {
        return Err(ApiError::bad_request(err.to_string()));
    }

    let application = state
        .ctx
        .profile_application()
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;
    let current_before = application.current_profile().await.ok();
    let is_current = current_before.as_deref() == Some(&name);
    let controller_before = if is_current || payload.activate.unwrap_or(false) {
        state.ctx.profile_controller_url().await.ok().flatten()
    } else {
        None
    };

    application
        .save_profile(&name, &payload.content)
        .await
        .map_err(|failure| ApiError::bad_request(failure.message))?;

    let mut controller_url = None;
    let mut controller_changed = None;
    let activate = payload.activate.unwrap_or(false);
    let mut rebuild_scheduled = false;
    if activate {
        let target = application
            .active_reference_target_for(&name)
            .await
            .map_err(|failure| ApiError::bad_request(failure.message))?;
        schedule_core_owner_action(
            &state.ctx,
            &state.rebuild_status,
            CoreOwnerAction::SelectProfile(target),
            "save-activate",
        );
        rebuild_scheduled = true;
        controller_url = state.ctx.profile_controller_url().await.ok().flatten();
    } else if application.current_profile().await.ok().as_deref() == Some(&name) {
        schedule_core_owner_action(
            &state.ctx,
            &state.rebuild_status,
            CoreOwnerAction::RestartCore,
            "save-current",
        );
        rebuild_scheduled = true;
        controller_url = state.ctx.profile_controller_url().await.ok().flatten();
    }
    if controller_url.is_some() {
        controller_changed = Some(controller_before != controller_url);
    }

    let mut info = application
        .load_profile_info(&name)
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    info.controller_url = controller_url;
    info.controller_changed = controller_changed;
    state
        .events
        .publish(AdminEvent::new(EVENT_PROFILES_CHANGED));
    Ok(Json(ProfileActionResponse {
        profile: info,
        rebuild_scheduled,
    }))
}

pub async fn clear_profiles_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
) -> Result<Json<ProfileActionResponse>, ApiError> {
    state
        .ctx
        .profile_reset_application()
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?
        .reset_to_default()
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    let application = state
        .ctx
        .profile_application()
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;
    let profile = application
        .load_profile_info("default")
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    // All previous profiles (and their auto-update jobs) are gone.
    cancel_all_profile_jobs();
    let mut info = profile;
    info.controller_url = state.ctx.profile_controller_url().await.ok().flatten();
    schedule_core_owner_action(
        &state.ctx,
        &state.rebuild_status,
        CoreOwnerAction::RecomposeSelectedProfile,
        "profiles-clear",
    );
    state
        .events
        .publish(AdminEvent::new(EVENT_PROFILES_CHANGED));
    Ok(Json(ProfileActionResponse {
        profile: info,
        rebuild_scheduled: true,
    }))
}

pub async fn delete_profile_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
    extract::Path(name): extract::Path<String>,
) -> Result<StatusCode, ApiError> {
    let profile_name = ensure_valid_profile_name(&name)?;
    let application = state
        .ctx
        .profile_application()
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;
    application
        .delete_profile(&profile_name)
        .await
        .map_err(|failure| ApiError::bad_request(failure.message))?;
    // The profile is gone: its periodic update job must not fire again.
    cancel_profile_update_job(&profile_name);
    state
        .events
        .publish(AdminEvent::new(EVENT_PROFILES_CHANGED));
    Ok(StatusCode::NO_CONTENT)
}

pub async fn set_profile_subscription_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
    extract::Path(name): extract::Path<String>,
    Json(payload): Json<SubscriptionConfigPayload>,
) -> Result<Json<ProfileInfo>, ApiError> {
    let profile_name = ensure_valid_profile_name(&name)?;
    let url = payload.url.trim();
    if url.is_empty() {
        return Err(ApiError::bad_request("订阅链接不能为空"));
    }
    if payload.auto_update_enabled
        && payload
            .cron_expression
            .as_deref()
            .is_none_or(|v| v.trim().is_empty())
        && payload.update_interval_hours.unwrap_or(0) == 0
    {
        return Err(ApiError::bad_request("更新间隔不能为空"));
    }
    // DUAL-07-03: a supplied Cron expression must parse before it is stored;
    // a cron-only schedule may omit the interval entirely.
    let cron_expression = match payload
        .cron_expression
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(expr) => Some(
            CronSchedule::parse(expr)
                .map_err(|error| ApiError::bad_request(format!("Cron 表达式无效: {error}")))?
                .raw,
        ),
        None => None,
    };
    if payload.auto_update_enabled
        && cron_expression.is_none()
        && payload.update_interval_hours.unwrap_or(0) == 0
    {
        return Err(ApiError::bad_request("更新间隔或 Cron 表达式至少需要一项"));
    }

    let application = state
        .ctx
        .profile_application()
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;
    application
        .load_profile_info(&profile_name)
        .await
        .map_err(|failure| ApiError::bad_request(failure.message))?;
    let mut metadata = application
        .load_metadata(&profile_name)
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    metadata.subscription_url = Some(url.to_string());
    metadata.auto_update_enabled = payload.auto_update_enabled;
    metadata.update_interval_hours = payload.update_interval_hours;
    metadata.cron_expression = cron_expression;
    metadata.next_update = if payload.auto_update_enabled {
        SubscriptionSchedule::from_metadata(
            metadata.update_interval_hours,
            metadata.cron_expression.as_deref(),
        )
        .ok()
        .and_then(|schedule| schedule.next_run(Utc::now()))
    } else {
        None
    };
    application
        .update_metadata(&profile_name, &metadata)
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    // Keep the per-profile periodic job in lockstep with the new metadata
    // (spawn on enable / interval change, cancel on disable).
    sync_profile_job(
        &state.ctx,
        &profile_name,
        metadata.auto_update_enabled,
        metadata.subscription_url.as_deref(),
        metadata.update_interval_hours,
        metadata.cron_expression.as_deref(),
    );
    let info = application
        .load_profile_info(&profile_name)
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    state
        .events
        .publish(AdminEvent::new(EVENT_PROFILES_CHANGED));
    Ok(Json(info))
}

pub async fn clear_profile_subscription_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
    extract::Path(name): extract::Path<String>,
) -> Result<Json<ProfileInfo>, ApiError> {
    let profile_name = ensure_valid_profile_name(&name)?;
    let application = state
        .ctx
        .profile_application()
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;
    application
        .load_profile_info(&profile_name)
        .await
        .map_err(|failure| ApiError::bad_request(failure.message))?;
    let mut metadata = application
        .load_metadata(&profile_name)
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    metadata.subscription_url = None;
    metadata.auto_update_enabled = false;
    metadata.update_interval_hours = None;
    metadata.last_updated = None;
    metadata.next_update = None;
    application
        .update_metadata(&profile_name, &metadata)
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    // Subscription (and auto-update with it) is gone: drop the periodic job.
    sync_profile_job(&state.ctx, &profile_name, false, None, None, None);
    let info = application
        .load_profile_info(&profile_name)
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    state
        .events
        .publish(AdminEvent::new(EVENT_PROFILES_CHANGED));
    Ok(Json(info))
}

pub async fn update_profile_now_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
    extract::Path(name): extract::Path<String>,
) -> Result<Json<ProfileActionResponse>, ApiError> {
    let profile_name = ensure_valid_profile_name(&name)?;
    let application = state
        .ctx
        .profile_application()
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;
    application
        .load_profile_info(&profile_name)
        .await
        .map_err(|failure| ApiError::bad_request(failure.message))?;
    let source = state
        .ctx
        .subscription_source()
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;
    application
        .update_subscription(source.as_ref(), &profile_name)
        .await
        .map_err(|failure| {
            if failure.code == ErrorCode::Configuration {
                ApiError::bad_request(failure.message)
            } else {
                ApiError::internal(failure.message)
            }
        })?;

    let rebuild_scheduled =
        application.current_profile().await.ok().as_deref() == Some(&profile_name);
    if rebuild_scheduled {
        schedule_core_owner_action(
            &state.ctx,
            &state.rebuild_status,
            CoreOwnerAction::RestartCore,
            "subscription-update-now",
        );
    }
    let profile = application
        .load_profile_info(&profile_name)
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    state
        .events
        .publish(AdminEvent::new(EVENT_PROFILES_CHANGED));
    Ok(Json(ProfileActionResponse {
        profile,
        rebuild_scheduled,
    }))
}

pub async fn update_all_profiles_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
) -> Result<Json<ProfilesUpdateAllResponse>, ApiError> {
    let summary = update_all_subscriptions(&state.ctx)
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;

    state
        .events
        .publish(AdminEvent::new(EVENT_PROFILES_CHANGED));
    Ok(Json(ProfilesUpdateAllResponse::from(summary)))
}

pub(crate) fn ensure_valid_profile_name(name: &str) -> Result<String, ApiError> {
    sanitize_profile_name(name).map_err(|e| ApiError::bad_request(e.to_string()))
}

async fn switch_profile_internal<C: AdminApiContext>(
    ctx: &C,
    rebuild_status: &Arc<RebuildStatus>,
    name: &str,
) -> anyhow::Result<ProfileInfo> {
    let profile_name = sanitize_profile_name(name)?;
    let application = ctx.profile_application().await?;
    let profile = application
        .load_profile_info(&profile_name)
        .await
        .map_err(|failure| anyhow!(failure.message))?;
    let target = application
        .active_reference_target_for(&profile_name)
        .await
        .map_err(|failure| anyhow!(failure.message))?;
    schedule_core_owner_action(
        ctx,
        rebuild_status,
        CoreOwnerAction::SelectProfile(target),
        "switch-profile",
    );
    Ok(profile)
}

async fn import_profile_from_url_internal<C: AdminApiContext>(
    ctx: &C,
    rebuild_status: &Arc<RebuildStatus>,
    name: &str,
    url: &str,
    activate: bool,
) -> anyhow::Result<(ProfileInfo, bool)> {
    let profile_name = sanitize_profile_name(name)?;
    let source_url = url.trim();
    if source_url.is_empty() {
        return Err(anyhow!("订阅链接不能为空"));
    }

    let masked_url = mask_subscription_url(source_url);
    info!(
        "admin import profile start: name={} url={}",
        profile_name, masked_url
    );
    let application = ctx.profile_application().await?;
    let source = ctx.subscription_source().await?;
    let mut info = application
        .import_subscription(
            source.as_ref(),
            &profile_name,
            source_url,
            &ProfileImportNetworkPolicy::Direct,
        )
        .await
        .map_err(|failure| anyhow!(failure.message))?;

    let mut rebuild_scheduled = false;
    if activate {
        let target = application
            .active_reference_target_for(&profile_name)
            .await
            .map_err(|failure| anyhow!(failure.message))?;
        schedule_core_owner_action(
            ctx,
            rebuild_status,
            CoreOwnerAction::SelectProfile(target),
            "import-activate",
        );
        rebuild_scheduled = true;
    }

    let metadata = application
        .load_metadata(&profile_name)
        .await
        .map_err(|failure| anyhow!(failure.message))?;
    // Re-import may have (re)enabled auto-update on an existing profile.
    sync_profile_job(
        ctx,
        &profile_name,
        metadata.auto_update_enabled,
        metadata.subscription_url.as_deref(),
        metadata.update_interval_hours,
        metadata.cron_expression.as_deref(),
    );

    if activate {
        info.controller_url = ctx.profile_controller_url().await.ok().flatten();
    }
    Ok((info, rebuild_scheduled))
}
