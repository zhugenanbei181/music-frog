//! test-intent: behavior
//! Exercise the mounted Proxies route with an in-memory owner, not a proxy
//! service. Deliberately reuse the group, node IDs and revision across owners.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::outbound::details::OutboundSnapshot;
use lurker_core_contract::outbound::identity::{OutboundId, SnapshotRevision};
use lurker_core_contract::outbound::inventory::{
    OutboundInventorySnapshot, OutboundInventoryState, OutboundSelectionSet,
    OutboundSelectionState, SelectionAvailability,
};
use lurker_core_contract::outbound::probe::OutboundSelectionIntent;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const SEARCH: &str = "id:proxies-search";
const ALPHA: &str = "id:proxies-select-main-alpha";
const BETA: &str = "id:proxies-select-main-beta";

fn outbound(id: &str) -> OutboundId {
    OutboundId::new(EngineId::concord(), id).unwrap()
}

fn inventory(scope: CoreScope, revision: u64, selected: OutboundId) -> OutboundInventorySnapshot {
    OutboundInventorySnapshot::new(
        scope,
        SnapshotRevision::new(revision),
        OutboundInventoryState::Ready {
            entries: [
                ("main", "Example group"),
                ("alpha", "Alpha fixture"),
                ("beta", "Beta fixture"),
            ]
            .into_iter()
            .map(|(id, name)| OutboundSnapshot {
                id: outbound(id),
                display_name: Some(name.into()),
            })
            .collect(),
            collections: vec![OutboundSelectionSet {
                id: outbound("main"),
                member_ids: vec![outbound("alpha"), outbound("beta")],
                availability: SelectionAvailability::Selectable,
                selection: OutboundSelectionState::Ready { selected },
                hidden: Default::default(),
                preferred: Default::default(),
            }],
        },
    )
    .unwrap()
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(CoreScope, SnapshotRevision, OutboundId)>>,
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("proxy selection bypassed its rendered Core scope")
    }

    async fn submit_rendered(
        &self,
        rendered: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let CommandIntent::SelectOutbound { request } = intent else {
            panic!("unexpected proxy command: {intent:?}");
        };
        let mut snapshot = self.snapshot.lock().unwrap();
        let scope = snapshot.core.scope().unwrap();
        assert_eq!(rendered.as_ref(), Some(&scope));
        let current = snapshot.outbound_inventory.data.as_ref().unwrap();
        assert_eq!(current.scope(), &scope);
        assert_eq!(request.expected_revision(), current.revision());
        assert_eq!(request.collection_id(), &outbound("main"));
        assert_eq!(snapshot.core.lifecycle, CoreLifecycle::Running);
        let OutboundSelectionIntent::Select(node) = request.intent() else {
            panic!("expected concrete member selection");
        };
        self.submitted
            .lock()
            .unwrap()
            .push((scope.clone(), current.revision(), node.clone()));
        let observed = inventory(scope, current.revision().value() + 1, node.clone());
        snapshot.outbound_inventory = PageData::ready(observed.clone());
        snapshot.revision += 1;
        Ok(CommandResult::Produced {
            request_id: RequestId(snapshot.revision),
            output: Box::new(CommandOutput::OutboundInventory(observed)),
        })
    }
}

#[test]
fn mounted_proxies_filters_and_only_selects_for_the_current_activation() {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic owner"),
    );
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("same-proxy-fixture").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 3;
    snapshot.core.session_token = Some(SessionToken::new(42));
    let old = snapshot.core.scope().unwrap();
    snapshot.outbound_inventory = PageData::ready(inventory(old.clone(), 7, outbound("alpha")));
    let owner = Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
    });
    queue_host(owner.clone());

    let mut app = Headless::start(EngineConfig::new(Root::of::<infiltrator_nsh::App>())).unwrap();
    app.wait_for("核心概览").unwrap();
    app.press("代理策略").unwrap();
    app.wait_for(ALPHA).unwrap();
    app.wait_for(BETA).unwrap();
    app.type_text(SEARCH, "Beta fixture").unwrap();
    app.wait_for_gone(ALPHA, WAIT).unwrap();
    app.press(BETA).unwrap();
    app.wait_for("选中: Beta fixture").unwrap();
    assert_eq!(
        &*owner.submitted.lock().unwrap(),
        &[(old.clone(), SnapshotRevision::new(7), outbound("beta"))],
    );

    let fresh = {
        let mut snapshot = owner.snapshot.lock().unwrap();
        snapshot.core.session_token = Some(SessionToken::new(43));
        snapshot.revision += 1;
        snapshot.core.scope().unwrap()
    };
    // Publication has changed Core scope, but no current inventory exists.
    app.wait_for_gone(BETA, WAIT).unwrap();
    let _ = app.press(BETA);
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);

    {
        let mut snapshot = owner.snapshot.lock().unwrap();
        snapshot.outbound_inventory =
            PageData::ready(inventory(fresh.clone(), 7, outbound("alpha")));
        snapshot.core.lifecycle = CoreLifecycle::Stopped;
        snapshot.revision += 1;
    }
    app.wait_for(BETA).unwrap();
    assert!(
        !app.screen().matches(ALPHA).unwrap(),
        "filter stays applied"
    );
    assert!(app.screen().press_target(BETA).unwrap().is_none());
    let _ = app.press(BETA);
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);

    {
        let mut snapshot = owner.snapshot.lock().unwrap();
        snapshot.core.lifecycle = CoreLifecycle::Running;
        snapshot.revision += 1;
    }
    app.wait_until("fresh proxy member becomes selectable", WAIT, |screen| {
        screen.press_target(BETA).unwrap().is_some()
    })
    .unwrap();
    app.press(BETA).unwrap();
    app.wait_for("选中: Beta fixture").unwrap();
    assert_eq!(
        &*owner.submitted.lock().unwrap(),
        &[
            (old, SnapshotRevision::new(7), outbound("beta")),
            (fresh, SnapshotRevision::new(7), outbound("beta"))
        ],
    );
}
