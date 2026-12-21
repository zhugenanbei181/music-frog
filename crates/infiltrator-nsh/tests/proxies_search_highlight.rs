//! test-intent: behavior
//! Mounted owner-backed Proxies search: typed preference writes, owner
//! readback, queueing, refusal/retry, refresh and activation replacement.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::language::LanguagePreference;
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
    OutboundInventorySnapshot, OutboundInventoryState, OutboundSelectionSet,
    OutboundSelectionState, SelectionAvailability,
};
use lurker_core_contract::outbound::preferences::{
    OutboundUiPreferenceIntent, OutboundUiPreferencesSnapshot, OutboundUiPreferencesValues,
};
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{px, size};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tokio::sync::oneshot;

const WAIT: Duration = Duration::from_secs(5);
const NAV: &str = "id:shell-side-proxies";
const SEARCH: &str = "id:proxies-search";
const GROUP: &str = "id:proxies-group-title-relay";
const CEDAR: &str = "id:proxies-member-relay-cedar";
const BIRCH: &str = "id:proxies-member-relay-birch";
const WILLOW: &str = "id:proxies-member-relay-willow";
const EMPTY: &str = "text:No matching nodes";
const FEEDBACK: &str = "id:proxies-search-feedback";
const RETRY: &str = "id:proxies-search-retry";

fn outbound(id: &str) -> OutboundId {
    OutboundId::new(EngineId::concord(), id).unwrap()
}

fn inventory(scope: CoreScope, revision: u64) -> OutboundInventorySnapshot {
    OutboundInventorySnapshot::new(
        scope,
        SnapshotRevision::new(revision),
        OutboundInventoryState::Ready {
            entries: [
                ("relay", "Relay"),
                ("cedar", "Cedar"),
                ("birch", "Birch"),
                ("willow", "Willow"),
            ]
            .into_iter()
            .map(|(id, name)| OutboundSnapshot {
                id: outbound(id),
                display_name: Some(name.into()),
            })
            .collect(),
            collections: vec![OutboundSelectionSet {
                id: outbound("relay"),
                member_ids: ["cedar", "birch", "willow"]
                    .into_iter()
                    .map(outbound)
                    .collect(),
                availability: SelectionAvailability::Selectable,
                selection: OutboundSelectionState::Ready {
                    selected: outbound("cedar"),
                },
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

fn base_snapshot(session: u128, query: &str) -> SurfaceSnapshot {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic owner-backed search fixture"),
    );
    snapshot.failure = None;
    snapshot.core.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("proxy-search-highlight-fixture").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 3;
    snapshot.core.session_token = Some(SessionToken::new(session));
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    let scope = snapshot.core.scope().unwrap();
    snapshot.outbound_inventory = PageData::ready(inventory(scope.clone(), 7));
    snapshot.outbound_ui_preferences = PageData::ready(preferences(scope, 3, query));
    snapshot
}

fn launch() -> Headless {
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = size(px(1180.0), px(780.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for(NAV).unwrap();
    app.press(NAV).unwrap();
    app.wait_for(SEARCH).unwrap();
    app
}

fn show_all(app: &mut Headless) {
    for row in [GROUP, CEDAR, BIRCH, WILLOW] {
        app.wait_for(row).unwrap();
    }
    assert!(!app.screen().matches(EMPTY).unwrap());
}

struct AutoOwner {
    snapshot: Mutex<SurfaceSnapshot>,
    searches: Mutex<Vec<(CoreScope, SnapshotRevision, String)>>,
    refuse: AtomicBool,
}

impl AutoOwner {
    fn new(snapshot: SurfaceSnapshot) -> Self {
        Self {
            snapshot: Mutex::new(snapshot),
            searches: Mutex::new(Vec::new()),
            refuse: AtomicBool::new(false),
        }
    }

    fn set_refuse(&self, refuse: bool) {
        self.refuse.store(refuse, Ordering::SeqCst);
    }

    fn last_search(&self) -> Option<(CoreScope, SnapshotRevision, String)> {
        self.searches.lock().unwrap().last().cloned()
    }

    fn current_query(&self) -> String {
        self.snapshot
            .lock()
            .unwrap()
            .outbound_ui_preferences
            .data
            .as_ref()
            .unwrap()
            .search_query
            .clone()
    }

    fn rename_member(&self, id: &str, label: &str) {
        let mut snapshot = self.snapshot.lock().unwrap();
        let next = {
            let scope = snapshot.core.scope().unwrap();
            let current = snapshot.outbound_inventory.data.as_ref().unwrap();
            let OutboundInventoryState::Ready {
                mut entries,
                collections,
            } = current.inventory().clone()
            else {
                panic!("the test inventory must be ready");
            };
            entries
                .iter_mut()
                .find(|entry| entry.id == outbound(id))
                .unwrap()
                .display_name = Some(label.to_owned());
            OutboundInventorySnapshot::new(
                scope,
                SnapshotRevision::new(current.revision().value() + 1),
                OutboundInventoryState::Ready {
                    entries,
                    collections,
                },
            )
            .unwrap()
        };
        snapshot.revision += 1;
        snapshot.outbound_inventory = PageData::ready(next);
    }

    fn replace_activation(&self, session: u128, query: &str) {
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.core.session_token = Some(SessionToken::new(session));
        snapshot.core.generation += 1;
        let scope = snapshot.core.scope().unwrap();
        let next_inventory = {
            let current = snapshot.outbound_inventory.data.as_ref().unwrap();
            OutboundInventorySnapshot::new(
                scope.clone(),
                SnapshotRevision::new(current.revision().value() + 1),
                current.inventory().clone(),
            )
            .unwrap()
        };
        let next_preferences = preferences(scope, 1, query);
        snapshot.revision += 1;
        snapshot.outbound_inventory = PageData::ready(next_inventory);
        snapshot.outbound_ui_preferences = PageData::ready(next_preferences);
    }
}

#[async_trait]
impl NshHost for AutoOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("a search write must carry its rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        rendered: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let CommandIntent::ApplyOutboundUiPreference { request } = intent else {
            panic!("expected a typed search preference: {intent:?}");
        };
        let OutboundUiPreferenceIntent::SetSearchQuery(query) = request.intent() else {
            panic!("expected a search query intent: {:?}", request.intent());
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
        if self.refuse.load(Ordering::SeqCst) {
            return Err(PortError::Rejected(Failure::new(
                ErrorCode::Storage,
                "fixture search refused",
                true,
            )));
        }
        snapshot.revision += 1;
        snapshot.outbound_ui_preferences = PageData::ready(readback.clone());
        Ok(CommandResult::Produced {
            request_id: RequestId(snapshot.revision),
            output: Box::new(CommandOutput::OutboundUiPreferencesApplied(readback)),
        })
    }
}

fn mount_auto(owner: Arc<AutoOwner>) -> Headless {
    queue_host(owner);
    let mut app = launch();
    show_all(&mut app);
    app
}

fn wait_for_applied(app: &mut Headless, owner: &AutoOwner, query: &str) {
    app.wait_until("the owner applied the search query", WAIT, |_| {
        owner
            .last_search()
            .is_some_and(|(_, _, last)| last == query)
    })
    .unwrap();
    let _ = app.settle();
}

struct HeldCall {
    rendered: Option<CoreScope>,
    expected_revision: SnapshotRevision,
    query: String,
    terminal: oneshot::Sender<CommandResult>,
}

struct HeldOwner {
    snapshot: Mutex<SurfaceSnapshot>,
    calls: Sender<HeldCall>,
}

#[async_trait]
impl NshHost for HeldOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("a search write must carry its rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        rendered: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let CommandIntent::ApplyOutboundUiPreference { request } = intent else {
            panic!("expected a typed search preference: {intent:?}");
        };
        let OutboundUiPreferenceIntent::SetSearchQuery(query) = request.intent() else {
            panic!("expected a search query intent: {:?}", request.intent());
        };
        let (terminal, response) = oneshot::channel();
        self.calls
            .send(HeldCall {
                rendered,
                expected_revision: request.expected_revision(),
                query: query.clone(),
                terminal,
            })
            .unwrap();
        response
            .await
            .map_err(|error| PortError::Failed(error.to_string()))
    }
}

fn apply_held_readback(owner: &HeldOwner, query: &str) -> OutboundUiPreferencesSnapshot {
    let mut snapshot = owner.snapshot.lock().unwrap();
    let readback = next_preferences(
        snapshot.outbound_ui_preferences.data.as_ref().unwrap(),
        query.to_owned(),
    );
    snapshot.revision += 1;
    snapshot.outbound_ui_preferences = PageData::ready(readback.clone());
    readback
}

#[test]
fn mounted_proxies_search_uses_owner_readback_narrows_refreshes_and_clears() {
    let owner = Arc::new(AutoOwner::new(base_snapshot(1, "")));
    let mut app = mount_auto(owner.clone());
    let scope = owner.snapshot.lock().unwrap().core.scope().unwrap();

    app.type_text(SEARCH, "BiRcH").unwrap();
    wait_for_applied(&mut app, &owner, "BiRcH");
    app.wait_for(BIRCH).unwrap();
    app.wait_for_gone(CEDAR, WAIT).unwrap();
    app.wait_for_gone(WILLOW, WAIT).unwrap();
    assert_eq!(app.screen().input_text(SEARCH).unwrap(), Some("BiRcH"));
    let last = owner.last_search().unwrap();
    assert_eq!(last.0, scope);
    assert!(last.1 >= SnapshotRevision::new(3));

    let writes_before_refresh = owner.searches.lock().unwrap().len();
    owner.rename_member("cedar", "Birch Extra");
    app.wait_for(CEDAR).unwrap();
    app.wait_until(
        "the refreshed inventory is filtered by the published owner query",
        WAIT,
        |screen| {
            screen.matches("text:Birch Extra").unwrap()
                && screen.matches(WILLOW) == Ok(false)
                && screen.matches(BIRCH) == Ok(true)
        },
    )
    .unwrap();
    assert_eq!(app.screen().input_text(SEARCH).unwrap(), Some("BiRcH"));
    assert_eq!(
        owner.searches.lock().unwrap().len(),
        writes_before_refresh,
        "a fresh read recomputes from the published query without a new write"
    );

    app.clear(SEARCH).unwrap();
    wait_for_applied(&mut app, &owner, "");
    show_all(&mut app);
    assert_eq!(app.screen().input_text(SEARCH).unwrap(), Some(""));
    assert_eq!(owner.last_search().unwrap().2, "");
}

#[test]
fn mounted_proxies_search_reports_no_match_after_retrying_a_refused_query() {
    let owner = Arc::new(AutoOwner::new(base_snapshot(1, "")));
    let mut app = mount_auto(owner.clone());
    owner.set_refuse(true);
    app.type_text(SEARCH, "zzz-no-match").unwrap();
    app.wait_for(FEEDBACK).unwrap();
    app.wait_until(
        "the localized failure message names the owner refusal",
        WAIT,
        |screen| {
            screen
                .texts()
                .iter()
                .any(|text| text.contains("Search was not applied: fixture search refused"))
        },
    )
    .unwrap();
    assert_eq!(
        app.screen().input_text(SEARCH).unwrap(),
        Some("zzz-no-match")
    );
    assert!(app.screen().enabled(RETRY).unwrap());
    assert_eq!(owner.current_query(), "");
    show_all(&mut app);
    let attempts_before_retry = owner.searches.lock().unwrap().len();

    owner.set_refuse(false);
    app.press(RETRY).unwrap();
    app.wait_for(EMPTY).unwrap();
    for row in [GROUP, CEDAR, BIRCH, WILLOW] {
        app.wait_for_gone(row, WAIT).unwrap();
    }
    app.wait_for_gone(FEEDBACK, WAIT).unwrap();
    assert_eq!(
        app.screen().input_text(SEARCH).unwrap(),
        Some("zzz-no-match")
    );
    assert_eq!(owner.current_query(), "zzz-no-match");
    assert_eq!(owner.last_search().unwrap().2, "zzz-no-match");
    assert!(owner.searches.lock().unwrap().len() > attempts_before_retry);
}

#[test]
fn mounted_proxies_search_serializes_latest_input_after_pending_readback() {
    let (calls, received): (Sender<HeldCall>, Receiver<HeldCall>) = channel();
    let owner = Arc::new(HeldOwner {
        snapshot: Mutex::new(base_snapshot(1, "")),
        calls,
    });
    queue_host(owner.clone());
    let mut app = launch();
    show_all(&mut app);
    let scope = owner.snapshot.lock().unwrap().core.scope().unwrap();

    app.type_text(SEARCH, "birch").unwrap();
    let first = received.recv_timeout(WAIT).unwrap();
    assert_eq!(first.rendered.as_ref(), Some(&scope));
    assert_eq!(first.expected_revision, SnapshotRevision::new(3));
    assert!(!first.query.is_empty() && "birch".starts_with(&first.query));
    assert_eq!(app.screen().input_text(SEARCH).unwrap(), Some("birch"));

    app.type_text(SEARCH, "x").unwrap();
    assert_eq!(app.screen().input_text(SEARCH).unwrap(), Some("birchx"));
    assert!(
        received.recv_timeout(Duration::from_millis(120)).is_err(),
        "a pending write must not be joined by a concurrent request"
    );
    let first_readback = apply_held_readback(&owner, &first.query);
    assert_eq!(first_readback.revision(), SnapshotRevision::new(4));
    first
        .terminal
        .send(CommandResult::Produced {
            request_id: RequestId(10),
            output: Box::new(CommandOutput::OutboundUiPreferencesApplied(first_readback)),
        })
        .unwrap();
    app.wait_for(BIRCH).unwrap();
    app.wait_for_gone(CEDAR, WAIT).unwrap();
    app.wait_for_gone(WILLOW, WAIT).unwrap();
    assert_eq!(app.screen().input_text(SEARCH).unwrap(), Some("birchx"));
    let _ = app.settle();
    let second = received.recv_timeout(WAIT).unwrap();
    assert_eq!(second.query, "birchx");
    assert_eq!(second.expected_revision, SnapshotRevision::new(4));
    assert_eq!(second.rendered.as_ref(), Some(&scope));
    assert!(received.try_recv().is_err());

    let second_readback = apply_held_readback(&owner, "birchx");
    assert_eq!(second_readback.revision(), SnapshotRevision::new(5));
    second
        .terminal
        .send(CommandResult::Produced {
            request_id: RequestId(11),
            output: Box::new(CommandOutput::OutboundUiPreferencesApplied(second_readback)),
        })
        .unwrap();
    app.wait_for(EMPTY).unwrap();
    app.wait_for_gone(BIRCH, WAIT).unwrap();
    app.wait_for_gone(FEEDBACK, WAIT).unwrap();
    assert_eq!(app.screen().input_text(SEARCH).unwrap(), Some("birchx"));
}

#[test]
fn mounted_proxies_search_retires_old_input_when_the_activation_changes() {
    let owner = Arc::new(AutoOwner::new(base_snapshot(1, "")));
    let mut app = mount_auto(owner.clone());
    let old_scope = owner.snapshot.lock().unwrap().core.scope().unwrap();
    app.type_text(SEARCH, "birch").unwrap();
    wait_for_applied(&mut app, &owner, "birch");
    app.wait_for(BIRCH).unwrap();
    app.wait_for_gone(CEDAR, WAIT).unwrap();
    app.wait_for_gone(WILLOW, WAIT).unwrap();
    let old_writes = owner.searches.lock().unwrap().len();

    owner.replace_activation(2, "cedar");
    app.wait_until(
        "the replacement owner's query is observed without a stale write",
        WAIT,
        |screen| {
            screen.matches(CEDAR) == Ok(true)
                && screen.matches(BIRCH) == Ok(false)
                && screen.matches(WILLOW) == Ok(false)
                && screen.input_text(SEARCH).unwrap() == Some("cedar")
        },
    )
    .unwrap();
    assert_eq!(
        owner.searches.lock().unwrap().len(),
        old_writes,
        "a new activation must not receive the old search draft"
    );
    let new_scope = owner.snapshot.lock().unwrap().core.scope().unwrap();
    assert_ne!(old_scope, new_scope);

    app.clear(SEARCH).unwrap();
    wait_for_applied(&mut app, &owner, "");
    show_all(&mut app);
    let last = owner.last_search().unwrap();
    assert_eq!(last.0, new_scope);
    assert_eq!(last.2, "");
    assert!(
        owner
            .searches
            .lock()
            .unwrap()
            .iter()
            .take(old_writes)
            .all(|(scope, _, _)| scope == &old_scope)
    );
}
