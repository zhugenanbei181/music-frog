//! test-intent: behavior
//! A real compact Proxies keyboard journey. The owner only accepts typed
//! Birch favorite intents and publishes a synthetic readback; there is no
//! actual proxy, selection, probe, OS setting, or persisted preference.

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
    OutboundFavoriteState, OutboundLayout, OutboundSortOrder, OutboundUiPreferenceIntent,
    OutboundUiPreferencesSnapshot, OutboundUiPreferencesValues,
};
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{Points, Size, px, size};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tokio::sync::Notify;

const WAIT: Duration = Duration::from_secs(5);
const COMPACT: Size<Points> = size(px(720.0), px(480.0));
const SEARCH: &str = "id:proxies-search";
const FAVORITE: &str = "id:proxies-member-relay-birch >> text:Favorite";
const ALPHABETICAL: [&str; 3] = ["alder", "birch", "willow"];
const BIRCH_FIRST: [&str; 3] = ["birch", "alder", "willow"];
const QUERY: &str = "fixture";
const PREFERENCES: u64 = 11;

fn outbound(id: &str) -> OutboundId {
    OutboundId::new(EngineId::concord(), id).unwrap()
}

fn inventory(scope: CoreScope, revision: u64, birch_label: &str) -> OutboundInventorySnapshot {
    OutboundInventorySnapshot::new(
        scope,
        SnapshotRevision::new(revision),
        OutboundInventoryState::Ready {
            entries: [
                ("relay", "Policy Relay"),
                ("alder", "Alder fixture"),
                ("birch", birch_label),
                ("willow", "Willow fixture"),
            ]
            .into_iter()
            .map(|(id, label)| OutboundSnapshot {
                id: outbound(id),
                display_name: Some(label.into()),
            })
            .collect(),
            collections: vec![OutboundSelectionSet {
                id: outbound("relay"),
                // The ready preference orders the members by name, not by
                // this deliberately different authored sequence.
                member_ids: ["willow", "alder", "birch"]
                    .into_iter()
                    .map(outbound)
                    .collect(),
                availability: SelectionAvailability::Selectable,
                selection: OutboundSelectionState::Ready {
                    selected: outbound("alder"),
                },
                hidden: Default::default(),
                preferred: Default::default(),
            }],
        },
    )
    .unwrap()
}

fn preferences(
    scope: CoreScope,
    revision: u64,
    state: OutboundFavoriteState,
) -> OutboundUiPreferencesSnapshot {
    OutboundUiPreferencesSnapshot::new(
        scope,
        SnapshotRevision::new(revision),
        OutboundUiPreferencesValues {
            sort_order: OutboundSortOrder::NameAscending,
            layout: OutboundLayout::CompactList,
            favorite_outbound_ids: if state == OutboundFavoriteState::Pinned {
                vec![outbound("birch")]
            } else {
                Vec::new()
            },
            ..Default::default()
        },
    )
    .unwrap()
}

fn next_preferences(
    current: &OutboundUiPreferencesSnapshot,
    revision: SnapshotRevision,
    search_query: String,
    favorite_outbound_ids: Vec<OutboundId>,
) -> OutboundUiPreferencesSnapshot {
    OutboundUiPreferencesSnapshot::new(
        current.scope().clone(),
        revision,
        OutboundUiPreferencesValues {
            search_query,
            favorite_outbound_ids,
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

type SearchCall = (CoreScope, SnapshotRevision, String);
type FavoriteCall = (CoreScope, SnapshotRevision, OutboundFavoriteState);

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    calls: Mutex<Vec<FavoriteCall>>,
    searches: Mutex<Vec<SearchCall>>,
    publish_receipt: Notify,
}

impl Owner {
    fn publish_member_label(&self, session: u128, revision: u64, label: &str) {
        let mut snapshot = self.snapshot.lock().unwrap();
        let old = snapshot.core.scope().unwrap();
        snapshot.core.session_token = Some(SessionToken::new(session));
        let scope = snapshot.core.scope().unwrap();
        snapshot.revision += 1;
        snapshot.outbound_inventory = PageData::ready(inventory(scope.clone(), revision, label));
        if scope != old {
            snapshot.outbound_ui_preferences = PageData::ready(preferences(
                scope,
                PREFERENCES,
                OutboundFavoriteState::Unpinned,
            ));
        }
    }
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("an explicit favorite must carry the rendered Core scope: {intent:?}");
    }

    async fn submit_rendered(
        &self,
        rendered: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let CommandIntent::ApplyOutboundUiPreference { request } = intent else {
            panic!("not a typed preference: {intent:?}");
        };
        match request.intent().clone() {
            OutboundUiPreferenceIntent::SetSearchQuery(query) => {
                let mut snapshot = self.snapshot.lock().unwrap();
                let scope = snapshot.core.scope().unwrap();
                assert_eq!(rendered.as_ref(), Some(&scope));
                let (expected, readback) = {
                    let current = snapshot.outbound_ui_preferences.data.as_ref().unwrap();
                    assert_eq!(current.scope(), &scope);
                    assert_eq!(request.expected_revision(), current.revision());
                    (
                        current.revision(),
                        next_preferences(
                            current,
                            SnapshotRevision::new(current.revision().value() + 1),
                            query.clone(),
                            current.favorite_outbound_ids.clone(),
                        ),
                    )
                };
                self.searches.lock().unwrap().push((scope, expected, query));
                snapshot.outbound_ui_preferences = PageData::ready(readback.clone());
                snapshot.revision += 1;
                Ok(CommandResult::Produced {
                    request_id: RequestId(snapshot.revision),
                    output: Box::new(CommandOutput::OutboundUiPreferencesApplied(readback)),
                })
            }
            OutboundUiPreferenceIntent::SetFavorite { outbound_id, state } => {
                assert_eq!(outbound_id, outbound("birch"));
                let scope = {
                    let snapshot = self.snapshot.lock().unwrap();
                    let scope = snapshot.core.scope().unwrap();
                    let current = snapshot.outbound_ui_preferences.data.as_ref().unwrap();
                    assert_eq!(rendered.as_ref(), Some(&scope));
                    assert_eq!(current.scope(), &scope);
                    assert_eq!(request.expected_revision(), current.revision());
                    assert_ne!(
                        current.favorite_outbound_ids.contains(&outbound_id),
                        state == OutboundFavoriteState::Pinned
                    );
                    scope
                };
                self.calls.lock().unwrap().push((
                    scope.clone(),
                    request.expected_revision(),
                    state,
                ));
                self.publish_receipt.notified().await;
                let mut snapshot = self.snapshot.lock().unwrap();
                assert_eq!(snapshot.core.scope().as_ref(), Some(&scope));
                let readback = {
                    let current = snapshot.outbound_ui_preferences.data.as_ref().unwrap();
                    next_preferences(
                        current,
                        SnapshotRevision::new(request.expected_revision().value() + 1),
                        current.search_query.clone(),
                        if state == OutboundFavoriteState::Pinned {
                            vec![outbound_id]
                        } else {
                            Vec::new()
                        },
                    )
                };
                snapshot.revision += 1;
                snapshot.outbound_ui_preferences = PageData::ready(readback.clone());
                Ok(CommandResult::Produced {
                    request_id: RequestId(snapshot.revision),
                    output: Box::new(CommandOutput::OutboundUiPreferencesApplied(readback)),
                })
            }
            other => panic!("not a typed favorite or search preference: {other:?}"),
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

fn drawn_members(screen: &Screen) -> Vec<String> {
    let mut rows: Vec<_> = screen
        .layout_nodes()
        .into_iter()
        .filter(|node| !node.hidden)
        .filter_map(|node| {
            let id = node
                .test_id?
                .strip_prefix("proxies-member-relay-")?
                .to_owned();
            Some((id, node.bounds.origin.y.0))
        })
        .collect();
    rows.sort_by(|left, right| left.1.total_cmp(&right.1));
    rows.into_iter().map(|(id, _)| id).collect()
}

fn favorite_state(screen: &Screen) -> Option<bool> {
    let button = screen.press_target(FAVORITE).unwrap()?;
    screen.selected(&format!("view:{button}")).ok()
}

fn mounted() -> (Headless, Arc<Owner>, CoreScope) {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic favorite preferences"),
    );
    snapshot.failure = None;
    snapshot.core.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("fixture-proxy-favorite-keyboard").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 3;
    snapshot.core.session_token = Some(SessionToken::new(41));
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    let scope = snapshot.core.scope().unwrap();
    snapshot.outbound_inventory = PageData::ready(inventory(scope.clone(), 7, "Birch fixture"));
    snapshot.outbound_ui_preferences = PageData::ready(preferences(
        scope.clone(),
        PREFERENCES,
        OutboundFavoriteState::Unpinned,
    ));
    let owner = Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        calls: Mutex::new(Vec::new()),
        searches: Mutex::new(Vec::new()),
        publish_receipt: Notify::new(),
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
    app.set_viewport(COMPACT).unwrap();
    app.wait_until(
        "the real 720×480 Proxies list is in name order",
        WAIT,
        |screen| {
            root_size(screen) == Some(COMPACT)
                && drawn_members(screen) == ALPHABETICAL
                && favorite_state(screen) == Some(false)
        },
    )
    .unwrap();
    assert!(!app.screen().matches("id:proxies-probe-all").unwrap());
    (app, owner, scope)
}

fn wait_for_search(app: &mut Headless, owner: &Owner, query: &str) {
    app.wait_until("the owner applied the typed search query", WAIT, |_| {
        let snapshot = owner.snapshot.lock().unwrap();
        snapshot
            .outbound_ui_preferences
            .data
            .as_ref()
            .is_some_and(|preferences| preferences.search_query == query)
    })
    .unwrap();
    let _ = app.settle();
    app.wait_for_gone("id:proxies-search-feedback", WAIT)
        .unwrap();
}

fn preferences_revision(owner: &Owner) -> SnapshotRevision {
    owner
        .snapshot
        .lock()
        .unwrap()
        .outbound_ui_preferences
        .data
        .as_ref()
        .unwrap()
        .revision()
}

fn tab_to_birch_favorite(app: &mut Headless, owner: &Owner) {
    if app.screen().input_text(SEARCH).unwrap() != Some("") {
        app.clear(SEARCH).unwrap();
    }
    app.type_text(SEARCH, QUERY).unwrap();
    assert_eq!(app.screen().input_text(SEARCH).unwrap(), Some(QUERY));
    wait_for_search(app, owner, QUERY);
    app.wait_until(
        "all three filtered members and the favorite are mounted",
        WAIT,
        |screen| drawn_members(screen) == ALPHABETICAL && favorite_state(screen) == Some(false),
    )
    .unwrap();

    // Count the actual shown pressable siblings after the focused search,
    // not the preference controls as a hard-coded Tab total. In this part of
    // the page there are only ordinary buttons, no other text fields or
    // custom tab stops. The following Enter proves the reached target.
    let screen = app.screen();
    let input = screen.id(SEARCH).unwrap();
    let target = screen.press_target(FAVORITE).unwrap().unwrap();
    let nodes = screen.layout_nodes();
    let after = nodes.iter().position(|node| node.id == input).unwrap() + 1;
    let before = nodes.iter().position(|node| node.id == target).unwrap();
    assert!(after <= before);
    let stops = nodes[after..=before]
        .iter()
        .filter(|node| {
            !node.hidden && screen.press_target(&format!("view:{}", node.id)) == Ok(Some(node.id))
        })
        .count();
    assert!(stops > 1);
    for _ in 0..stops {
        app.press_key("Tab").unwrap();
    }
}

#[test]
fn mounted_proxy_favorite_keeps_keyboard_through_pin_and_unpin_readback_that_reorders_rows() {
    let (mut app, owner, scope) = mounted();
    tab_to_birch_favorite(&mut app, &owner);
    let before_favorite = preferences_revision(&owner);
    let before = app.screen().press_target(FAVORITE).unwrap();
    app.press_key("Enter").unwrap();
    app.wait_until("first real Enter reached the synthetic owner", WAIT, |_| {
        owner.calls.lock().unwrap().len() == 1
    })
    .unwrap();
    assert_eq!(
        owner.calls.lock().unwrap().as_slice(),
        &[(
            scope.clone(),
            before_favorite,
            OutboundFavoriteState::Pinned
        )],
    );
    assert_eq!(favorite_state(app.screen()), Some(false));
    assert_eq!(drawn_members(app.screen()), ALPHABETICAL);

    owner.publish_receipt.notify_one();
    app.wait_until(
        "the observed favorite moves Birch above Alder",
        WAIT,
        |screen| favorite_state(screen) == Some(true) && drawn_members(screen) == BIRCH_FIRST,
    )
    .unwrap();
    let after = app.screen().press_target(FAVORITE).unwrap();

    // The same keyboard stop must now unpin the same Birch, not write to
    // whatever member is at its old row index or lose its keyboard target.
    app.press_key("Enter").unwrap();
    app.run_for(Duration::from_millis(200)).unwrap();
    assert_eq!(
        owner.calls.lock().unwrap().as_slice(),
        &[
            (
                scope.clone(),
                before_favorite,
                OutboundFavoriteState::Pinned
            ),
            (
                scope,
                SnapshotRevision::new(before_favorite.value() + 1),
                OutboundFavoriteState::Unpinned
            ),
        ],
        "the confirmed reorder did not keep Birch Favorite's keyboard target (pressable {before:?}->{after:?}); no pointer/extra Tab"
    );
    assert_eq!(favorite_state(app.screen()), Some(true));
    assert_eq!(drawn_members(app.screen()), BIRCH_FIRST);

    owner.publish_receipt.notify_one();
    app.wait_until(
        "the confirmed unpin puts Birch back in name order",
        WAIT,
        |screen| favorite_state(screen) == Some(false) && drawn_members(screen) == ALPHABETICAL,
    )
    .unwrap();
}

#[test]
fn mounted_proxy_favorite_never_follows_new_owner_or_a_member_excluded_by_the_active_filter() {
    let (mut app, owner, _) = mounted();
    tab_to_birch_favorite(&mut app, &owner);
    owner.publish_member_label(42, 7, "Birch replacement fixture");
    app.wait_for("text:Birch replacement fixture").unwrap();
    app.wait_for(FAVORITE).unwrap();
    app.press_key("Enter").unwrap();
    app.run_for(Duration::from_millis(160)).unwrap();
    assert!(owner.calls.lock().unwrap().is_empty());
    assert_eq!(favorite_state(app.screen()), Some(false));

    tab_to_birch_favorite(&mut app, &owner);
    // The input keeps focus only when explicitly targeted above. Here the
    // owner's label update makes the still-active query exclude the focused
    // Favorite without new typing or a focus-resetting pointer gesture.
    owner.publish_member_label(42, 8, "Birch excluded");
    app.wait_for_gone(FAVORITE, WAIT).unwrap();
    assert_eq!(app.screen().input_text(SEARCH).unwrap(), Some(QUERY));
    assert_eq!(drawn_members(app.screen()), ["alder", "willow"]);
    owner.publish_member_label(42, 9, "Birch returned fixture");
    app.wait_for("text:Birch returned fixture").unwrap();
    app.wait_for(FAVORITE).unwrap();
    assert_eq!(app.screen().input_text(SEARCH).unwrap(), Some(QUERY));
    app.press_key("Enter").unwrap();
    app.run_for(Duration::from_millis(160)).unwrap();
    assert!(owner.calls.lock().unwrap().is_empty());
    assert_eq!(favorite_state(app.screen()), Some(false));
}
