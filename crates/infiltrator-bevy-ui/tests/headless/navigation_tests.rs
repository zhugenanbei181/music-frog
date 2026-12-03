//! The shell's passive consumption of the owner-published navigation capability.

use crate::support::{headless_plugins, subtree_has_text};
use bevy::app::App;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::message::Messages;
use bevy::ecs::query::With;
use bevy::ui::Display;
use bevy::ui::prelude::Node;
use bevy::ui_widgets::Activate;
use infiltrator_bevy_ui::app::{BottomNavItem, ShellPlugin, SidebarNavItem, SidebarNavStack};
use infiltrator_bevy_ui::pages::about::{
    ToolEntryButton, ToolsPageRoot, ToolsRouteIntent, ToolsSectionMarker, ToolsUnavailableRow,
    tool_route,
};
use infiltrator_bevy_ui::route::{PagesPlugin, Route, RouteChanged};
use infiltrator_bevy_ui::surface::{DemoSurfaceSource, SurfaceSnapshotUpdated};
use infiltrator_bevy_widgets::icon::IconPlate;
use infiltrator_bevy_widgets::palette::rem;
use infiltrator_contract::navigation_capability::{
    NavigationCapabilitySnapshot, NavigationFeatureState,
};
use infiltrator_contract::surface::SurfaceKind;
use infiltrator_presentation::tools_page_projection::ToolsPageTarget;
use infiltrator_presentation::tools_page_projection::ToolsSectionKind;
use lurker_core_contract::page::PageData;

fn mounted_source() -> DemoSurfaceSource {
    DemoSurfaceSource::running()
}

fn app_with_source(source: DemoSurfaceSource) -> App {
    let mut app = App::new();
    headless_plugins(&mut app);
    app.add_message::<ToolsRouteIntent>();
    app.add_plugins(ShellPlugin::new_with_width(
        infiltrator_contract::theme::ThemePreference::default(),
        1180.0,
    ));
    app.add_plugins(PagesPlugin::new_surface(source));
    app.update();
    app
}

fn row_display(app: &mut App, target: Route) -> Display {
    app.world_mut()
        .query::<(&SidebarNavItem, &Node)>()
        .iter(app.world())
        .find_map(|(item, node)| (item.0 == target).then_some(node.display))
        .expect("the requested sidebar row is mounted")
}

fn has_row(app: &mut App, target: Route) -> bool {
    row_display(app, target) != Display::None
}

fn set_capability(app: &mut App, features: NavigationFeatureState) {
    let mut snapshot = app
        .world()
        .resource::<infiltrator_bevy_ui::surface::LatestSurfaceSnapshot>()
        .0
        .clone();
    snapshot.revision += 1;
    snapshot.core.revision += 1;
    snapshot.navigation_capability = PageData::ready(NavigationCapabilitySnapshot::resolve(
        SurfaceKind::BevyDesktop,
        features,
        "overview",
    ));
    app.world_mut()
        .commands()
        .trigger(SurfaceSnapshotUpdated(snapshot));
    app.update();
}

fn section_markers(world: &mut bevy::ecs::world::World) -> Vec<ToolsSectionKind> {
    let root_entity = world
        .query_filtered::<bevy::ecs::entity::Entity, bevy::ecs::query::With<ToolsPageRoot>>()
        .single(world)
        .expect("tools page mounted");
    crate::support::subtree_with::<ToolsSectionMarker>(world, root_entity)
        .into_iter()
        .map(|entity| {
            world
                .get::<ToolsSectionMarker>(entity)
                .copied()
                .expect("section marker")
                .0
        })
        .collect()
}

fn tools_root(world: &mut bevy::ecs::world::World) -> bevy::ecs::entity::Entity {
    world
        .query_filtered::<bevy::ecs::entity::Entity, bevy::ecs::query::With<ToolsPageRoot>>()
        .single(world)
        .expect("tools page mounted")
}

#[test]
fn tools_mounts_typed_sections_in_owner_order_and_routes_available_rows() {
    let mut app = app_with_source(mounted_source());
    app.add_message::<ToolsRouteIntent>();
    app.world_mut().trigger(RouteChanged(Route::Tools));
    app.update();

    assert_eq!(
        section_markers(app.world_mut()),
        vec![
            ToolsSectionKind::Navigation,
            ToolsSectionKind::Settings,
            ToolsSectionKind::Other,
        ]
    );
    let root_entity = tools_root(app.world_mut());
    assert!(
        subtree_has_text(app.world(), root_entity, "免责声明"),
        "Other owns the disclaimer row"
    );
    assert!(
        subtree_has_text(app.world(), root_entity, "开源许可"),
        "Other owns the licenses row"
    );

    let doctor_button = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &ToolEntryButton)>()
        .iter(app.world())
        .find_map(|(entity, button)| (button.0 == Route::Doctor).then_some(entity))
        .expect("doctor available row");
    app.world_mut().trigger(Activate {
        entity: doctor_button,
    });
    app.update();
    assert_eq!(
        app.world()
            .resource::<Messages<ToolsRouteIntent>>()
            .get_cursor()
            .read(app.world().resource::<Messages<ToolsRouteIntent>>())
            .last()
            .map(|intent| intent.0),
        Some(Route::Doctor),
    );
    assert_eq!(
        app.world()
            .resource::<infiltrator_bevy_ui::route::ActiveRoute>()
            .0,
        Some(Route::Doctor)
    );
}

#[test]
fn unavailable_settings_rows_render_without_controls_or_intents() {
    let mut app = app_with_source(mounted_source());
    app.world_mut().trigger(RouteChanged(Route::Tools));
    app.update();

    let root_entity = tools_root(app.world_mut());
    assert!(
        subtree_has_text(app.world(), root_entity, "桌面快捷键"),
        "the typed unavailable row is visible"
    );

    let unavailable_entities =
        crate::support::subtree_with::<ToolsUnavailableRow>(app.world(), root_entity);
    assert_eq!(
        unavailable_entities.len(),
        4,
        "Hotkey, Access, Backup and Advanced are the typed unavailable rows"
    );
    assert!(
        unavailable_entities
            .iter()
            .all(|entity| app.world().get::<ToolEntryButton>(*entity).is_none()),
        "unavailable rows have no typed navigation control"
    );

    let before = app
        .world()
        .resource::<infiltrator_bevy_ui::route::ActiveRoute>()
        .0;
    for entity in unavailable_entities {
        app.world_mut().trigger(Activate { entity });
        app.update();
    }
    assert_eq!(
        before,
        app.world()
            .resource::<infiltrator_bevy_ui::route::ActiveRoute>()
            .0,
        "unavailable rows dispatch no route intent"
    );
}

#[test]
fn settings_rows_reuse_the_existing_settings_route() {
    assert_eq!(tool_route(ToolsPageTarget::Settings), Route::Settings);
}

#[test]
fn the_sidebar_hides_capability_gated_rows_from_the_owner_readback() {
    let mut app = app_with_source(mounted_source());
    assert!(has_row(&mut app, Route::Proxies));
    assert!(has_row(&mut app, Route::Logs));

    set_capability(&mut app, NavigationFeatureState::new(false, false));
    assert!(!has_row(&mut app, Route::Proxies));
    assert!(!has_row(&mut app, Route::Logs));
    assert!(has_row(&mut app, Route::Overview));

    set_capability(&mut app, NavigationFeatureState::new(true, true));
    assert!(has_row(&mut app, Route::Proxies));
    assert!(has_row(&mut app, Route::Logs));
}

#[test]
fn a_capability_reduced_rail_uses_the_shared_density_owner() {
    let mut app = App::new();
    headless_plugins(&mut app);
    app.add_plugins(ShellPlugin::new_with_width(
        infiltrator_contract::theme::ThemePreference::default(),
        720.0,
    ));
    app.add_plugins(PagesPlugin::new_surface(mounted_source()));
    app.update();

    set_capability(&mut app, NavigationFeatureState::new(false, false));
    let (row_count, heights, icons) = {
        let world = app.world_mut();
        let mut rows = world.query::<(&SidebarNavItem, &Node, &Children)>();
        let visible: Vec<_> = rows
            .iter(world)
            .filter(|(_, node, _)| node.display != Display::None)
            .map(|(_, node, children)| {
                (
                    node.min_height,
                    children.iter().copied().collect::<Vec<_>>(),
                )
            })
            .collect();
        let mut icon_nodes = world.query_filtered::<&Node, With<IconPlate>>();
        let icons = visible
            .iter()
            .filter_map(|(_, children)| {
                children
                    .iter()
                    .find_map(|child| icon_nodes.get(world, *child).ok())
                    .map(|node| node.width)
            })
            .collect::<Vec<_>>();
        (
            visible.len(),
            visible
                .iter()
                .map(|(height, _)| *height)
                .collect::<Vec<_>>(),
            icons,
        )
    };
    assert_eq!(row_count, 6, "two capability-gated rows are hidden");
    assert!(heights.iter().all(|height| *height == rem(60.0)));
    assert!(icons.iter().all(|icon| *icon == rem(32.0)));
    {
        let world = app.world_mut();
        let mut stacks = world.query_filtered::<&Node, With<SidebarNavStack>>();
        let stack = stacks.single(world).expect("one sidebar destination stack");
        assert_eq!(stack.row_gap, rem(0.0));
    }

    set_capability(&mut app, NavigationFeatureState::new(true, true));
    let (row_count, heights) = {
        let world = app.world_mut();
        let mut rows = world.query::<(&SidebarNavItem, &Node)>();
        let heights = rows
            .iter(world)
            .filter(|(_, node)| node.display != Display::None)
            .map(|(_, node)| node.min_height)
            .collect::<Vec<_>>();
        (heights.len(), heights)
    };
    assert_eq!(row_count, 8);
    assert!(heights.iter().all(|height| *height == rem(44.0)));
}

#[test]
fn the_dock_hides_capability_gated_rows_from_the_same_readback() {
    let mut app = App::new();
    headless_plugins(&mut app);
    app.add_plugins(ShellPlugin::new_with_width(
        infiltrator_contract::theme::ThemePreference::default(),
        480.0,
    ));
    app.add_plugins(PagesPlugin::new_surface(mounted_source()));
    app.update();

    set_capability(&mut app, NavigationFeatureState::new(false, false));
    let mut query = app.world_mut().query::<(&BottomNavItem, &Node)>();
    let displays: Vec<(Route, Display)> = query
        .iter(app.world())
        .map(|(item, node)| (item.0, node.display))
        .collect();
    assert!(
        displays
            .iter()
            .any(|(route, display)| *route == Route::Proxies && *display == Display::None),
        "the owner hides proxies on the mobile row as well"
    );
}

#[test]
fn tools_mounts_the_owner_capability_entries_and_routes_them() {
    let mut app = app_with_source(mounted_source());
    app.world_mut().trigger(RouteChanged(Route::Tools));
    app.update();

    let root = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &ToolsPageRoot)>()
        .single(app.world())
        .expect("tools page mounted")
        .0;
    assert!(
        subtree_has_text(app.world(), root, "自愈诊断"),
        "the owner's Tools entries reach the mounted page"
    );
    assert!(subtree_has_text(app.world(), root, "应用分流"));

    let button = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &ToolEntryButton)>()
        .iter(app.world())
        .find_map(|(entity, target)| (target.0 == Route::Doctor).then_some(entity))
        .expect("doctor has a typed Tools button");
    app.world_mut().trigger(Activate { entity: button });
    app.update();
    assert_eq!(
        app.world()
            .resource::<infiltrator_bevy_ui::route::ActiveRoute>()
            .0,
        Some(Route::Doctor)
    );
}
