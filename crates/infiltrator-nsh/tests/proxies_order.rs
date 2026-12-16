//! test-intent: behavior
//! Use the mounted NSH group arrows and the owner's returned order. No node,
//! controller or network is involved.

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
    OutboundGroupVisibility, OutboundInventorySnapshot, OutboundInventoryState,
    OutboundSelectionSet, OutboundSelectionState, SelectionAvailability,
};
use lurker_core_contract::outbound::preferences::{
    OutboundUiPreferenceIntent, OutboundUiPreferencesSnapshot, OutboundUiPreferencesValues,
};
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

const WAIT: Duration = Duration::from_secs(5);
const MOVE_SOUTH: &str = "id:proxies-group-up-south";
const AUTHORED: [&str; 4] = ["north", "hidden", "middle", "south"];

fn outbound(id: &str) -> OutboundId {
    OutboundId::new(EngineId::concord(), id).unwrap()
}

fn ids(names: &[&str]) -> Vec<OutboundId> {
    names.iter().map(|id| outbound(id)).collect()
}

type Reorder = (SnapshotRevision, SnapshotRevision, Vec<OutboundId>);

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<Reorder>>,
    apply: Notify,
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("group order bypassed the rendered Core scope")
    }

    async fn submit_rendered(
        &self,
        rendered: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let CommandIntent::ApplyOutboundUiPreference { request } = intent else {
            panic!("expected a typed group order write");
        };
        let OutboundUiPreferenceIntent::ReorderGroups {
            group_ids,
            inventory_revision,
        } = request.intent()
        else {
            panic!(
                "expected a complete group order, received {:?}",
                request.intent()
            );
        };
        {
            let current = self.snapshot.lock().unwrap();
            assert_eq!(current.core.scope(), rendered);
            assert_eq!(
                current.outbound_inventory.data.as_ref().unwrap().revision(),
                *inventory_revision
            );
            assert_eq!(
                current
                    .outbound_ui_preferences
                    .data
                    .as_ref()
                    .unwrap()
                    .revision(),
                request.expected_revision()
            );
        }
        self.submitted.lock().unwrap().push((
            request.expected_revision(),
            *inventory_revision,
            group_ids.clone(),
        ));
        self.apply.notified().await;
        let mut current = self.snapshot.lock().unwrap();
        let readback = OutboundUiPreferencesSnapshot::new(
            rendered.unwrap(),
            SnapshotRevision::new(request.expected_revision().value() + 1),
            OutboundUiPreferencesValues {
                group_order: group_ids.clone(),
                ..Default::default()
            },
        )
        .unwrap();
        current.outbound_ui_preferences = PageData::ready(readback.clone());
        current.revision += 1;
        Ok(CommandResult::Produced {
            request_id: RequestId(current.revision),
            output: Box::new(CommandOutput::OutboundUiPreferencesApplied(readback)),
        })
    }
}

fn fixture() -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic owner"),
    );
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("proxy-order-fixture").unwrap(),
        None,
    ));
    snapshot.core.session_token = Some(SessionToken::new(42));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    let scope = snapshot.core.scope().unwrap();
    let inventory = OutboundInventorySnapshot::new(
        scope.clone(),
        SnapshotRevision::new(17),
        OutboundInventoryState::Ready {
            entries: AUTHORED
                .into_iter()
                .chain(["member"])
                .map(|name| OutboundSnapshot {
                    id: outbound(name),
                    display_name: Some(name.into()),
                })
                .collect(),
            collections: AUTHORED
                .into_iter()
                .map(|name| OutboundSelectionSet {
                    id: outbound(name),
                    member_ids: ids(&["member"]),
                    hidden: if name == "hidden" {
                        OutboundGroupVisibility::Hidden
                    } else {
                        OutboundGroupVisibility::Visible
                    },
                    availability: SelectionAvailability::Selectable,
                    selection: OutboundSelectionState::Ready {
                        selected: outbound("member"),
                    },
                    preferred: Default::default(),
                })
                .collect(),
        },
    )
    .unwrap();
    snapshot.outbound_inventory = PageData::ready(inventory);
    snapshot.outbound_ui_preferences = PageData::ready(
        OutboundUiPreferencesSnapshot::new(scope, SnapshotRevision::new(11), Default::default())
            .unwrap(),
    );
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
        apply: Notify::new(),
    })
}

fn drawn_groups(screen: &Screen) -> Vec<String> {
    let mut headers: Vec<_> = screen
        .layout_nodes()
        .into_iter()
        .filter(|node| !node.hidden)
        .filter_map(|node| {
            let group = node
                .test_id?
                .strip_prefix("proxies-group-title-")?
                .to_owned();
            Some((group, node.bounds.origin.y.0))
        })
        .collect();
    headers.sort_by(|a, b| a.1.total_cmp(&b.1));
    headers.into_iter().map(|(id, _)| id).collect()
}

#[test]
fn mounted_proxies_moves_a_group_twice_using_confirmed_order_and_keeps_hidden_groups() {
    let owner = fixture();
    queue_host(owner.clone());
    let mut app = Headless::start(EngineConfig::new(Root::of::<infiltrator_nsh::App>())).unwrap();
    app.wait_for("核心概览").unwrap();
    app.press("代理策略").unwrap();
    app.wait_until("the authored order is painted", WAIT, |screen| {
        drawn_groups(screen) == ["north", "middle", "south"]
    })
    .unwrap();

    app.press(MOVE_SOUTH).unwrap();
    app.wait_until("the owner received the first move", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    assert_eq!(drawn_groups(app.screen()), ["north", "middle", "south"]);
    owner.apply.notify_one();
    app.wait_until("the owner's first order is painted", WAIT, |screen| {
        drawn_groups(screen) == ["north", "south", "middle"]
    })
    .unwrap();

    app.press(MOVE_SOUTH).unwrap();
    app.wait_until("the owner received the second move", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 2
    })
    .unwrap();
    assert_eq!(drawn_groups(app.screen()), ["north", "south", "middle"]);
    owner.apply.notify_one();
    app.wait_until("the owner's second order is painted", WAIT, |screen| {
        drawn_groups(screen) == ["south", "north", "middle"]
    })
    .unwrap();
    assert!(!app.screen().matches(MOVE_SOUTH).unwrap());
    assert!(app.screen().matches("id:proxies-group-down-south").unwrap());
    assert_eq!(
        &*owner.submitted.lock().unwrap(),
        &[
            (
                SnapshotRevision::new(11),
                SnapshotRevision::new(17),
                ids(&["north", "hidden", "south", "middle"])
            ),
            (
                SnapshotRevision::new(12),
                SnapshotRevision::new(17),
                ids(&["south", "hidden", "north", "middle"])
            ),
        ]
    );
}
