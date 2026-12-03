//! test-intent: behavior
//! Application session changes retire legacy facts; delayed/unscoped reads cannot reintroduce them.
use crate::state::AppState;
use crate::state::runtime::ProxyGroupOrderDialogState;
use crate::state::runtime::ProxyGroupOrderDialogState::Closed;
use crate::test_mounts::command_harness::{
    RecordingHandler, install_lifecycle_test_capabilities, install_test_core_capabilities,
};
use crate::test_mounts::execute_at_observed_scope;
use crate::test_mounts::identified_core_application::identified_core_application;
use crate::test_mounts::outbound_fixtures::{
    OutboundFixture, OutboundFixtureInput, OutboundMemberFixture,
};
use crate::types::message::bus::Message;
use infiltrator_application::core_application::CoreApplication;
use infiltrator_composition::capture_fixtures::populate_logs;
use infiltrator_composition::surface_reader::ProductSurfaceReader;
use infiltrator_composition::tokio_application_runtime;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::core_capabilities::{CoreOperation, OutboundOperation};
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_iced::state::proxy_search::ProxySearchPhase;
use infiltrator_ports::surface::SurfaceReader;
use infiltrator_test_support::connection_grouping_fixtures::grouping_observation;
use infiltrator_test_support::log_capture_fixtures::LogCaptureProcess;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::outbound::details::OutboundHealthObservation;
use lurker_core_contract::outbound::details::OutboundObservation;
use lurker_core_contract::outbound::details::OutboundProbeAvailability;
use lurker_core_contract::outbound::preferences::OutboundHealthFilter;
use lurker_core_contract::outbound::preferences::OutboundLayout;
use lurker_core_contract::outbound::preferences::OutboundSortOrder;
use lurker_core_contract::outbound::preferences::OutboundUiPreferenceIntent;
use lurker_core_contract::outbound::preferences::OutboundUiPreferencesSnapshot;
use lurker_core_contract::outbound::preferences::OutboundUiPreferencesValues;
use lurker_core_contract::outbound::{
    details::OutboundSnapshot,
    identity::{OutboundId, SnapshotRevision},
    inventory::{
        OutboundGroupVisibility, OutboundInventorySnapshot, OutboundInventoryState,
        OutboundPreferredSelectionState, OutboundSelectionSet, OutboundSelectionState,
        SelectionAvailability,
    },
    probe::OutboundSelectionRequest,
};
use lurker_core_contract::page::{PageData, PageStatus};
use std::sync::Arc;
use tokio::runtime::Builder;

fn inventory(
    scope: &CoreScope,
    revision: u64,
    availability: SelectionAvailability,
) -> OutboundInventorySnapshot {
    let engine = scope.identity.engine.clone();
    let group = OutboundId::new(engine.clone(), "PROXY").unwrap();
    let first = OutboundId::new(engine.clone(), "node-a").unwrap();
    let second = OutboundId::new(engine, "node-b").unwrap();
    OutboundInventorySnapshot::new(
        scope.clone(),
        SnapshotRevision::new(revision),
        OutboundInventoryState::Ready {
            entries: vec![
                OutboundSnapshot {
                    id: first.clone(),
                    display_name: Some("Node A".into()),
                },
                OutboundSnapshot {
                    id: second.clone(),
                    display_name: Some("Node B".into()),
                },
            ],
            collections: vec![OutboundSelectionSet {
                id: group,
                member_ids: vec![first.clone(), second],
                hidden: OutboundGroupVisibility::Visible,
                availability,
                preferred: OutboundPreferredSelectionState::Unsupported,
                selection: OutboundSelectionState::Ready { selected: first },
            }],
        },
    )
    .unwrap()
}

fn inventory_with_two_collections(scope: &CoreScope, revision: u64) -> OutboundInventorySnapshot {
    let engine = scope.identity.engine.clone();
    let group = OutboundId::new(engine.clone(), "PROXY").unwrap();
    let second_group = OutboundId::new(engine.clone(), "SECOND").unwrap();
    let first = OutboundId::new(engine.clone(), "node-a").unwrap();
    let second = OutboundId::new(engine, "node-b").unwrap();
    OutboundInventorySnapshot::new(
        scope.clone(),
        SnapshotRevision::new(revision),
        OutboundInventoryState::Ready {
            entries: vec![
                OutboundSnapshot {
                    id: first.clone(),
                    display_name: Some("Node A".into()),
                },
                OutboundSnapshot {
                    id: second.clone(),
                    display_name: Some("Node B".into()),
                },
            ],
            collections: vec![
                OutboundSelectionSet {
                    id: group,
                    member_ids: vec![first.clone(), second.clone()],
                    hidden: OutboundGroupVisibility::Visible,
                    availability: SelectionAvailability::Selectable,
                    preferred: OutboundPreferredSelectionState::Unsupported,
                    selection: OutboundSelectionState::Ready {
                        selected: first.clone(),
                    },
                },
                OutboundSelectionSet {
                    id: second_group,
                    member_ids: vec![second.clone()],
                    hidden: OutboundGroupVisibility::Visible,
                    availability: SelectionAvailability::Selectable,
                    preferred: OutboundPreferredSelectionState::Unsupported,
                    selection: OutboundSelectionState::Ready { selected: second },
                },
            ],
        },
    )
    .unwrap()
}

fn product_state(
    inventory_page: impl FnOnce(&CoreScope) -> PageData<OutboundInventorySnapshot>,
    core_operations: impl IntoIterator<Item = CoreOperation>,
) -> (AppState, CoreApplication, CoreScope, Arc<RecordingHandler>) {
    let core = identified_core_application();
    install_test_core_capabilities(&core, core_operations);
    let handler = Arc::new(RecordingHandler::default());
    core.install_command_handler(handler.clone());
    let scope = core.snapshot().scope().expect("identified core scope");
    let mut state = AppState::empty();
    state.attach_product_application(core.clone());
    state.shell.demo = false;

    let mut snapshot = SurfaceSnapshot::unavailable(
        SurfaceKind::IcedDesktop,
        HostKind::Desktop,
        Failure::unsupported("unrelated page capability"),
    );
    snapshot.core = core.snapshot();
    snapshot.generation = snapshot.core.generation;
    snapshot.revision = 1;
    snapshot.outbound_inventory = inventory_page(&scope);
    let preference_fixture = OutboundFixture::new(OutboundFixtureInput {
        scope: &scope,
        revision: 41,
        members: &[
            OutboundMemberFixture {
                id: "node-a",
                display_name: "Node A",
                health: OutboundHealthObservation::Unknown,
                latency_ms: None,
                probe_availability: OutboundProbeAvailability::Unknown,
            },
            OutboundMemberFixture {
                id: "node-b",
                display_name: "Node B",
                health: OutboundHealthObservation::Unknown,
                latency_ms: None,
                probe_availability: OutboundProbeAvailability::Unknown,
            },
        ],
        selected: Some("node-a"),
        favorites: &[],
        health_filter: OutboundHealthFilter::All,
        sort_order: OutboundSortOrder::LatencyAscending,
        layout: OutboundLayout::Grid,
    });
    snapshot.outbound_details = PageData::unavailable(Failure::unsupported(
        "outbound details have not been observed for this test core",
    ));
    snapshot.outbound_ui_preferences = PageData::ready(preference_fixture.preferences);
    assert!(state.apply_shared_surface_snapshot(snapshot));
    (state, core, scope, handler)
}

fn outbound_preferences(
    scope: &CoreScope,
    revision: u64,
    search_query: &str,
    favorite_ids: &[&str],
    health_filter: OutboundHealthFilter,
    sort_order: OutboundSortOrder,
    layout: OutboundLayout,
) -> OutboundUiPreferencesSnapshot {
    let favorite_outbound_ids = favorite_ids
        .iter()
        .map(|value| OutboundId::new(scope.identity.engine.clone(), *value).unwrap())
        .collect();
    OutboundUiPreferencesSnapshot::new(
        scope.clone(),
        SnapshotRevision::new(revision),
        OutboundUiPreferencesValues {
            search_query: search_query.to_owned(),
            favorite_outbound_ids,
            group_order: Vec::new(),
            collapsed_group_ids: Vec::new(),
            sort_order,
            health_filter,
            layout,
        },
    )
    .unwrap()
}

fn terminal(task: iced::Task<Message>) -> Message {
    use futures_util::StreamExt;
    use iced_runtime::Action;
    use iced_runtime::task::into_stream;

    Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let mut stream = into_stream(task).expect("outbound command task");
            let Some(Action::Output(message)) = stream.next().await else {
                panic!("outbound command must deliver a terminal message")
            };
            assert!(stream.next().await.is_none());
            message
        })
}

#[test]
fn composed_snapshot_retires_demo_rows_and_rejects_reads_from_the_previous_core_session() {
    let runtime = tokio_application_runtime().unwrap();
    let process = Arc::new(LogCaptureProcess::default());
    let core = CoreApplication::new(process.clone(), process, runtime.clone());
    install_lifecycle_test_capabilities(&core);
    let producing = core.clone();
    runtime.block_on(Box::pin(async move {
        populate_logs(&producing).await.unwrap();
    }));
    let reader = ProductSurfaceReader::new(
        Arc::new(core.clone()),
        SurfaceKind::IcedDesktop,
        HostKind::Desktop,
    );
    let (mut state, _) = AppState::new();
    let _ = state.update(Message::ConnectionsReceived(grouping_observation()));
    assert_eq!(state.diag.connections_model.source_count(), 9);
    state.attach_product_application(core.clone());
    state.shell.demo = false;
    let first_scope = core.snapshot().scope().expect("initial product scope");
    let first_inventory = inventory(&first_scope, 31, SelectionAvailability::Selectable);
    state
        .runtime
        .filtered_groups
        .push(("old-demo-group".into(), vec!["old-demo".into()]));
    let publish = |state: &mut AppState, typed_inventory: Option<OutboundInventorySnapshot>| {
        let snapshot = Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(reader.read())
            .unwrap();
        let mut snapshot = snapshot;
        if let Some(inventory) = typed_inventory {
            snapshot.outbound_inventory = PageData::ready(inventory);
        }
        assert!(state.apply_shared_surface_snapshot(snapshot));
    };
    publish(&mut state, Some(first_inventory.clone()));
    assert!(
        !state
            .runtime
            .filtered_groups
            .iter()
            .any(|(name, _)| name == "old-demo-group")
    );
    assert!(state.diag.connections.is_none());
    assert_eq!(state.diag.connections_model.source_count(), 0);
    assert_eq!(
        state.runtime.filtered_groups,
        vec![(
            "PROXY".to_owned(),
            vec!["node-a".to_owned(), "node-b".to_owned()]
        )],
        "the product view contains only the typed inventory's outbound IDs"
    );
    assert_eq!(
        state.runtime.proxy_groups[0]
            .proxies
            .iter()
            .map(|member| member.search_name())
            .collect::<Vec<_>>(),
        ["Node A", "Node B"],
        "typed inventory display names remain visible"
    );
    assert_eq!(
        state.runtime.outbound_inventory.data.as_ref(),
        Some(&first_inventory),
        "same-session owner snapshots retain the typed outbound observation"
    );
    let restarting = core.clone();
    runtime.block_on(Box::pin(async move {
        execute_at_observed_scope(&restarting, CommandIntent::RestartCore)
            .await
            .into_unit()
            .unwrap();
    }));
    publish(&mut state, None);
    assert!(
        !state
            .runtime
            .filtered_groups
            .iter()
            .any(|(name, _)| name == "old-demo-group")
    );
    assert!(
        state
            .runtime
            .outbound_inventory
            .data
            .as_ref()
            .is_none_or(|inventory| inventory.scope() != &first_scope)
    );
    let stale_inventory = inventory(&first_scope, 32, SelectionAvailability::Selectable);
    let _ = state.update(Message::OutboundInventoryReadFinished {
        requested_scope: Some(first_scope.clone()),
        terminal_scope: Some(first_scope.clone()),
        result: Ok(stale_inventory),
    });
    assert!(
        state
            .runtime
            .outbound_inventory
            .data
            .as_ref()
            .is_none_or(|inventory| inventory.scope() != &first_scope)
    );
    let current = core.snapshot();
    let current_scope = current.scope().expect("restarted product scope");
    let current_inventory = inventory(&current_scope, 1, SelectionAvailability::Selectable);
    let mut current_surface = SurfaceSnapshot::unavailable(
        SurfaceKind::IcedDesktop,
        HostKind::Desktop,
        Failure::unsupported("unrelated surface page"),
    );
    current_surface.core = current;
    current_surface.generation = current_surface.core.generation;
    current_surface.revision = state
        .surface
        .latest()
        .map_or(1, |latest| latest.revision + 1);
    current_surface.outbound_inventory = PageData::ready(current_inventory.clone());
    assert!(state.apply_shared_surface_snapshot(current_surface));
    assert_eq!(
        state.runtime.outbound_inventory.data.as_ref(),
        Some(&current_inventory)
    );
    assert!(
        !state
            .runtime
            .filtered_groups
            .iter()
            .any(|(name, _)| name == "old-demo-group")
    );
    let closing = core.clone();
    runtime.block_on(Box::pin(async move {
        closing.close().await.unwrap();
    }));
}

#[test]
fn product_proxy_page_does_not_fall_back_to_legacy_groups_when_inventory_is_unavailable() {
    let failure = Failure::new(ErrorCode::NotReady, "inventory has not been observed", true);
    let (state, _, _, _) = product_state(
        |_| PageData::unavailable(failure.clone()),
        [CoreOperation::Outbound(OutboundOperation::Select)],
    );

    assert!(state.runtime.proxy_groups.is_empty());
    assert!(state.runtime.filtered_groups.is_empty());
    assert_eq!(
        state.runtime.outbound_inventory.status,
        PageStatus::Unavailable { failure }
    );
    assert!(state.runtime.outbound_inventory.data.is_none());
    assert!(
        state
            .outbound_selection_message("legacy-group", "legacy-node")
            .is_none()
    );
}

#[test]
fn product_proxy_selection_captures_the_accepted_scope_and_inventory_revision() {
    let (mut state, _, scope, _) = product_state(
        |scope| PageData::ready(inventory(scope, 41, SelectionAvailability::Selectable)),
        [CoreOperation::Outbound(OutboundOperation::Select)],
    );
    let group = &state.runtime.proxy_groups[0];
    assert_eq!(group.name, "PROXY");
    assert_eq!(group.current(), Some("node-a"));
    let member = group
        .proxies
        .iter()
        .find(|member| member.name == "node-b")
        .expect("typed member row");
    assert_eq!(member.display_name.as_deref(), Some("Node B"));
    assert_eq!(member.protocol_display_name, None);
    assert_eq!(member.health, OutboundHealthObservation::Unknown);
    assert_eq!(member.current_latency_ms, OutboundObservation::Unknown);
    assert_eq!(member.features, OutboundObservation::Unknown);

    let message = state
        .outbound_selection_message("PROXY", "node-b")
        .expect("selectable typed outbound");
    let Message::SelectOutbound {
        scope: captured_scope,
        request,
    } = message.clone()
    else {
        panic!("the proxy page must produce a typed outbound selection")
    };
    assert_eq!(captured_scope, scope);
    assert_eq!(request.collection_id().value(), "PROXY");
    assert_eq!(
        request
            .target_outbound()
            .expect("selection has a target")
            .value(),
        "node-b"
    );
    assert_eq!(request.expected_revision(), SnapshotRevision::new(41));

    let mut newer = state.surface.latest().unwrap().clone();
    newer.revision += 1;
    newer.outbound_inventory =
        PageData::ready(inventory(&scope, 42, SelectionAvailability::Unsupported));
    assert!(state.apply_shared_surface_snapshot(newer));
    assert_eq!(
        state.runtime.proxy_groups[0].availability,
        SelectionAvailability::Unsupported
    );
    assert!(
        state
            .outbound_selection_message("PROXY", "node-b")
            .is_none()
    );
    assert_eq!(state.update(message).units(), 0);
}

#[test]
fn product_proxy_selection_dispatches_only_the_typed_outbound_intent() {
    let (mut state, _, scope, handler) = product_state(
        |scope| PageData::ready(inventory(scope, 51, SelectionAvailability::Selectable)),
        [CoreOperation::Outbound(OutboundOperation::Select)],
    );
    *handler.1.lock().unwrap() = Some(Failure::new(
        ErrorCode::Network,
        "selection command rejected for this fixture",
        true,
    ));
    let Message::SelectOutbound {
        scope: captured_scope,
        request,
    } = state
        .outbound_selection_message("PROXY", "node-b")
        .expect("typed selection request")
    else {
        panic!("the proxy page must emit SelectOutbound")
    };
    assert_eq!(captured_scope, scope);

    let terminal = terminal(state.update(Message::SelectOutbound {
        scope: captured_scope.clone(),
        request: request.clone(),
    }));
    let Message::OutboundSelectionFinished {
        scope: result_scope,
        request: finished_request,
        terminal_scope,
        result,
    } = terminal
    else {
        panic!("typed selection must receive a correlated terminal")
    };
    assert_eq!(result_scope, captured_scope);
    assert_eq!(terminal_scope, Some(scope));
    assert_eq!(finished_request, request);
    assert_eq!(request.expected_revision(), SnapshotRevision::new(51));
    assert!(result.is_err());
    assert!(matches!(
        handler.0.lock().unwrap().as_slice(),
        [CommandIntent::SelectOutbound { request: recorded }]
            if recorded == &request
    ));
}

#[path = "proxy_scope/ingress_tests.rs"]
mod ingress_tests;
