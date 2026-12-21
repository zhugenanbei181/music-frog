//! test-intent: behavior
//! Drive the mounted NSH Proxies member detail expansion through the
//! owner's published inventory, details and typed node-probe requests.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::runtime_settings::{RuntimeProbeSettings, RuntimeProbeSettingsState};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::outbound::details::{
    OutboundDetail, OutboundDetailsSnapshot, OutboundDetailsState, OutboundEgressSample,
    OutboundEndpoint, OutboundFeature, OutboundHealthObservation, OutboundObservation,
    OutboundProbeAvailability, OutboundProtocolObservation, OutboundRttStatistics,
    OutboundSnapshot, OutboundUdpSupport,
};
use lurker_core_contract::outbound::identity::{
    OutboundCipherId, OutboundId, OutboundProtocolId, SnapshotRevision,
};
use lurker_core_contract::outbound::inventory::{
    OutboundInventorySnapshot, OutboundInventoryState, OutboundSelectionSet,
    OutboundSelectionState, SelectionAvailability,
};
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{px, size};
use nsh_core::platform::{Idiom, Os};
use nsh_core::time::Clock;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(5);
const NAV: &str = "id:shell-side-proxies";
const HK_MEMBER: &str = "id:proxies-member-relay-hk";
const JP_MEMBER: &str = "id:proxies-member-relay-jp";
const EXPAND_HK: &str = "id:proxies-member-relay-hk >> text:Expand";
const COLLAPSE_HK: &str = "id:proxies-member-relay-hk >> text:Collapse";
const PROBE_HK: &str = "id:proxies-member-relay-hk >> text:Test";
const PROBE_JP: &str = "id:proxies-member-relay-jp >> text:Test";
const INITIAL_REVISION: u64 = 17;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DetailsMode {
    Observed,
    Unsupported,
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
    attempts: Mutex<usize>,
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

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the node probe must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        if !matches!(intent, CommandIntent::ProbeOutbound { .. }) {
            panic!("unexpected owner command: {intent:?}");
        }
        self.submitted.lock().unwrap().push((scope, intent));
        let attempt = {
            let mut attempts = self.attempts.lock().unwrap();
            *attempts += 1;
            *attempts
        };
        let message = match attempt {
            1 => "fixture node probe unavailable",
            2 => "fixture node probe retry failed",
            other => panic!("unexpected node probe attempt {other}"),
        };
        Ok(CommandResult::Rejected {
            request_id: RequestId(attempt as u64),
            failure: Failure::new(ErrorCode::Network, message, true),
        })
    }
}

fn outbound(id: &str) -> OutboundId {
    OutboundId::new(EngineId::concord(), id).unwrap()
}

fn inventory(
    scope: CoreScope,
    revision: u64,
    members: &[&str],
    selected: OutboundId,
) -> OutboundInventorySnapshot {
    let mut entries = vec![OutboundSnapshot {
        id: outbound("relay"),
        display_name: Some("Relay".into()),
    }];
    for member in members {
        entries.push(OutboundSnapshot {
            id: outbound(member),
            display_name: Some(
                match *member {
                    "hk" => "HK 01",
                    "jp" => "JP 01",
                    other => other,
                }
                .into(),
            ),
        });
    }
    let member_ids = members.iter().map(|member| outbound(member)).collect();
    OutboundInventorySnapshot::new(
        scope,
        SnapshotRevision::new(revision),
        OutboundInventoryState::Ready {
            entries,
            collections: vec![OutboundSelectionSet {
                id: outbound("relay"),
                member_ids,
                hidden: Default::default(),
                availability: SelectionAvailability::Selectable,
                selection: OutboundSelectionState::Ready { selected },
                preferred: Default::default(),
            }],
        },
    )
    .unwrap()
}

fn observed_detail(member: &str, id: OutboundId) -> OutboundDetail {
    OutboundDetail {
        id,
        protocol: OutboundProtocolObservation::Reported(
            OutboundProtocolId::new(EngineId::concord(), format!("{member}-proto")).unwrap(),
        ),
        protocol_display_name: Some("VLESS".into()),
        cipher: OutboundObservation::Observed(
            OutboundCipherId::new(EngineId::concord(), format!("{member}-cipher")).unwrap(),
        ),
        cipher_display_name: Some("AES-128-GCM".into()),
        collection_kind: OutboundObservation::Unknown,
        features: OutboundObservation::Observed(vec![OutboundFeature::Udp]),
        endpoint: OutboundObservation::Observed(OutboundEndpoint {
            host: format!("node-{member}.example.test"),
            port: OutboundObservation::Observed(443),
        }),
        udp: OutboundUdpSupport::Supported,
        health: OutboundHealthObservation::Healthy,
        current_latency_ms: OutboundObservation::Observed(42),
        latency_history: OutboundObservation::Unknown,
        rtt: OutboundObservation::Observed(OutboundRttStatistics {
            min_ms: Some(31),
            max_ms: Some(55),
            avg_ms: Some(47),
            valid_count: 3,
        }),
        historical_egress: OutboundObservation::Observed(vec![OutboundEgressSample {
            ip: format!("203.0.113.{}", if member == "hk" { 7 } else { 8 }),
            country: Some("HK".into()),
            observed_at_epoch_ms: Some(1_700_000_000_000),
        }]),
        probe_availability: OutboundProbeAvailability::Supported,
    }
}

fn details_snapshot(
    scope: CoreScope,
    revision: u64,
    state: OutboundDetailsState,
) -> OutboundDetailsSnapshot {
    OutboundDetailsSnapshot::new(scope, SnapshotRevision::new(revision), state).unwrap()
}

fn observed_details(scope: CoreScope, revision: u64, members: &[&str]) -> OutboundDetailsSnapshot {
    let details = members
        .iter()
        .map(|member| observed_detail(member, outbound(member)))
        .collect();
    details_snapshot(scope, revision, OutboundDetailsState::Ready { details })
}

fn owner(mode: DetailsMode) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic node detail owner"),
    );
    snapshot.failure = None;
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.core.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("proxies-node-detail-fixture").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 3;
    snapshot.core.session_token = Some(SessionToken::new(41));
    let scope = snapshot.core.scope().unwrap();
    snapshot.outbound_inventory = PageData::ready(inventory(
        scope.clone(),
        INITIAL_REVISION,
        &["hk", "jp"],
        outbound("hk"),
    ));
    snapshot.outbound_details = PageData::ready(match mode {
        DetailsMode::Observed => observed_details(scope, 5, &["hk", "jp"]),
        DetailsMode::Unsupported => details_snapshot(scope, 5, OutboundDetailsState::Unsupported),
    });
    snapshot.probe_settings = RuntimeProbeSettingsState::Available {
        settings: RuntimeProbeSettings::new("https://probe.example.test/check", 5000).unwrap(),
    };
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
        attempts: Mutex::new(0),
    })
}

fn mount(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = size(px(1180.0), px(780.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for(NAV).unwrap();
    app.press(NAV).unwrap();
    app.wait_for("id:proxies-rows").unwrap();
    app.wait_for(HK_MEMBER).unwrap();
    app.wait_for(JP_MEMBER).unwrap();
    app
}

fn shows(app: &Headless, needle: &str) -> bool {
    app.screen()
        .texts()
        .iter()
        .any(|text| text.contains(needle))
}

fn wait_text(app: &mut Headless, description: &str, needle: &str) {
    app.wait_until(description, WAIT, |screen| {
        screen.texts().iter().any(|text| text.contains(needle))
    })
    .unwrap();
}

fn member_y(screen: &Screen, member: &str) -> Option<f32> {
    let id = format!("proxies-member-relay-{member}");
    screen
        .layout_nodes()
        .into_iter()
        .find(|node| node.test_id.as_deref() == Some(id.as_str()))
        .map(|node| node.bounds.origin.y.0)
}

#[test]
fn mounted_node_detail_drawer_opens_observed_fields_and_closes_locally() {
    let owner = owner(DetailsMode::Observed);
    let mut app = mount(owner.clone());
    assert!(!app.screen().shows("Protocol"));
    assert!(!shows(&app, "node-hk.example.test"));

    app.press(EXPAND_HK).unwrap();
    wait_text(
        &mut app,
        "the expanded node detail renders its protocol label",
        "Protocol",
    );
    assert!(app.screen().shows("Protocol"));
    assert!(app.screen().shows("Server Address"));
    assert!(app.screen().shows("node-hk.example.test"));
    assert!(app.screen().shows("443"));
    assert!(app.screen().shows("AES-128-GCM"));
    assert!(app.screen().shows("UDP Relay"));
    assert!(app.screen().shows("Supported"));
    assert!(app.screen().shows("Kernel reports alive"));
    assert!(app.screen().shows("Latest delay observation"));
    assert!(app.screen().shows("42 ms"));
    assert!(app.screen().shows("31 ms"));
    assert!(app.screen().shows("55 ms"));
    assert!(app.screen().shows("47 ms"));
    assert!(app.screen().shows("203.0.113.7 (HK)"));
    assert!(app.screen().shows("1700000000000 ms"));
    assert!(!shows(&app, "node-jp.example.test"));
    assert!(app.screen().matches(COLLAPSE_HK).unwrap());
    assert!(
        owner.submitted.lock().unwrap().is_empty(),
        "expanding inspection details is a local disclosure, not an owner write"
    );

    app.press(COLLAPSE_HK).unwrap();
    app.wait_for_gone("text:Protocol", WAIT).unwrap();
    assert!(!shows(&app, "node-hk.example.test"));
    assert!(app.screen().matches(EXPAND_HK).unwrap());
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_node_detail_drawer_unsupported_source_renders_unknown_without_probe() {
    let owner = owner(DetailsMode::Unsupported);
    let mut app = mount(owner.clone());
    app.press(EXPAND_HK).unwrap();
    wait_text(
        &mut app,
        "the unsupported detail source renders unknown rows",
        "Not observed",
    );
    assert!(app.screen().shows("Protocol"));
    assert!(app.screen().shows("Health"));
    assert!(app.screen().shows("Not observed"));
    assert!(app.screen().shows("Not measured yet"));
    assert!(!app.screen().matches(PROBE_HK).unwrap());
    assert!(!app.screen().matches(PROBE_JP).unwrap());
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_node_detail_drawer_follows_owner_reorder_and_member_removal() {
    let owner = owner(DetailsMode::Observed);
    let mut app = mount(owner.clone());
    app.press(EXPAND_HK).unwrap();
    wait_text(&mut app, "the member detail opens", "Protocol");
    assert!(shows(&app, "node-hk.example.test"));
    let hk_before = member_y(app.screen(), "hk").unwrap();
    let jp_before = member_y(app.screen(), "jp").unwrap();
    assert!(
        hk_before < jp_before,
        "the initial owner order is hk then jp: {hk_before} vs {jp_before}"
    );

    owner.publish(|snapshot| {
        let scope = snapshot.core.scope().unwrap();
        snapshot.outbound_inventory = PageData::ready(inventory(
            scope,
            INITIAL_REVISION + 1,
            &["jp", "hk"],
            outbound("jp"),
        ));
    });
    app.run_for(Duration::from_millis(1200)).unwrap();
    app.wait_until(
        "the member rows follow the owner's reordered inventory",
        WAIT,
        |screen| match (member_y(screen, "hk"), member_y(screen, "jp")) {
            (Some(hk), Some(jp)) => jp < hk,
            _ => false,
        },
    )
    .unwrap();
    assert!(
        app.screen().shows("Protocol"),
        "the open detail stays attached to its reordered member"
    );
    assert!(shows(&app, "node-hk.example.test"));
    assert!(!shows(&app, "node-jp.example.test"));

    owner.publish(|snapshot| {
        let scope = snapshot.core.scope().unwrap();
        snapshot.outbound_inventory = PageData::ready(inventory(
            scope.clone(),
            INITIAL_REVISION + 2,
            &["jp"],
            outbound("jp"),
        ));
        snapshot.outbound_details = PageData::ready(observed_details(scope, 6, &["jp"]));
    });
    app.run_for(Duration::from_millis(1200)).unwrap();
    app.wait_for_gone(HK_MEMBER, WAIT).unwrap();
    app.wait_for_gone("text:Protocol", WAIT).unwrap();
    assert!(!shows(&app, "node-hk.example.test"));
    app.wait_for(JP_MEMBER).unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_node_detail_drawer_probe_refusal_shows_error_and_same_control_retries() {
    let owner = owner(DetailsMode::Observed);
    let expected_scope = owner.snapshot.lock().unwrap().core.scope().unwrap();
    let mut app = mount(owner.clone());
    app.press(EXPAND_HK).unwrap();
    wait_text(
        &mut app,
        "the member detail opens before probing",
        "Protocol",
    );
    app.wait_for(PROBE_HK).unwrap();
    app.press(PROBE_HK).unwrap();
    app.wait_until("the owner received the first node probe", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    let first = owner.submitted.lock().unwrap()[0].clone();
    assert_eq!(first.0, Some(expected_scope.clone()));
    let CommandIntent::ProbeOutbound {
        request: first_request,
    } = &first.1
    else {
        panic!("expected ProbeOutbound");
    };
    assert_eq!(first_request.outbound_id(), &outbound("hk"));
    assert_eq!(
        first_request.expected_inventory_revision(),
        SnapshotRevision::new(INITIAL_REVISION)
    );
    assert_eq!(first_request.test_url(), "https://probe.example.test/check");
    assert_eq!(first_request.timeout_ms(), 5000);

    wait_text(
        &mut app,
        "the refused node probe renders its failure notice",
        "fixture node probe unavailable",
    );
    assert!(app.screen().shows("Protocol"));
    app.press(PROBE_HK).unwrap();
    app.wait_until("the owner received the retried node probe", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 2
    })
    .unwrap();
    let second = owner.submitted.lock().unwrap()[1].clone();
    assert_eq!(
        second.1, first.1,
        "the same probe control resubmits the same typed request"
    );
    assert_eq!(second.0, first.0);
    wait_text(
        &mut app,
        "the retried node probe refusal updates the notice",
        "fixture node probe retry failed",
    );
    assert!(!shows(&app, "fixture node probe unavailable"));
    assert!(app.screen().shows("Protocol"));
    assert!(
        owner
            .submitted
            .lock()
            .unwrap()
            .iter()
            .all(|(_, intent)| matches!(intent, CommandIntent::ProbeOutbound { .. }))
    );
}
