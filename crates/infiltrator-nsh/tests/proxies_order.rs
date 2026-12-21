//! test-intent: behavior
//! Drive the mounted NSH group-order review on the shared typed draft editor.
//! No node, controller or network is involved.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::{ErrorCode, Failure};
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
use std::collections::VecDeque;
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

#[derive(Clone, Debug)]
enum Reply {
    Accept,
    Refuse(Failure),
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<Reorder>>,
    replies: Mutex<VecDeque<Reply>>,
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
        let reply = self
            .replies
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Reply::Accept);
        if let Reply::Refuse(failure) = reply {
            return Err(PortError::Rejected(failure));
        }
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
        replies: Mutex::new(VecDeque::new()),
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

fn screen_has(screen: &Screen, needle: &str) -> bool {
    screen.texts().iter().any(|text| text.contains(needle))
}

fn wait_text(app: &mut Headless, description: &str, needle: &str) {
    app.wait_until(description, WAIT, |screen| screen_has(screen, needle))
        .unwrap();
}

fn open_proxies(owner: &Arc<Owner>) -> Headless {
    queue_host(owner.clone());
    let mut app = Headless::start(EngineConfig::new(Root::of::<infiltrator_nsh::App>())).unwrap();
    app.wait_for("核心概览").unwrap();
    app.press("代理策略").unwrap();
    app.wait_until("the authored order is painted", WAIT, |screen| {
        drawn_groups(screen) == ["north", "middle", "south"]
    })
    .unwrap();
    app
}

#[test]
fn mounted_proxies_reorders_groups_through_review_and_keeps_hidden_groups() {
    let owner = fixture();
    let mut app = open_proxies(&owner);

    app.press(MOVE_SOUTH).unwrap();
    app.wait_for("id:proxies-order-review").unwrap();
    wait_text(
        &mut app,
        "the draft moves south across middle",
        "north -> hidden -> south -> middle",
    );

    app.press("id:proxies-order-apply").unwrap();
    app.wait_until("the owner received the order", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    owner.apply.notify_one();
    app.wait_until("the owner's order is painted", WAIT, |screen| {
        drawn_groups(screen) == ["north", "south", "middle"]
    })
    .unwrap();
    assert_eq!(
        &*owner.submitted.lock().unwrap(),
        &[(
            SnapshotRevision::new(11),
            SnapshotRevision::new(17),
            ids(&["north", "hidden", "south", "middle"])
        )]
    );

    app.press("id:proxies-order-cancel").unwrap();
    app.wait_for_gone("id:proxies-order-review", WAIT).unwrap();
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}

#[test]
fn mounted_proxies_cancel_discards_the_order_draft_without_a_write() {
    let owner = fixture();
    let mut app = open_proxies(&owner);

    app.press(MOVE_SOUTH).unwrap();
    app.wait_for("id:proxies-order-review").unwrap();
    wait_text(
        &mut app,
        "the draft moved",
        "north -> hidden -> south -> middle",
    );
    app.press(MOVE_SOUTH).unwrap();
    wait_text(
        &mut app,
        "the draft moved twice",
        "south -> hidden -> north -> middle",
    );

    app.press("id:proxies-order-cancel").unwrap();
    app.wait_for_gone("id:proxies-order-review", WAIT).unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());

    // Opening a new review starts from the accepted owner order again.
    app.press(MOVE_SOUTH).unwrap();
    app.wait_for("id:proxies-order-review").unwrap();
    wait_text(
        &mut app,
        "the rejected draft was discarded",
        "north -> hidden -> south -> middle",
    );
    assert_eq!(drawn_groups(app.screen()), ["north", "middle", "south"]);
    app.press("id:proxies-order-cancel").unwrap();
    app.wait_for_gone("id:proxies-order-review", WAIT).unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_proxies_refused_order_keeps_the_draft_and_retries() {
    let owner = fixture();
    owner
        .replies
        .lock()
        .unwrap()
        .push_back(Reply::Refuse(Failure::new(
            ErrorCode::Storage,
            "group order write failed",
            true,
        )));
    let mut app = open_proxies(&owner);

    app.press(MOVE_SOUTH).unwrap();
    app.wait_for("id:proxies-order-review").unwrap();
    app.press("id:proxies-order-apply").unwrap();
    app.wait_until("the owner received the first attempt", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    owner.apply.notify_one();
    wait_text(
        &mut app,
        "the refusal is visible",
        "group order write failed",
    );
    app.wait_for("id:proxies-order-apply").unwrap();
    assert!(screen_has(app.screen(), "重试") || screen_has(app.screen(), "Retry"));
    wait_text(
        &mut app,
        "the draft survives the refusal",
        "north -> hidden -> south -> middle",
    );

    app.press("id:proxies-order-apply").unwrap();
    app.wait_until("the owner received the retry", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 2
    })
    .unwrap();
    owner.apply.notify_one();
    app.wait_until("the retried order is painted", WAIT, |screen| {
        drawn_groups(screen) == ["north", "south", "middle"]
    })
    .unwrap();
    let submitted = owner.submitted.lock().unwrap().clone();
    assert_eq!(submitted.len(), 2);
    assert_eq!(submitted[0], submitted[1]);
}

#[test]
fn mounted_proxies_changed_inventory_marks_the_order_stale() {
    let owner = fixture();
    let mut app = open_proxies(&owner);

    app.press(MOVE_SOUTH).unwrap();
    app.wait_for("id:proxies-order-review").unwrap();

    {
        let mut snapshot = owner.snapshot.lock().unwrap();
        let scope = snapshot.core.scope().unwrap();
        let current = snapshot.outbound_inventory.data.take().unwrap();
        let OutboundInventoryState::Ready {
            entries,
            collections,
        } = current.inventory()
        else {
            panic!("fixture inventory must be ready");
        };
        let moved = OutboundInventorySnapshot::new(
            scope,
            SnapshotRevision::new(18),
            OutboundInventoryState::Ready {
                entries: entries.clone(),
                collections: collections.clone(),
            },
        )
        .unwrap();
        snapshot.outbound_inventory = PageData::ready(moved);
        snapshot.revision += 1;
    }
    app.wait_until(
        "the owner inventory change reaches the review",
        WAIT,
        |screen| screen_has(screen, "outbound inventory changed"),
    )
    .unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());

    app.press("id:proxies-order-cancel").unwrap();
    app.wait_for_gone("id:proxies-order-review", WAIT).unwrap();
    assert_eq!(drawn_groups(app.screen()), ["north", "middle", "south"]);
}
