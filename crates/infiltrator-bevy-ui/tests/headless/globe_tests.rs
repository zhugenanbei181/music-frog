//! test-intent: behavior
//!
//! Headless behavior tests for the Globe page (BEVY-030 / BANDROID-016): the
//! page mounts, real known geo plots markers/arcs, unknown or country-only
//! geo renders the typed empty state, the mode toggle restamps the plate, and
//! the page never fabricates a coordinate for an unknown node.

use crate::support::{headless_plugins, subtree_has_text};
use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::scene::{CommandsSceneExt, Scene};
use bevy::ui_widgets::ValueChange;
use infiltrator_bevy_ui::app::ShellPlugin;
use infiltrator_bevy_ui::pages::globe::{
    GlobeData, GlobeDataUpdated, GlobeEmptyState, GlobeModeStrip, GlobeObservation,
    GlobePagePlugin, GlobePageRoot, GlobePickRecord, GlobePicked, GlobeSectionSlot, GlobeViewState,
    LastGlobeData, globe_data_from_observation, globe_empty_detail_from_readback, globe_page,
    globe_page_from_readback, globe_unknown_detail,
};
use infiltrator_bevy_ui::route::{PageRoot, PagesPlugin, Route};
use infiltrator_bevy_ui::surface::SurfaceSnapshotUpdated;
use infiltrator_bevy_ui::surface::{DemoSurfaceSource, SurfaceSource};
use infiltrator_bevy_widgets::globe::{
    GeoLocation, GeoPoint, GeoPrecision, GeoSource, GeoUnknown, GlobeLink, GlobeMode, GlobeNode,
    GlobeNodeCategory, GlobePlate, GlobeProjection, build_globe_arcs, project_flat_nodes,
    project_globe_nodes,
};
use infiltrator_bevy_widgets::palette::UiPalette;
use infiltrator_bevy_widgets::tabs::SegmentedTab;
use infiltrator_bevy_widgets::theme::Theme;
use infiltrator_contract::geo_observation::{
    GeoObservationLink, GeoObservationLocation, GeoObservationNode, GeoObservationNodeKind,
    GeoObservationPoint, GeoObservationPrecision, GeoObservationReadback, GeoObservationSnapshot,
    GeoObservationSource, GeoObservationUnknown,
};
use lurker_core_contract::identity::{
    CoreGeneration, CoreIdentity, CoreInstanceId, CoreScope, CoreVersion, EngineId,
};

/// The Eco tab's index inside the official strip: the strip lists the modes
/// in the page's mode order.
const ECO_MODE_INDEX: usize = 2;

fn city_point(lat: f64, lon: f64) -> GeoPoint {
    GeoPoint::new(lat, lon, GeoSource::GeoIpDatabase, GeoPrecision::City).expect("valid city point")
}

fn node(id: &str, lat: f64, lon: f64, category: GlobeNodeCategory) -> GlobeNode {
    GlobeNode::new(id, id, GeoLocation::Known(city_point(lat, lon)), category)
}

fn page_app(palette: UiPalette) -> App {
    let mut app = App::new();
    headless_plugins(&mut app);
    app.insert_resource(palette);
    app.add_plugins(GlobePagePlugin);
    app
}

fn mount(app: &mut App, scene: impl Scene) {
    app.world_mut().commands().spawn_scene(scene);
    app.update();
    app.update();
}

fn globe_root(app: &mut App) -> Entity {
    let mut roots = app.world_mut().query::<(Entity, &GlobePageRoot)>();
    roots
        .iter(app.world())
        .next()
        .expect("globe page root mounted")
        .0
}

fn first_plate(app: &mut App) -> GlobePlate {
    let mut plates = app.world_mut().query::<&GlobePlate>();
    plates
        .iter(app.world())
        .next()
        .expect("globe plate mounted")
        .clone()
}

/// The page mounts its root and, for a plottable projection, a globe plate.
#[test]
fn globe_page_mounts_with_a_plate_for_known_geo() {
    let palette = UiPalette::new(&Theme::dark());
    let mut app = page_app(palette);
    let data = GlobeData::new(
        vec![
            node("london", 51.5, -0.1, GlobeNodeCategory::Home),
            node("paris", 48.8, 2.3, GlobeNodeCategory::Relay),
        ],
        vec![GlobeLink::new("london", "paris", 5_000_000.0)],
    );
    mount(&mut app, globe_page(&data, GlobeMode::Flat2d, &palette));

    let root = globe_root(&mut app);
    assert!(
        app.world().get_entity(root).is_ok(),
        "the page root is mounted"
    );
    let plate = first_plate(&mut app);
    assert_eq!(plate.0.nodes.len(), 2);
    assert_eq!(plate.0.links.len(), 1);
}

/// Real known geo plots markers on both the sphere and the lossless flat map,
/// and a link between two known nodes produces an arc.
#[test]
fn known_geo_renders_markers_and_arcs() {
    let palette = UiPalette::new(&Theme::dark());
    let mut app = page_app(palette);
    let data = GlobeData::new(
        vec![
            node("london", 51.5, -0.1, GlobeNodeCategory::Home),
            node("paris", 48.8, 2.3, GlobeNodeCategory::Relay),
        ],
        vec![GlobeLink::new("london", "paris", 5_000_000.0)],
    );
    mount(&mut app, globe_page(&data, GlobeMode::Flat2d, &palette));
    let plate = first_plate(&mut app);

    assert_eq!(
        project_flat_nodes(&plate.0).len(),
        2,
        "the flat fallback is lossless: every known node plots"
    );
    let projection = GlobeProjection::from_spec(&plate.0);
    assert_eq!(
        project_globe_nodes(&plate.0, &projection).len(),
        2,
        "both front-hemisphere known nodes plot on the sphere"
    );
    assert_eq!(build_globe_arcs(&plate.0).len(), 1);
}

/// Unknown and country-only locations render the explicit typed empty state,
/// with no plate and no fabricated point.
#[test]
fn unknown_geo_shows_the_typed_empty_state() {
    let palette = UiPalette::new(&Theme::dark());
    let mut app = page_app(palette);
    let country = GlobeNode::new(
        "country",
        "Country",
        GeoLocation::Known(
            GeoPoint::new(10.0, 10.0, GeoSource::GeoIpDatabase, GeoPrecision::Country)
                .expect("in-range country point"),
        ),
        GlobeNodeCategory::Exit,
    );
    let unknown = GlobeNode::new(
        "unknown",
        "Unknown",
        GeoLocation::Unknown(GeoUnknown::NotObserved),
        GlobeNodeCategory::Relay,
    );
    let data = GlobeData::new(
        vec![country, unknown],
        vec![GlobeLink::new("country", "unknown", 1_000_000.0)],
    );
    mount(&mut app, globe_page(&data, GlobeMode::Globe, &palette));

    let root = globe_root(&mut app);
    assert!(
        first_plate_opt(&mut app).is_none(),
        "no globe plate is mounted for a non-plottable projection"
    );
    assert!(subtree_has_text(app.world(), root, "无可用地理定位节点"));
    assert!(subtree_has_text(app.world(), root, "country-level only"));
    assert_eq!(
        globe_unknown_detail(&data),
        "country-level only, not observed"
    );
}

fn first_plate_opt(app: &mut App) -> Option<GlobePlate> {
    let mut plates = app.world_mut().query::<&GlobePlate>();
    plates.iter(app.world()).next().cloned()
}

/// The mode switch goes through the OFFICIAL tab strip: the page observes
/// the official `ValueChange` selection request, restamps the mounted plate
/// in place and persists the mode in the page-local view state. Eco is the
/// minimal degradation: no link geometry.
#[test]
fn mode_toggle_restamps_the_plate() {
    let palette = UiPalette::new(&Theme::dark());
    let mut app = page_app(palette);
    let data = GlobeData::new(
        vec![
            node("london", 51.5, -0.1, GlobeNodeCategory::Home),
            node("paris", 48.8, 2.3, GlobeNodeCategory::Relay),
        ],
        vec![GlobeLink::new("london", "paris", 5_000_000.0)],
    );
    mount(&mut app, globe_page(&data, GlobeMode::Globe, &palette));
    assert_eq!(first_plate(&mut app).0.mode, GlobeMode::Globe);

    let strip = {
        let mut strips = app.world_mut().query::<(Entity, &GlobeModeStrip)>();
        strips
            .iter(app.world())
            .next()
            .expect("globe mode strip mounted")
            .0
    };
    let eco = {
        let mut tabs = app.world_mut().query::<(Entity, &SegmentedTab)>();
        tabs.iter(app.world())
            .find(|(_, tab)| tab.0 == ECO_MODE_INDEX)
            .expect("eco mode tab mounted")
            .0
    };
    app.world_mut()
        .commands()
        .trigger(ValueChange::<Option<Entity>> {
            source: strip,
            value: Some(eco),
            is_final: true,
        });
    app.update();

    let plate = first_plate(&mut app);
    assert_eq!(plate.0.mode, GlobeMode::Eco);
    assert!(!plate.0.mode.draws_links(), "Eco degrades link geometry");
    assert!(!plate.0.mode.animates(), "Eco disables animation");
    assert_eq!(
        app.world().resource::<GlobeViewState>().0,
        GlobeMode::Eco,
        "the selected mode persists in the page state"
    );
}

/// A shared projection update restamps the mounted plate in place.
#[test]
fn shared_projection_update_restamps_the_plate() {
    let palette = UiPalette::new(&Theme::dark());
    let mut app = page_app(palette);
    let first = GlobeData::new(
        vec![node("london", 51.5, -0.1, GlobeNodeCategory::Home)],
        Vec::new(),
    );
    mount(&mut app, globe_page(&first, GlobeMode::Flat2d, &palette));
    let updated = GlobeData::new(
        vec![
            node("london", 51.5, -0.1, GlobeNodeCategory::Home),
            node("paris", 48.8, 2.3, GlobeNodeCategory::Relay),
        ],
        vec![GlobeLink::new("london", "paris", 5_000_000.0)],
    );
    app.world_mut()
        .commands()
        .trigger(GlobeDataUpdated(updated.clone()));
    app.update();

    assert_eq!(first_plate(&mut app).0.nodes.len(), 2);
    assert_eq!(first_plate(&mut app).0.links.len(), 1);
}

fn observed_fixture() -> GeoObservationSnapshot {
    let scope = CoreScope {
        identity: CoreIdentity::new(
            EngineId::mihomo(),
            CoreInstanceId::new("desktop-main").expect("instance id"),
            Some(CoreVersion::new("1.19.12").expect("version")),
        ),
        generation: CoreGeneration::new(1),
        session_token: None,
    };
    GeoObservationSnapshot {
        scope,
        revision: 1,
        nodes: vec![
            GeoObservationNode {
                id: "london".to_owned(),
                label: "London".to_owned(),
                kind: GeoObservationNodeKind::Home,
                location: GeoObservationLocation::Known {
                    point: GeoObservationPoint::new(
                        51.5,
                        -0.1,
                        GeoObservationSource::GeoIpDatabase,
                        GeoObservationPrecision::City,
                    )
                    .expect("city point"),
                },
            },
            GeoObservationNode {
                id: "paris".to_owned(),
                label: "Paris".to_owned(),
                kind: GeoObservationNodeKind::Relay,
                location: GeoObservationLocation::Known {
                    point: GeoObservationPoint::new(
                        48.8,
                        2.3,
                        GeoObservationSource::GeoIpDatabase,
                        GeoObservationPrecision::City,
                    )
                    .expect("city point"),
                },
            },
        ],
        links: vec![GeoObservationLink {
            from: "london".to_owned(),
            to: "paris".to_owned(),
            latency_ms: 5_000_000.0,
        }],
    }
}

/// The default readback is typed `Unobserved`, never an `Option::None`
/// bypass, and the page renders the typed reason with no fabricated plate.
#[test]
fn default_observation_is_typed_unobserved() {
    let palette = UiPalette::new(&Theme::dark());
    let mut app = page_app(palette);
    let observation = app.world().resource::<GlobeObservation>().0.clone();
    assert_eq!(
        observation,
        GeoObservationReadback::Unobserved {
            reason: GeoObservationUnknown::NotObserved
        }
    );
    assert!(globe_data_from_observation(&observation).nodes.is_empty());
    assert_eq!(
        globe_empty_detail_from_readback(&observation),
        "not observed"
    );

    app.world_mut().spawn(GlobeSectionSlot);
    app.update();
    let root = globe_root(&mut app);
    assert!(subtree_has_text(app.world(), root, "not observed"));
    assert!(
        first_plate_opt(&mut app).is_none(),
        "the unobserved readback never mounts a fabricated plate"
    );
}

/// The production path: an observed contract snapshot becomes a
/// `GlobeDataUpdated` projection and the mounted plate carries exactly the
/// contract coordinates.
#[test]
fn observed_readback_publishes_globe_data_updated() {
    let palette = UiPalette::new(&Theme::dark());
    let mut app = page_app(palette);
    let snapshot = observed_fixture();
    app.world_mut()
        .insert_resource(GlobeObservation(GeoObservationReadback::Observed {
            snapshot: snapshot.clone(),
        }));
    app.world_mut().spawn(GlobeSectionSlot);
    app.update();

    let plate = first_plate(&mut app);
    assert_eq!(plate.0.nodes.len(), 2);
    assert_eq!(plate.0.links.len(), 1);
    assert_eq!(
        app.world().resource::<LastGlobeData>().0.plottable_count(),
        2,
        "publish_globe_observation projected the observed snapshot"
    );
    assert_eq!(
        globe_data_from_observation(&GeoObservationReadback::Observed { snapshot })
            .plottable_count(),
        2
    );
}

/// The production surface path: a `SurfaceSnapshot` carrying an observed geo
/// readback restamps the page's `GlobeObservation` resource, so the globe is
/// driven by the same owner snapshot as every other page.
#[test]
fn surface_snapshot_updates_the_globe_observation_owner() {
    let palette = UiPalette::new(&Theme::dark());
    let mut app = App::new();
    headless_plugins(&mut app);
    app.insert_resource(palette);
    app.add_plugins(ShellPlugin::default());
    app.add_plugins(PagesPlugin::demo());
    app.update();

    let observed = observed_fixture();
    // Start from the demo owner snapshot so the core identity matches the
    // initial resource; only the revision and the geo readback advance.
    let mut surface = DemoSurfaceSource::running().surface_snapshot();
    surface.revision = 999;
    surface.core.revision = 999;
    surface.geo_observation = GeoObservationReadback::Observed {
        snapshot: observed.clone(),
    };

    app.world_mut().trigger(SurfaceSnapshotUpdated(surface));
    app.update();

    assert_eq!(
        app.world().resource::<GlobeObservation>().0,
        GeoObservationReadback::Observed { snapshot: observed }
    );
}

/// A pre-projected readback mounts the plate directly; this is the same
/// projection the production publish system consumes.
#[test]
fn readback_projection_mounts_the_plate_on_observed_fixture() {
    let palette = UiPalette::new(&Theme::dark());
    let mut app = page_app(palette);
    let readback = GeoObservationReadback::Observed {
        snapshot: observed_fixture(),
    };
    mount(
        &mut app,
        globe_page_from_readback(&readback, GlobeMode::Flat2d, &palette),
    );
    let plate = first_plate(&mut app);
    assert_eq!(plate.0.nodes.len(), 2);
    assert_eq!(plate.0.links.len(), 1);
    assert_eq!(globe_empty_detail_from_readback(&readback), "");
}

/// A host that cannot observe geo reports typed `Unsupported`; the page
/// renders the reason and never invents a coordinate.
#[test]
fn unsupported_readback_renders_typed_reason() {
    let palette = UiPalette::new(&Theme::dark());
    let mut app = page_app(palette);
    app.world_mut()
        .insert_resource(GlobeObservation(GeoObservationReadback::Unsupported {
            reason: "no GeoIP database".to_owned(),
        }));
    app.world_mut().spawn(GlobeSectionSlot);
    app.update();
    let root = globe_root(&mut app);
    assert!(subtree_has_text(
        app.world(),
        root,
        "geo observation unavailable: no GeoIP database"
    ));
    assert!(first_plate_opt(&mut app).is_none());
}

/// An unknown node never becomes a marker and never gains a coordinate; the
/// range-validating constructor is the only point entry.
#[test]
fn page_never_fabricates_a_coordinate() {
    let palette = UiPalette::new(&Theme::dark());
    let mut app = page_app(palette);
    let data = GlobeData::new(
        vec![
            node("london", 51.5, -0.1, GlobeNodeCategory::Home),
            GlobeNode::new(
                "unknown",
                "Unknown",
                GeoLocation::Unknown(GeoUnknown::SourceEmpty),
                GlobeNodeCategory::Reject,
            ),
        ],
        Vec::new(),
    );
    mount(&mut app, globe_page(&data, GlobeMode::Flat2d, &palette));
    let plate = first_plate(&mut app);

    let unknown = plate
        .0
        .nodes
        .iter()
        .find(|node| node.id == "unknown")
        .expect("unknown node carried honestly");
    assert!(matches!(
        unknown.location,
        GeoLocation::Unknown(GeoUnknown::SourceEmpty)
    ));
    assert!(unknown.location.plottable().is_none());
    assert_eq!(
        project_flat_nodes(&plate.0).len(),
        1,
        "only the known node is plotted"
    );
    let projection = GlobeProjection::from_spec(&plate.0);
    assert_eq!(project_globe_nodes(&plate.0, &projection).len(), 1);
    assert!(
        GeoPoint::new(120.0, 0.0, GeoSource::Configured, GeoPrecision::City).is_none(),
        "out-of-range coordinates cannot exist"
    );
}

/// The product shell has no standalone Globe route, so the page is wired as
/// the Overview route's geo section: it mounts into the Overview page's geo
/// slot (the page owns the section's position) and honestly shows the typed
/// not-observed state by default.
#[test]
fn overview_route_mounts_the_globe_section() {
    let mut app = App::new();
    headless_plugins(&mut app);
    app.add_plugins(ShellPlugin::default());
    app.add_plugins(PagesPlugin::demo());
    app.update();
    app.update();

    let globe_root = {
        let mut roots = app.world_mut().query::<(Entity, &GlobePageRoot)>();
        roots
            .iter(app.world())
            .next()
            .expect("globe section mounted")
            .0
    };
    let slot = {
        let mut slots = app.world_mut().query::<(Entity, &GlobeSectionSlot)>();
        slots
            .iter(app.world())
            .next()
            .expect("globe slot mounted")
            .0
    };
    let overview_root = {
        let mut roots = app.world_mut().query::<(Entity, &PageRoot)>();
        roots
            .iter(app.world())
            .find(|(_, root)| root.0 == Route::Overview)
            .expect("overview page root mounted")
            .0
    };
    assert_eq!(
        app.world()
            .get::<ChildOf>(globe_root)
            .expect("globe section parented")
            .0,
        slot,
        "the globe section fills the Overview page's geo slot"
    );
    assert_eq!(
        app.world()
            .get::<ChildOf>(slot)
            .expect("globe slot parented")
            .0,
        overview_root,
        "the geo slot is a child of the Overview page root"
    );
    assert!(
        first_plate_opt(&mut app).is_none(),
        "the default projection is not observed: no fabricated plate"
    );
    assert!(
        {
            let mut states = app.world_mut().query::<&GlobeEmptyState>();
            states.iter(app.world()).next().is_some()
        },
        "the default projection renders the typed empty state"
    );
}

/// BANDROID-016.1: NotObserved, SourceEmpty, SourceUnavailable, CountryOnly, and City-Exact
/// five-state fixtures are distinguished; non-plottable states hide the map plate.
#[test]
fn test_geo_projection_five_states_fixtures_distinguish_and_hide_map() {
    let palette = UiPalette::new(&Theme::dark());

    // 1. NotObserved: empty state with "not observed", no plate mounted
    {
        let mut app = page_app(palette);
        let node = GlobeNode::new(
            "node_not_observed",
            "Node",
            GeoLocation::Unknown(GeoUnknown::NotObserved),
            GlobeNodeCategory::Home,
        );
        let data = GlobeData::new(vec![node], Vec::new());
        mount(&mut app, globe_page(&data, GlobeMode::Globe, &palette));
        let root = globe_root(&mut app);
        assert!(
            first_plate_opt(&mut app).is_none(),
            "NotObserved must hide the globe map plate"
        );
        assert!(subtree_has_text(app.world(), root, "not observed"));
        assert_eq!(globe_unknown_detail(&data), "not observed");
    }

    // 2. SourceEmpty: empty state with "source returned no data", no plate mounted
    {
        let mut app = page_app(palette);
        let node = GlobeNode::new(
            "node_source_empty",
            "Node",
            GeoLocation::Unknown(GeoUnknown::SourceEmpty),
            GlobeNodeCategory::Relay,
        );
        let data = GlobeData::new(vec![node], Vec::new());
        mount(&mut app, globe_page(&data, GlobeMode::Globe, &palette));
        let root = globe_root(&mut app);
        assert!(
            first_plate_opt(&mut app).is_none(),
            "SourceEmpty must hide the globe map plate"
        );
        assert!(subtree_has_text(
            app.world(),
            root,
            "source returned no data"
        ));
        assert_eq!(globe_unknown_detail(&data), "source returned no data");
    }

    // 3. SourceUnavailable: empty state with "source unavailable", no plate mounted (no city/latency inference)
    {
        let mut app = page_app(palette);
        let node = GlobeNode::new(
            "node_source_unavailable",
            "Node",
            GeoLocation::Unknown(GeoUnknown::SourceUnavailable),
            GlobeNodeCategory::Exit,
        );
        let data = GlobeData::new(vec![node], Vec::new());
        mount(&mut app, globe_page(&data, GlobeMode::Globe, &palette));
        let root = globe_root(&mut app);
        assert!(
            first_plate_opt(&mut app).is_none(),
            "SourceUnavailable must hide the globe map plate"
        );
        assert!(subtree_has_text(app.world(), root, "source unavailable"));
        assert_eq!(globe_unknown_detail(&data), "source unavailable");
    }

    // 4. CountryOnly: country precision carries no point (prohibits centroid inference), no plate mounted
    {
        let mut app = page_app(palette);
        let country_point =
            GeoPoint::new(35.0, 105.0, GeoSource::GeoIpDatabase, GeoPrecision::Country)
                .expect("valid country range");
        assert!(
            !country_point.is_plottable(),
            "country precision must not be plottable"
        );
        let node = GlobeNode::new(
            "node_country_only",
            "Node",
            GeoLocation::Known(country_point),
            GlobeNodeCategory::Direct,
        );
        let data = GlobeData::new(vec![node], Vec::new());
        mount(&mut app, globe_page(&data, GlobeMode::Globe, &palette));
        let root = globe_root(&mut app);
        assert!(
            first_plate_opt(&mut app).is_none(),
            "CountryOnly must hide the globe map plate"
        );
        assert!(subtree_has_text(app.world(), root, "country-level only"));
        assert_eq!(globe_unknown_detail(&data), "country-level only");
    }

    // 5. City-Exact: verified real coordinate with City or Exact precision -> mounts globe plate and plots
    {
        let mut app = page_app(palette);
        let exact_point = GeoPoint::new(
            31.23,
            121.47,
            GeoSource::EndpointReported,
            GeoPrecision::Exact,
        )
        .expect("valid exact point");
        assert!(
            exact_point.is_plottable(),
            "exact precision must be plottable"
        );
        let node_exact = GlobeNode::new(
            "node_city_exact",
            "Shanghai",
            GeoLocation::Known(exact_point),
            GlobeNodeCategory::Exit,
        );
        let city_point = GeoPoint::new(35.68, 139.69, GeoSource::GeoIpDatabase, GeoPrecision::City)
            .expect("valid city point");
        assert!(
            city_point.is_plottable(),
            "city precision must be plottable"
        );
        let node_city = GlobeNode::new(
            "node_city",
            "Tokyo",
            GeoLocation::Known(city_point),
            GlobeNodeCategory::Relay,
        );
        let data = GlobeData::new(
            vec![node_exact, node_city],
            vec![GlobeLink::new("node_city_exact", "node_city", 1_000_000.0)],
        );
        mount(&mut app, globe_page(&data, GlobeMode::Globe, &palette));
        assert!(
            first_plate_opt(&mut app).is_some(),
            "City-Exact must mount the globe plate"
        );
        let plate = first_plate(&mut app);
        assert_eq!(plate.0.nodes.len(), 2);
        assert_eq!(plate.0.links.len(), 1);
        assert_eq!(data.plottable_count(), 2);
    }
}

/// EFFECTS-027 #99: the pick record restamps the header's detail line from
/// the single pick truth, and the idle line states that no pick happened.
#[test]
fn picked_record_restamps_the_detail_line() {
    let palette = UiPalette::new(&Theme::dark());
    let mut app = page_app(palette);
    let data = GlobeData::new(
        vec![node("london", 51.5, -0.1, GlobeNodeCategory::Home)],
        Vec::new(),
    );
    mount(&mut app, globe_page(&data, GlobeMode::Globe, &palette));

    let root = globe_root(&mut app);
    assert!(
        subtree_has_text(app.world(), root, "点击可定位节点查看其地理位置"),
        "the idle detail line states that no pick happened"
    );

    app.world_mut()
        .insert_resource(GlobePicked(Some(GlobePickRecord {
            id: "london".to_owned(),
            label: "london".to_owned(),
            lat_deg: 51.5,
            lon_deg: -0.1,
        })));
    app.update();

    let root = globe_root(&mut app);
    assert!(
        subtree_has_text(app.world(), root, "london — 51.50°, -0.10°"),
        "the detail line restamps from the pick record"
    );
}
