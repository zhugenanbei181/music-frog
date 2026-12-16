//! The lifecycle mutex serializes reads, writes, and stops. Every operation
//! checks the bound owner, launched session and live version. A successful HTTP
//! write is never presented as success without an authoritative readback.

use crate::controller::Controller;
use crate::runtime::Phase;
use crate::{ConcordProcess, invalid_state};
use async_trait::async_trait;
use lurker_core_contract::capability::Capability;
use lurker_core_contract::identity::{CoreScope, EngineId};
use lurker_core_contract::outbound::details::{
    OutboundDetailsSnapshot, OutboundDetailsState, OutboundSnapshot,
};
use lurker_core_contract::outbound::identity::{OutboundId, SnapshotRevision};
use lurker_core_contract::outbound::inventory::{
    OutboundGroupVisibility, OutboundInventorySnapshot, OutboundInventoryState,
    OutboundObservationSnapshot, OutboundPreferredSelectionState, OutboundProbeSnapshot,
    OutboundSelectionSet, OutboundSelectionState, SelectionAvailability,
};
use lurker_core_contract::routing_intent::RoutingIntent;
use lurker_core_ports::core_scope::{CoreScopeObservation, CoreScopeSource};
use lurker_core_ports::engine_backend::EngineBackendOwnerScopeBinding;
use lurker_core_ports::error::PortError;
use lurker_core_ports::outbound::{OutboundPort, OutboundProbeRequest};
use lurker_core_ports::routing_intent::RoutingIntentPort;
use reqwest::Method;
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) struct Actions {
    process: Arc<ConcordProcess>,
    owner: Arc<EngineBackendOwnerScopeBinding>,
}

impl Actions {
    pub(super) fn new(
        process: Arc<ConcordProcess>,
        owner: Arc<EngineBackendOwnerScopeBinding>,
    ) -> Self {
        Self { process, owner }
    }

    fn authorize<'p>(
        &self,
        phase: &'p mut Phase,
        scope: &CoreScope,
    ) -> Result<&'p Controller, PortError> {
        match self.owner.scope_observation() {
            CoreScopeObservation::Observed(current) if &current == scope => {}
            _ => return Err(invalid_state("missing or stale Concord owner scope")),
        }
        let running = phase.running()?;
        running.check_context(scope)?;
        Ok(running.controller())
    }

    async fn checked<'p>(
        &self,
        phase: &'p mut Phase,
        scope: &CoreScope,
    ) -> Result<&'p Controller, PortError> {
        let actual = self.authorize(phase, scope)?.version().await?;
        if scope.identity.version.as_ref() != Some(&actual) {
            return Err(invalid_state("stale Concord version scope"));
        }
        self.authorize(phase, scope)
    }

    async fn inventory_at(
        &self,
        phase: &mut Phase,
        scope: &CoreScope,
    ) -> Result<OutboundInventorySnapshot, PortError> {
        let response = self
            .checked(phase, scope)
            .await?
            .read("proxies", 16 * 1024 * 1024)
            .await?;
        self.authorize(phase, scope)?;
        let inventory = decode_inventory(&response)?;
        phase.running()?.inventory.record(scope, inventory)
    }

    async fn routing_at(
        &self,
        phase: &mut Phase,
        scope: &CoreScope,
    ) -> Result<RoutingIntent, PortError> {
        let response = self
            .checked(phase, scope)
            .await?
            .read("configs", 1024 * 1024)
            .await?;
        self.authorize(phase, scope)?;
        match response["mode"].as_str() {
            Some("rule") => Ok(RoutingIntent::FollowRules),
            Some("global") => Ok(RoutingIntent::RouteAllThroughProxy),
            Some("direct") => Ok(RoutingIntent::BypassProxy),
            _ => Err(PortError::unsupported(
                Capability::RoutingIntent,
                "unrecognized Concord routing mode",
            )),
        }
    }
}

#[async_trait]
impl RoutingIntentPort for Actions {
    async fn observe(&self, scope: &CoreScope) -> Result<RoutingIntent, PortError> {
        let mut phase = self.process.phase.lock().await;
        self.routing_at(&mut phase, scope).await
    }

    async fn apply(
        &self,
        scope: &CoreScope,
        intent: RoutingIntent,
    ) -> Result<RoutingIntent, PortError> {
        let mode = match &intent {
            RoutingIntent::FollowRules => "rule",
            RoutingIntent::RouteAllThroughProxy => "global",
            RoutingIntent::BypassProxy => "direct",
            RoutingIntent::EngineDefined(_) => {
                return Err(PortError::unsupported(
                    Capability::RoutingIntent,
                    "Concord requires a common routing mode",
                ));
            }
        };
        let mut phase = self.process.phase.lock().await;
        self.checked(&mut phase, scope)
            .await?
            .write(Method::PATCH, &["configs"], json!({"mode": mode}))
            .await?;
        let observed = self.routing_at(&mut phase, scope).await?;
        if observed != intent {
            return Err(invalid_state("Concord routing mode readback mismatch"));
        }
        Ok(observed)
    }
}

#[async_trait]
impl OutboundPort for Actions {
    async fn inventory(&self, scope: CoreScope) -> Result<OutboundInventorySnapshot, PortError> {
        let mut phase = self.process.phase.lock().await;
        self.inventory_at(&mut phase, &scope).await
    }

    async fn observation(
        &self,
        scope: CoreScope,
    ) -> Result<OutboundObservationSnapshot, PortError> {
        let inventory = self.inventory(scope.clone()).await?;
        let details = OutboundDetailsSnapshot::new(
            scope,
            inventory.revision(),
            OutboundDetailsState::Unsupported,
        )
        .map_err(|_| invalid_state("invalid Concord detail scope"))?;
        OutboundObservationSnapshot::new(inventory, details)
            .map_err(|_| invalid_state("inconsistent Concord observation"))
    }

    async fn select(
        &self,
        scope: CoreScope,
        expected_revision: SnapshotRevision,
        collection_id: OutboundId,
        outbound_id: OutboundId,
    ) -> Result<OutboundInventorySnapshot, PortError> {
        let mut phase = self.process.phase.lock().await;
        phase
            .running()?
            .inventory
            .require(&scope, expected_revision)?;
        let current = self.inventory_at(&mut phase, &scope).await?;
        if current.revision() != expected_revision {
            return Err(invalid_state("Concord inventory changed before selection"));
        }
        let group = collection(&current, &collection_id)?;
        if group.availability != SelectionAvailability::Selectable
            || !group.member_ids.contains(&outbound_id)
        {
            return Err(invalid_state(
                "Concord selection requires an available selector member",
            ));
        }
        self.authorize(&mut phase, &scope)?
            .write(
                Method::PUT,
                &["proxies", collection_id.value()],
                json!({"name":outbound_id.value()}),
            )
            .await?;
        let observed = self.inventory_at(&mut phase, &scope).await?;
        let expected = OutboundSelectionState::Ready {
            selected: outbound_id,
        };
        if collection(&observed, &collection_id)?.selection != expected {
            return Err(invalid_state("Concord selector readback mismatch"));
        }
        Ok(observed)
    }

    async fn probe(
        &self,
        _scope: CoreScope,
        _expected_revision: SnapshotRevision,
        _outbound_id: OutboundId,
        _request: OutboundProbeRequest,
    ) -> Result<OutboundProbeSnapshot, PortError> {
        Err(PortError::unsupported(
            Capability::Speedtest,
            "Concord delay probe is not verified",
        ))
    }
}

fn collection<'a>(
    snapshot: &'a OutboundInventorySnapshot,
    id: &OutboundId,
) -> Result<&'a OutboundSelectionSet, PortError> {
    if let OutboundInventoryState::Ready { collections, .. } = snapshot.inventory()
        && let Some(group) = collections.iter().find(|group| &group.id == id)
    {
        return Ok(group);
    }
    Err(invalid_state("unknown Concord selector"))
}

/// Concord has no CAS endpoint. Keep the revision alongside the live child;
/// restart invalidates the whole observation, even on identical documents.
pub(super) enum Inventory {
    Unobserved,
    Observed(OutboundInventorySnapshot),
}

impl Inventory {
    pub(super) fn require(
        &self,
        scope: &CoreScope,
        revision: SnapshotRevision,
    ) -> Result<(), PortError> {
        match self {
            Self::Observed(last) if last.scope() == scope && last.revision() == revision => Ok(()),
            _ => Err(invalid_state("stale or unobserved Concord inventory")),
        }
    }

    pub(super) fn record(
        &mut self,
        scope: &CoreScope,
        inventory: OutboundInventoryState,
    ) -> Result<OutboundInventorySnapshot, PortError> {
        let revision = match self {
            Self::Unobserved => 1,
            Self::Observed(last) if last.scope() == scope && last.inventory() == &inventory => {
                return Ok(last.clone());
            }
            Self::Observed(last) => last
                .revision()
                .value()
                .checked_add(1)
                .ok_or_else(|| invalid_state("Concord revision overflow"))?,
        };
        let snapshot = OutboundInventorySnapshot::new(
            scope.clone(),
            SnapshotRevision::new(revision),
            inventory,
        )
        .map_err(|_| invalid_state("inconsistent Concord inventory"))?;
        *self = Self::Observed(snapshot.clone());
        Ok(snapshot)
    }
}

fn outbound_id(name: &str) -> Result<OutboundId, PortError> {
    OutboundId::new(EngineId::concord(), name)
        .map_err(|_| invalid_state("invalid Concord outbound identifier"))
}

pub(super) fn decode_inventory(payload: &Value) -> Result<OutboundInventoryState, PortError> {
    let proxies = payload["proxies"]
        .as_object()
        .ok_or_else(|| invalid_state("missing Concord inventory"))?;
    if proxies.is_empty() {
        return Ok(OutboundInventoryState::Empty);
    }
    let mut entries = Vec::with_capacity(proxies.len());
    let mut collections = Vec::new();
    for (name, proxy) in proxies {
        if proxy["name"].as_str() != Some(name.as_str()) {
            return Err(invalid_state("Concord proxy identity mismatch"));
        }
        let id = outbound_id(name)?;
        entries.push(OutboundSnapshot {
            id: id.clone(),
            display_name: Some(name.clone()),
        });
        let Some(all) = proxy.get("all") else {
            if proxy["type"] == "Selector" {
                return Err(invalid_state("Concord selector has no member list"));
            }
            continue;
        };
        let member_ids = all
            .as_array()
            .ok_or_else(|| invalid_state("invalid Concord group"))?
            .iter()
            .map(|value| {
                outbound_id(
                    value
                        .as_str()
                        .ok_or_else(|| invalid_state("invalid Concord member"))?,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let selection = match proxy["now"].as_str() {
            _ if member_ids.is_empty() => OutboundSelectionState::Empty,
            Some(value) if member_ids.iter().any(|member| member.value() == value) => {
                OutboundSelectionState::Ready {
                    selected: outbound_id(value)?,
                }
            }
            _ => OutboundSelectionState::Unknown,
        };
        let availability = match proxy["type"].as_str() {
            Some("Selector") if matches!(selection, OutboundSelectionState::Ready { .. }) => {
                SelectionAvailability::Selectable
            }
            Some("URLTest" | "Fallback" | "Smart" | "LoadBalance") => {
                SelectionAvailability::Automatic
            }
            _ => SelectionAvailability::Unknown,
        };
        let hidden = match proxy["hidden"].as_bool() {
            Some(true) => OutboundGroupVisibility::Hidden,
            Some(false) => OutboundGroupVisibility::Visible,
            None => OutboundGroupVisibility::Unknown,
        };
        collections.push(OutboundSelectionSet {
            id,
            member_ids,
            hidden,
            availability,
            preferred: OutboundPreferredSelectionState::Unsupported,
            selection,
        });
    }
    entries.sort_by(|a, b| a.id.value().cmp(b.id.value()));
    collections.sort_by(|a, b| a.id.value().cmp(b.id.value()));
    Ok(OutboundInventoryState::Ready {
        entries,
        collections,
    })
}
