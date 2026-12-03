//! Behavior cases for overview public.
//! test-intent: behavior

use super::*;
use bevy::ui::InteractionDisabled;
use infiltrator_bevy_ui::pages::overview_public_ip::{
    IpQualityTextKind, PublicIpQualityRefreshButton, PublicIpQualityRefreshText,
    PublicIpQualityText,
};
use infiltrator_bevy_ui::surface::{DemoSurfaceSource, SurfaceSource};
use infiltrator_contract::ip_quality::{
    IpQualityRecord, IpQualitySnapshot, IpRiskLevel, IpUsageType,
};
use infiltrator_contract::public_ip::PublicIpProbeSnapshot;

#[test]
fn overview_public_ip_probe_card_mounts_and_updates_in_place() {
    let mut app = mounted_default();
    let card_entity = {
        let world = app.world_mut();
        let mut cards = world.query::<(Entity, &PublicIpProbeCard)>();
        cards.single(world).expect("public ip probe card").0
    };
    assert!(card_entity != Entity::PLACEHOLDER);

    {
        let world = app.world_mut();
        let mut texts = world.query::<(&PublicIpText, &Text)>();
        assert!(
            texts.iter(world).any(|(marker, text)| {
                marker.0 == PublicIpTextKind::Ip && text.0 == "203.0.113.7"
            })
        );
    }

    let mut projection = DemoOverviewSource::running().current();
    projection.public_ip = PublicIpProbeSnapshot::failed(1, 2, "network timeout");
    app.world_mut()
        .commands()
        .trigger(OverviewProjectionUpdated(projection));
    app.update();

    let world = app.world_mut();
    let mut texts = world.query::<(&PublicIpText, &Text)>();
    assert!(texts.iter(world).any(|(marker, text)| {
        marker.0 == PublicIpTextKind::Status && text.0 == "network timeout"
    }));
}

/// The hero's exit facts are another projection consumer, not a second
/// business source: the same typed public-IP refresh updates them in place.
#[test]
fn overview_hero_exit_facts_restamp_with_public_ip_snapshot() {
    let mut app = mounted_default();
    let mut projection = DemoOverviewSource::running().current();
    projection.public_ip = PublicIpProbeSnapshot::failed(1, 2, "network timeout");
    app.world_mut()
        .commands()
        .trigger(OverviewProjectionUpdated(projection));
    app.update();

    let world = app.world_mut();
    let mut texts = world.query::<(&PublicIpText, &Text)>();
    let values: Vec<_> = texts
        .iter(world)
        .map(|(marker, text)| (marker.0, text.0.clone()))
        .collect();
    assert!(
        values
            .iter()
            .any(|(kind, text)| { *kind == PublicIpTextKind::Ip && text == "—" })
    );
    assert!(
        values
            .iter()
            .any(|(kind, text)| { *kind == PublicIpTextKind::Location && text == "—" })
    );
    assert!(
        values
            .iter()
            .any(|(kind, text)| { *kind == PublicIpTextKind::Isp && text == "—" })
    );
}

#[test]
fn overview_public_ip_refresh_button_submits_refresh_command() {
    let sink = Arc::new(DemoCommandSink::accepting());
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins((AssetPlugin::default(), ScenePlugin));
    app.init_asset::<Image>();
    app.add_plugins(ShellPlugin::default());
    app.add_plugins(PagesPlugin::demo());
    app.add_plugins(CommandPumpPlugin::new(sink.clone()));
    app.update();

    let button = {
        let world = app.world_mut();
        let mut buttons = world.query::<(Entity, &PublicIpRefreshButton)>();
        buttons
            .iter(world)
            .next()
            .expect("public ip refresh button")
            .0
    };

    app.world_mut()
        .commands()
        .trigger(Activate { entity: button });
    app.update();

    assert!(sink.submitted().contains(&UiCommand::RefreshPublicIpProbe));
}

fn quality_record(ip: &str) -> IpQualityRecord {
    IpQualityRecord::new(
        ip,
        IpUsageType::Residential,
        IpRiskLevel::Clean,
        1_741_300_000_000,
    )
}

fn app_with_quality(quality: IpQualitySnapshot, public_ip: Option<String>) -> App {
    let mut snapshot = DemoSurfaceSource::running().surface_snapshot();
    snapshot.revision += 1;
    snapshot.ip_quality = quality;
    snapshot.public_ip.ip = public_ip;
    let mut app = mounted_app_with(DemoSurfaceSource::with_snapshot(snapshot.clone()));
    app.world_mut()
        .trigger(infiltrator_bevy_ui::surface::SurfaceSnapshotUpdated(
            snapshot,
        ));
    app.update();
    app
}

#[test]
fn overview_ip_quality_refresh_is_owner_state_driven() {
    let mut app = app_with_quality(
        IpQualitySnapshot::ready(1, 2, quality_record("198.51.100.7"), true, Some(60)),
        Some("203.0.113.7".to_owned()),
    );
    let world = app.world_mut();
    let mut facts = world.query::<(&PublicIpQualityText, &Text)>();
    assert!(facts.iter(world).any(|(marker, text)| {
        marker.0 == IpQualityTextKind::Status
            && text.0 == "quality · Residential · Clean · cached 60s"
    }));
    let mut refresh = world.query::<(&PublicIpQualityRefreshText, &Text)>();
    assert!(
        refresh
            .iter(world)
            .any(|(_, text)| text.0 == "refresh quality")
    );
}

#[test]
fn overview_ip_quality_probing_disables_refresh_and_writes_progress_copy() {
    let mut app = app_with_quality(
        IpQualitySnapshot::probing(1, 2),
        Some("203.0.113.7".to_owned()),
    );
    let world = app.world_mut();
    let mut refresh = world.query::<(&PublicIpQualityRefreshText, &Text)>();
    assert!(refresh.iter(world).any(|(_, text)| text.0 == "probing..."));
    let mut disabled = world.query::<(&PublicIpQualityRefreshButton, &InteractionDisabled)>();
    assert!(disabled.iter(world).count() > 0);
}

#[test]
fn overview_ip_quality_unsupported_cannot_refresh_and_shows_owner_reason() {
    let mut app = app_with_quality(
        IpQualitySnapshot::unsupported(1, 2, "no local quality owner"),
        None,
    );
    let world = app.world_mut();
    let mut facts = world.query::<(&PublicIpQualityText, &Text)>();
    assert!(facts.iter(world).any(|(marker, text)| {
        marker.0 == IpQualityTextKind::Status && text.0 == "quality · unsupported"
    }));
    assert!(facts.iter(world).any(|(marker, text)| {
        marker.0 == IpQualityTextKind::Reason && text.0 == "unsupported: no local quality owner"
    }));
    let mut disabled = world.query::<(&PublicIpQualityRefreshButton, &InteractionDisabled)>();
    assert!(disabled.iter(world).count() > 0);
}

#[test]
fn overview_ip_quality_refresh_submits_the_current_owner_address() {
    let sink = Arc::new(DemoCommandSink::accepting());
    let mut app = app_with_quality(
        IpQualitySnapshot::ready(1, 2, quality_record("198.51.100.7"), false, None),
        Some("203.0.113.7".to_owned()),
    );
    app.add_plugins(CommandPumpPlugin::new(sink.clone()));
    app.update();

    let button = {
        let world = app.world_mut();
        let mut buttons = world.query::<(Entity, &PublicIpQualityRefreshButton)>();
        buttons
            .iter(world)
            .next()
            .expect("quality refresh button")
            .0
    };
    app.world_mut()
        .commands()
        .trigger(Activate { entity: button });
    app.update();

    assert!(sink.submitted().contains(&UiCommand::RefreshIpQuality {
        ip: Some("203.0.113.7".to_owned()),
    }));
    assert!(!sink.submitted().contains(&UiCommand::RefreshPublicIpProbe));
}

/// The hero's exit address rides the same marker as the probe card's, so the
/// page's one refresh pass restamps the banner too. A hero that keeps the
/// address it read at mount is a second, staler copy of one fact.
#[test]
fn overview_hero_exit_address_restamps_with_the_public_ip_snapshot() {
    let mut app = mounted_default();
    let banner = {
        let world = app.world_mut();
        let mut banners = world.query::<(Entity, &OverviewStatusCard)>();
        banners.iter(world).next().expect("the hero band mounts").0
    };

    let mut projection = DemoOverviewSource::running().current();
    projection.public_ip = PublicIpProbeSnapshot::failed(1, 2, "network timeout");
    app.world_mut()
        .commands()
        .trigger(OverviewProjectionUpdated(projection));
    app.update();

    let world = app.world_mut();
    let inside = descendants(world, banner);
    let mut facts = world.query::<(Entity, &PublicIpText, &Text)>();
    let hero: Vec<(PublicIpTextKind, String)> = facts
        .iter(world)
        .filter(|(entity, ..)| inside.contains(entity))
        .map(|(_, marker, text)| (marker.0, text.0.clone()))
        .collect();
    assert!(
        hero.iter()
            .any(|(kind, text)| { *kind == PublicIpTextKind::Ip && text == "—" }),
        "the hero must follow the failed probe, got {hero:?}"
    );
}
