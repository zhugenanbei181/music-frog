//! test-intent: behavior
use super::capability::ConcordCapabilities;
use super::*;
use concord_driver::{PROFILE_FORMAT, VERSION};
use infiltrator_contract::core_capabilities::{
    CapabilityMaturity, CoreCapabilityKey, CoreCapabilityStatus, CoreLifecycleOperation,
    CoreOperation, EngineBinaryTarget, OutboundOperation,
};
use infiltrator_ports::core_binary_selection::{
    BundledBinarySource, CoreBinarySelectionPolicy, CoreBinarySelectionPort,
    CoreBinarySelectionRequest,
};
use infiltrator_ports::core_capability_provider::CoreCapabilityProvider;
use infiltrator_test_support::memory_credential_store::MemoryCredentialStore;
use lurker_core_contract::identity::CoreVersion;
use lurker_core_contract::profile_document_identity::ProfileId;
use std::fs;

#[tokio::test]
async fn stored_document_has_a_distinct_engine_and_format_and_retains_raw_bytes() {
    let root = tempfile::tempdir().unwrap();
    let store = profile_store(root.path().to_owned(), MemoryCredentialStore::new()).unwrap();
    let content = "# preserve comments\nmode: rule\nrules: [MATCH]\n";
    store.save_inactive_profile("local", content).await.unwrap();
    let workspace = store
        .load_workspace(&ProfileId::new("local").unwrap())
        .await
        .unwrap();
    let identity = &workspace.document.identity;
    assert_eq!(identity.engine_id, EngineId::concord());
    assert_eq!(identity.format_id.as_str(), PROFILE_FORMAT);
    assert_eq!(workspace.document.raw_bytes, content.as_bytes());
    assert_eq!(store.config_dir(), root.path().join("engines/concord"));
}

#[tokio::test]
async fn managed_only_rejects_other_engines_bundles_and_a_tampered_asset() {
    let root = tempfile::tempdir().unwrap();
    let binary = ConcordBinary::new(root.path().to_owned());
    for request in [
        CoreBinarySelectionRequest {
            engine_id: EngineId::sing_box(),
            policy: CoreBinarySelectionPolicy::ManagedOnly,
        },
        CoreBinarySelectionRequest {
            engine_id: EngineId::concord(),
            policy: CoreBinarySelectionPolicy::PreferBundled(BundledBinarySource {
                candidates: Vec::new(),
                data_directory: root.path().to_owned(),
            }),
        },
    ] {
        assert!(matches!(
            binary.select(request).await,
            Err(PortError::Unsupported { .. })
        ));
    }
    assert!(binary.resolve().await.is_err());
    if let Ok(asset) = binary.path() {
        fs::create_dir_all(asset.parent().unwrap()).unwrap();
        fs::write(&asset, b"not concord").unwrap();
        assert!(
            binary
                .resolve()
                .await
                .unwrap_err()
                .to_string()
                .contains("SHA-256")
        );
    }
}

#[test]
fn capability_matrix_requires_correct_engine_target_and_version_and_rejects_probe() {
    let provider = ConcordCapabilities;
    let current = CoreVersion::new(VERSION).unwrap();
    let other = CoreVersion::new("v99.99.99").unwrap();
    assert!(
        provider
            .matrix_for(&EngineId::sing_box(), Some(&current))
            .is_err()
    );
    let resolve = |version: &CoreVersion, operation| {
        let matrix = provider
            .matrix_for(&EngineId::concord(), Some(version))
            .unwrap();
        matrix
            .resolve(CoreCapabilityKey::new(matrix.scope.clone(), operation))
            .status
    };
    let start = CoreOperation::Lifecycle(CoreLifecycleOperation::Start);
    if EngineBinaryTarget::current()
        .target_triple()
        .and_then(concord_driver::official_asset)
        .is_some()
    {
        assert!(matches!(
            resolve(&current, start),
            CoreCapabilityStatus::Available {
                maturity: CapabilityMaturity::Experimental,
                ..
            }
        ));
        assert!(matches!(
            resolve(&other, start),
            CoreCapabilityStatus::VersionUnavailable { .. }
        ));
    } else {
        assert!(matches!(
            resolve(&current, start),
            CoreCapabilityStatus::HostUnavailable { .. }
        ));
    }
    assert!(!matches!(
        resolve(&current, CoreOperation::Outbound(OutboundOperation::Probe)),
        CoreCapabilityStatus::Available { .. }
    ));
}
