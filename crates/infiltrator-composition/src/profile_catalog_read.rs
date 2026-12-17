//! Resolve an offline catalog by the persisted engine identity. This binding
//! exposes no process, controller, binary validation or service operation.
use crate::concord;
use infiltrator_ports::secure_store::SecureStore;
use infiltrator_profile_store::store::EngineProfileStore;
use lurker_core_contract::capability::Capability;
use lurker_core_contract::identity::EngineId;
use lurker_core_ports::error::PortError;
use lurker_profile_store::store::ProfileDocumentExtension;
use singbox_config::profile_document_codec::SingBoxProfileConfigurationCodec;
use std::sync::Arc;

pub fn for_engine<S: SecureStore + 'static>(
    mihomo: Arc<EngineProfileStore<S>>,
    engine: &EngineId,
    credentials: S,
) -> Result<Arc<EngineProfileStore<S>>, PortError> {
    if mihomo.engine_id() != EngineId::mihomo() {
        return Err(PortError::Failed(
            "invalid Mihomo profile catalog binding".into(),
        ));
    }
    if engine == &mihomo.engine_id() {
        return Ok(mihomo);
    }
    let root = mihomo.config_root().to_path_buf();
    if engine == &EngineId::concord() {
        return concord::registered_store(root, credentials);
    }
    if engine == &EngineId::sing_box() {
        return Ok(Arc::new(EngineProfileStore::new(
            engine.clone(),
            root,
            Arc::new(SingBoxProfileConfigurationCodec::new()),
            ProfileDocumentExtension::Json,
            credentials,
        )?));
    }
    Err(PortError::unsupported(
        Capability::Profiles,
        format!(
            "no CLI profile reader is registered for engine {}",
            engine.as_str()
        ),
    ))
}
