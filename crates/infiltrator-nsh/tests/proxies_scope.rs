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
use lurker_core_contract::outbound::preferences::{
    OutboundUiPreferenceIntent, OutboundUiPreferencesSnapshot, OutboundUiPreferencesValues,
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

fn preferences(scope: CoreScope, revision: u64, query: &str) -> OutboundUiPreferencesSnapshot {
    OutboundUiPreferencesSnapshot::new(
        scope,
        SnapshotRevision::new(revision),
        OutboundUiPreferencesValues {
            search_query: query.to_owned(),
            ..Default::default()
        },
    )
    .unwrap()
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(CoreScope, SnapshotRevision, OutboundId)>>,
    searches: Mutex<Vec<(CoreScope, SnapshotRevision, String)>>,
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
        match intent {
            CommandIntent::ApplyOutboundUiPreference { request } => {
                let OutboundUiPreferenceIntent::SetSearchQuery(query) = request.intent() else {
                    panic!("not a typed search query: {:?}", request.intent());
                };
                let mut snapshot = self.snapshot.lock().unwrap();
                let scope = snapshot.core.scope().unwrap();
                assert_eq!(rendered.as_ref(), Some(&scope));
                let (expected, values, show_hidden) = {
                    let current = snapshot.outbound_ui_preferences.data.as_ref().unwrap();
                    assert_eq!(current.scope(), &scope);
                    assert_eq!(request.expected_revision(), current.revision());
                    (
                        current.revision(),
                        OutboundUiPreferencesValues {
                            search_query: query.clone(),
                            favorite_outbound_ids: current.favorite_outbound_ids.clone(),
                            group_order: current.group_order.clone(),
                            collapsed_group_ids: current.collapsed_group_ids.clone(),
                            sort_order: current.sort_order,
                            health_filter: current.health_filter,
                            layout: current.layout,
                        },
                        current.show_hidden_groups,
                    )
                };
                let readback = OutboundUiPreferencesSnapshot::new(
                    scope.clone(),
                    SnapshotRevision::new(expected.value() + 1),
                    values,
                )
                .unwrap()
                .with_show_hidden_groups(show_hidden);
                self.searches
                    .lock()
                    .unwrap()
                    .push((scope, expected, query.clone()));
                snapshot.outbound_ui_preferences = PageData::ready(readback.clone());
                snapshot.revision += 1;
                Ok(CommandResult::Produced {
                    request_id: RequestId(snapshot.revision),
                    output: Box::new(CommandOutput::OutboundUiPreferencesApplied(readback)),
                })
            }
            CommandIntent::SelectOutbound { request } => {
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
                self.submitted.lock().unwrap().push((
                    scope.clone(),
                    current.revision(),
                    node.clone(),
                ));
                let observed = inventory(scope, current.revision().value() + 1, node.clone());
                snapshot.outbound_inventory = PageData::ready(observed.clone());
                snapshot.revision += 1;
                Ok(CommandResult::Produced {
                    request_id: RequestId(snapshot.revision),
                    output: Box::new(CommandOutput::OutboundInventory(observed)),
                })
            }
            other => panic!("unexpected proxy command: {other:?}"),
        }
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
    snapshot.outbound_ui_preferences = PageData::ready(preferences(old.clone(), 3, ""));
    let owner = Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
        searches: Mutex::new(Vec::new()),
    });
    queue_host(owner.clone());

    let mut app = Headless::start(EngineConfig::new(Root::of::<infiltrator_nsh::App>())).unwrap();
    app.wait_for("核心概览").unwrap();
    app.press("代理策略").unwrap();
    app.wait_for(ALPHA).unwrap();
    app.wait_for(BETA).unwrap();
    app.type_text(SEARCH, "Beta fixture").unwrap();
    app.wait_until("owner applied the typed search query", WAIT, |_| {
        owner
            .searches
            .lock()
            .unwrap()
            .last()
            .is_some_and(|(scope, _, query)| scope == &old && query == "Beta fixture")
    })
    .unwrap();
    let _ = app.settle();
    app.wait_for_gone("id:proxies-search-feedback", WAIT)
        .unwrap();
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
        let fresh = snapshot.core.scope().unwrap();
        snapshot.outbound_ui_preferences =
            PageData::ready(preferences(fresh.clone(), 5, "Beta fixture"));
        snapshot.revision += 1;
        fresh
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
        "the new owner's published search query filters the list"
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
            (old.clone(), SnapshotRevision::new(7), outbound("beta")),
            (fresh, SnapshotRevision::new(7), outbound("beta"))
        ],
    );
    assert!(
        owner
            .searches
            .lock()
            .unwrap()
            .iter()
            .all(|(scope, _, _)| scope == &old),
        "search writes retired with the old owner and never wrote the new owner"
    );
}
