//! Static config read-write endpoints for the generated mihomo config:
//! DNS, fake-ip, rule/proxy providers, sniffer, rules, and TUN
//! (`/admin/api/dns`, `/admin/api/fake-ip`, `/admin/api/*-providers`,
//! `/admin/api/sniffer`, `/admin/api/rules`, `/admin/api/tun`).

use super::schedule_core_owner_action;
use crate::admin_api::events::{
    AdminEvent, EVENT_DNS_CHANGED, EVENT_FAKE_IP_CHANGED, EVENT_PROXY_PROVIDERS_CHANGED,
    EVENT_RULE_PROVIDERS_CHANGED, EVENT_RULES_CHANGED, EVENT_SNIFFER_CHANGED, EVENT_TUN_CHANGED,
};
use crate::admin_api::models::*;
use crate::admin_api::state::{AdminApiContext, AdminApiState, CoreOwnerAction};
use axum::{Json, extract};
use infiltrator_contract::profile_configuration::{
    DnsConfiguration, DnsPatch, FakeIpConfiguration, FakeIpPatch, SnifferConfiguration,
    TunProfileConfiguration, TunProfilePatch,
};
use infiltrator_domain::proxy_providers;
use infiltrator_domain::rules::{RuleProvidersPayload, RulesPayload};

pub async fn get_dns_config_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
) -> Result<Json<DnsConfiguration>, ApiError> {
    let config = state
        .ctx
        .configuration_application()
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .load_dns_config()
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    Ok(Json(config))
}

pub async fn save_dns_config_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
    Json(payload): Json<DnsPatch>,
) -> Result<Json<DnsConfiguration>, ApiError> {
    let config = state
        .ctx
        .configuration_application()
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .save_dns_config(payload)
        .await
        .map_err(|failure| ApiError::bad_request(failure.message))?;
    schedule_core_owner_action(
        &state.ctx,
        &state.rebuild_status,
        CoreOwnerAction::RestartCore,
        "dns-update",
    );
    state.events.publish(AdminEvent::new(EVENT_DNS_CHANGED));
    Ok(Json(config))
}

pub async fn get_fake_ip_config_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
) -> Result<Json<FakeIpConfiguration>, ApiError> {
    let config = state
        .ctx
        .configuration_application()
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .load_fake_ip_config()
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    Ok(Json(config))
}

pub async fn save_fake_ip_config_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
    Json(payload): Json<FakeIpPatch>,
) -> Result<Json<FakeIpConfiguration>, ApiError> {
    let config = state
        .ctx
        .configuration_application()
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .save_fake_ip_config(payload)
        .await
        .map_err(|failure| ApiError::bad_request(failure.message))?;
    schedule_core_owner_action(
        &state.ctx,
        &state.rebuild_status,
        CoreOwnerAction::RestartCore,
        "fake-ip-update",
    );
    state.events.publish(AdminEvent::new(EVENT_FAKE_IP_CHANGED));
    Ok(Json(config))
}

pub async fn flush_fake_ip_cache_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
) -> Result<Json<CacheFlushResponse>, ApiError> {
    let removed = state
        .ctx
        .cache_application()
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .clear_fake_ip()
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    Ok(Json(CacheFlushResponse { removed }))
}

pub async fn get_rule_providers_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
) -> Result<Json<RuleProvidersPayload>, ApiError> {
    let providers = state
        .ctx
        .configuration_application()
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .load_rule_providers()
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    Ok(Json(RuleProvidersPayload { providers }))
}

pub async fn save_rule_providers_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
    Json(payload): Json<RuleProvidersPayload>,
) -> Result<Json<RuleProvidersPayload>, ApiError> {
    let providers = state
        .ctx
        .configuration_application()
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .save_rule_providers(payload.providers)
        .await
        .map_err(|failure| ApiError::bad_request(failure.message))?;
    schedule_core_owner_action(
        &state.ctx,
        &state.rebuild_status,
        CoreOwnerAction::RestartCore,
        "rule-providers-update",
    );
    state
        .events
        .publish(AdminEvent::new(EVENT_RULE_PROVIDERS_CHANGED));
    Ok(Json(RuleProvidersPayload { providers }))
}

pub async fn get_proxy_providers_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
) -> Result<Json<proxy_providers::ProxyProvidersPayload>, ApiError> {
    let providers = state
        .ctx
        .configuration_application()
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .load_proxy_providers()
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    Ok(Json(proxy_providers::ProxyProvidersPayload { providers }))
}

pub async fn save_proxy_providers_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
    Json(payload): Json<proxy_providers::ProxyProvidersPayload>,
) -> Result<Json<proxy_providers::ProxyProvidersPayload>, ApiError> {
    let providers = state
        .ctx
        .configuration_application()
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .save_proxy_providers(payload.providers)
        .await
        .map_err(|failure| ApiError::bad_request(failure.message))?;
    schedule_core_owner_action(
        &state.ctx,
        &state.rebuild_status,
        CoreOwnerAction::RestartCore,
        "proxy-providers-update",
    );
    state
        .events
        .publish(AdminEvent::new(EVENT_PROXY_PROVIDERS_CHANGED));
    Ok(Json(proxy_providers::ProxyProvidersPayload { providers }))
}

pub async fn get_sniffer_config_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let config = state
        .ctx
        .configuration_application()
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .load_sniffer_config()
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    Ok(Json(config))
}

pub async fn save_sniffer_config_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
    Json(payload): Json<SnifferConfiguration>,
) -> Result<Json<SnifferConfiguration>, ApiError> {
    let config = state
        .ctx
        .configuration_application()
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .save_typed_sniffer_config(payload)
        .await
        .map_err(|failure| ApiError::bad_request(failure.message))?;
    schedule_core_owner_action(
        &state.ctx,
        &state.rebuild_status,
        CoreOwnerAction::RestartCore,
        "sniffer-update",
    );
    state.events.publish(AdminEvent::new(EVENT_SNIFFER_CHANGED));
    Ok(Json(config))
}

pub async fn get_rules_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
) -> Result<Json<RulesPayload>, ApiError> {
    let rules_list = state
        .ctx
        .configuration_application()
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .load_rules()
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    Ok(Json(RulesPayload { rules: rules_list }))
}

pub async fn save_rules_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
    Json(payload): Json<RulesPayload>,
) -> Result<Json<RulesPayload>, ApiError> {
    let rules_list = state
        .ctx
        .configuration_application()
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .save_rules(payload.rules)
        .await
        .map_err(|failure| ApiError::bad_request(failure.message))?;
    schedule_core_owner_action(
        &state.ctx,
        &state.rebuild_status,
        CoreOwnerAction::RestartCore,
        "rules-update",
    );
    state.events.publish(AdminEvent::new(EVENT_RULES_CHANGED));
    Ok(Json(RulesPayload { rules: rules_list }))
}

pub async fn get_tun_config_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
) -> Result<Json<TunProfileConfiguration>, ApiError> {
    let config = state
        .ctx
        .configuration_application()
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .load_tun_config()
        .await
        .map_err(|failure| ApiError::internal(failure.message))?;
    Ok(Json(config))
}

pub async fn save_tun_config_http<C: AdminApiContext>(
    extract::State(state): extract::State<AdminApiState<C>>,
    Json(payload): Json<TunProfilePatch>,
) -> Result<Json<TunProfileConfiguration>, ApiError> {
    let config = state
        .ctx
        .configuration_application()
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .save_tun_config(payload)
        .await
        .map_err(|failure| ApiError::bad_request(failure.message))?;
    schedule_core_owner_action(
        &state.ctx,
        &state.rebuild_status,
        CoreOwnerAction::RestartCore,
        "tun-update",
    );
    state.events.publish(AdminEvent::new(EVENT_TUN_CHANGED));
    Ok(Json(config))
}
