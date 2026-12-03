//! test-intent: behavior
//!
//! The DNS route consumes the shared `DnsQueryHistorySnapshot` through
//! `project_dns_history_page`; this suite proves the production projection and
//! page renderer carry those rows, not just the demo fixture.

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::asset::{AssetApp, AssetPlugin};
use bevy::ecs::entity::Entity;
use bevy::ecs::query::With;
use bevy::image::Image;
use bevy::scene::{CommandsSceneExt, ScenePlugin};
use bevy::ui::widget::Text;
use infiltrator_bevy_ui::pages::dns::{DnsPagePlugin, DnsProjectionUpdated, dns_page};
use infiltrator_bevy_ui::pages::dns_history::{DnsHistoryCard, DnsHistoryListing};
use infiltrator_bevy_ui::surface::dns_projection;
use infiltrator_bevy_widgets::localization::UiLocale;
use infiltrator_bevy_widgets::palette::UiPalette;
use infiltrator_bevy_widgets::theme::Theme;
use infiltrator_contract::dns_query_history::DnsQueryHistorySnapshot;
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::{DnsPageSnapshot, SurfaceSnapshot};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::page::PageData;

fn test_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), ScenePlugin));
    app.init_asset::<Image>();
    app.insert_resource(UiPalette::new(&Theme::dark()));
    app.insert_resource(UiLocale::default());
    app.add_plugins(DnsPagePlugin);
    app
}

#[test]
fn the_dns_route_consumes_the_shared_query_history_readback() {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SurfaceKind::BevyDesktop,
        HostKind::Desktop,
        Failure::new(ErrorCode::NotReady, "test surface", true),
    );
    snapshot.pages.dns = PageData::ready(DnsPageSnapshot::default());
    snapshot.dns_query_history = DnsQueryHistorySnapshot::demo_fixture();

    let projection = dns_projection(&snapshot);
    assert_eq!(projection.history.total_count, 3);
    assert_eq!(projection.history.filtered_count, 3);
    assert_eq!(
        projection.history.rows[0].domain,
        "nonexistent-test-host.local"
    );

    let mut app = test_app();
    let palette = UiPalette::new(&Theme::dark());
    app.world_mut()
        .commands()
        .spawn_scene(dns_page(&projection, &palette));
    app.update();

    let world = app.world_mut();
    let mut cards = world.query_filtered::<Entity, With<DnsHistoryCard>>();
    assert!(
        cards.single(world).is_ok(),
        "the DNS page rendered the history card"
    );
    let mut listings = world.query::<(&Text, &DnsHistoryListing)>();
    let (text, _) = listings
        .single(world)
        .expect("the DNS page rendered the history listing");
    let newest = text
        .0
        .find("nonexistent-test-host.local")
        .expect("newest record reaches the listing");
    let oldest = text
        .0
        .find("api.github.com")
        .expect("oldest record reaches the listing");
    assert!(newest < oldest, "history rows stay newest-first");

    let mut changed_snapshot = snapshot.clone();
    changed_snapshot.dns_query_history.records[0].name = "updated.example".to_owned();
    let changed = dns_projection(&changed_snapshot);
    app.world_mut()
        .commands()
        .trigger(DnsProjectionUpdated(changed));
    app.update();

    let world = app.world_mut();
    let mut listings = world.query::<(&Text, &DnsHistoryListing)>();
    let (text, _) = listings
        .single(world)
        .expect("the DNS page kept its history listing");
    assert!(text.0.contains("updated.example"));
    assert!(!text.0.contains("api.github.com"));
}
