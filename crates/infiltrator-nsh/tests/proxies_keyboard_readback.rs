//! test-intent: behavior
//! Actual compact Linux Proxies keyboard traversal. Only a synthetic owner
//! answers inventory reads/selection; no Core process, probe or network.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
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
use nsh_core::NodeId;
use nsh_core::geometry::{Points, Size, px, size};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(5);
const COMPACT: Size<Points> = size(px(720.0), px(480.0));
const SEARCH: &str = "id:proxies-search";
const CEDAR: &str = "id:proxies-select-relay-cedar";
const BIRCH: &str = "id:proxies-select-relay-birch";
const EXPAND: &str = "id:proxies-member-relay-birch >> text:Expand";
const COLLAPSE: &str = "id:proxies-member-relay-birch >> text:Collapse";
const BIRCH_NAME: &str = "Birch fixture";
const REPLACEMENT_NAME: &str = "Birch replacement";
const RETURNED_NAME: &str = "Birch returned";

fn outbound(id: &str) -> OutboundId {
    OutboundId::new(EngineId::concord(), id).unwrap()
}

fn inventory(
    scope: CoreScope,
    revision: u64,
    birch: Option<&str>,
    selected: OutboundId,
) -> OutboundInventorySnapshot {
    let display = [
        Some(("relay", "Fixture Relay")),
        Some(("cedar", "Cedar fixture")),
        birch.map(|name| ("birch", name)),
    ];
    let entries = display
        .into_iter()
        .flatten()
        .map(|(id, name)| OutboundSnapshot {
            id: outbound(id),
            display_name: Some(name.into()),
        })
        .collect();
    let member_ids = [Some("cedar"), birch.map(|_| "birch")]
        .into_iter()
        .flatten()
        .map(outbound)
        .collect();
    OutboundInventorySnapshot::new(
        scope,
        SnapshotRevision::new(revision),
        OutboundInventoryState::Ready {
            entries,
            collections: vec![OutboundSelectionSet {
                id: outbound("relay"),
                member_ids,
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

fn next_preferences(
    current: &OutboundUiPreferencesSnapshot,
    query: String,
) -> OutboundUiPreferencesSnapshot {
    OutboundUiPreferencesSnapshot::new(
        current.scope().clone(),
        SnapshotRevision::new(current.revision().value() + 1),
        OutboundUiPreferencesValues {
            search_query: query,
            favorite_outbound_ids: current.favorite_outbound_ids.clone(),
            group_order: current.group_order.clone(),
            collapsed_group_ids: current.collapsed_group_ids.clone(),
            sort_order: current.sort_order,
            health_filter: current.health_filter,
            layout: current.layout,
        },
    )
    .unwrap()
    .with_show_hidden_groups(current.show_hidden_groups)
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    selected: Mutex<Vec<(CoreScope, SnapshotRevision, OutboundId)>>,
    searches: Mutex<Vec<(CoreScope, SnapshotRevision, String)>>,
}

impl Owner {
    fn publish(&self, session: u64, revision: u64, birch: Option<&str>) {
        let mut snapshot = self.snapshot.lock().unwrap();
        let old = snapshot.core.scope().unwrap();
        snapshot.core.session_token = Some(SessionToken::new(u128::from(session)));
        snapshot.revision += 1;
        let scope = snapshot.core.scope().unwrap();
        if scope != old {
            snapshot.outbound_ui_preferences = PageData::ready(preferences(scope.clone(), 3, ""));
        }
        snapshot.outbound_inventory =
            PageData::ready(inventory(scope, revision, birch, outbound("cedar")));
    }
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("a selection must carry its rendered Core scope: {intent:?}");
    }

    async fn submit_rendered(
        &self,
        rendered: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        match intent {
            CommandIntent::ApplyOutboundUiPreference { request } => {
                let OutboundUiPreferenceIntent::SetSearchQuery(query) = request.intent() else {
                    panic!("unexpected preference intent: {:?}", request.intent());
                };
                let mut snapshot = self.snapshot.lock().unwrap();
                let scope = snapshot.core.scope().unwrap();
                assert_eq!(rendered.as_ref(), Some(&scope));
                let (expected, readback) = {
                    let current = snapshot.outbound_ui_preferences.data.as_ref().unwrap();
                    assert_eq!(current.scope(), &scope);
                    assert_eq!(request.expected_revision(), current.revision());
                    (current.revision(), next_preferences(current, query.clone()))
                };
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
                let current = snapshot.outbound_inventory.data.as_ref().unwrap();
                assert_eq!(rendered.as_ref(), Some(&scope));
                assert_eq!(current.scope(), &scope);
                assert_eq!(request.expected_revision(), current.revision());
                assert_eq!(request.collection_id(), &outbound("relay"));
                let OutboundSelectionIntent::Select(node) = request.intent() else {
                    panic!("not a concrete member selection");
                };
                assert_eq!(node, &outbound("birch"));
                self.selected.lock().unwrap().push((
                    scope.clone(),
                    current.revision(),
                    node.clone(),
                ));
                let observed = inventory(
                    scope,
                    current.revision().value() + 1,
                    Some(BIRCH_NAME),
                    node.clone(),
                );
                snapshot.revision += 1;
                snapshot.outbound_inventory = PageData::ready(observed.clone());
                Ok(CommandResult::Produced {
                    request_id: RequestId(snapshot.revision),
                    output: Box::new(CommandOutput::OutboundInventory(observed)),
                })
            }
            other => panic!("only synthetic search/selection are allowed: {other:?}"),
        }
    }
}

fn root_size(screen: &Screen) -> Option<Size<Points>> {
    let nodes = screen.layout_nodes();
    let mut root = nodes
        .iter()
        .find(|node| node.test_id.as_deref() == Some("shell-workspace"))?;
    while let Some(parent) = nodes.iter().find(|node| node.id == root.parent) {
        root = parent;
    }
    Some(root.bounds.size)
}

fn mounted() -> (Headless, Arc<Owner>, CoreScope) {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic keyboard-only Proxies owner"),
    );
    snapshot.failure = None;
    snapshot.core.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("fixture-proxy-keyboard").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 3;
    snapshot.core.session_token = Some(SessionToken::new(41));
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    let scope = snapshot.core.scope().unwrap();
    snapshot.outbound_inventory = PageData::ready(inventory(
        scope.clone(),
        7,
        Some(BIRCH_NAME),
        outbound("cedar"),
    ));
    snapshot.outbound_ui_preferences = PageData::ready(preferences(scope.clone(), 3, ""));
    let owner = Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        selected: Mutex::new(Vec::new()),
        searches: Mutex::new(Vec::new()),
    });
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = size(px(1180.), px(780.));
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:shell-side-proxies").unwrap();
    app.press("id:shell-side-proxies").unwrap();
    app.wait_for(SEARCH).unwrap();
    app.wait_for(CEDAR).unwrap();
    app.wait_for(BIRCH).unwrap();
    app.set_viewport(COMPACT).unwrap();
    app.wait_until("actual Linux root is 720×480", WAIT, |screen| {
        root_size(screen) == Some(COMPACT)
    })
    .unwrap();
    (app, owner, scope)
}

fn stops_between(screen: &Screen, from: NodeId, to: NodeId) -> usize {
    let nodes = screen.layout_nodes();
    let after = nodes.iter().position(|node| node.id == from).unwrap() + 1;
    let before = nodes.iter().position(|node| node.id == to).unwrap();
    assert!(
        after <= before,
        "source control must precede target in layout"
    );
    nodes[after..=before]
        .iter()
        .filter(|node| {
            !node.hidden && screen.press_target(&format!("view:{}", node.id)) == Ok(Some(node.id))
        })
        .count()
}

fn tab_to(app: &mut Headless, from: NodeId, to: NodeId) {
    let stops = stops_between(app.screen(), from, to);
    for _ in 0..stops {
        app.press_key("Tab").unwrap();
    }
}

fn shift_tab_to(app: &mut Headless, from: NodeId, to: NodeId) {
    let stops = stops_between(app.screen(), from, to);
    for _ in 0..stops {
        app.press_key("shift+tab").unwrap();
    }
}

fn tab_from_filtered_search(app: &mut Headless) {
    if app.screen().input_text(SEARCH).unwrap() != Some("") {
        app.clear(SEARCH).unwrap();
    }
    app.type_text(SEARCH, "birch").unwrap();
    assert_eq!(app.screen().input_text(SEARCH).unwrap(), Some("birch"));
    app.wait_for_gone(CEDAR, WAIT).unwrap();
    app.wait_for(BIRCH).unwrap();
    app.wait_for(EXPAND).unwrap();
    let from = app.screen().id(SEARCH).unwrap();
    let to = app.screen().press_target(BIRCH).unwrap().unwrap();
    tab_to(app, from, to);
}

fn same_member_keyboard_select_readback(app: &mut Headless, owner: &Owner, scope: &CoreScope) {
    app.press_key("Enter").unwrap();
    app.wait_until(
        "the selected Birch member and group readback both arrived",
        WAIT,
        |screen| {
            screen.matches("text:Selected: Birch fixture") == Ok(true)
                && screen.selected(BIRCH) == Ok(true)
        },
    )
    .unwrap();
    assert_eq!(
        owner.selected.lock().unwrap().as_slice(),
        &[(scope.clone(), SnapshotRevision::new(7), outbound("birch"))],
        "the actual first Tab/Enter must select only the observed Birch member"
    );
}

#[test]
fn mounted_proxy_selection_readback_keeps_keyboard_at_the_same_members_next_control() {
    let (mut app, owner, scope) = mounted();
    tab_from_filtered_search(&mut app);
    let before = app.screen().id(BIRCH).unwrap();
    same_member_keyboard_select_readback(&mut app, &owner, &scope);
    let after = app.screen().id(BIRCH).unwrap();
    // No traversal reset or pointer refocus. The next control after the
    // selected member is its existing read-only Details disclosure.
    let from = app.screen().press_target(BIRCH).unwrap().unwrap();
    let to = app.screen().press_target(EXPAND).unwrap().unwrap();
    tab_to(&mut app, from, to);
    app.press_key("Enter").unwrap();
    let _ = app.settle();
    let disclosure = app.screen().matches(COLLAPSE).unwrap();
    let body = app.screen().matches("text:Protocol").unwrap();
    assert_eq!(owner.selected.lock().unwrap().len(), 1, "details are local");
    assert!(
        disclosure && body,
        "after the same member readback one more Tab/Enter should open its details (select control {before:?}->{after:?}; disclosure={disclosure}; detail body={body}); mounted: {:?}",
        app.screen().texts()
    );
}

#[test]
fn mounted_proxy_keyboard_does_not_follow_a_replaced_owner_or_a_removed_member() {
    let (mut app, owner, _) = mounted();
    tab_from_filtered_search(&mut app);
    // Atomic replacement (same group/member IDs and revision). Keeping the
    // first member's focus across an owner epoch would now select a different
    // owner on Enter, which must require a fresh explicit focus instead.
    owner.publish(42, 7, Some(REPLACEMENT_NAME));
    app.wait_for("text:Birch replacement").unwrap();
    app.press_key("Enter").unwrap();
    app.run_for(Duration::from_millis(160)).unwrap();
    assert!(owner.selected.lock().unwrap().is_empty());
    assert!(!app.screen().matches(COLLAPSE).unwrap());

    tab_from_filtered_search(&mut app);
    owner.publish(42, 8, None);
    app.wait_for_gone(BIRCH, WAIT).unwrap();
    app.wait_for("text:No matching nodes").unwrap();
    owner.publish(42, 9, Some(RETURNED_NAME));
    app.wait_for("text:Birch returned").unwrap();
    app.press_key("Enter").unwrap();
    app.run_for(Duration::from_millis(160)).unwrap();
    assert!(owner.selected.lock().unwrap().is_empty());
    assert!(!app.screen().matches(COLLAPSE).unwrap());
}

fn details_are_open(screen: &Screen) -> bool {
    let expanded = screen.matches(COLLAPSE).unwrap();
    assert_ne!(expanded, screen.matches(EXPAND).unwrap());
    assert_eq!(expanded, screen.matches("text:Protocol").unwrap());
    expanded
}

fn focus_local_disclosure(app: &mut Headless) {
    tab_from_filtered_search(app);
    // Reach the rendered member's existing Details button by keyboard.
    let from = app.screen().press_target(BIRCH).unwrap().unwrap();
    let to = app.screen().press_target(EXPAND).unwrap().unwrap();
    tab_to(app, from, to);
}

fn open_focused_details(app: &mut Headless) {
    app.press_key("Enter").unwrap();
    app.wait_until(
        "the local disclosure and its detail body opened",
        WAIT,
        |screen| {
            screen.matches(COLLAPSE) == Ok(true) && screen.matches("text:Protocol") == Ok(true)
        },
    )
    .unwrap();
}

#[test]
fn mounted_proxy_detail_can_open_and_close_with_successive_enter_on_the_same_keyboard_target() {
    let (mut app, owner, _) = mounted();
    focus_local_disclosure(&mut app);
    let before = app.screen().press_target(EXPAND).unwrap();
    open_focused_details(&mut app);
    let after = app.screen().press_target(COLLAPSE).unwrap();
    assert!(before.is_some() && after.is_some());
    assert!(
        owner.selected.lock().unwrap().is_empty(),
        "the positively observed open was local"
    );

    // The field was just opened from the keyboard. With no extra tab,
    // pointer or owner update, the same keyboard control should close it.
    app.press_key("Enter").unwrap();
    app.run_for(Duration::from_millis(160)).unwrap();
    let open = details_are_open(app.screen());
    assert!(owner.selected.lock().unwrap().is_empty());
    assert!(
        !open,
        "the second Enter did not close the same local disclosure after it opened (pressable {before:?}->{after:?}, Protocol still mounted: {}); no selection sent",
        app.screen().matches("text:Protocol").unwrap()
    );
}

#[test]
fn mounted_proxy_detail_focus_does_not_transfer_when_the_open_members_scope_or_row_is_retired() {
    let (mut app, owner, _) = mounted();
    focus_local_disclosure(&mut app);
    open_focused_details(&mut app);

    // Keep the IDs/revision but publish a different Core epoch in one sample.
    // The previous activation's open details must not give the new row its
    // focus, even if the newly rendered member is also named Birch.
    owner.publish(42, 7, Some(REPLACEMENT_NAME));
    app.wait_for("text:Birch replacement").unwrap();
    app.wait_for(EXPAND).unwrap();
    app.wait_for_gone("text:Protocol", WAIT).unwrap();
    app.press_key("Enter").unwrap();
    app.run_for(Duration::from_millis(160)).unwrap();
    assert!(!details_are_open(app.screen()));
    assert!(owner.selected.lock().unwrap().is_empty());

    focus_local_disclosure(&mut app);
    open_focused_details(&mut app);
    owner.publish(42, 8, None);
    app.wait_for_gone(BIRCH, WAIT).unwrap();
    app.wait_for("text:No matching nodes").unwrap();
    app.wait_for_gone("text:Protocol", WAIT).unwrap();
    owner.publish(42, 9, Some(RETURNED_NAME));
    app.wait_for("text:Birch returned").unwrap();
    app.wait_until(
        "the returned local disclosure is rendered coherently",
        WAIT,
        |screen| {
            let open = screen.matches(COLLAPSE) == Ok(true);
            let closed = screen.matches(EXPAND) == Ok(true);
            open != closed && open == (screen.matches("text:Protocol") == Ok(true))
        },
    )
    .unwrap();
    // Whether the same owner's reopened row remembers expansion is separate
    // from focus: Enter without a fresh Tab must not toggle either state.
    let before = details_are_open(app.screen());
    app.press_key("Enter").unwrap();
    app.run_for(Duration::from_millis(160)).unwrap();
    assert_eq!(details_are_open(app.screen()), before);
    assert!(owner.selected.lock().unwrap().is_empty());
}

#[path = "proxies_keyboard_readback/shared_member.rs"]
mod shared_member;

#[test]
fn filtering_out_and_restoring_a_disclosure_does_not_steal_search_typing_or_submit() {
    let (mut app, owner, _) = mounted();
    focus_local_disclosure(&mut app);
    open_focused_details(&mut app);
    // Return to the search field entirely with the keyboard. We prove which
    // control owns focus by reading the actual text after a printable key,
    // not by selecting the input with a test helper.
    let from = app.screen().id(SEARCH).unwrap();
    let focused_details = app.screen().press_target(COLLAPSE).unwrap().unwrap();
    shift_tab_to(&mut app, from, focused_details);
    for suffix in ["x", "z"] {
        app.press_key(suffix).unwrap();
        assert_eq!(
            app.screen().input_text(SEARCH).unwrap(),
            Some(format!("birch{suffix}").as_str())
        );
        app.wait_for_gone(BIRCH, WAIT).unwrap();
        app.wait_for("text:No matching nodes").unwrap();
        assert!(!app.screen().shows("Protocol"));
        app.press_key("backspace").unwrap();
        assert_eq!(app.screen().input_text(SEARCH).unwrap(), Some("birch"));
        app.wait_for(BIRCH).unwrap();
        app.wait_until(
            "a restored disclosure reports one coherent state",
            WAIT,
            |screen| {
                let expanded = screen.matches(COLLAPSE) == Ok(true);
                let closed = screen.matches(EXPAND) == Ok(true);
                expanded != closed && expanded == screen.shows("Protocol")
            },
        )
        .unwrap();
    }
    // Only deliberate Tab traversal may activate the restored row.
    let was_open = details_are_open(app.screen());
    let from = app.screen().id(SEARCH).unwrap();
    let target = if was_open { COLLAPSE } else { EXPAND };
    let to = app.screen().press_target(target).unwrap().unwrap();
    tab_to(&mut app, from, to);
    app.press_key("Enter").unwrap();
    app.wait_until(
        "fresh keyboard traversal toggles the restored disclosure",
        WAIT,
        |screen| {
            screen.matches(COLLAPSE) == Ok(!was_open)
                && screen.matches(EXPAND) == Ok(was_open)
                && screen.shows("Protocol") != was_open
        },
    )
    .unwrap();
    assert!(owner.selected.lock().unwrap().is_empty());
}
