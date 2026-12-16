//! Concord's neutral driver has no dependency on product contracts. The
//! composition root validates its typed declaration against the asset lock.

use concord_driver::{VERSION, official_asset};
use infiltrator_contract::adapter_operation_declaration::{
    AdapterOperationDeclarationFile, OperationEvidenceLock, ValidatedAdapterOperationDeclarations,
};
use infiltrator_contract::core_capabilities::{
    AdapterCapabilityDecision, AdapterRevision, CoreCapabilityEntry, CoreCapabilityMatrix,
    CoreCapabilityScope, CoreOperation, EngineBinaryTarget, EngineCapabilityDecision,
    HostCapabilityDecision, OutboundOperation, ProxyControlOperation,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_ports::core_capability_provider::{
    CoreCapabilityProvider, CoreCapabilityProviderError,
};
use lurker_core_contract::identity::{CoreVersion, EngineId};
use std::sync::OnceLock;

const REVISION: AdapterRevision = AdapterRevision::new(1);
const DECLARATION: &str =
    include_str!("../../../concord-driver/adapter-operation-declarations.json");
const ASSETS: &str = include_str!("../../../../packaging/concord-evidence-assets.json");
const CONTROLS: [CoreOperation; 4] = [
    CoreOperation::Outbound(OutboundOperation::List),
    CoreOperation::Outbound(OutboundOperation::Select),
    CoreOperation::ProxyControl(ProxyControlOperation::GetRoutingIntent),
    CoreOperation::ProxyControl(ProxyControlOperation::SetRoutingIntent),
];

fn declarations() -> Result<&'static ValidatedAdapterOperationDeclarations, String> {
    static VALIDATED: OnceLock<Result<ValidatedAdapterOperationDeclarations, String>> =
        OnceLock::new();
    VALIDATED
        .get_or_init(|| {
            let declaration: AdapterOperationDeclarationFile = serde_json::from_str(DECLARATION)
                .map_err(|error| format!("Concord declaration: {error}"))?;
            let evidence = OperationEvidenceLock::from_manifest_json(ASSETS, EngineId::CONCORD)?;
            ValidatedAdapterOperationDeclarations::validate(
                declaration,
                EngineId::CONCORD,
                &evidence,
            )
            .map_err(|error| error.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

// The driver exposes its controls as one bundle. Never bind an unverified
// operation merely because a different target supports the same protocol.
pub(super) fn controller_available(
    target: EngineBinaryTarget,
    version: &CoreVersion,
) -> Result<bool, String> {
    let records = declarations()?;
    Ok(version.raw() == VERSION
        && CONTROLS.into_iter().all(|operation| {
            records.has_verified_support_for_scope(operation, version, target, REVISION)
        }))
}

/// Capabilities for the desktop Concord owner, evaluated on the compiled target.
pub struct ConcordCapabilities;

impl CoreCapabilityProvider for ConcordCapabilities {
    fn matrix_for(
        &self,
        engine_id: &EngineId,
        core_version: Option<&CoreVersion>,
    ) -> Result<CoreCapabilityMatrix, CoreCapabilityProviderError> {
        if engine_id != &EngineId::concord() {
            return Err(CoreCapabilityProviderError::EngineUnavailable {
                engine_id: engine_id.clone(),
                reason: "Concord cannot authorize another engine".to_owned(),
            });
        }
        let records = declarations()
            .map_err(|reason| CoreCapabilityProviderError::MatrixUnavailable { reason })?;
        let scope = CoreCapabilityScope::new(
            engine_id.clone(),
            core_version.cloned(),
            HostKind::Desktop,
            REVISION,
        );
        let target = scope.binary_target;
        let host = if records.has_registered_target(target, REVISION)
            && target.target_triple().and_then(official_asset).is_some()
        {
            HostCapabilityDecision::Experimental
        } else {
            HostCapabilityDecision::HostUnavailable {
                reason: "no locked Concord binary for this desktop target".to_owned(),
            }
        };
        let entries = CoreOperation::all()
            .iter()
            .copied()
            .map(|operation| {
                let lifecycle = matches!(operation, CoreOperation::Lifecycle(_));
                let engine =
                    if lifecycle && core_version.is_some_and(|version| version.raw() != VERSION) {
                        EngineCapabilityDecision::VersionUnavailable {
                            reason: "Concord version does not match the pinned build".to_owned(),
                        }
                    } else {
                        records.engine_decision_for_scope(operation, core_version, target, REVISION)
                    };
                let adapter = if lifecycle || CONTROLS.contains(&operation) {
                    AdapterCapabilityDecision::Supported
                } else {
                    AdapterCapabilityDecision::AdapterMissing {
                        reason: "operation not connected to Concord".to_owned(),
                    }
                };
                CoreCapabilityEntry::new(operation, engine, host.clone(), adapter)
            })
            .collect();
        CoreCapabilityMatrix::new(scope, entries).map_err(|error| {
            CoreCapabilityProviderError::MatrixUnavailable {
                reason: error.to_string(),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn evidence_only_authorizes_observed_build_and_target_and_matches_driver_digests() {
        let evidence: Value = serde_json::from_str(ASSETS).unwrap();
        let current = CoreVersion::new(VERSION).unwrap();
        let other = CoreVersion::new("v0.1.1").unwrap();
        let assets = evidence["assets"].as_array().unwrap();
        assert_eq!(assets.len(), 6);
        for asset in assets {
            let triple = asset["binary_target"].as_str().unwrap();
            let target = EngineBinaryTarget::from_target_triple(triple).unwrap();
            let (filename, digest) = official_asset(triple).unwrap();
            assert_eq!(asset["version"], VERSION);
            assert_eq!(asset["binary"], filename);
            assert_eq!(asset["binary_sha256"], digest);
            assert_eq!(
                controller_available(target, &current).unwrap(),
                target == EngineBinaryTarget::X86_64UnknownLinuxGnu
            );
            assert!(!controller_available(target, &other).unwrap());
        }
    }
}
