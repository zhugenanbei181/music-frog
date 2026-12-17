//! Concord plugs into the same profile, capability and process ownership
//! contracts as the other engines. A profile is immutable for one binding:
//! changing it requires an owner replacement, never a Mihomo YAML patch.

pub mod binary;
pub mod capability;
mod doctor;

use binary::ConcordBinary;
use capability::controller_available;
use std::process;

use concord_driver::{ConcordProcess, ConcordProfileDocumentCodec};
use infiltrator_ports::core_binary_selection::CoreBinarySelection;
use infiltrator_ports::engine_backend::{ProductEngineBackendPorts, ProductEngineOperationPorts};
use infiltrator_ports::profile_configuration_transaction::{
    ProfileConfigurationTransactionBinding, ProfileConfigurationTransactionScope,
    UnavailableProfileConfigurationTransaction,
};
use infiltrator_ports::profile_document_codec::ProfileConfigurationCodecPort;
use infiltrator_ports::profile_store::ProfileStore;
use infiltrator_ports::secure_store::SecureStore;
use infiltrator_profile_store::store::EngineProfileStore;
use lurker_core_contract::capability::Capability;
use lurker_core_contract::identity::{CoreInstanceId, EngineId};
use lurker_core_contract::profile_document::DocumentValidation;
use lurker_core_contract::profile_document_identity::ProfileDocument;
use lurker_core_ports::engine_backend::{EngineBackendProvider, EngineOperationPorts};
use lurker_core_ports::error::PortError;
use lurker_core_ports::profile_document_codec::{
    ProfileDocumentCodecPort, ProfileDocumentCodecScope,
};
use lurker_profile_store::store::ProfileDocumentExtension;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

struct ConcordProfileCodec;

impl ProfileDocumentCodecPort for ConcordProfileCodec {
    fn scope(&self) -> ProfileDocumentCodecScope {
        ConcordProfileDocumentCodec.scope()
    }

    fn inspect(&self, bytes: &[u8]) -> Result<DocumentValidation, PortError> {
        ConcordProfileDocumentCodec.inspect(bytes)
    }
}

// Product-specific editor operations retain the trait's typed Unsupported
// responses. Concord syntax validation belongs solely to the neutral driver.
impl ProfileConfigurationCodecPort for ConcordProfileCodec {}

/// Resolve an independent namespace beside the other engines, retaining the
/// product-wide reference and owner journal (including custom config roots).
pub fn profile_store(
    config_root: PathBuf,
    credentials: impl SecureStore + 'static,
) -> Result<Arc<dyn ProfileStore>, PortError> {
    Ok(registered_store(config_root, credentials)?)
}

pub(super) fn registered_store<S: SecureStore + 'static>(
    config_root: PathBuf,
    credentials: S,
) -> Result<Arc<EngineProfileStore<S>>, PortError> {
    Ok(Arc::new(EngineProfileStore::new(
        EngineId::concord(),
        config_root,
        Arc::new(ConcordProfileCodec),
        ProfileDocumentExtension::Yaml,
        credentials,
    )?))
}

pub struct ConcordEngineBackendProvider {
    ports: ProductEngineBackendPorts,
}

fn build_process(
    selected: &CoreBinarySelection,
    store: &dyn ProfileStore,
    profile: &[u8],
) -> Result<ConcordProcess, PortError> {
    ConcordBinary::validate_selection(selected)?;
    if store.engine_id() != EngineId::concord() {
        return Err(PortError::unsupported(
            Capability::Profiles,
            "Concord cannot use another engine's profile store",
        ));
    }
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| PortError::Failed(error.to_string()))?
        .as_nanos();
    let instance = CoreInstanceId::new(format!("desktop-concord-{}-{timestamp}", process::id()))
        .map_err(|error| PortError::Failed(error.to_string()))?;
    ConcordProcess::new(
        selected.binary_path.clone(),
        store.config_dir().join(".runtime"),
        profile.to_vec(),
        instance,
    )
}

/// Offline validation for a newly imported document. Never starts a service.
pub async fn validate_import(
    selected: &CoreBinarySelection,
    store: &dyn ProfileStore,
    profile: &[u8],
) -> Result<(), PortError> {
    build_process(selected, store, profile)?
        .validate_profile()
        .await
}

impl ConcordEngineBackendProvider {
    /// Run Concord's native validator before the selector can reserve or
    /// terminate the old owner. The new process consumes the exact bytes
    /// validated here; the selector fences their revision until admission.
    pub async fn prepare(
        selected: &CoreBinarySelection,
        store: &dyn ProfileStore,
        document: &ProfileDocument,
    ) -> Result<Self, PortError> {
        let codec: Arc<dyn ProfileConfigurationCodecPort> = Arc::new(ConcordProfileCodec);
        let scope = codec.scope();
        if document.identity.engine_id != scope.engine_id
            || document.identity.format_id != scope.format_id
            || document.identity.schema_version != scope.schema_version
        {
            return Err(PortError::unsupported(
                Capability::Profiles,
                "Concord requires a native document with matching codec identity",
            ));
        }
        if store
            .load_workspace(&document.identity.profile_id)
            .await?
            .document
            != *document
        {
            return Err(PortError::Failed(
                "Concord profile changed during preflight".to_owned(),
            ));
        }
        let process = Arc::new(build_process(selected, store, &document.raw_bytes)?);
        process.validate_profile().await?;
        let scope = ProfileConfigurationTransactionScope::new(scope);
        let transactions = Arc::new(ProfileConfigurationTransactionBinding::new(scope.clone()));
        transactions.bind(Arc::new(UnavailableProfileConfigurationTransaction::new(
            scope,
            "Concord profile replacement requires a new Core owner",
        )))?;
        let controls = if controller_available(selected.binary_target, &selected.version)
            .map_err(PortError::Failed)?
        {
            process.operations()
        } else {
            EngineOperationPorts::unsupported("Concord controls are not verified on this target")
        };
        let ports = ProductEngineBackendPorts::new(
            EngineId::concord(),
            process.clone(),
            process,
            codec,
            transactions,
            controls,
            ProductEngineOperationPorts::unsupported(
                "Concord provider and Geo operations are not bound",
            ),
        )?;
        Ok(Self { ports })
    }
}

impl EngineBackendProvider<ProductEngineBackendPorts> for ConcordEngineBackendProvider {
    fn engine_id(&self) -> EngineId {
        self.ports.engine_id().clone()
    }

    fn create_backend(&self) -> Result<ProductEngineBackendPorts, PortError> {
        Ok(self.ports.clone())
    }
}

#[cfg(test)]
mod tests;
