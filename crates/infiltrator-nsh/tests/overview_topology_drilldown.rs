//! test-intent: behavior
//! Drive the mounted NSH Overview topology stages against a synthetic owner:
//! stage drilldowns navigate to the shared target page, Back closes the
//! drilldown, and no stage press ever submits a business write.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::traffic_topology::{
    TrafficTopologySnapshot, TrafficTopologyStage, TrafficTopologyStatus, adjacent_links,
};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{Size, px};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(5);
const STAGE_IDS: [&str; 5] = [
    "overview-topology-stage-inbound",
    "overview-topology-stage-sniffer",
    "overview-topology-stage-rule_set",
    "overview-topology-stage-proxy_group",
    "overview-topology-stage-outbound",
];

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<CommandIntent>>,
}

impl Owner {
    fn publish(&self, edit: impl FnOnce(&mut SurfaceSnapshot)) {
        let mut snapshot = self.snapshot.lock().unwrap();
        edit(&mut snapshot);
        snapshot.revision += 1;
    }
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push(intent);
        Err(PortError::Rejected(Failure::unsupported(
            "the synthetic topology owner is read-only",
        )))
    }

    async fn submit_rendered(
        &self,
        _: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submit(intent).await
    }
}

fn owner(topology: TrafficTopologySnapshot) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic topology owner"),
    );
    snapshot.failure = None;
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.core.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("overview-topology-fixture").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 7;
    snapshot.traffic_topology = topology;
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
    })
}

fn mount(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = Size {
        width: px(1180.),
        height: px(1320.),
    };
    Headless::start(config).unwrap()
}

fn forms(screen: &Screen, needle: &str) -> bool {
    screen.texts().iter().any(|text| text.contains(needle))
}

fn wait_text(app: &mut Headless, description: &str, needle: &str) {
    app.wait_until(description, WAIT, |screen| forms(screen, needle))
        .unwrap();
}

fn stage_buttons(screen: &Screen) -> Vec<String> {
    screen
        .layout_nodes()
        .into_iter()
        .filter(|node| !node.hidden)
        .filter_map(|node| node.test_id)
        .map(|id| id.to_string())
        .filter(|id| id.starts_with("overview-topology-stage-"))
        .collect()
}

fn idle_topology() -> TrafficTopologySnapshot {
    let fixture = TrafficTopologySnapshot::demo_fixture();
    let nodes = fixture
        .nodes
        .into_iter()
        .map(|mut node| {
            node.active = false;
            node.active_connections = 0;
            node
        })
        .collect();
    TrafficTopologySnapshot {
        status: TrafficTopologyStatus::Empty,
        nodes,
        links: adjacent_links(0, 0.0, false),
        active_connections: 0,
        flow_bps: 0.0,
        ..fixture
    }
}

#[test]
fn mounted_topology_stages_open_shared_targets_and_close_back_to_overview() {
    let owner = owner(TrafficTopologySnapshot::demo_fixture());
    let mut app = mount(owner.clone());
    app.wait_for("id:overview-topology-stages").unwrap();
    for stage in STAGE_IDS {
        app.wait_for(&format!("id:{stage}")).unwrap();
    }
    wait_text(&mut app, "topology flow status", "12 connections · flowing");
    wait_text(&mut app, "topology summary", "5 nodes · 4 links");
    for stage in ["Inbound", "Sniffer", "Rule set", "Proxy group", "Outbound"] {
        wait_text(&mut app, "localized stage title", stage);
    }
    for detail in [
        "Mixed :7890",
        "enabled",
        "MRS / GeoIP",
        "GLOBAL / PROXIES",
        "香港 01 · BGP 专线",
    ] {
        wait_text(&mut app, "owner published stage detail", detail);
    }
    assert!(
        app.screen()
            .matches("id:overview-topology-link-inbound-sniffer")
            .unwrap()
    );

    app.press("id:overview-topology-stage-rule_set").unwrap();
    app.wait_for("id:rules-search").unwrap();
    app.wait_for_gone("id:overview-topology-stages", WAIT)
        .unwrap();
    app.press("id:shell-back").unwrap();
    app.wait_for("id:overview-topology-stage-rule_set").unwrap();
    app.wait_for_gone("id:rules-search", WAIT).unwrap();

    app.press("id:overview-topology-stage-proxy_group").unwrap();
    app.wait_for("id:proxies-viewport").unwrap();
    app.press("id:shell-back").unwrap();
    app.wait_for("id:overview-topology-stage-proxy_group")
        .unwrap();
    app.wait_for_gone("id:proxies-viewport", WAIT).unwrap();

    app.press("id:overview-topology-stage-inbound").unwrap();
    app.wait_for("id:settings-link-cmd_nav_dns").unwrap();
    app.press("id:shell-back").unwrap();
    app.wait_for("id:overview-topology-stage-inbound").unwrap();
    app.wait_for_gone("id:settings-link-cmd_nav_dns", WAIT)
        .unwrap();

    assert!(
        owner.submitted.lock().unwrap().is_empty(),
        "stage drilldown only consumes the owner snapshot and never writes"
    );
}

#[test]
fn mounted_topology_follows_owner_published_facts_without_a_write() {
    let owner = owner(idle_topology());
    let mut app = mount(owner.clone());
    wait_text(&mut app, "idle topology status", "0 connections · idle");
    app.wait_for("id:overview-topology-stages").unwrap();
    wait_text(&mut app, "first stage detail", "Mixed :7890");
    assert_eq!(stage_buttons(app.screen()).len(), 5);

    owner.publish(|snapshot| {
        let mut topology = TrafficTopologySnapshot::demo_fixture();
        topology.active_connections = 3;
        topology.flow_bps = 4_000_000.0;
        topology.links = adjacent_links(3, topology.flow_bps, true);
        for node in &mut topology.nodes {
            node.active_connections = 3;
            if node.stage == TrafficTopologyStage::RuleSet {
                node.detail = "Fixture custom rule set".into();
            }
        }
        snapshot.traffic_topology = topology;
    });
    wait_text(
        &mut app,
        "updated owner flow status",
        "3 connections · flowing",
    );
    wait_text(
        &mut app,
        "updated owner stage detail",
        "Fixture custom rule set",
    );
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_topology_without_a_drawable_snapshot_offers_no_stage_drilldown() {
    let owner = owner(TrafficTopologySnapshot::default());
    let mut app = mount(owner.clone());
    wait_text(
        &mut app,
        "unobserved topology status",
        "Topology not observed",
    );
    assert!(stage_buttons(app.screen()).is_empty());

    owner.publish(|snapshot| {
        snapshot.traffic_topology =
            TrafficTopologySnapshot::failed(7, 2, "fixture topology source failed");
    });
    wait_text(&mut app, "failed topology status", "Topology read failed");
    assert!(stage_buttons(app.screen()).is_empty());

    owner.publish(|snapshot| {
        snapshot.traffic_topology =
            TrafficTopologySnapshot::unsupported(7, 3, "fixture host has no topology source");
    });
    wait_text(
        &mut app,
        "unsupported topology status",
        "Topology unavailable",
    );
    for stage in STAGE_IDS {
        assert!(app.press(&format!("id:{stage}")).is_err());
    }
    assert!(owner.submitted.lock().unwrap().is_empty());
}
