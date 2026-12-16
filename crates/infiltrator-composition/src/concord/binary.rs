//! Only the official standalone asset for the compiled host is eligible.
//! No PATH lookup, automatic download, unverified override or Go fallback.

use async_trait::async_trait;
use concord_driver::{VERSION, official_asset, verify_binary};
use infiltrator_contract::core_capabilities::EngineBinaryTarget;
use infiltrator_contract::version::CoreArtifactVerification;
use infiltrator_ports::core_binary_selection::{
    CoreBinarySelection, CoreBinarySelectionPolicy, CoreBinarySelectionPort,
    CoreBinarySelectionRequest, CoreBinarySelectionSource,
};
use infiltrator_ports::engine_version_backend_factory::EngineVersionBackendFactory;
use infiltrator_ports::version::VersionPort;
use lurker_core_contract::capability::Capability;
use lurker_core_contract::identity::{CoreVersion, EngineId};
use lurker_core_ports::error::PortError;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone)]
pub struct ConcordBinary {
    home: PathBuf,
}

impl ConcordBinary {
    pub fn new(home: PathBuf) -> Self {
        Self { home }
    }

    pub fn validate_selection(selection: &CoreBinarySelection) -> Result<(), PortError> {
        let engine_id = EngineId::concord();
        let target = EngineBinaryTarget::current();
        selection.validate_for(&engine_id, target)?;
        if target.target_triple().and_then(official_asset).is_none()
            || selection.version.raw() != VERSION
            || !matches!(selection.source, CoreBinarySelectionSource::ManagedVersion)
            || !matches!(&selection.verification, CoreArtifactVerification::Verified {
                engine_id: engine, version
            } if engine == &engine_id && version == VERSION)
        {
            return Err(PortError::unsupported(
                Capability::CoreLifecycle,
                "Concord requires a verified, target-matching standalone release",
            ));
        }
        Ok(())
    }

    /// Absolute installation location for the standalone executable on this host.
    pub fn path(&self) -> Result<PathBuf, PortError> {
        let (filename, _) = EngineBinaryTarget::current()
            .target_triple()
            .and_then(official_asset)
            .ok_or_else(unsupported_target)?;
        Ok(self.home.join("engines").join("concord").join(filename))
    }

    /// Used by offline profile admission as well as desktop startup/switch.
    pub async fn resolve(&self) -> Result<CoreBinarySelection, PortError> {
        let binary_target = EngineBinaryTarget::current();
        let target = binary_target
            .target_triple()
            .ok_or_else(unsupported_target)?;
        let binary_path = self.path()?;
        verify_binary(&binary_path, target).await.map_err(|error| {
            PortError::Failed(format!(
                "install the official Concord executable at {}: {error}",
                binary_path.display()
            ))
        })?;
        Ok(CoreBinarySelection {
            engine_id: EngineId::concord(),
            binary_target,
            version: CoreVersion::new(VERSION)
                .map_err(|error| PortError::Failed(error.to_string()))?,
            binary_path,
            related_asset_candidates: Vec::new(),
            source: CoreBinarySelectionSource::ManagedVersion,
            verification: CoreArtifactVerification::Verified {
                engine_id: EngineId::concord(),
                version: VERSION.to_owned(),
            },
        })
    }
}

fn unsupported_target() -> PortError {
    PortError::unsupported(
        Capability::CoreLifecycle,
        "no official Concord executable is locked for this target",
    )
}

#[async_trait]
impl CoreBinarySelectionPort for ConcordBinary {
    fn engine_id(&self) -> EngineId {
        EngineId::concord()
    }

    async fn select(
        &self,
        request: CoreBinarySelectionRequest,
    ) -> Result<CoreBinarySelection, PortError> {
        if request.engine_id != self.engine_id()
            || request.policy != CoreBinarySelectionPolicy::ManagedOnly
        {
            return Err(PortError::unsupported(
                Capability::CoreLifecycle,
                "Concord requires its own managed binary, never a bundled fallback",
            ));
        }
        self.resolve().await
    }
}

impl EngineVersionBackendFactory for ConcordBinary {
    fn version_port(&self, _engine_id: &EngineId) -> Result<Arc<dyn VersionPort>, PortError> {
        Err(PortError::unsupported(
            Capability::CoreVersionInstall,
            "Concord does not support in-app installation or updates",
        ))
    }

    fn binary_selection_port(
        &self,
        engine_id: &EngineId,
    ) -> Result<Arc<dyn CoreBinarySelectionPort>, PortError> {
        if engine_id != &self.engine_id() {
            return Err(PortError::unsupported(
                Capability::CoreLifecycle,
                "Concord cannot select an executable for a different engine",
            ));
        }
        Ok(Arc::new(self.clone()))
    }
}
