use super::*;
use infiltrator_contract::adapter_operation_declaration::AdapterOperationOwner;
use infiltrator_contract::core_capabilities::{
    CapabilityAccess, CapabilityMaturity, ConnectionOperation, CoreCapabilityKey,
    CoreCapabilityStatus, CoreLifecycleOperation, EngineCapabilityDecision, OutboundOperation,
    ProxyControlOperation, VersionOperation,
};
use lurker_core_contract::identity::CoreVersion;

fn desktop_provider() -> SingBoxCoreCapabilityProvider {
    SingBoxCoreCapabilityProvider::new_for_target(
        HostKind::Desktop,
        EngineBinaryTarget::X86_64UnknownLinuxGnu,
        [
            CoreOperation::Lifecycle(CoreLifecycleOperation::Start),
            CoreOperation::Lifecycle(CoreLifecycleOperation::Stop),
        ],
    )
}

fn locked_version() -> CoreVersion {
    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../../packaging/sing-box-evidence-assets.json"
    ))
    .expect("sing-box evidence lock is valid JSON");
    CoreVersion::new(
        manifest["release"]["version"]
            .as_str()
            .expect("sing-box evidence lock names its release version"),
    )
    .expect("locked sing-box version is valid")
}

#[test]
fn desktop_lifecycle_is_owner_managed_while_uncomposed_outbound_stays_adapter_missing() {
    let provider = desktop_provider();
    let engine = EngineId::sing_box();
    let version = locked_version();
    let matrix = provider
        .matrix_for(&engine, Some(&version))
        .expect("registered sing-box declaration creates a matrix");
    let start_key = CoreCapabilityKey::new(
        matrix.scope.clone(),
        CoreOperation::Lifecycle(CoreLifecycleOperation::Start),
    );
    let start = matrix.resolve(start_key);
    assert!(matches!(
        start.engine,
        Some(EngineCapabilityDecision::OwnerManaged {
            owner: AdapterOperationOwner::CoreLifecycle
        })
    ));
    assert_eq!(
        start.status,
        CoreCapabilityStatus::Available {
            access: CapabilityAccess::Supported,
            maturity: CapabilityMaturity::Stable,
        }
    );

    let outbound_key = CoreCapabilityKey::new(
        matrix.scope.clone(),
        CoreOperation::Outbound(OutboundOperation::List),
    );
    assert!(matches!(
        matrix.resolve(outbound_key).status,
        CoreCapabilityStatus::AdapterMissing { .. }
    ));
    let connection_key = CoreCapabilityKey::new(
        matrix.scope.clone(),
        CoreOperation::Connection(ConnectionOperation::List),
    );
    assert!(matches!(
        matrix.resolve(connection_key).status,
        CoreCapabilityStatus::AdapterMissing { .. }
    ));
}

#[test]
fn sing_box_read_operations_require_the_locked_target_and_version() {
    let engine = EngineId::sing_box();
    let operations = [
        CoreOperation::Outbound(OutboundOperation::List),
        CoreOperation::Outbound(OutboundOperation::Select),
        CoreOperation::Outbound(OutboundOperation::Probe),
        CoreOperation::ProxyControl(ProxyControlOperation::GetRoutingIntent),
        CoreOperation::Connection(ConnectionOperation::List),
        CoreOperation::Connection(ConnectionOperation::Close),
    ];
    let composed_provider = SingBoxCoreCapabilityProvider::new_for_target(
        HostKind::Desktop,
        EngineBinaryTarget::X86_64UnknownLinuxGnu,
        [
            CoreOperation::Lifecycle(CoreLifecycleOperation::Start),
            CoreOperation::Lifecycle(CoreLifecycleOperation::Stop),
            operations[0],
            operations[1],
            operations[2],
            operations[3],
            operations[4],
            operations[5],
        ],
    );
    let version = locked_version();
    let matrix = composed_provider
        .matrix_for(&engine, Some(&version))
        .expect("registered sing-box declaration creates a matrix");
    for operation in operations {
        let resolution = matrix.resolve(CoreCapabilityKey::new(matrix.scope.clone(), operation));
        assert_eq!(
            resolution.status,
            CoreCapabilityStatus::Available {
                access: CapabilityAccess::Supported,
                maturity: CapabilityMaturity::Stable,
            },
            "the locked Linux target must expose {operation:?}"
        );
    }

    let older_version = CoreVersion::new("v1.14.2").expect("valid sing-box version");
    let older_matrix = composed_provider
        .matrix_for(&engine, Some(&older_version))
        .expect("registered sing-box declaration creates a matrix");
    for operation in operations {
        let resolution = older_matrix.resolve(CoreCapabilityKey::new(
            older_matrix.scope.clone(),
            operation,
        ));
        assert!(
            matches!(
                resolution.status,
                CoreCapabilityStatus::VersionUnavailable { .. }
            ),
            "an unproven sing-box version must not inherit the locked evidence for {operation:?}"
        );
    }

    let windows_provider = SingBoxCoreCapabilityProvider::new_for_target(
        HostKind::Desktop,
        EngineBinaryTarget::X86_64PcWindowsMsvc,
        [
            CoreOperation::Lifecycle(CoreLifecycleOperation::Start),
            operations[0],
            operations[1],
            operations[2],
            operations[3],
            operations[4],
            operations[5],
        ],
    );
    let windows_matrix = windows_provider
        .matrix_for(&engine, Some(&version))
        .expect("an unregistered target still produces an honest matrix");
    for operation in operations {
        let resolution = windows_matrix.resolve(CoreCapabilityKey::new(
            windows_matrix.scope.clone(),
            operation,
        ));
        assert!(
            matches!(
                resolution.status,
                CoreCapabilityStatus::HostUnavailable { .. }
            ),
            "an unproven target must not inherit the Linux evidence for {operation:?}"
        );
    }
}

#[test]
fn sing_box_rollback_is_available_only_when_the_product_composes_its_version_owner() {
    let engine = EngineId::sing_box();
    let operations = [
        CoreOperation::Version(VersionOperation::Inspect),
        CoreOperation::Version(VersionOperation::Rollback),
    ];
    let uncomposed_matrix = desktop_provider()
        .matrix_for(&engine, None)
        .expect("registered sing-box declaration creates a matrix");
    for operation in operations {
        let uncomposed = uncomposed_matrix.resolve(CoreCapabilityKey::new(
            uncomposed_matrix.scope.clone(),
            operation,
        ));
        assert!(matches!(
            uncomposed.status,
            CoreCapabilityStatus::AdapterMissing { .. }
        ));
    }

    let composed_provider = SingBoxCoreCapabilityProvider::new_for_target(
        HostKind::Desktop,
        EngineBinaryTarget::X86_64UnknownLinuxGnu,
        [
            CoreOperation::Lifecycle(CoreLifecycleOperation::Start),
            CoreOperation::Lifecycle(CoreLifecycleOperation::Stop),
            operations[0],
            operations[1],
        ],
    );
    let matrix = composed_provider
        .matrix_for(&engine, None)
        .expect("registered sing-box declaration creates a matrix");
    for operation in operations {
        let version = matrix.resolve(CoreCapabilityKey::new(matrix.scope.clone(), operation));
        assert!(matches!(
            version.engine,
            Some(EngineCapabilityDecision::OwnerManaged {
                owner: AdapterOperationOwner::VersionManagement
            })
        ));
        assert_eq!(
            version.status,
            CoreCapabilityStatus::Available {
                access: CapabilityAccess::Supported,
                maturity: CapabilityMaturity::Stable,
            }
        );
    }
}

#[test]
fn sing_box_capability_provider_rejects_foreign_engine_and_unregistered_target() {
    let provider = desktop_provider();
    let mihomo = EngineId::new("mihomo").expect("valid engine ID");
    assert!(matches!(
        provider.matrix_for(&mihomo, None),
        Err(CoreCapabilityProviderError::EngineUnavailable { .. })
    ));

    let unsupported_target = SingBoxCoreCapabilityProvider::new_for_target(
        HostKind::Desktop,
        EngineBinaryTarget::X86_64PcWindowsMsvc,
        [CoreOperation::Lifecycle(CoreLifecycleOperation::Start)],
    );
    let matrix = unsupported_target
        .matrix_for(&EngineId::sing_box(), None)
        .expect("unsupported target still produces an honest matrix");
    let key = CoreCapabilityKey::new(
        matrix.scope.clone(),
        CoreOperation::Lifecycle(CoreLifecycleOperation::Start),
    );
    assert!(matches!(
        matrix.resolve(key).status,
        CoreCapabilityStatus::HostUnavailable { .. }
    ));
}
