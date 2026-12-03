//! Iced adapter tests for the shared surface revision/status boundary.
//! test-intent: behavior

use crate::state::AppState;
use crate::surface::{SurfaceBridge, SurfaceModel};
use crate::types::message::bus::Message;
use crate::types::runtime::RuntimeStatus;
use async_trait::async_trait;
use infiltrator_application::surface_application::SurfacePump;
use infiltrator_contract::controller::{ControllerAuthSnapshot, ControllerAuthStatus};
use infiltrator_contract::offline_startup::{
    LocalAssetStatus, OfflineStartupSnapshot, OfflineStartupState,
};
use infiltrator_contract::reconnect_mask::ReconnectMaskSnapshot;
use infiltrator_contract::resources::{
    CORE_MEMORY_SOFT_LIMIT_BYTES, CoreGcStatus, CoreResourceSnapshot, ResourceAvailability,
};
use infiltrator_contract::service_mode::{
    ServiceModePlatform, ServiceModeSnapshot, ServiceModeState,
};
use infiltrator_contract::snapshot::{CoreWatchdogSnapshot, CoreWatchdogState};
use infiltrator_contract::subscription_quota::SubscriptionQuotaSnapshot;
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::{PageId, SurfaceSnapshot};
use infiltrator_contract::traffic_topology::TrafficTopologySnapshot;
use infiltrator_contract::version::{
    CoreArtifactVerification, CoreChannelSnapshot, CoreChannelStatus, CoreRelease,
    CoreRollbackSnapshot, CoreVersionSnapshot, EngineReleaseChannel, ReleaseChannelId,
};
use infiltrator_ports::application_runtime::{
    ApplicationFuture, ApplicationRuntime, ApplicationSleep,
};
use infiltrator_ports::surface::SurfaceReader;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{
    CoreGeneration, CoreIdentity, CoreInstanceId, CoreScope, EngineId,
};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageStatus;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use std::sync::Arc;
use std::thread::yield_now;
use std::time::{Duration, Instant};
use tokio::runtime::{Builder, Runtime};
use tokio::time::sleep;

fn snapshot(revision: u64) -> SurfaceSnapshot {
    let mut value = SurfaceSnapshot::unavailable(
        SurfaceKind::IcedDesktop,
        HostKind::Desktop,
        Failure::new(ErrorCode::NotReady, "not ready", true),
    );
    value.revision = revision;
    value.core.revision = revision;
    value
}

fn session_snapshot(revision: u64, generation: u64, token: u128) -> SurfaceSnapshot {
    let mut value = snapshot(revision);
    value.generation = generation;
    value.core.generation = generation;
    value.core.session_token = Some(SessionToken::new(token));
    value
}

#[test]
fn stale_surface_events_are_rejected() {
    let mut model = SurfaceModel::default();
    assert!(model.apply(snapshot(2)));
    assert!(!model.apply(snapshot(1)));
    assert_eq!(model.revision(), 2);
    assert!(matches!(
        model.page_status(PageId::Overview),
        Some(PageStatus::Unavailable { .. })
    ));
}

#[test]
fn stale_session_snapshot_is_rejected_even_with_a_larger_revision() {
    let mut model = SurfaceModel::default();
    assert!(model.apply(session_snapshot(2, 4, 40)));
    assert!(!model.apply(session_snapshot(3, 4, 39)));
    assert_eq!(model.revision(), 2);
    assert_eq!(
        model
            .latest()
            .and_then(|snapshot| snapshot.core.session_token)
            .map(|token| token.value()),
        Some(40)
    );
    assert!(model.apply(session_snapshot(1, 5, 50)));
    assert_eq!(model.revision(), 1);
}

#[test]
fn hot_reload_snapshot_keeps_the_session_identity_and_generation() {
    let mut model = SurfaceModel::default();
    assert!(model.apply(session_snapshot(2, 4, 40)));
    assert!(model.apply(session_snapshot(3, 4, 40)));
    let latest = model.latest().expect("hot reload snapshot");
    assert_eq!(latest.revision, 3);
    assert_eq!(latest.generation, 4);
    assert_eq!(
        latest.core.session_token.map(|token| token.value()),
        Some(40)
    );
}

#[test]
fn shared_topology_snapshot_reaches_the_iced_runtime_projection() {
    let (mut state, _) = AppState::new();
    let mut value = snapshot(6);
    value.traffic_topology = TrafficTopologySnapshot::demo_fixture();
    value.traffic_topology.revision = 6;

    assert!(state.apply_shared_surface_snapshot(value));
    assert_eq!(state.runtime.traffic_topology.active_connections, 12);
    assert_eq!(state.runtime.traffic_topology.nodes.len(), 5);
    assert_eq!(state.runtime.traffic_topology.links.len(), 4);
    assert!(state.runtime.traffic_topology.is_flowing());
}

#[test]
fn shared_subscription_quota_reaches_the_iced_runtime_projection() {
    let (mut state, _) = AppState::new();
    let mut value = snapshot(7);
    value.subscription_quota = SubscriptionQuotaSnapshot::demo_fixture();
    value.subscription_quota.revision = 7;

    assert!(state.apply_shared_surface_snapshot(value));
    assert_eq!(
        state.runtime.subscription_quota.profile_name.as_deref(),
        Some("主力高速订阅")
    );
    assert_eq!(state.runtime.subscription_quota.usage_percent, Some(24.9));
    assert!(state.runtime.subscription_quota.reset_days.is_none());
}

#[test]
fn shared_watchdog_snapshot_updates_the_iced_diagnostics_projection() {
    let (mut state, _) = AppState::new();
    let mut snapshot = snapshot(4);
    snapshot.core.session_token = Some(SessionToken::new(42));
    snapshot.core.watchdog = CoreWatchdogSnapshot {
        state: CoreWatchdogState::Waiting {
            attempt: 2,
            retry_in_ms: 200,
        },
        session_token: snapshot.core.session_token,
        consecutive_failures: 2,
        last_error: Some(Failure::new(ErrorCode::Internal, "core exited", true)),
    };

    assert!(state.apply_shared_surface_snapshot(snapshot));
    assert_eq!(
        state.diag.crash_watchdog.shared.state,
        CoreWatchdogState::Waiting {
            attempt: 2,
            retry_in_ms: 200,
        }
    );
    assert_eq!(state.diag.crash_watchdog.shared.consecutive_failures, 2);
    assert_eq!(
        state.diag.crash_watchdog.last_crash_summary.as_deref(),
        Some("core exited")
    );
}

#[test]
fn offline_startup_snapshot_updates_the_iced_runtime_projection() {
    let (mut state, _) = AppState::new();
    let mut snapshot = snapshot(5);
    snapshot.offline_startup = OfflineStartupSnapshot::ready(LocalAssetStatus::Missing);

    assert!(state.apply_shared_surface_snapshot(snapshot));
    assert!(state.runtime.offline_startup.is_offline_startable());
    assert_eq!(
        state.runtime.offline_startup.state,
        OfflineStartupState::Degraded
    );
}

#[test]
fn shared_core_lifecycle_snapshot_drives_iced_status_for_every_phase() {
    let (mut state, _) = AppState::new();
    let phases = [
        (CoreLifecycle::Starting, "starting"),
        (CoreLifecycle::Ready, "running"),
        (CoreLifecycle::Running, "running"),
        (CoreLifecycle::Stopping, "starting"),
        (CoreLifecycle::Stopped, "stopped"),
        (CoreLifecycle::Failed, "failed"),
    ];

    for (revision, (lifecycle, expected)) in phases.into_iter().enumerate() {
        let mut snapshot = snapshot((revision + 1) as u64);
        snapshot.core.lifecycle = lifecycle.clone();
        if expected == "failed" {
            snapshot.core.failure = Some(Failure::new(
                ErrorCode::Internal,
                "shared lifecycle failure",
                true,
            ));
        }
        assert!(state.apply_shared_surface_snapshot(snapshot));
        assert_eq!(state.runtime.core_lifecycle.lifecycle, lifecycle);
        assert_eq!(state.runtime.core_lifecycle.revision, (revision + 1) as u64);
        match expected {
            "starting" => assert!(matches!(state.runtime.status, RuntimeStatus::Starting)),
            "running" => assert!(matches!(state.runtime.status, RuntimeStatus::Running)),
            "stopped" => assert!(matches!(state.runtime.status, RuntimeStatus::Stopped)),
            "failed" => assert!(matches!(state.runtime.status, RuntimeStatus::Error(_))),
            _ => unreachable!(),
        }
    }
}

#[test]
fn shared_core_channel_probe_updates_the_iced_kernel_projection() {
    let (mut state, _) = AppState::new();
    let mut snapshot = snapshot(5);
    snapshot.controller_auth = ControllerAuthSnapshot {
        status: ControllerAuthStatus::Secured,
    };
    snapshot.service_mode = ServiceModeSnapshot {
        platform: ServiceModePlatform::LinuxPolkit,
        state: ServiceModeState::Ready,
    };
    let scope = CoreScope {
        identity: CoreIdentity::new(
            EngineId::new("mihomo").unwrap(),
            CoreInstanceId::new("surface-test").unwrap(),
            None,
        ),
        generation: CoreGeneration::new(5),
        session_token: None,
    };
    snapshot.core.identity = Some(scope.identity.clone());
    snapshot.generation = 5;
    snapshot.core.generation = 5;
    snapshot.resources = CoreResourceSnapshot::Observed {
        scope: Box::new(scope),
        memory: ResourceAvailability::Available(512 * 1024 * 1024 + 1),
        cpu_percent: ResourceAvailability::Available(12.5),
        memory_soft_limit_bytes: CORE_MEMORY_SOFT_LIMIT_BYTES,
        gc: Box::new(CoreGcStatus::Collected {
            before_bytes: 512 * 1024 * 1024 + 1,
            after_bytes: 400 * 1024 * 1024,
        }),
    };
    snapshot.versions = CoreVersionSnapshot {
        engine_id: EngineId::new("mihomo").unwrap(),
        revision: 1,
        channels: vec![CoreChannelSnapshot {
            engine_id: EngineId::new("mihomo").unwrap(),
            channel: EngineReleaseChannel::new(
                EngineId::new("mihomo").unwrap(),
                ReleaseChannelId::new("meta-core").unwrap(),
            ),
            status: CoreChannelStatus::Ready {
                release: CoreRelease {
                    engine_id: EngineId::new("mihomo").unwrap(),
                    version: "v1.19.30".to_owned(),
                    release_date: "2026-08-16".to_owned(),
                },
            },
        }],
        channel_failure: None,
        verification: CoreArtifactVerification::Verified {
            engine_id: EngineId::new("mihomo").unwrap(),
            version: "v1.19.30".to_owned(),
        },
        rollback: CoreRollbackSnapshot {
            engine_id: EngineId::new("mihomo").unwrap(),
            current: Some("v1.19.30".to_owned()),
            target: Some("v1.19.29".to_owned()),
            history: vec!["v1.19.29".to_owned()],
        },
    };

    assert!(state.apply_shared_surface_snapshot(snapshot));
    assert_eq!(state.runtime.core_versions.revision, 1);
    assert_eq!(
        state.runtime.core_versions.channels[0].channel,
        EngineReleaseChannel::new(
            EngineId::new("mihomo").unwrap(),
            ReleaseChannelId::new("meta-core").unwrap(),
        )
    );
    assert_eq!(
        state.runtime.core_integrity,
        CoreArtifactVerification::Verified {
            engine_id: EngineId::new("mihomo").unwrap(),
            version: "v1.19.30".to_owned(),
        }
    );
    assert_eq!(
        state.runtime.core_versions.rollback.target.as_deref(),
        Some("v1.19.29")
    );
    assert_eq!(
        state.runtime.controller_auth.status,
        ControllerAuthStatus::Secured
    );
    assert_eq!(state.runtime.service_mode.state, ServiceModeState::Ready);
    assert!(matches!(
        &state.runtime.core_resources,
        CoreResourceSnapshot::Observed {
            cpu_percent: ResourceAvailability::Available(cpu),
            ..
        } if *cpu == 12.5
    ));
}

struct TokioRuntime(Runtime);

impl ApplicationRuntime for TokioRuntime {
    fn block_on(&self, future: ApplicationFuture) {
        self.0.block_on(future);
    }

    fn sleep(&self, duration: Duration) -> ApplicationSleep<'_> {
        Box::pin(sleep(duration))
    }
}

struct StaticReader;

#[async_trait]
impl SurfaceReader for StaticReader {
    async fn read(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(snapshot(7))
    }
}

#[test]
fn surface_bridge_translates_the_application_snapshot_to_an_iced_message() {
    let runtime = Arc::new(TokioRuntime(
        Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime"),
    ));
    let initial = snapshot(1);
    let pump = SurfacePump::spawn(Arc::new(StaticReader), Duration::ZERO, runtime, initial);
    let bridge = SurfaceBridge::from_pump(pump);
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let messages = bridge.drain_messages();
        if let Some(message) = messages.into_iter().next() {
            match message {
                Message::SurfaceSnapshotUpdated(snapshot) => {
                    assert_eq!(snapshot.revision, 7);
                    assert_eq!(snapshot.surface, SurfaceKind::IcedDesktop);
                }
                other => panic!("unexpected message: {other:?}"),
            }
            break;
        }
        assert!(Instant::now() < deadline, "bridge did not deliver");
        yield_now();
    }
}

#[test]
fn shared_reconnect_mask_reaches_the_iced_runtime_projection() {
    let (mut state, _) = AppState::new();
    assert!(!state.runtime.reconnect_mask.is_active());

    let mut value = snapshot(8);
    value.reconnect_mask =
        ReconnectMaskSnapshot::reconnecting(2, 4_000, "看门狗重连中，保留上一帧快照");
    assert!(state.apply_shared_surface_snapshot(value));
    assert!(state.runtime.reconnect_mask.is_active());
    assert_eq!(
        state.runtime.reconnect_mask.attempt,
        Some(2),
        "the watchdog attempt count must surface for the overview banner"
    );
    assert_eq!(state.runtime.reconnect_mask.retry_in_ms, Some(4_000));

    // A newer normal snapshot clears the degradation state.
    let mut cleared = snapshot(9);
    cleared.reconnect_mask = ReconnectMaskSnapshot::normal();
    assert!(state.apply_shared_surface_snapshot(cleared));
    assert!(!state.runtime.reconnect_mask.is_active());
}
