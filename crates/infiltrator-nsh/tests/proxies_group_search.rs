//! test-intent: behavior
//! Owner-backed Proxies search on the mounted page; no network or probe.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::theme::{SystemAppearance, ThemePreference, ThemeSkin};
use infiltrator_contract::theme_palette::{ResolvedThemePalette, SystemDynamicColor};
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
    OutboundLayout, OutboundUiPreferenceIntent, OutboundUiPreferencesSnapshot,
    OutboundUiPreferencesValues,
};
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::Rgba;
use nsh_core::geometry::{Points, Size, size};
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const COMPACT: Size<Points> = size(px(720.0), px(480.0));
const NAV: &str = "id:shell-side-proxies";
const SEARCH: &str = "id:proxies-search";
const SEARCH_PROMPT: &str = "Search groups or nodes…";
const GROUP: &str = "id:proxies-group-title-relay";
const CEDAR: &str = "id:proxies-member-relay-cedar";
const BIRCH: &str = "id:proxies-member-relay-birch";
const WILLOW: &str = "id:proxies-member-relay-willow";
const EMPTY: &str = "text:No matching nodes";
const GROUP_QUERY: &str = " aMbEr ReLaY ";

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    reads: AtomicUsize,
    submitted: Mutex<Vec<(CoreScope, SnapshotRevision, String)>>,
}

impl Owner {
    fn last_search(&self) -> Option<(CoreScope, SnapshotRevision, String)> {
        self.submitted.lock().unwrap().last().cloned()
    }
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("a search write must carry its rendered Core scope: {intent:?}");
    }

    async fn submit_rendered(
        &self,
        rendered: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let CommandIntent::ApplyOutboundUiPreference { request } = intent else {
            panic!("not a typed search preference: {intent:?}");
        };
        let OutboundUiPreferenceIntent::SetSearchQuery(query) = request.intent() else {
            panic!("not a search query intent: {:?}", request.intent());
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
        self.submitted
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
}

fn outbound(id: &str) -> OutboundId {
    OutboundId::new(EngineId::concord(), id).unwrap()
}

fn owner(skin: Option<ThemeSkin>) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic owner-backed Proxies search witness"),
    );
    snapshot.failure = None;
    snapshot.core.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("proxy-group-search-fixture").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.session_token = Some(SessionToken::new(1));
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    if let Some(skin) = skin {
        snapshot.theme_readback = ResolvedThemePalette::resolve(
            ThemePreference::Fixed(skin),
            SystemAppearance::Unobserved,
            SystemDynamicColor::Unobserved,
        );
    }
    let scope = snapshot.core.scope().unwrap();
    snapshot.outbound_inventory = PageData::ready(
        OutboundInventorySnapshot::new(
            scope.clone(),
            SnapshotRevision::new(7),
            OutboundInventoryState::Ready {
                entries: [
                    ("relay", "Amber Relay"),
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
        .unwrap(),
    );
    snapshot.outbound_ui_preferences = PageData::ready(
        OutboundUiPreferencesSnapshot::new(
            scope,
            SnapshotRevision::new(3),
            OutboundUiPreferencesValues {
                layout: OutboundLayout::Grid,
                ..Default::default()
            },
        )
        .unwrap(),
    );
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        reads: AtomicUsize::new(0),
        submitted: Mutex::new(Vec::new()),
    })
}

fn show_all(app: &mut Headless) {
    for row in [GROUP, CEDAR, BIRCH, WILLOW] {
        app.wait_for(row).unwrap();
    }
    assert!(!app.screen().matches(EMPTY).unwrap());
}

fn wait_for_applied(app: &mut Headless, owner: &Owner, query: &str) {
    app.wait_until("the owner applied the typed search query", WAIT, |_| {
        owner
            .last_search()
            .is_some_and(|(_, _, last)| last == query)
    })
    .unwrap();
    let _ = app.settle();
}

#[test]
fn mounted_proxy_search_finds_the_visible_group_name_without_hiding_its_members() {
    let owner = owner(None);
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.viewport = size(px(1180.0), px(780.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for(NAV).unwrap();
    app.press(NAV).unwrap();
    app.wait_for(SEARCH).unwrap();
    app.set_viewport(COMPACT).unwrap();
    app.wait_until("actual compact desktop layout", WAIT, |screen| {
        let nodes = screen.layout_nodes();
        let Some(mut root) = nodes
            .iter()
            .find(|node| node.test_id.as_deref() == Some("shell-workspace"))
        else {
            return false;
        };
        while let Some(parent) = nodes.iter().find(|node| node.id == root.parent) {
            root = parent;
        }
        root.bounds.size == COMPACT
    })
    .unwrap();
    show_all(&mut app);
    app.wait_for("text:Amber Relay").unwrap();
    assert!(owner.reads.load(Ordering::SeqCst) > 0);
    assert!(!app.screen().matches("id:proxies-probe-all").unwrap());

    app.type_text(SEARCH, "bIrCh").unwrap();
    wait_for_applied(&mut app, &owner, "bIrCh");
    app.wait_for(BIRCH).unwrap();
    app.wait_for_gone(CEDAR, WAIT).unwrap();
    app.wait_for_gone(WILLOW, WAIT).unwrap();
    app.clear(SEARCH).unwrap();
    wait_for_applied(&mut app, &owner, "");
    show_all(&mut app);

    app.type_text(SEARCH, "unmatched local fixture name")
        .unwrap();
    wait_for_applied(&mut app, &owner, "unmatched local fixture name");
    app.wait_for(EMPTY).unwrap();
    app.wait_for_gone(GROUP, WAIT).unwrap();
    app.clear(SEARCH).unwrap();
    wait_for_applied(&mut app, &owner, "");
    show_all(&mut app);

    app.type_text(SEARCH, GROUP_QUERY).unwrap();
    wait_for_applied(&mut app, &owner, GROUP_QUERY);
    assert_eq!(app.screen().input_text(SEARCH).unwrap(), Some(GROUP_QUERY));
    let no_match = app.screen().matches(EMPTY).unwrap();
    let shown = [GROUP, CEDAR, BIRCH, WILLOW].map(|row| app.screen().matches(row).unwrap());
    assert!(
        !no_match && shown == [true; 4],
        "searching the observed group name must keep its original members (group/Cedar/Birch/Willow: {shown:?}; no-match shown: {no_match})"
    );
    let scope = owner.snapshot.lock().unwrap().core.scope().unwrap();
    let submitted = owner.submitted.lock().unwrap();
    assert!(
        !submitted.is_empty(),
        "search must write the typed owner preference"
    );
    assert!(submitted.iter().all(|(owner, _, _)| owner == &scope));
    assert_eq!(submitted.last().unwrap().2, GROUP_QUERY);
    drop(submitted);
    app.clear(SEARCH).unwrap();
    wait_for_applied(&mut app, &owner, "");
    show_all(&mut app);
}

#[test]
fn mounted_proxy_search_pairs_the_active_theme_and_follows_owner_readback() {
    for (skin, viewport) in [
        (ThemeSkin::Dark, COMPACT),
        (ThemeSkin::Light, size(px(1180.0), px(780.0))),
    ] {
        let owner = owner(Some(skin));
        let card = owner
            .snapshot
            .lock()
            .unwrap()
            .theme_readback
            .palette
            .core
            .card;
        let expected = u32::from(Rgba {
            r: card.r,
            g: card.g,
            b: card.b,
            a: card.a,
        });
        queue_host(owner.clone());
        let mut config = EngineConfig::new(Root::of::<App>());
        config.environment.os = Os::Linux;
        config.environment.idiom = Idiom::Desktop;
        config.viewport = viewport;
        let mut app = Headless::start(config).unwrap();
        app.wait_for(NAV).unwrap();
        app.press(NAV).unwrap();
        app.wait_for(SEARCH).unwrap();
        show_all(&mut app);

        let screen = app.screen();
        let field = screen.layout(SEARCH).unwrap().unwrap();
        assert!(!field.hidden && !field.clipped);
        assert_eq!(
            screen.view_style(SEARCH).unwrap().unwrap().background_color,
            Some(expected),
            "{skin:?}: the mounted Proxies input should use the resolved card background"
        );
        assert_eq!(
            screen.accessibility(Some(SEARCH)).unwrap().unwrap().name,
            SEARCH_PROMPT
        );
        assert_eq!(screen.input_text(SEARCH).unwrap(), Some(""));

        app.type_text(SEARCH, "bIrCh").unwrap();
        wait_for_applied(&mut app, &owner, "bIrCh");
        app.wait_for(BIRCH).unwrap();
        app.wait_for_gone(CEDAR, WAIT).unwrap();
        app.wait_for_gone(WILLOW, WAIT).unwrap();
        assert_eq!(app.screen().input_text(SEARCH).unwrap(), Some("bIrCh"));
        app.clear(SEARCH).unwrap();
        wait_for_applied(&mut app, &owner, "");
        show_all(&mut app);
        assert!(owner.reads.load(Ordering::SeqCst) > 0);
        let submitted = owner.submitted.lock().unwrap();
        assert!(!submitted.is_empty());
        assert_eq!(submitted.last().unwrap().2, "");
    }
}
