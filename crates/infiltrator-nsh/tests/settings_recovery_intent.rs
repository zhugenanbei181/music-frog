//! test-intent: behavior
//! Use the mounted NSH Settings recovery controls. Only a synthetic owner:
//! no core, no network, no real files.

use infiltrator_contract::capability::{Availability, CapabilityStatus};
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::network_roaming::{NetworkRoamingSnapshot, NetworkRoamingStatus};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::system_proxy::{
    SystemProxyObservation, SystemProxyRecoverySnapshot, SystemProxyRecoveryStatus,
};
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::capability::Capability;
use lurker_core_contract::error::Failure;
use lurker_core_ports::error::PortError;
use nsh_core::prelude::{Size, px};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const RECOVER: &str = "id:settings-system-proxy-recover";
const ROAMING_REFRESH: &str = "id:settings-network-roaming-refresh";
const ROAMING_REPAIR: &str = "id:settings-network-roaming-repair";

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<CommandIntent>>,
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the surface must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        _scope: Option<lurker_core_contract::identity::CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push(intent);
        Ok(CommandResult::Completed {
            request_id: RequestId(1),
        })
    }
}

fn fixture(recovery: SystemProxyRecoveryStatus, roaming: NetworkRoamingStatus) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic recovery owner"),
    );
    snapshot.capabilities.entries.push(CapabilityStatus {
        capability: Capability::NetworkRoaming,
        availability: Availability::Supported,
    });
    snapshot.capabilities.entries.push(CapabilityStatus {
        capability: Capability::SystemProxy,
        availability: Availability::Supported,
    });
    snapshot.system_proxy_recovery = SystemProxyRecoverySnapshot {
        status: recovery,
        revision: 3,
    };
    snapshot.network_roaming = NetworkRoamingSnapshot {
        status: roaming,
        revision: 4,
        ..NetworkRoamingSnapshot::default()
    };
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
    })
}

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
    config.viewport = Size {
        width: px(1180.),
        height: px(1200.),
    };
    Headless::start(config).unwrap()
}

#[test]
fn the_recovery_controls_submit_the_shared_owner_commands() {
    let owner = fixture(
        SystemProxyRecoveryStatus::Failed {
            failure: lurker_core_contract::error::Failure::new(
                lurker_core_contract::error::ErrorCode::Network,
                "proxy restore failed",
                true,
            ),
        },
        NetworkRoamingStatus::Degraded {
            reason: "gateway changed".to_owned(),
        },
    );
    let mut app = start(owner.clone());
    app.wait_for("id:shell-side-settings").unwrap();
    app.press("id:shell-side-settings").unwrap();
    app.wait_for(RECOVER).unwrap();
    app.press(RECOVER).unwrap();
    app.wait_until("the owner received the proxy recovery", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap()[0],
        CommandIntent::RecoverSystemProxy
    );

    app.press(ROAMING_REFRESH).unwrap();
    app.wait_until("the owner received the roaming refresh", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 2
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap()[1],
        CommandIntent::RefreshNetworkRoaming
    );

    app.press(ROAMING_REPAIR).unwrap();
    app.wait_until("the owner received the route repair", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 3
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap()[2],
        CommandIntent::RepairNetworkRoutes
    );
}

#[test]
fn a_healthy_owner_offers_no_proxy_recovery_retry() {
    let owner = fixture(
        SystemProxyRecoveryStatus::Restored {
            previous: SystemProxyObservation {
                enabled: false,
                endpoint: None,
                bypass: None,
            },
            restored: SystemProxyObservation {
                enabled: false,
                endpoint: None,
                bypass: None,
            },
        },
        NetworkRoamingStatus::Stable,
    );
    let mut app = start(owner.clone());
    app.wait_for("id:shell-side-settings").unwrap();
    app.press("id:shell-side-settings").unwrap();
    app.wait_for(RECOVER).unwrap();
    assert!(app.press(RECOVER).is_err());
    assert!(owner.submitted.lock().unwrap().is_empty());
}
