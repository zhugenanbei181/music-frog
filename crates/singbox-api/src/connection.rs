//! CoreScope- and revision-fenced sing-box connection observation and control.
//!
//! sing-box publishes its live connections through the Clash API with
//! `upload`/`download` counters, while the shared product fact uses the
//! [`Connection`] shape. This product adapter owns that conversion, validates
//! the engine scope around every controller request, and accepts a close only
//! after the engine's own readback no longer contains the addressed IDs.

use async_trait::async_trait;
use infiltrator_contract::connection::{ConnectionContractError, validate_connection_ids};
use infiltrator_domain::runtime::{Connection, ConnectionMetadata, ConnectionSnapshot};
use infiltrator_ports::connection::{
    ConnectionControlError, ConnectionControlReceipt, ConnectionControlRequest,
    ConnectionControlTarget, ConnectionObservationSnapshot, ConnectionPort,
};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::outbound::identity::SnapshotRevision;
use lurker_core_ports::core_scope::{CoreScopeObservation, CoreScopeSource};
use lurker_core_ports::error::PortError;
use serde::Deserialize;
use singbox_driver::api::clash_api::{SingBoxClashApiClient, SingBoxCoreVersionProvider};
use std::sync::Arc;
use tokio::sync::{Mutex, MutexGuard};

/// Scope- and revision-fenced connection adapter for the sing-box Clash API.
///
/// The engine has no revision/CAS endpoint for connections. The adapter
/// therefore serializes its own observations, derives a revision from the
/// connection identity set (ID plus start), validates the owner scope before
/// and after controller I/O, and verifies every close by reading the live
/// list back.
pub struct SingBoxConnectionPort {
    api: SingBoxClashApiClient,
    scope_source: Arc<dyn CoreScopeSource>,
    version_provider: SingBoxCoreVersionProvider,
    revision_state: Mutex<ConnectionRevisionState>,
}

impl SingBoxConnectionPort {
    /// Creates the adapter over one API client and the active Core owner.
    pub fn new(api: SingBoxClashApiClient, scope_source: Arc<dyn CoreScopeSource>) -> Self {
        Self {
            version_provider: SingBoxCoreVersionProvider::new(api.clone()),
            api,
            scope_source,
            revision_state: Mutex::new(ConnectionRevisionState::default()),
        }
    }

    async fn read_locked(
        &self,
        scope: &CoreScope,
        revision_state: &mut MutexGuard<'_, ConnectionRevisionState>,
    ) -> Result<ConnectionObservationSnapshot, PortError> {
        verify_live_scope(&self.version_provider, self.scope_source.as_ref(), scope).await?;
        let response: ClashConnectionsResponse = self.api.get_json(&["connections"]).await?;
        verify_live_scope(&self.version_provider, self.scope_source.as_ref(), scope).await?;
        let snapshot = response.into_snapshot();
        validate_connection_ids(
            &scope.identity.engine,
            snapshot
                .connections
                .iter()
                .map(|connection| connection.id.clone()),
        )
        .map_err(observation_contract_error)?;
        let revision = revision_state.advance(scope, &snapshot)?;
        ConnectionObservationSnapshot::new(scope.clone(), revision, snapshot)
            .map_err(observation_contract_error)
    }
}

#[async_trait]
impl ConnectionPort for SingBoxConnectionPort {
    async fn observe(&self, scope: CoreScope) -> Result<ConnectionObservationSnapshot, PortError> {
        let mut revision_state = self.revision_state.lock().await;
        self.read_locked(&scope, &mut revision_state).await
    }

    async fn close(
        &self,
        request: ConnectionControlRequest,
    ) -> Result<ConnectionControlReceipt, PortError> {
        let scope = request.scope().clone();
        let mut revision_state = self.revision_state.lock().await;
        let observed = self.read_locked(&scope, &mut revision_state).await?;
        if observed.revision() != request.expected_revision() {
            return Err(stale_revision());
        }

        let closing = match request.target() {
            ConnectionControlTarget::One(id) => vec![id.clone()],
            ConnectionControlTarget::All => observed.connection_ids().to_vec(),
        };
        if let Some(missing) = closing
            .iter()
            .find(|id| !observed.connection_ids().contains(id))
        {
            return Err(PortError::NotFound(format!(
                "connection `{}` is not present in the accepted observation",
                missing.value()
            )));
        }

        verify_owner_scope(self.scope_source.as_ref(), &scope)?;
        match request.target() {
            ConnectionControlTarget::One(id) => {
                self.api.delete(&["connections", id.value()]).await?;
            }
            ConnectionControlTarget::All if !closing.is_empty() => {
                self.api.delete(&["connections"]).await?;
            }
            ConnectionControlTarget::All => {
                return ConnectionControlReceipt::new(scope, observed.revision(), closing)
                    .map_err(receipt_contract_error);
            }
        }

        verify_owner_scope(self.scope_source.as_ref(), &scope)?;
        let readback = self.read_locked(&scope, &mut revision_state).await?;
        if let Some(remaining) = closing
            .iter()
            .find(|id| readback.connection_ids().contains(id))
        {
            return Err(PortError::Failed(format!(
                "sing-box did not remove connection `{}` in readback",
                remaining.value()
            )));
        }
        ConnectionControlReceipt::new(scope, readback.revision(), closing)
            .map_err(receipt_contract_error)
    }
}

fn verify_owner_scope(
    scope_source: &dyn CoreScopeSource,
    requested: &CoreScope,
) -> Result<(), PortError> {
    if requested.identity.engine != crate::engine_id() {
        return Err(rejected(
            ErrorCode::InvalidState,
            "sing-box connection adapter received a scope for another engine",
        ));
    }
    if requested.identity.version.is_none() {
        return Err(rejected(
            ErrorCode::NotReady,
            "sing-box connection operations require an observed core version in CoreScope",
        ));
    }
    match scope_source.scope_observation() {
        CoreScopeObservation::Observed(current) if &current == requested => Ok(()),
        CoreScopeObservation::Observed(_) => Err(rejected(
            ErrorCode::InvalidState,
            "active CoreScope changed during sing-box connection operation",
        )),
        CoreScopeObservation::Unavailable => Err(rejected(
            ErrorCode::NotReady,
            "no active CoreScope is available for sing-box connection operation",
        )),
    }
}

async fn verify_live_scope(
    version_provider: &SingBoxCoreVersionProvider,
    scope_source: &dyn CoreScopeSource,
    requested: &CoreScope,
) -> Result<(), PortError> {
    verify_owner_scope(scope_source, requested)?;
    let actual = version_provider.observe().await?;
    verify_owner_scope(scope_source, requested)?;
    if requested.identity.version.as_ref() != Some(&actual) {
        return Err(rejected(
            ErrorCode::InvalidState,
            "live sing-box version differs from the observed CoreScope version",
        ));
    }
    Ok(())
}

fn rejected(code: ErrorCode, message: impl Into<String>) -> PortError {
    PortError::Rejected(Failure::new(code, message, false))
}

#[derive(Default)]
struct ConnectionRevisionState {
    phase: ConnectionRevisionPhase,
}

#[derive(Default)]
enum ConnectionRevisionPhase {
    #[default]
    Unobserved,
    Observed {
        scope: CoreScope,
        identities: Vec<(String, String)>,
        revision: u64,
    },
}

impl ConnectionRevisionState {
    fn advance(
        &mut self,
        scope: &CoreScope,
        snapshot: &ConnectionSnapshot,
    ) -> Result<SnapshotRevision, PortError> {
        let mut identities = snapshot
            .connections
            .iter()
            .map(|connection| (connection.id.clone(), connection.start.clone()))
            .collect::<Vec<_>>();
        identities.sort_unstable();

        match &mut self.phase {
            ConnectionRevisionPhase::Unobserved => {
                self.phase = ConnectionRevisionPhase::Observed {
                    scope: scope.clone(),
                    identities,
                    revision: 1,
                };
                Ok(SnapshotRevision::new(1))
            }
            ConnectionRevisionPhase::Observed {
                scope: observed_scope,
                identities: observed_identities,
                revision,
            } => {
                let next_revision = if observed_scope != scope {
                    1
                } else if *observed_identities == identities {
                    *revision
                } else {
                    revision.checked_add(1).ok_or_else(|| {
                        PortError::Failed(
                            "sing-box connection observation revision exhausted".to_owned(),
                        )
                    })?
                };
                *observed_scope = scope.clone();
                *observed_identities = identities;
                *revision = next_revision;
                Ok(SnapshotRevision::new(next_revision))
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClashConnectionsResponse {
    download_total: u64,
    upload_total: u64,
    connections: Vec<ClashConnection>,
}

impl ClashConnectionsResponse {
    fn into_snapshot(self) -> ConnectionSnapshot {
        ConnectionSnapshot {
            download_total: self.download_total,
            upload_total: self.upload_total,
            connections: self
                .connections
                .into_iter()
                .map(ClashConnection::into_connection)
                .collect(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClashConnection {
    id: String,
    metadata: ClashConnectionMetadata,
    upload: u64,
    download: u64,
    start: String,
    rule: String,
    rule_payload: String,
    chains: Vec<String>,
}

impl ClashConnection {
    fn into_connection(self) -> Connection {
        Connection {
            id: self.id,
            metadata: self.metadata.into_metadata(),
            upload: self.upload,
            download: self.download,
            start: self.start,
            rule: self.rule,
            rule_payload: self.rule_payload,
            chains: self.chains,
        }
    }
}

#[derive(Deserialize)]
struct ClashConnectionMetadata {
    network: String,
    #[serde(rename = "type")]
    connection_type: String,
    #[serde(rename = "sourceIP")]
    source_ip: String,
    #[serde(rename = "destinationIP")]
    destination_ip: String,
    #[serde(rename = "sourcePort")]
    source_port: String,
    #[serde(rename = "destinationPort")]
    destination_port: String,
    host: String,
    #[serde(rename = "dnsMode")]
    dns_mode: String,
    #[serde(rename = "processPath")]
    process_path: String,
}

impl ClashConnectionMetadata {
    fn into_metadata(self) -> ConnectionMetadata {
        ConnectionMetadata {
            network: self.network,
            connection_type: self.connection_type,
            source_ip: self.source_ip,
            destination_ip: self.destination_ip,
            source_port: self.source_port,
            destination_port: self.destination_port,
            host: self.host,
            dns_mode: self.dns_mode,
            process_path: self.process_path,
            special_proxy: String::new(),
            destination_geo_ip: None,
            destination_ip_asn: String::new(),
        }
    }
}

fn observation_contract_error(error: ConnectionContractError) -> PortError {
    rejected(ErrorCode::InvalidState, error.to_string())
}

fn receipt_contract_error(error: ConnectionControlError) -> PortError {
    rejected(ErrorCode::InvalidState, error.to_string())
}

fn stale_revision() -> PortError {
    rejected(
        ErrorCode::InvalidState,
        "connection identity set changed after it was observed",
    )
}

#[cfg(test)]
#[path = "connection_tests.rs"]
mod tests;
