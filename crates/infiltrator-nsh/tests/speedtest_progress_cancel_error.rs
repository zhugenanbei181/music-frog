//! test-intent: behavior
//! The mounted NSH Proxies speedtest band's error path: when the owner
//! refuses the typed StartSpeedtest intent, the refusal reaches the
//! shell notice and the band keeps rendering the owner's published
//! phase. Only a synthetic owner: no core, no network, no real files.

use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::core_capabilities::{
    AdapterCapabilityDecision, AdapterRevision, CoreCapabilityEntry, CoreCapabilityMatrix,
    CoreCapabilityScope, CoreCapabilitySnapshot, CoreOperation, EngineCapabilityDecision,
    HostCapabilityDecision, OutboundOperation,
};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::speedtest::{SpeedtestConcurrency, SpeedtestSnapshot};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::outbound::details::OutboundSnapshot;
use lurker_core_contract::outbound::identity::{OutboundId, SnapshotRevision};
use lurker_core_contract::outbound::inventory::{
    OutboundGroupVisibility, OutboundInventorySnapshot, OutboundInventoryState,
    OutboundSelectionSet, OutboundSelectionState, SelectionAvailability,
};
use lurker_core_contract::page::PageData;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{Size, px};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const START: &str = "id:proxies-speedtest-start";
const PHASE: &str = "id:proxies-speedtest-phase";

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
        panic!("the surface must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push((scope, intent));
        Err(PortError::Rejected(Failure::new(
            ErrorCode::Permission,
            "speedtest probe refused by owner",
            false,
        )))
    }
}

fn identity() -> CoreIdentity {
    CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("speedtest-error-fixture").unwrap(),
        None,
    )
}

fn outbound(name: &str) -> OutboundId {
    OutboundId::new(EngineId::concord(), name).expect("valid outbound id")
}

fn fixture() -> Arc<Owner> {
    let mut snapshot =
        SurfaceSnapshot::unavailable(SURFACE, HostKind::Desktop, Failure::unsupported("fixture"));
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.core.identity = Some(identity());
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 5;
    snapshot.core.failure = None;
    let scope = snapshot.core.scope().expect("fixture scope");
    let inventory = OutboundInventorySnapshot::new(
        scope.clone(),
        SnapshotRevision::new(11),
        OutboundInventoryState::Ready {
            entries: vec![OutboundSnapshot {
                id: outbound("member"),
                display_name: Some("member".into()),
            }],
            collections: vec![OutboundSelectionSet {
                id: outbound("group"),
                member_ids: vec![outbound("member")],
                hidden: OutboundGroupVisibility::Visible,
                availability: SelectionAvailability::Selectable,
                selection: OutboundSelectionState::Ready {
                    selected: outbound("member"),
                },
                preferred: Default::default(),
            }],
        },
    )
    .expect("ready inventory");
    snapshot.outbound_inventory = PageData::ready(inventory);
    snapshot.speedtest = SpeedtestSnapshot {
        concurrency: SpeedtestConcurrency::new(4).expect("valid concurrency"),
        ..Default::default()
    };
    let matrix = CoreCapabilityMatrix::new(
        CoreCapabilityScope::new(
            EngineId::concord(),
            None,
            HostKind::Desktop,
            AdapterRevision::new(1),
        ),
        vec![CoreCapabilityEntry::new(
            CoreOperation::Outbound(OutboundOperation::Probe),
            EngineCapabilityDecision::Supported,
            HostCapabilityDecision::Supported,
            AdapterCapabilityDecision::Supported,
        )],
    )
    .expect("ready capability matrix");
    snapshot.core_capability_snapshot =
        PageData::ready(CoreCapabilitySnapshot::from_matrix(&matrix));
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
    })
}

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.viewport = Size {
        width: px(1180.0),
        height: px(900.0),
    };
    Headless::start(config).unwrap()
}

#[test]
fn mounted_speedtest_owner_refusal_reaches_the_notice_and_keeps_the_published_phase() {
    let owner = fixture();
    let mut app = start(owner.clone());
    app.wait_for("id:shell-side-proxies").unwrap();
    app.press("id:shell-side-proxies").unwrap();
    app.wait_for(START).unwrap();
    // The owner publishes an idle run before the press.
    app.wait_for(PHASE).unwrap();
    app.wait_for("text:Idle").unwrap();

    app.press(START).unwrap();
    app.wait_until("the owner received the probe start", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    let (scope, intent) = owner.submitted.lock().unwrap()[0].clone();
    assert_eq!(
        scope.as_ref(),
        owner.snapshot.lock().unwrap().core.scope().as_ref()
    );
    let CommandIntent::StartSpeedtest { target } = &intent else {
        panic!("expected a typed speedtest start, received {intent:?}");
    };
    assert_eq!(
        target.expected_inventory_revision(),
        SnapshotRevision::new(11)
    );
    // The owner's typed refusal reaches the shell notice.
    app.wait_for("text:/speedtest probe refused by owner/")
        .unwrap();
    // The band keeps rendering the owner's published phase, never a local
    // optimistic state.
    app.wait_for("text:Idle").unwrap();
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}
