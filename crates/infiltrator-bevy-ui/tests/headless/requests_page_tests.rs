//! The Requests route mounts the tracker's own readback, and its feed and
//! five facet controls re-project that same readback through contract types.

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::asset::{AssetApp, AssetPlugin};
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::image::Image;
use bevy::scene::{CommandsSceneExt, ScenePlugin};
use bevy::ui::prelude::{Display, Node};
use bevy::ui::widget::Text;
use bevy::ui_widgets::Activate;
use infiltrator_bevy_ui::app::ContentSlot;
use infiltrator_bevy_ui::pages::requests::actions::{CloseLiveFeedButton, RequestsSummaryText};
use infiltrator_bevy_ui::pages::requests::facets::RequestFacetChips;
use infiltrator_bevy_ui::pages::requests::view::{
    RequestFacetChoice, RequestFacetKind, RequestSelectionControl, RequestSelectionVisual,
    RequestsViewStateComponent, facet_options_for,
};
use infiltrator_bevy_ui::pages::requests::{
    RequestFeed, RequestRecordRow, RequestsPagePlugin, RequestsPageRoot, RequestsProjectionUpdated,
    requests_page,
};
use infiltrator_bevy_ui::route::{PageRoot, Route};
use infiltrator_bevy_ui::surface::LatestSurfaceSnapshot;
use infiltrator_bevy_widgets::palette::UiPalette;
use infiltrator_bevy_widgets::theme::Theme;
use infiltrator_contract::request_tracker::facets::{
    RequestAppId, RequestFacetOptions, RequestMitmFacet, RequestMitmObservation, RequestRuleKind,
};
use infiltrator_contract::request_tracker::{
    DEFAULT_REQUEST_HISTORY_CAPACITY, RequestNetwork, RequestRecord, RequestTrackerSnapshot,
    RequestTrackingState,
};
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use lurker_core_contract::error::{ErrorCode, Failure};

fn test_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), ScenePlugin));
    app.init_asset::<Image>();
    app.world_mut().spawn(ContentSlot);
    app
}

fn mounted(snapshot: &RequestTrackerSnapshot, feed: RequestFeed) -> App {
    let mut app = test_app();
    let palette = UiPalette::new(&Theme::dark());
    app.insert_resource(palette);
    app.add_plugins(RequestsPagePlugin);
    let palette = UiPalette::new(&Theme::dark());
    let mut surface = SurfaceSnapshot::unavailable(
        SurfaceKind::BevyDesktop,
        HostKind::Desktop,
        Failure::new(ErrorCode::NotReady, "test surface", true),
    );
    surface.requests = snapshot.clone();
    app.insert_resource(LatestSurfaceSnapshot(surface));
    app.world_mut()
        .commands()
        .spawn_scene(requests_page(snapshot, feed, &palette));
    app.update();
    app
}

fn visible_row_ids(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    let mut rows = world.query::<(&RequestRecordRow, &Node)>();
    let mut ids: Vec<String> = rows
        .iter(world)
        .filter(|(_, node)| node.display != Display::None)
        .map(|(row, _)| row.0.clone())
        .collect();
    ids.sort();
    ids
}

fn summary_text(app: &mut App) -> String {
    let world = app.world_mut();
    let mut summaries = world.query_filtered::<&Text, With<RequestsSummaryText>>();
    summaries
        .single(world)
        .expect("the Requests summary is mounted")
        .0
        .clone()
}

fn selection_entity(app: &mut App, control: &RequestSelectionControl) -> Entity {
    let world = app.world_mut();
    let mut visuals = world.query::<(Entity, &RequestSelectionVisual)>();
    visuals
        .iter(world)
        .find(|(_, visual)| visual.0 == *control)
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("the page offers {control:?}"))
}

fn click(app: &mut App, entity: Entity) {
    app.world_mut().commands().trigger(Activate { entity });
    app.update();
}

fn facet_choices(app: &mut App, kind: RequestFacetKind) -> Vec<RequestFacetChoice> {
    let world = app.world_mut();
    let row = {
        let mut chips = world.query::<(Entity, &RequestFacetChips)>();
        chips
            .iter(world)
            .find(|(_, chips)| chips.0 == kind)
            .map(|(entity, _)| entity)
            .unwrap_or_else(|| panic!("{kind:?} mounts an option row"))
    };
    let children = world
        .get::<Children>(row)
        .expect("the facet row mounts its chips");
    children
        .iter()
        .filter_map(|child| world.get::<RequestSelectionVisual>(*child))
        .filter_map(|visual| match &visual.0 {
            RequestSelectionControl::Facet(choice) => Some(choice.clone()),
            _ => None,
        })
        .collect()
}

fn facet_fixture() -> RequestTrackerSnapshot {
    let records = vec![
        RequestRecord::new(
            "net-tcp",
            1_741_300_000_000,
            "api.github.com:443",
            RequestNetwork::Tcp,
            "HK",
        )
        .with_rule("DomainSuffix", "github.com")
        .with_process("git", None),
        RequestRecord::new(
            "net-udp",
            1_741_300_001_000,
            "dns.example:53",
            RequestNetwork::Udp,
            "US",
        )
        .with_rule("RuleSet", "dns")
        .with_process("chrome", None)
        .with_mitm(RequestMitmObservation::Intercepted),
        RequestRecord::new(
            "net-geo",
            1_741_300_002_000,
            "cn.example:80",
            RequestNetwork::Tcp,
            "DIRECT",
        )
        .with_rule("GeoIP", "cn")
        .with_process("firefox", None),
    ];
    RequestTrackerSnapshot {
        generation: 1,
        revision: 3,
        records,
        capacity: DEFAULT_REQUEST_HISTORY_CAPACITY,
        total_requests_observed: 3,
        active_count: 3,
        tracking_state: RequestTrackingState::Active,
    }
}

#[test]
fn the_requests_route_mounts_every_published_record() {
    let snapshot = RequestTrackerSnapshot::demo_fixture();
    let mut app = mounted(&snapshot, RequestFeed::Recent);
    let world = app.world_mut();
    let mut roots = world.query_filtered::<Entity, With<RequestsPageRoot>>();
    let root = roots.single(world).expect("the Requests page mounted");
    let marker = world
        .get::<PageRoot>(root)
        .expect("the page names its route");
    assert_eq!(marker.0, Route::Requests);

    let ids = visible_row_ids(&mut app);
    assert_eq!(ids.len(), snapshot.records.len());
    for record in &snapshot.records {
        assert!(
            ids.contains(&record.id),
            "the published record {} reaches a visible row",
            record.id
        );
    }
}

#[test]
fn the_live_feed_shows_only_the_owners_active_records() {
    let snapshot = RequestTrackerSnapshot::demo_fixture();
    let mut app = mounted(&snapshot, RequestFeed::Live);
    assert_eq!(visible_row_ids(&mut app), vec!["req-2".to_owned()]);
}

#[test]
fn feed_tabs_and_close_live_follow_the_typed_three_state_feed() {
    let snapshot = RequestTrackerSnapshot::demo_fixture();
    let mut app = mounted(&snapshot, RequestFeed::Recent);
    assert!(summary_text(&mut app).contains("当前显示 3 条"));

    let close = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<CloseLiveFeedButton>>()
            .single(world)
            .expect("the close-live control is mounted")
    };
    assert_eq!(
        app.world().get::<Node>(close).unwrap().display,
        Display::None
    );

    let live = selection_entity(&mut app, &RequestSelectionControl::Feed(RequestFeed::Live));
    click(&mut app, live);
    assert_eq!(visible_row_ids(&mut app), vec!["req-2".to_owned()]);
    assert!(summary_text(&mut app).contains("当前显示 1 条"));

    assert_ne!(
        app.world().get::<Node>(close).unwrap().display,
        Display::None
    );
    click(&mut app, close);
    let state = {
        let world = app.world_mut();
        world
            .query_filtered::<&RequestsViewStateComponent, With<RequestsPageRoot>>()
            .single(world)
            .expect("the page keeps its view state")
            .0
            .clone()
    };
    assert_eq!(state.feed, RequestFeed::Closed);
    assert_eq!(
        visible_row_ids(&mut app),
        vec!["req-1".to_owned(), "req-2".to_owned(), "req-3".to_owned()]
    );
    assert!(summary_text(&mut app).contains("当前显示 3 条"));
    assert_eq!(
        app.world().get::<Node>(close).unwrap().display,
        Display::None
    );

    let recent = selection_entity(
        &mut app,
        &RequestSelectionControl::Feed(RequestFeed::Recent),
    );
    click(&mut app, recent);
    let state = {
        let world = app.world_mut();
        world
            .query_filtered::<&RequestsViewStateComponent, With<RequestsPageRoot>>()
            .single(world)
            .expect("the page keeps its view state")
            .0
            .clone()
    };
    assert_eq!(state.feed, RequestFeed::Recent);

    let live = selection_entity(&mut app, &RequestSelectionControl::Feed(RequestFeed::Live));
    click(&mut app, live);
    assert_eq!(visible_row_ids(&mut app), vec!["req-2".to_owned()]);
}

#[test]
fn every_facet_option_comes_from_the_snapshot() {
    let snapshot = facet_fixture();
    let mut app = mounted(&snapshot, RequestFeed::Recent);
    let options: RequestFacetOptions = snapshot.facet_options();

    for kind in RequestFacetKind::ALL {
        assert_eq!(
            facet_choices(&mut app, kind),
            facet_options_for(kind, &options),
            "{kind:?} renders exactly the contract-published option list"
        );
    }
}

#[test]
fn facet_chips_filter_the_visible_rows_through_the_contract() {
    let snapshot = facet_fixture();
    let mut app = mounted(&snapshot, RequestFeed::Recent);

    let cases = [
        (
            RequestFacetChoice::Network(RequestNetwork::Udp),
            vec!["net-udp".to_owned()],
        ),
        (
            RequestFacetChoice::Rule(RequestRuleKind::GeoIp),
            vec!["net-geo".to_owned()],
        ),
        (
            RequestFacetChoice::Mitm(RequestMitmFacet::Intercepted),
            vec!["net-udp".to_owned()],
        ),
        (
            RequestFacetChoice::App(RequestAppId::from_process_name("git").unwrap()),
            vec!["net-tcp".to_owned()],
        ),
        (
            RequestFacetChoice::Outbound("DIRECT".to_owned()),
            vec!["net-geo".to_owned()],
        ),
    ];

    for (choice, expected) in cases {
        let kind = choice.kind();
        let chip = selection_entity(&mut app, &RequestSelectionControl::Facet(choice.clone()));
        click(&mut app, chip);
        assert_eq!(
            visible_row_ids(&mut app),
            expected,
            "{choice:?} filters through RequestHistoryFilter"
        );

        let clear = selection_entity(&mut app, &RequestSelectionControl::Clear(kind));
        click(&mut app, clear);
        assert_eq!(
            visible_row_ids(&mut app),
            vec![
                "net-geo".to_owned(),
                "net-tcp".to_owned(),
                "net-udp".to_owned()
            ],
            "clearing {kind:?} restores every row"
        );
    }
}

#[test]
fn a_new_snapshot_reconciles_rows_and_summary_without_losing_filtered_records() {
    let mut snapshot = facet_fixture();
    let mut app = mounted(&snapshot, RequestFeed::Recent);
    assert_eq!(visible_row_ids(&mut app).len(), 3);

    snapshot.records.retain(|record| record.id != "net-tcp");
    snapshot.records.push(
        RequestRecord::new(
            "net-new",
            1_741_300_003_000,
            "new.example:443",
            RequestNetwork::Tcp,
            "JP",
        )
        .with_rule("RuleSet", "new")
        .with_process("curl", None),
    );
    snapshot.generation += 1;
    snapshot.total_requests_observed += 1;

    {
        let mut latest = app.world_mut().resource_mut::<LatestSurfaceSnapshot>();
        latest.0.requests = snapshot.clone();
    }
    app.world_mut()
        .commands()
        .trigger(RequestsProjectionUpdated(snapshot));
    app.update();

    assert_eq!(
        visible_row_ids(&mut app),
        vec![
            "net-geo".to_owned(),
            "net-new".to_owned(),
            "net-udp".to_owned()
        ],
        "the updated owner snapshot replaces the stale record and mounts the new one"
    );
    assert!(
        summary_text(&mut app).contains("共记录 3 条"),
        "the summary follows the same snapshot update"
    );

    let udp = RequestFacetChoice::Network(RequestNetwork::Udp);
    let chip = selection_entity(&mut app, &RequestSelectionControl::Facet(udp));
    click(&mut app, chip);
    assert_eq!(visible_row_ids(&mut app), vec!["net-udp".to_owned()]);

    let clear = selection_entity(
        &mut app,
        &RequestSelectionControl::Clear(RequestFacetKind::Network),
    );
    click(&mut app, clear);
    assert_eq!(
        visible_row_ids(&mut app),
        vec![
            "net-geo".to_owned(),
            "net-new".to_owned(),
            "net-udp".to_owned()
        ],
        "clearing a facet restores the newly mounted rows that the filter had hidden"
    );
}
