use super::*;
use async_trait::async_trait;
use infiltrator_application::command_application::CommandApplication;
use infiltrator_application::core_application::CoreApplication;
use infiltrator_application::geo_observation_application::GeoObservationApplication;
use infiltrator_application::ip_quality_application::IpQualityApplication;
use infiltrator_application::public_ip_probe_application::PublicIpProbeApplication;
use infiltrator_application::traffic_history_application::TrafficHistoryApplication;
use infiltrator_contract::capability::{Availability, CapabilitySnapshot, CapabilityStatus};
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::geo_observation::{
    GeoObservationLocation, GeoObservationNode, GeoObservationNodeKind, GeoObservationPoint,
    GeoObservationPrecision, GeoObservationReadback, GeoObservationSnapshot, GeoObservationSource,
    GeoObservationUnknown,
};
use infiltrator_contract::ip_quality::IpQualityStatus;
use infiltrator_contract::public_ip::{PublicIpProbeSnapshot, PublicIpProbeStatus};
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_ports::application_runtime::{
    ApplicationFuture, ApplicationRuntime, ApplicationSleep,
};
use infiltrator_ports::capability_provider::CapabilityProvider;
use infiltrator_ports::geo_observation::GeoObservationPort;
use infiltrator_ports::surface::SurfaceReader;
use lurker_core_contract::capability::Capability;
use lurker_core_contract::core_process::CoreProcessStartContext;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_ports::core_process::{CoreProcess, CoreReadiness};
use lurker_core_ports::error::PortError;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::runtime::Builder;
use tokio::time::sleep;

struct PublicIpTestRuntime;

impl ApplicationRuntime for PublicIpTestRuntime {
    fn block_on(&self, future: ApplicationFuture) {
        Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(future);
    }

    fn sleep(&self, duration: Duration) -> ApplicationSleep<'_> {
        Box::pin(sleep(duration))
    }
}

struct ScopedProcess;

struct SupportedCapabilities;

impl CapabilityProvider for SupportedCapabilities {
    fn host_kind(&self) -> HostKind {
        HostKind::Desktop
    }

    fn capabilities(&self) -> CapabilitySnapshot {
        CapabilitySnapshot::new(
            HostKind::Desktop,
            1,
            vec![CapabilityStatus {
                capability: Capability::Speedtest,
                availability: Availability::Supported,
            }],
        )
    }
}

#[async_trait]
impl CoreProcess for ScopedProcess {
    fn core_identity(&self) -> Option<CoreIdentity> {
        Some(CoreIdentity::new(
            EngineId::new("mihomo").expect("test engine ID"),
            CoreInstanceId::new("public-ip-readback").expect("test instance ID"),
            None,
        ))
    }

    async fn start(&self, _context: CoreProcessStartContext) -> Result<(), PortError> {
        Ok(())
    }

    async fn stop(&self) -> Result<(), PortError> {
        Ok(())
    }

    async fn status(&self) -> Result<CoreLifecycle, PortError> {
        Ok(CoreLifecycle::Ready)
    }

    fn controller_endpoint(&self) -> Option<String> {
        None
    }
}

struct ReadyReadiness;

#[async_trait]
impl CoreReadiness for ReadyReadiness {
    async fn probe(&self) -> Result<String, PortError> {
        Ok("ready".to_owned())
    }
}

#[tokio::test]
async fn surface_reader_publishes_the_public_ip_probe_owner_readback() {
    let core = Arc::new(CoreApplication::new(
        Arc::new(ScopedProcess),
        Arc::new(ReadyReadiness),
        Arc::new(PublicIpTestRuntime),
    ));
    let owner = PublicIpProbeApplication::unconfigured();
    core.install_public_ip_probe_application(owner.clone())
        .expect("install public IP probe owner");
    install_lifecycle_capabilities(&core);
    core.install_command_handler(Arc::new(
        CommandApplication::new()
            .with_host_capabilities(Arc::new(SupportedCapabilities))
            .with_public_ip_probe(owner.clone()),
    ));
    let reader =
        ProductSurfaceReader::new(core.clone(), SurfaceKind::BevyDesktop, HostKind::Desktop)
            .with_public_ip_probe(owner.clone());

    let before = reader.read().await.expect("initial surface read");
    assert_eq!(before.public_ip.status, PublicIpProbeStatus::Unknown);

    test_execute_result_at_current_scope(&core, CommandIntent::RefreshPublicIpProbe)
        .await
        .into_unit()
        .expect("typed refresh through Core command route");

    let after = reader.read().await.expect("terminal surface read");
    assert_eq!(after.public_ip.status, PublicIpProbeStatus::Failed);
    assert_eq!(after.public_ip, owner.snapshot());
    assert_ne!(after.public_ip, PublicIpProbeSnapshot::default());
}

#[tokio::test]
async fn surface_reader_publishes_the_traffic_history_and_ip_quality_owners() {
    let core = Arc::new(CoreApplication::new(
        Arc::new(ScopedProcess),
        Arc::new(ReadyReadiness),
        Arc::new(PublicIpTestRuntime),
    ));
    install_lifecycle_capabilities(&core);

    let traffic_history = TrafficHistoryApplication::new();
    let now_ms = i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after epoch")
            .as_millis(),
    )
    .expect("epoch millis fit in i64");
    traffic_history.record_rates_at_epoch_ms(10.0, 20.0, Duration::from_secs(1), now_ms);

    let ip_quality = IpQualityApplication::new(None);
    let reader = ProductSurfaceReader::new(core, SurfaceKind::BevyDesktop, HostKind::Desktop)
        .with_traffic_history(traffic_history)
        .with_ip_quality(ip_quality);
    let snapshot = reader.read().await.expect("surface read");

    assert_eq!(snapshot.traffic_history.today_upload_bytes, 10);
    assert_eq!(snapshot.traffic_history.today_download_bytes, 20);
    assert!(snapshot.traffic_history.today_has_data);
    assert_eq!(snapshot.ip_quality.status, IpQualityStatus::Unknown);
    assert!(
        snapshot
            .ip_quality
            .failure
            .as_deref()
            .is_some_and(|reason| reason.contains("core is not running")),
        "the IP quality owner projection must run even while the core is idle"
    );
}

struct ConfiguredGeoPort;

#[async_trait]
impl GeoObservationPort for ConfiguredGeoPort {
    async fn observe(&self, scope: &CoreScope) -> Result<GeoObservationSnapshot, PortError> {
        Ok(GeoObservationSnapshot {
            scope: scope.clone(),
            revision: 1,
            nodes: vec![GeoObservationNode {
                id: "hk".to_owned(),
                label: "Hong Kong".to_owned(),
                kind: GeoObservationNodeKind::Exit,
                location: GeoObservationLocation::Known {
                    point: GeoObservationPoint::new(
                        22.3193,
                        114.1694,
                        GeoObservationSource::Configured,
                        GeoObservationPrecision::City,
                    )
                    .expect("city point"),
                },
            }],
            links: Vec::new(),
        })
    }
}

#[tokio::test]
async fn surface_reader_publishes_the_geo_observation_owner_readback() {
    let core = Arc::new(CoreApplication::new(
        Arc::new(ScopedProcess),
        Arc::new(ReadyReadiness),
        Arc::new(PublicIpTestRuntime),
    ));
    install_lifecycle_capabilities(&core);
    let owner = GeoObservationApplication::new(Arc::new(ConfiguredGeoPort));
    core.install_geo_observation_application(owner.clone())
        .expect("install geo observation owner");

    let reader = ProductSurfaceReader::new(core, SurfaceKind::BevyDesktop, HostKind::Desktop)
        .with_geo_observation(owner);
    let snapshot = reader.read().await.expect("surface read");

    let GeoObservationReadback::Observed { snapshot: observed } = &snapshot.geo_observation else {
        panic!(
            "expected an observed geo readback, got {:?}",
            snapshot.geo_observation
        );
    };
    assert_eq!(observed.revision, 1);
    assert_eq!(observed.plottable_count(), 1);
    assert_eq!(observed.nodes[0].label, "Hong Kong");
}

#[tokio::test]
async fn a_surface_without_a_geo_owner_reports_typed_unsupported() {
    let core = Arc::new(CoreApplication::new(
        Arc::new(ScopedProcess),
        Arc::new(ReadyReadiness),
        Arc::new(PublicIpTestRuntime),
    ));
    install_lifecycle_capabilities(&core);

    let reader = ProductSurfaceReader::new(core, SurfaceKind::BevyDesktop, HostKind::Desktop);
    let snapshot = reader.read().await.expect("surface read");

    assert!(matches!(
        snapshot.geo_observation,
        GeoObservationReadback::Unsupported { .. }
    ));
    assert!(!matches!(
        snapshot.geo_observation,
        GeoObservationReadback::Unobserved {
            reason: GeoObservationUnknown::NotObserved
        }
    ));
}
