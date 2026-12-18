//! test-intent: behavior
//! Use the mounted NSH Overview egress controls. Only a synthetic owner:
//! no core, no network, no real files.

use infiltrator_contract::capability::{Availability, CapabilityStatus};
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::ip_quality::IpQualityStatus;
use infiltrator_contract::public_ip::PublicIpProbeStatus;
use infiltrator_contract::snapshot::CoreSessionObservation;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::capability::Capability;
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_ports::error::PortError;
use nsh_core::prelude::{Size, px};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const PROBE: &str = "id:overview-hero-ip-probe";
const QUALITY: &str = "id:overview-hero-ip-quality-refresh";

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the Overview must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push((scope, intent));
        Ok(CommandResult::Completed {
            request_id: RequestId(1),
        })
    }
}

fn fixture(speedtest: bool) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic Overview probe owner"),
    );
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("overview-probe-fixture").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 3;
    snapshot.core.failure = None;
    // The observed uptime is the marker that the owner published a
    // snapshot: without it the page renders the unobserved state.
    snapshot.core.session = CoreSessionObservation::Active {
        started_at_epoch_ms: 0,
        elapsed_ms: 30_000,
    };
    if speedtest {
        snapshot.capabilities.entries.push(CapabilityStatus {
            capability: Capability::Speedtest,
            availability: Availability::Supported,
        });
    }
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
        height: px(900.),
    };
    Headless::start(config).unwrap()
}

/// Wait until the owner published its snapshot: the observed uptime is
/// rendered only when a snapshot with that observation is on screen.
fn wait_published(app: &mut Headless) {
    app.wait_until("the owner snapshot is published", WAIT, |screen| {
        screen
            .accessibility(Some("text:00:00:30"))
            .ok()
            .flatten()
            .is_some()
    })
    .unwrap();
}

#[test]
fn the_overview_egress_controls_submit_the_shared_probe_intents() {
    let owner = fixture(true);
    let mut app = start(owner.clone());
    wait_published(&mut app);

    app.press(PROBE).unwrap();
    app.wait_until("the owner received the egress probe", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    {
        let calls = owner.submitted.lock().unwrap();
        let (scope, intent) = &calls[0];
        let expected = owner.snapshot.lock().unwrap().core.scope();
        assert_eq!(scope.as_ref(), expected.as_ref());
        assert_eq!(*intent, CommandIntent::RefreshPublicIpProbe);
    }

    app.press(QUALITY).unwrap();
    app.wait_until("the owner received the IP quality refresh", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 2
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap()[1].1,
        CommandIntent::RefreshIpQuality { ip: None }
    );
}

#[test]
fn an_unsupported_host_offers_no_egress_probe() {
    let owner = fixture(false);
    let mut app = start(owner.clone());
    wait_published(&mut app);
    assert!(app.press(PROBE).is_err());
    assert!(app.press(QUALITY).is_err());
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn a_probing_owner_offers_no_second_probe() {
    let owner = fixture(true);
    {
        let mut snapshot = owner.snapshot.lock().unwrap();
        snapshot.public_ip.status = PublicIpProbeStatus::Probing;
        snapshot.ip_quality.status = IpQualityStatus::Probing;
    }
    let mut app = start(owner.clone());
    wait_published(&mut app);
    assert!(app.press(PROBE).is_err());
    assert!(app.press(QUALITY).is_err());
    assert!(owner.submitted.lock().unwrap().is_empty());
}
