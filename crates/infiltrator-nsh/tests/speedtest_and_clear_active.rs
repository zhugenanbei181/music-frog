//! test-intent: behavior
//! Use the mounted NSH Proxies speedtest band and the Profiles row's
//! "unset current profile" action. Only a synthetic owner: no core, no
//! network, no real files.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::core_capabilities::{
    AdapterCapabilityDecision, AdapterRevision, CoreCapabilityEntry, CoreCapabilityMatrix,
    CoreCapabilityScope, CoreOperation, EngineCapabilityDecision, HostCapabilityDecision,
    OutboundOperation,
};
use infiltrator_contract::speedtest::{
    SpeedtestConcurrency, SpeedtestRounds, SpeedtestRunId, SpeedtestRunState, SpeedtestTarget,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{
    ProfileSnapshot, ProfilesPageSnapshot, SurfaceSnapshot,
};
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::outbound::details::OutboundSnapshot;
use lurker_core_contract::outbound::identity::{OutboundId, SnapshotRevision};
use lurker_core_contract::outbound::inventory::{
    OutboundInventorySnapshot, OutboundInventoryState, OutboundSelectionSet,
};
use lurker_core_contract::outbound::probe::OutboundProbeBatchScope;
use lurker_core_contract::page::PageData;
use lurker_core_contract::profile_protection::ProfileWriteProtection;
use lurker_core_ports::error::PortError;
use nsh_core::prelude::{Size, px};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const START: &str = "id:proxies-speedtest-start";
const CANCEL: &str = "id:proxies-speedtest-cancel";
const CONCURRENCY_UP: &str = "id:proxies-speedtest-concurrency-up";
const CLEAR_ACTIVE: &str = "id:profile-clear-active-opaque-north";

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
        Ok(CommandResult::Completed {
            request_id: RequestId(1),
        })
    }
}

fn identity() -> CoreIdentity {
    CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("speedtest-fixture").unwrap(),
        None,
    )
}

fn outbound(name: &str) -> OutboundId {
    OutboundId::new(EngineId::concord(), name).expect("valid outbound id")
}

fn profile(id: &str, name: &str, active: bool) -> ProfileSnapshot {
    ProfileSnapshot {
        id: id.into(),
        name: name.into(),
        url: String::new(),
        updated_at: String::new(),
        upload_bytes: None,
        download_bytes: None,
        total_bytes: None,
        is_active: active,
        user_agent: String::new(),
        insecure_skip_verify: false,
        etag: None,
        last_modified: None,
        has_backup: false,
        cron_expression: None,
        auto_update_enabled: false,
        update_interval_hours: None,
        next_update: None,
        auto_reload_core: true,
        filter: Default::default(),
        filter_source: Err(Failure::unsupported("not part of this scenario")),
        write_protection: ProfileWriteProtection::Editable,
    }
}

fn fixture() -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic speedtest owner"),
    );
    snapshot.core.identity = Some(identity());
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 5;
    snapshot.core.failure = None;
    snapshot.pages.profiles = PageData::ready(ProfilesPageSnapshot {
        profiles: vec![
            profile("opaque-north", "North", true),
            profile("opaque-south", "South", false),
        ],
        auto_update_interval_hours: 0,
        updating: false,
        aggregation: None,
        aggregation_templates: Vec::new(),
        aggregation_templates_available: false,
        snapshot_history: None,
        apply_transaction: None,
        named_overrides: Default::default(),
    });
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
                hidden: lurker_core_contract::outbound::inventory::OutboundGroupVisibility::Visible,
                availability:
                    lurker_core_contract::outbound::inventory::SelectionAvailability::Selectable,
                selection:
                    lurker_core_contract::outbound::inventory::OutboundSelectionState::Ready {
                        selected: outbound("member"),
                    },
                preferred: Default::default(),
            }],
        },
    )
    .expect("ready inventory");
    snapshot.outbound_inventory = PageData::ready(inventory);
    snapshot.speedtest.concurrency = SpeedtestConcurrency::new(4).expect("valid concurrency");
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
    snapshot.core_capability_snapshot = PageData::ready(
        infiltrator_contract::core_capabilities::CoreCapabilitySnapshot::from_matrix(&matrix),
    );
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

#[test]
fn the_speedtest_band_submits_the_shared_probe_intents() {
    let owner = fixture();
    let mut app = start(owner.clone());
    app.wait_for("id:shell-side-proxies").unwrap();
    app.press("id:shell-side-proxies").unwrap();
    app.wait_for(START).unwrap();

    app.press(START).unwrap();
    app.wait_until("the owner received the probe start", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    {
        let calls = owner.submitted.lock().unwrap();
        let (scope, intent) = &calls[0];
        let expected = owner.snapshot.lock().unwrap().core.scope();
        assert_eq!(scope.as_ref(), expected.as_ref());
        let CommandIntent::StartSpeedtest { target } = intent else {
            panic!("expected a typed speedtest start, received {intent:?}");
        };
        assert_eq!(
            target.expected_inventory_revision(),
            SnapshotRevision::new(11)
        );
    }

    app.press(CONCURRENCY_UP).unwrap();
    app.wait_until("the owner received the concurrency change", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 2
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap()[1].1,
        CommandIntent::SetSpeedtestConcurrency {
            concurrency: SpeedtestConcurrency::new(5).expect("valid concurrency"),
        }
    );
}

#[test]
fn a_running_probe_offers_only_the_cancel_control() {
    let owner = fixture();
    {
        let mut snapshot = owner.snapshot.lock().unwrap();
        let scope = snapshot.core.scope().expect("fixture scope");
        let target = SpeedtestTarget::new(
            scope,
            SnapshotRevision::new(11),
            OutboundProbeBatchScope::All,
            SpeedtestRounds::DEFAULT,
        )
        .expect("valid speedtest target");
        snapshot.speedtest.state = SpeedtestRunState::Probing {
            run_id: SpeedtestRunId::new(9).expect("valid run id"),
            target,
            progress: Default::default(),
        };
    }
    let mut app = start(owner.clone());
    app.wait_for("id:shell-side-proxies").unwrap();
    app.press("id:shell-side-proxies").unwrap();
    app.wait_for(CANCEL).unwrap();
    app.press(CANCEL).unwrap();
    app.wait_until("the owner received the cancel", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap()[0].1,
        CommandIntent::CancelSpeedtestRun {
            run_id: SpeedtestRunId::new(9).expect("valid run id"),
        }
    );
}

#[test]
fn the_active_profile_row_offers_the_unset_action() {
    let owner = fixture();
    let mut app = start(owner.clone());
    app.wait_for("id:shell-side-profiles").unwrap();
    app.press("id:shell-side-profiles").unwrap();
    app.wait_for(CLEAR_ACTIVE).unwrap();
    app.press(CLEAR_ACTIVE).unwrap();
    app.wait_until("the owner received the unset", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap()[0].1,
        CommandIntent::ClearActiveProfile
    );
}
