//! Settings snapshot construction belongs to the settings adapter.
use crate::pages::settings::settings_core::SettingsProjection;
use infiltrator_contract::runtime_control::RuntimeControlStatus;
use infiltrator_contract::surface_snapshot;
use infiltrator_contract::tray_status::TrayIconColorMode;
use infiltrator_contract::version::CoreVersionSnapshot;
use lurker_core_contract::identity::EngineId;
use lurker_core_contract::page::PageStatus;

pub(crate) fn empty_settings() -> SettingsProjection {
    SettingsProjection {
        close_to_tray: None,
        notifications_enabled: None,
        preference_status: PageStatus::Loading,
        runtime_status: RuntimeControlStatus::Unobserved,
        theme: "system".into(),
        autostart: false,
        system_proxy: false,
        system_proxy_snapshot: Default::default(),
        system_proxy_recovery: Default::default(),
        lan_sharing: None,
        lan_security: None,
        ipv6_routing: None,
        pac: Default::default(),
        network_roaming: Default::default(),
        vpn: Default::default(),
        privileged_network: Default::default(),
        tun_enabled: None,
        tun_stack: None,
        tun_auto_route: None,
        tun_strict_route: None,
        controller_port: None,
        controller_revision: 0,
        log_level: None,
        core_channel: String::new(),
        core_versions: CoreVersionSnapshot::for_engine(
            EngineId::new("mihomo").expect("demo Mihomo engine ID is valid"),
        ),
        core_integrity: Default::default(),
        controller_auth: Default::default(),
        service_mode: Default::default(),
        port_conflicts: Default::default(),
        core_resources: Default::default(),
        offline_startup: Default::default(),
        mtu: Default::default(),
        mini_hud: Default::default(),
        tray_icon_color_mode: TrayIconColorMode::default(),
    }
}

impl From<SettingsProjection> for surface_snapshot::SettingsPageSnapshot {
    fn from(value: SettingsProjection) -> Self {
        Self {
            close_to_tray: value.close_to_tray,
            notifications_enabled: value.notifications_enabled,
            language: "zh-CN".into(),
            theme: value.theme,
            autostart: value.autostart,
            system_proxy: value.system_proxy,
            lan_sharing: value.lan_sharing,
            lan_security: value.lan_security,
            ipv6_routing: value.ipv6_routing,
            pac: value.pac,
            tun_enabled: value.tun_enabled,
            tun_stack: value.tun_stack,
            tun_auto_route: value.tun_auto_route,
            tun_strict_route: value.tun_strict_route,
            controller_port: value.controller_port,
            controller_revision: value.controller_revision,
            log_level: value.log_level,
            core_channel: value.core_channel,
            mini_hud: value.mini_hud,
            refresh_current_profile_on_start: false,
            custom_accent_color: None,
            tray_icon_color_mode: value.tray_icon_color_mode,
            sidebar_expansion: Default::default(),
            connection_view: Default::default(),
        }
    }
}
