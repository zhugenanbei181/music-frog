//! Headless tests for the complete Bevy 0.30 business page matrix:
//! testing route mounting under ContentSlot, typed in-place projection updates,
//! AccessKit semantic markers, and idempotency across all 11 routes.

use bevy::MinimalPlugins;
use bevy::a11y::AccessibilityNode;
use bevy::app::App;
use bevy::asset::{AssetApp, AssetPlugin};
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::world::World;
use bevy::image::Image;
use bevy::scene::ScenePlugin;
use bevy::ui::widget::Text;
use infiltrator_bevy_ui::app::{ContentSlot, ShellPlugin};
use infiltrator_bevy_ui::pages::app_routing::{
    AppItem, AppRoutingProjection, AppRoutingProjectionUpdated, AppRuleText,
};
use infiltrator_bevy_ui::pages::connections::{
    ConnSpeedText, ConnectionsProjection, ConnectionsProjectionUpdated,
};
use infiltrator_bevy_ui::pages::dns::{DnsProjection, DnsProjectionUpdated, DnsServerItem};
use infiltrator_bevy_ui::pages::dns_servers::DnsServerLatency;
use infiltrator_bevy_ui::pages::doctor::{
    CheckStateText, DoctorCheckItem, DoctorProjection, DoctorProjectionUpdated,
};
use infiltrator_bevy_ui::pages::logs::{
    LogEntry, LogMessageText, LogsProjection, LogsProjectionUpdated,
};
use infiltrator_bevy_ui::pages::profiles::{
    ProfileItem, ProfileNameText, ProfilesProjection, ProfilesProjectionUpdated,
};
use infiltrator_bevy_ui::pages::proxies::{
    LatencyText, NodeNameText, ProxiesProjection, ProxiesProjectionUpdated, ProxyGroup, ProxyNode,
};
use infiltrator_bevy_ui::pages::rules::{RuleItem, RulesProjection, RulesProjectionUpdated};
use infiltrator_bevy_ui::pages::rules_projection::{RuleHitText, RuleProxyText};
use infiltrator_bevy_ui::pages::settings::SettingsProjectionUpdated;
use infiltrator_bevy_ui::pages::settings::settings_core::{
    SettingsLine, SettingsLineKind, SettingsProjection,
};
use infiltrator_bevy_ui::pages::sync::sync_backup::{BackupCardLine, BackupCardText};
use infiltrator_bevy_ui::pages::sync::{
    SnapshotItem, SyncLine, SyncLineKind, SyncProjection, SyncProjectionUpdated,
};
use infiltrator_bevy_ui::projection::DemoOverviewSource;
use infiltrator_bevy_ui::route::{PageRoot, PagesPlugin, Route, RouteChanged};
use infiltrator_bevy_widgets::localization::UiLocale;
use infiltrator_contract::backup_restore::{
    BackupDeliveryTarget, BackupOperationReceipt, BackupRestoreSnapshot,
};
use infiltrator_contract::connection::{ConnectionRateObservation, ConnectionStreamPhase};
use infiltrator_contract::controller::{ControllerAuthSnapshot, ControllerAuthStatus};
use infiltrator_contract::dns::{
    DnsCoreSwitches, DnsEnhancedMode, DnsFakeIpFilterMode, FakeIpMappingPool,
};
use infiltrator_contract::dns_cache::DnsCacheFlushReport;
use infiltrator_contract::dns_form::DnsWorkbenchForm;
use infiltrator_contract::dns_latency::DnsLatencyReport;
use infiltrator_contract::dns_leak::DnsLeakReport;
use infiltrator_contract::dns_self_heal::DnsSelfHealSnapshot;
use infiltrator_contract::doctor::DoctorStatus;
use infiltrator_contract::ipv6::Ipv6RoutingSnapshot;
use infiltrator_contract::lan::LanSharingSnapshot;
use infiltrator_contract::logs::LogLevel;
use infiltrator_contract::offline_startup::{LocalAssetStatus, OfflineStartupSnapshot};
use infiltrator_contract::port_conflict::{PortBinding, PortConflict, PortConflictSnapshot};
use infiltrator_contract::proxies::ProxyGroupClassification;
use infiltrator_contract::resources::{CoreGcStatus, CoreResourceSnapshot, ResourceAvailability};
use infiltrator_contract::rule_provider_snapshot::RuleProviderSnapshot;
use infiltrator_contract::runtime_control::RuntimeControlStatus;
use infiltrator_contract::service_mode::{
    ServiceModePlatform, ServiceModeSnapshot, ServiceModeState,
};
use infiltrator_contract::stun_probe::StunProbeReport;
use infiltrator_contract::surface_snapshot::ConnectionSnapshot;
use infiltrator_contract::sync::SyncStatus;
use infiltrator_contract::version::{
    CoreArtifactVerification, CoreChannelSnapshot, CoreChannelStatus, CoreRelease,
    CoreRollbackSnapshot, CoreVersionSnapshot, EngineNeutralReleaseChannel, EngineReleaseChannel,
};
use infiltrator_domain::app_routing::{AppRoutingMode, AppRoutingRule};
use infiltrator_domain::rules::view::RULE_PUBLISH_LIMIT;
use infiltrator_presentation::resource_manifest_projection::ResourceManifestProjection;
use infiltrator_test_support::subscription_filter_fixture::{FIXTURE_DOCUMENT, observation};
use lurker_core_contract::identity::{
    CoreGeneration, CoreIdentity, CoreInstanceId, CoreScope, CoreVersion, EngineId,
};
use lurker_core_contract::outbound::details::OutboundHealthObservation;
use lurker_core_contract::outbound::preferences::OutboundLayout;
use lurker_core_contract::page::PageStatus;

fn create_test_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins((AssetPlugin::default(), ScenePlugin));
    app.init_asset::<Image>();
    app.add_plugins(ShellPlugin::default());
    app.add_plugins(PagesPlugin::new(DemoOverviewSource::running()));
    app.update();
    app
}

fn current_page_root(world: &mut World) -> (Entity, Route) {
    let mut roots = world.query::<(Entity, &PageRoot)>();
    let (id, root) = roots.single(world).expect("exactly one mounted page root");
    (id, root.0)
}

fn content_slot_entity(world: &mut World) -> Entity {
    let mut slots = world.query::<(Entity, &ContentSlot)>();
    slots.single(world).expect("content slot").0
}

#[test]
fn all_eleven_routes_mount_under_content_slot() {
    let mut app = create_test_app();
    let slot = content_slot_entity(app.world_mut());

    for route in Route::ALL {
        app.world_mut().commands().trigger(RouteChanged(route));
        app.update();

        let world = app.world_mut();
        let (root, mounted_route) = current_page_root(world);
        assert_eq!(mounted_route, route, "route matches {route:?}");

        let parent = world
            .get::<ChildOf>(root)
            .expect("mounted page has parent")
            .0;
        assert_eq!(
            parent, slot,
            "page root is parented under ContentSlot for {route:?}"
        );

        let mut a11y_query = world.query::<&AccessibilityNode>();
        assert!(
            a11y_query.iter(world).count() > 0,
            "page carries semantic nodes"
        );
    }
}

#[test]
fn proxies_page_in_place_update() {
    let mut app = create_test_app();
    app.world_mut()
        .commands()
        .trigger(RouteChanged(Route::Proxies));
    app.update();

    let world = app.world_mut();
    let (_, route) = current_page_root(world);
    assert_eq!(route, Route::Proxies);

    // Initial check from demo
    {
        let mut names = world.query::<(&Text, &NodeNameText)>();
        let node0 = names
            .iter(world)
            .find(|(_, m)| m.group_idx == 0 && m.node_idx == 0);
        assert!(node0.is_some());
    }

    // Trigger updated projection
    let updated = ProxiesProjection {
        name_runs: Default::default(),
        search_query: String::new(),
        active_exit: "🇯🇵 日本东京 01 · 专线".to_owned(),
        testing: true,
        filter_alive: false,
        sort_order: Default::default(),
        layout: OutboundLayout::Grid,
        custom_node: Default::default(),
        groups: vec![ProxyGroup {
            collection_id: None,
            name: "节点选择 (PROXIES)".to_owned(),
            group_type: "Selector".to_owned(),
            classification: ProxyGroupClassification::Selector,
            current: "🇯🇵 日本东京 01 · 专线".to_owned(),
            outbound_selection_available: true,
            expanded: true,
            proxies: vec![ProxyNode {
                outbound_id: None,
                name: "🇯🇵 日本东京 01 · 专线".to_owned(),
                node_type: "Shadowsocks".to_owned(),
                delay_ms: Some(42),
                latency_samples: Default::default(),
                health: OutboundHealthObservation::Unknown,
                selected: true,
                favorite: true,
                features: vec!["Reality".to_owned()],
            }],
        }],
    };

    app.world_mut()
        .commands()
        .trigger(ProxiesProjectionUpdated(updated));
    app.update();

    let world = app.world_mut();
    let mut names = world.query::<(&Text, &NodeNameText)>();
    let (text, _) = names
        .iter(world)
        .find(|(_, m)| m.group_idx == 0 && m.node_idx == 0)
        .expect("node found");
    assert_eq!(text.0, "🇯🇵 日本东京 01 · 专线");

    let mut latencies = world.query::<(&Text, &LatencyText)>();
    let (lat_text, _) = latencies
        .iter(world)
        .find(|(_, m)| m.group_idx == 0 && m.node_idx == 0)
        .expect("latency found");
    assert_eq!(lat_text.0, "42 ms");
}

#[test]
fn profiles_page_in_place_update() {
    let mut app = create_test_app();
    app.world_mut()
        .commands()
        .trigger(RouteChanged(Route::Profiles));
    app.update();

    let updated = ProfilesProjection {
        auto_update_interval_hours: 12,
        updating: false,
        aggregation: None,
        aggregation_templates: Vec::new(),
        aggregation_templates_available: true,
        yaml_ast_diff: None,
        snapshot_history: None,
        apply_transaction: None,
        editor_read: Default::default(),
        profile_document: None,
        profile_options: None,
        script_sandbox: None,
        script_export: None,
        profiles: vec![ProfileItem {
            id: "sub-custom".to_owned(),
            name: "自建中继节点订阅".to_owned(),
            url: "https://my.nodes.net/sub".to_owned(),
            updated_at: "2026-09-02 11:00".to_owned(),
            upload_bytes: Some(500_000_000),
            download_bytes: Some(20_000_000_000),
            total_bytes: Some(500_000_000_000),
            is_active: true,
            user_agent: "Clash.Meta/1.18.0".to_owned(),
            insecure_skip_verify: false,
            etag: Some("\"etag-custom\"".to_owned()),
            last_modified: None,
            has_backup: false,
            cron_expression: None,
            auto_update_enabled: true,
            update_interval_hours: Some(12),
            next_update: None,
            auto_reload_core: true,
            filter: Default::default(),
            filter_source: observation("sub-custom", FIXTURE_DOCUMENT, Default::default())
                .map(|observation| observation.workspace_identity),
            write_protection: Default::default(),
            failure: None,
        }],
    };

    app.world_mut()
        .commands()
        .trigger(ProfilesProjectionUpdated(updated));
    app.update();

    let world = app.world_mut();
    let mut names = world.query::<(&Text, &ProfileNameText)>();
    let (text, _) = names
        .iter(world)
        .find(|(_, m)| m.0 == 0)
        .expect("profile name");
    assert_eq!(text.0, "自建中继节点订阅");
}

#[test]
fn rules_page_in_place_update() {
    let mut app = create_test_app();
    app.insert_resource(UiLocale::new("en-US"));
    app.world_mut()
        .commands()
        .trigger(RouteChanged(Route::Rules));
    app.update();

    let updated = RulesProjection {
        total_rules: 9999,
        default_action: "REJECT".to_owned(),
        manifest: ResourceManifestProjection {
            rule_providers: vec![RuleProviderSnapshot {
                name: "custom-mrs".to_owned(),
                provider_type: "mrs".to_owned(),
                rule_count: 5000,
                behavior: "domain".to_owned(),
                vehicle_type: "File".to_owned(),
                updated_at: "2026-09-02 12:00".to_owned(),
                source_url: None,
                refresh_interval_secs: Some(86_400),
                cache_fingerprint: None,
                controller: None,
            }],
            ..Default::default()
        },
        rules: vec![RuleItem {
            edit_id: None,
            raw: "DOMAIN-SUFFIX,anthropic.com,AI-PROXIES".to_owned(),
            source_ip: false,
            no_resolve: false,
            failure: None,
            id: 1,
            rule_type: "DOMAIN-SUFFIX".to_owned(),
            payload: "anthropic.com".to_owned(),
            proxy: "AI-PROXIES".to_owned(),
            hit_count: Some(8888),
            is_enabled: true,
            last_hit_secs: None,
            is_shadowed: false,
            shadow_reason: None,
        }],
        tracer: Default::default(),
        hit_audit: Default::default(),
        mrs_acceleration: Default::default(),
        truncated_rule_count: None,
        rule_publish_limit: RULE_PUBLISH_LIMIT,
        provider_cache: Default::default(),
        etag_support: Default::default(),
        json_documents: Vec::new(),
    };

    app.world_mut()
        .commands()
        .trigger(RulesProjectionUpdated(updated));
    app.update();

    let world = app.world_mut();
    let mut hits = world.query::<(&Text, &RuleHitText)>();
    let (hit_text, _) = hits.iter(world).find(|(_, m)| m.0 == 0).expect("rule hit");
    assert_eq!(hit_text.0, "8888 local trace hits");

    let mut proxies = world.query::<(&Text, &RuleProxyText)>();
    let (proxy_text, _) = proxies
        .iter(world)
        .find(|(_, m)| m.0 == 0)
        .expect("rule proxy");
    assert_eq!(proxy_text.0, "AI-PROXIES");
}

#[test]
fn connections_page_in_place_update() {
    let mut app = create_test_app();
    app.world_mut()
        .commands()
        .trigger(RouteChanged(Route::Connections));
    app.update();

    let updated = ConnectionsProjection {
        total_connections: 1,
        total_upload_bytes: 1_000_000,
        total_download_bytes: 5_000_000,
        stream_phase: ConnectionStreamPhase::Live,
        connections: vec![ConnectionSnapshot {
            start: String::new(),
            id: "c-test".to_owned(),
            destination_host: "musicfrog.app:443".to_owned(),
            host: "musicfrog.app:443".to_owned(),
            process: "musicfrog-client".to_owned(),
            rule: "DOMAIN musicfrog.app".to_owned(),
            rule_payload: "musicfrog.app".to_owned(),
            chain: "DIRECT".to_owned(),
            chains: vec!["DIRECT".to_owned()],
            network: "tcp".to_owned(),
            source_ip: "192.168.1.20".to_owned(),
            source_port: "51432".to_owned(),
            destination_ip: "203.0.113.10".to_owned(),
            destination_port: "443".to_owned(),
            destination_geo_ip: None,
            destination_ip_asn: String::new(),
            rate_observation: ConnectionRateObservation::Measured,
            upload_bps: 1024.0,
            download_bps: 2048.0,
            upload_total: 100_000,
            download_total: 500_000,
        }],
    };

    app.world_mut()
        .commands()
        .trigger(ConnectionsProjectionUpdated(updated));
    app.update();

    let world = app.world_mut();
    let mut speeds = world.query::<(&Text, &ConnSpeedText)>();
    let (speed_text, _) = speeds
        .iter(world)
        .find(|(_, m)| m.0 == 0)
        .expect("conn speed");
    assert!(speed_text.0.contains("1.00 KB/s"));
}

#[test]
fn logs_page_in_place_update() {
    let mut app = create_test_app();
    app.world_mut()
        .commands()
        .trigger(RouteChanged(Route::Logs));
    app.update();

    let updated = LogsProjection {
        status: PageStatus::Ready,
        generation: 0,
        session_token: None,
        total_entries: 1,
        active_level: Some(LogLevel::Warn),
        entries: vec![LogEntry {
            id: 1,
            timestamp: "12:00:00.000".to_owned(),
            level: LogLevel::Warn,
            tag: "CORE".to_owned(),
            message: "Config reload successful without drops".to_owned(),
        }],
    };

    app.world_mut()
        .commands()
        .trigger(LogsProjectionUpdated(updated));
    app.update();

    let world = app.world_mut();
    let mut msgs = world.query::<(&Text, &LogMessageText)>();
    let (msg_text, _) = msgs.iter(world).find(|(_, m)| m.0 == 0).expect("log msg");
    assert_eq!(msg_text.0, "Config reload successful without drops");
}

#[test]
fn settings_page_in_place_update() {
    let mut app = create_test_app();
    app.world_mut()
        .commands()
        .trigger(RouteChanged(Route::Settings));
    app.update();

    let updated = SettingsProjection {
        close_to_tray: Some(false),
        notifications_enabled: Some(true),
        preference_status: PageStatus::Ready,
        runtime_status: RuntimeControlStatus::Ready,
        theme: "system".into(),
        autostart: false,
        system_proxy: false,
        system_proxy_snapshot: Default::default(),
        system_proxy_recovery: Default::default(),
        lan_sharing: Some(LanSharingSnapshot::new(4, true, 7895, "192.168.1.10")),
        lan_security: Some(Default::default()),
        ipv6_routing: Some(Ipv6RoutingSnapshot::new(1, false, true)),
        pac: Default::default(),
        network_roaming: Default::default(),
        vpn: Default::default(),
        privileged_network: Default::default(),
        tun_enabled: Some(true),
        tun_stack: Some("System (Native Stack)".to_owned()),
        tun_auto_route: Some(true),
        tun_strict_route: Some(true),
        controller_port: Some(9099),
        controller_revision: 1,
        log_level: Some("debug".to_owned()),
        core_channel: "alpha".to_owned(),
        core_versions: CoreVersionSnapshot {
            engine_id: EngineId::new("mihomo").unwrap(),
            revision: 1,
            channels: vec![CoreChannelSnapshot {
                engine_id: EngineId::new("mihomo").unwrap(),
                channel: EngineReleaseChannel::common(
                    EngineId::new("mihomo").unwrap(),
                    EngineNeutralReleaseChannel::Alpha,
                ),
                status: CoreChannelStatus::Ready {
                    release: CoreRelease {
                        engine_id: EngineId::new("mihomo").unwrap(),
                        version: "Prerelease-Alpha".to_owned(),
                        release_date: "2026-09-05".to_owned(),
                    },
                },
            }],
            channel_failure: None,
            verification: CoreArtifactVerification::Verified {
                engine_id: EngineId::new("mihomo").unwrap(),
                version: "v1.19.30".to_owned(),
            },
            rollback: CoreRollbackSnapshot::for_engine(EngineId::new("mihomo").unwrap()),
        },
        core_integrity: CoreArtifactVerification::Verified {
            engine_id: EngineId::new("mihomo").unwrap(),
            version: "v1.19.30".to_owned(),
        },
        controller_auth: ControllerAuthSnapshot {
            status: ControllerAuthStatus::Secured,
        },
        service_mode: ServiceModeSnapshot {
            platform: ServiceModePlatform::LinuxPolkit,
            state: ServiceModeState::Ready,
        },
        port_conflicts: PortConflictSnapshot {
            revision: 1,
            conflicts: vec![PortConflict {
                binding: PortBinding::Controller,
                port: 9090,
                available: false,
                owner_pid: Some(4242),
                owner_name: Some("mihomo".to_owned()),
                can_release: true,
            }],
        },
        core_resources: CoreResourceSnapshot::Observed {
            scope: Box::new(CoreScope {
                identity: CoreIdentity::new(
                    EngineId::new("mihomo").unwrap(),
                    CoreInstanceId::new("bevy-settings-matrix").unwrap(),
                    Some(CoreVersion::new("test").unwrap()),
                ),
                generation: CoreGeneration::new(1),
                session_token: None,
            }),
            memory: ResourceAvailability::Available(400 * 1024 * 1024),
            cpu_percent: ResourceAvailability::Available(12.5),
            memory_soft_limit_bytes: 512 * 1024 * 1024,
            gc: Box::new(CoreGcStatus::NotNeeded),
        },
        offline_startup: OfflineStartupSnapshot::ready(LocalAssetStatus::Available),
        mtu: Default::default(),
        mini_hud: Default::default(),
        tray_icon_color_mode: Default::default(),
    };

    app.world_mut()
        .commands()
        .trigger(SettingsProjectionUpdated(updated));
    app.update();

    let world = app.world_mut();
    let mut lines = world.query::<(&Text, &SettingsLine)>();
    let port_text = lines
        .iter(world)
        .find(|(_, l)| l.0 == SettingsLineKind::MixedPort);
    assert_eq!(port_text.unwrap().0.0, "端口: 7895");

    let ctrl_text = lines
        .iter(world)
        .find(|(_, l)| l.0 == SettingsLineKind::ControllerPort);
    assert_eq!(ctrl_text.unwrap().0.0, "127.0.0.1:9099");

    let channel_text = lines
        .iter(world)
        .find(|(_, l)| l.0 == SettingsLineKind::CoreChannel);
    assert_eq!(channel_text.unwrap().0.0, "内核通道: alpha");

    let offline_text = lines
        .iter(world)
        .find(|(_, l)| l.0 == SettingsLineKind::OfflineStartup);
    assert!(offline_text.unwrap().0.0.contains("离线优先"));

    let versions_text = lines
        .iter(world)
        .find(|(_, l)| l.0 == SettingsLineKind::CoreVersions);
    assert_eq!(versions_text.unwrap().0.0, "alpha=Prerelease-Alpha");

    let integrity_text = lines
        .iter(world)
        .find(|(_, l)| l.0 == SettingsLineKind::CoreIntegrity);
    assert_eq!(integrity_text.unwrap().0.0, "已验证 (v1.19.30)");
    let auth_text = lines
        .iter(world)
        .find(|(_, l)| l.0 == SettingsLineKind::ControllerAuth);
    assert_eq!(auth_text.unwrap().0.0, "已保护 · Bearer");
    let service_text = lines
        .iter(world)
        .find(|(_, l)| l.0 == SettingsLineKind::ServiceMode);
    assert_eq!(service_text.unwrap().0.0, "Linux Polkit · 已就绪");
    let ports_text = lines
        .iter(world)
        .find(|(_, l)| l.0 == SettingsLineKind::PortConflicts);
    assert!(ports_text.unwrap().0.0.contains("external-controller 9090"));
    let resources_text = lines
        .iter(world)
        .find(|(_, l)| l.0 == SettingsLineKind::CoreResources);
    assert!(resources_text.unwrap().0.0.contains("内存=400.0 MiB"));
}

#[test]
fn sync_page_in_place_update() {
    let mut app = create_test_app();
    app.world_mut()
        .commands()
        .trigger(RouteChanged(Route::Sync));
    app.update();

    let updated = SyncProjection {
        status: SyncStatus::Syncing,
        history_status: PageStatus::Ready,
        server_url: "https://webdav.custom.org/".to_owned(),
        username: "user2@custom.org".to_owned(),
        last_sync: Some("2026-09-02 12:30".to_owned()),
        auto_sync: false,
        conflict: None,
        snapshots: vec![SnapshotItem {
            profile: "main".into(),
            id: "snap-new".to_owned(),
            timestamp: "2026-09-02 12:30".to_owned(),
            device: "SteamDeck".to_owned(),
            size_bytes: Some(99_000),
        }],
        backup_restore: BackupRestoreSnapshot::default(),
    };

    app.world_mut()
        .commands()
        .trigger(SyncProjectionUpdated(updated));
    app.update();

    let world = app.world_mut();
    let (_, route) = current_page_root(world);
    assert_eq!(route, Route::Sync);

    let mut lines = world.query::<(&Text, &SyncLine)>();
    let summary = lines
        .iter(world)
        .find(|(_, l)| l.0 == SyncLineKind::Summary);
    assert!(summary.unwrap().0.0.contains("正在同步数据中..."));
}

#[test]
fn sync_page_restamps_the_encrypted_backup_receipt() {
    let mut app = create_test_app();
    app.world_mut()
        .commands()
        .trigger(RouteChanged(Route::Sync));
    app.update();

    let mut updated = SyncProjection {
        status: SyncStatus::Connected,
        history_status: PageStatus::Ready,
        server_url: "https://webdav.example/".to_owned(),
        username: "user@example.com".to_owned(),
        last_sync: None,
        auto_sync: true,
        conflict: None,
        snapshots: Vec::new(),
        backup_restore: BackupRestoreSnapshot::default(),
    };
    updated.backup_restore.last_receipt = BackupOperationReceipt::ExportSucceeded {
        target: BackupDeliveryTarget::LocalFile,
        destination: "music-frog-backup.encpkg".to_owned(),
        bundle_version: "2.0.0".to_owned(),
        sha256_digest: "abcdef0123456789".to_owned(),
        profile_count: 2,
        exported_at_unix_ms: 1,
    };

    app.world_mut()
        .commands()
        .trigger(SyncProjectionUpdated(updated));
    app.update();

    let world = app.world_mut();
    let mut headlines = world.query::<(&Text, &BackupCardText)>();
    let headline = headlines
        .iter(world)
        .find(|(_, line)| line.0 == BackupCardLine::ReceiptHeadline)
        .expect("the backup receipt headline is restamped");
    assert!(headline.0.0.contains("已导出至"));
}

#[test]
fn doctor_page_in_place_update() {
    let mut app = create_test_app();
    app.world_mut()
        .commands()
        .trigger(RouteChanged(Route::Doctor));
    app.update();

    let updated = DoctorProjection {
        report_finished_at: Some(20),
        overall_healthy: false,
        last_run: "2026-09-02 12:45".to_owned(),
        checks: vec![DoctorCheckItem {
            kind: None,
            detail_copy_key: None,
            hint: None,
            id: "chk-fail".to_owned(),
            name: "TUN Device Error".to_owned(),
            category: "TUN".to_owned(),
            state: DoctorStatus::Fail,
            detail: "Interface down".to_owned(),
            fix_available: true,
        }],
        watchdog: Default::default(),
    };

    app.world_mut()
        .commands()
        .trigger(DoctorProjectionUpdated(updated));
    app.update();

    let world = app.world_mut();
    let mut states = world.query::<(&Text, &CheckStateText)>();
    let (state_text, _) = states
        .iter(world)
        .find(|(_, m)| m.0 == "chk-fail")
        .expect("check state");
    assert_eq!(state_text.0, "失败");
}

#[test]
fn app_routing_page_in_place_update() {
    let mut app = create_test_app();
    app.world_mut()
        .commands()
        .trigger(RouteChanged(Route::AppRouting));
    app.update();

    let updated = AppRoutingProjection {
        mode: Some(AppRoutingMode::BypassSelected),
        include_system: true,
        apps: vec![AppItem {
            id: "app-block".to_owned(),
            name: "Malicious App".to_owned(),
            process_name: "bad.exe".to_owned(),
            rule: AppRoutingRule::Block,
            is_system: false,
        }],
        uwp_loopback: Default::default(),
    };

    app.world_mut()
        .commands()
        .trigger(AppRoutingProjectionUpdated(updated));
    app.update();

    let world = app.world_mut();
    let mut rules = world.query::<(&Text, &AppRuleText)>();
    let (rule_text, _) = rules.iter(world).find(|(_, m)| m.0 == 0).expect("app rule");
    assert_eq!(rule_text.0, "拦截");
}

#[test]
fn dns_page_in_place_update() {
    let mut app = create_test_app();
    app.world_mut().commands().trigger(RouteChanged(Route::Dns));
    app.update();

    let updated = DnsProjection {
        mode: DnsEnhancedMode::RedirHost,
        cache_entries: 512,
        fake_ip_range: "198.18.0.0/15".to_owned(),
        switches: DnsCoreSwitches::default(),
        filter_mode: DnsFakeIpFilterMode::Whitelist,
        servers: vec![DnsServerItem {
            address: "https://dns.quad9.net/dns-query".to_owned(),
            protocol: "DoH (Quad9)".to_owned(),
            latency_ms: Some(19),
            is_fallback: false,
            tags: Vec::new(),
        }],
        form: DnsWorkbenchForm::default(),
        cache_flush: DnsCacheFlushReport::default(),
        fake_ip_pool: FakeIpMappingPool::default(),
        latency: DnsLatencyReport::default(),
        leak: DnsLeakReport::default(),
        stun: StunProbeReport::default(),
        self_heal: DnsSelfHealSnapshot::default(),
        hosts: Vec::new(),
        history: Default::default(),
    };

    app.world_mut()
        .commands()
        .trigger(DnsProjectionUpdated(updated));
    app.update();

    let world = app.world_mut();
    let mut latencies = world.query::<(&Text, &DnsServerLatency)>();
    let (lat_text, _) = latencies
        .iter(world)
        .find(|(_, m)| m.0 == 0)
        .expect("dns latency");
    assert_eq!(lat_text.0, "19 ms");
}
