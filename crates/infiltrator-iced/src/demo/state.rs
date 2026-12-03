//! Demo-mode [`AppState`] constructor: seeds every page with the fixture
//! tables so the full UI renders without any runtime or side effects.

use super::DemoEnv;
use super::fixtures::{
    demo_connections, demo_logs, demo_observation, demo_profiles, demo_rules, demo_traffic_history,
    demo_traffic_waveform, dns_json_fixture, fake_ip_json_fixture, profile_yaml_fixture,
    proxy_providers_json_fixture, rule_providers_json_fixture, sniffer_json_fixture,
    tun_json_fixture,
};
use super::proxy_fixtures::demo_outbound_surface;
use crate::admin_server::ADMIN_DEFAULT_PORT;
use crate::capture_scenario;
use crate::capture_section::CaptureSection;
use crate::demo::owner::attach_capture_traffic_audit_owner;
use crate::state::AppState;
use crate::state::runtime::SystemProxyStage;
use crate::types::app::SyncConflict;
use crate::types::dns::{FakeIpFormDraft, TunFormDraft};
use crate::types::message::bus::Message;
use crate::types::message::traffic_page_intent::TrafficPageIntent;
use crate::types::options::{MrsProviderDetail, SyncDiffBundle, SyncDiffState};
use crate::types::runtime::RuntimeStatus;
use iced::widget::text_editor::Content;
use infiltrator_composition::capture_fixtures::list_document;
use infiltrator_contract::active_exit::ActiveExitSnapshot;
use infiltrator_contract::connection_view_preference::{
    ConnectionColumnSet, ConnectionViewPreference,
};
use infiltrator_contract::dns::{DnsCoreSwitches, DnsEnhancedMode, DnsFakeIpFilterMode};
use infiltrator_contract::dns_form::DnsWorkbenchForm;
use infiltrator_contract::network_roaming::{
    NetworkInterfaceKind, NetworkInterfaceSnapshot, NetworkRoamingEvent, NetworkRoamingSnapshot,
    NetworkRoamingStatus,
};
use infiltrator_contract::responsive_viewport::ResponsiveViewportSnapshot;
use infiltrator_contract::rule_provider_snapshot::RuleProviderSnapshot;
use infiltrator_contract::rules_workspace::{RulesJsonSection, RulesTab};
use infiltrator_contract::runtime_settings::{RuntimeProbeSettings, RuntimeProbeSettingsState};
use infiltrator_contract::subscription_quota::SubscriptionQuotaSnapshot;
use infiltrator_contract::system_toggle::SystemToggleSnapshot;
use infiltrator_contract::traffic_topology::TrafficTopologySnapshot;
use infiltrator_contract::version::InstalledCoreVersion;
use infiltrator_domain::filter_policy_form::filter_spec_to_draft;
use infiltrator_domain::mrs::{Behavior, MrsMetadata};
use infiltrator_domain::profile_options::{FilterDedup, FilterSpec, RenameSpec};
use infiltrator_domain::runtime::TrafficData;
use infiltrator_domain::traffic_scale::compute;
use infiltrator_presentation::connection_view_projection::project_connection_view;
use infiltrator_presentation::rule_list_editor::RuleListReadback;
use infiltrator_test_support::subscription_filter_fixture::observation;
use lurker_core_contract::identity::EngineId;
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::routing_intent::{RoutingIntent, RoutingIntentSnapshot};
use std::path::PathBuf;
use std::time;
use std::time::Instant;

impl AppState {
    /// Fully populated demo state: every page renders with realistic data and
    /// no runtime is created (`AppState::runtime` stays `None`), so every
    /// network/runtime guard in the update paths no-ops naturally.
    ///
    /// Public so the `tests/headless` integration harnesses can drive the
    /// demo fixture through the crate's public API.
    pub fn demo(env: &DemoEnv) -> (Self, iced::Task<Message>) {
        let mut state = Self::empty();
        // demo-mode: mark the session before anything else can touch a system.
        state.shell.demo = true;
        state.shell.capture_marker = env.capture_marker.clone();
        state.shell.capture_scenario = env.scenario;
        state.shell.capture_section = env.capture_section;
        state.shell.current_route = env.page;
        state.shell.theme = env.skin.clone();
        state.shell.lang = env.lang.clone();
        state.shell.viewport =
            ResponsiveViewportSnapshot::from_dimensions(env.window_size.0, env.window_size.1);
        // The demo fixture is the settings owner's readback stand-in, so the
        // expansion preference a capture names is seeded here and nowhere else:
        // the pane resolves it into a form and the frame receipt publishes that
        // same answer.
        state.shell.sidebar_expansion = env.sidebar_expansion;

        // ---- runtime status -------------------------------------------
        state.runtime.status = RuntimeStatus::Stopped;
        state.runtime.routing_intent = Some(RoutingIntent::FollowRules);
        state.runtime.routing_intent_state = RoutingIntentSnapshot::demo_fixture();
        state.runtime.tun_enabled = Some(false);
        state.runtime.system_proxy_stage = SystemProxyStage::Enabled;
        state.runtime.system_toggles = SystemToggleSnapshot::from_legacy(true, Some(false), 1);
        state.editor.tun_stack = "gvisor".to_string();
        state.editor.tun_auto_route = true;
        state.editor.tun_strict_route = false;
        state.runtime.network_roaming = demo_network_roaming_snapshot();
        state.editor.sniffer_enabled = true;
        state.diag.public_ip = Some("203.0.113.7".to_string());
        state.shell.error_msg = None;
        state.runtime.autostart_enabled = false;
        state.shell.is_admin = false;

        // ---- proxies page ----------------------------------------------
        state.runtime.runtime_selected_group = "GLOBAL".to_string();
        state.observe_probe_settings(&RuntimeProbeSettingsState::Available {
            settings: RuntimeProbeSettings::default(),
        });
        let _ = state.apply_shared_surface_snapshot(demo_outbound_surface(CoreLifecycle::Running));
        // The demo fixture is the settings owner's readback stand-in: the
        // Connections morphology a capture names is seeded here and nowhere
        // else, through the same shared projection the production readback
        // uses, so a frame never renders a second column or mode truth.
        let connection_view = ConnectionViewPreference {
            mode: env.connection_view_mode,
            visible_columns: env
                .connection_columns
                .clone()
                .unwrap_or_else(|| ConnectionViewPreference::default().visible_columns),
        };
        state.diag.connection_view =
            project_connection_view(&ConnectionColumnSet::all(), &connection_view);
        state.runtime.traffic_topology = TrafficTopologySnapshot::demo_fixture();
        state.runtime.active_exit = ActiveExitSnapshot::demo_fixture();
        state.runtime.subscription_quota = SubscriptionQuotaSnapshot::demo_fixture();

        // ---- traffic / memory / connections ----------------------------
        let history = demo_traffic_history();
        let last = *history.back().expect("demo traffic history is seeded");
        state.diag.traffic_history = history;
        state.diag.traffic = Some(TrafficData {
            up: last.0,
            down: last.1,
        });
        // The shared live-waveform slot carries the fixture history so the
        // demo HUD/Overview strip is the same projection the live pump feeds,
        // and the shared scale projection is derived from it (the Overview
        // card consumes both; a default scale would flatten the demo chart).
        state.runtime.traffic_waveform = demo_traffic_waveform();
        state.runtime.traffic_scale = compute(&state.runtime.traffic_waveform, 60);
        // DUAL-13-10/12: seed the demo rows through the real rate derivation —
        // a previous observation of the same fixture two seconds earlier —
        // so the demo shows the same instantaneous rates and pulse the live
        // stream produces instead of a hand-written speed.
        let connections = demo_connections();
        let mut previous = connections.clone();
        for conn in &mut previous.connections {
            conn.upload /= 2;
            conn.download /= 2;
        }
        if env.capture_section == CaptureSection::TrafficAudit {
            attach_capture_traffic_audit_owner(&mut state);
        }
        let now = Instant::now();
        let _ = state.apply_connections_snapshot(
            demo_observation(previous),
            now - time::Duration::from_secs(2),
        );
        let _ = state.apply_connections_snapshot(demo_observation(connections), now);
        // A capture may ask for a non-default range and dimension. It is
        // applied through the production message path - the same messages the
        // two controls send - so the frame proves the selection itself moved,
        // not that a state field was written behind the control's back.
        if let Some((window, dimension)) = env.traffic_audit {
            let _ = state.update(Message::TrafficPage(TrafficPageIntent::SetWindow(window)));
            let _ = state.update(Message::TrafficPage(TrafficPageIntent::SetDimension(
                dimension,
            )));
        }
        state.diag.log_level = "info".to_string();
        state.diag.logs = demo_logs();
        state.diag.observe_log_records();

        // ---- rules page ---------------------------------------------------
        let document = list_document(demo_rules());
        state
            .editor
            .rule_list
            .observe_readback(RuleListReadback::Observed(document));
        state
            .editor
            .rule_form_binding
            .observe(&state.editor.rule_list);
        state.editor.rules_loaded_once = true;
        state.editor.rules_heavy_ready = true;
        // Capture variant `rules-providers` opens the Providers tab so the
        // provider lists and MRS metadata panel are in frame.
        if env.providers_tab {
            state.editor.rules_model.select_tab(RulesTab::Providers);
            state.editor.rules_providers_expanded = true;
        }
        state.rebuild_rules_render_cache();
        state.apply_rules_filter();
        state.editor.rule_providers = vec![
            RuleProviderSnapshot {
                name: "reject".to_string(),
                provider_type: "classical".to_string(),
                behavior: "domain".to_string(),
                vehicle_type: "HTTP".to_string(),
                updated_at: "2026-08-29T12:00:00.000000+08:00".to_string(),
                rule_count: 52_345,
                controller: None,
                source_url: None,
                refresh_interval_secs: None,
                cache_fingerprint: None,
            },
            RuleProviderSnapshot {
                name: "cn-cidr".to_string(),
                provider_type: "classical".to_string(),
                behavior: "ipcidr".to_string(),
                vehicle_type: "HTTP".to_string(),
                updated_at: "2026-08-29T12:00:00.000000+08:00".to_string(),
                rule_count: 9_412,
                controller: None,
                source_url: None,
                refresh_interval_secs: None,
                cache_fingerprint: None,
            },
        ];
        // The JSON documents are the shared rules page model's drafts; the
        // demo publishes them as the committed baseline.
        state.editor.rules_model.observe_json_document(
            RulesJsonSection::RuleProviders,
            rule_providers_json_fixture(),
        );
        state.editor.rules_model.observe_json_document(
            RulesJsonSection::ProxyProviders,
            proxy_providers_json_fixture(),
        );
        state
            .editor
            .rules_model
            .observe_json_document(RulesJsonSection::Sniffer, sniffer_json_fixture());
        // MRS metadata details paired with the rule providers above; the
        // last entry demonstrates the missing-cache failure projection.
        state.editor.mrs_details = vec![
            MrsProviderDetail {
                name: "reject".to_string(),
                behavior: "domain".to_string(),
                file: Some(PathBuf::from(
                    "/home/demo/.config/musicfrog-infiltrator/providers/rules/reject.mrs",
                )),
                metadata: Some(MrsMetadata {
                    behavior: Behavior::Domain,
                    rule_count: 52_345,
                    version: 1,
                    payload_size: 1_882_304,
                    description: "reject-list".to_string(),
                }),
                errors: Vec::new(),
            },
            MrsProviderDetail {
                name: "cn-cidr".to_string(),
                behavior: "ipcidr".to_string(),
                file: Some(PathBuf::from(
                    "/home/demo/.config/musicfrog-infiltrator/providers/rules/cn-cidr.mrs",
                )),
                metadata: Some(MrsMetadata {
                    behavior: Behavior::IpCidr,
                    rule_count: 9_412,
                    version: 1,
                    payload_size: 264_180,
                    description: "cn-cidr-list".to_string(),
                }),
                errors: Vec::new(),
            },
            MrsProviderDetail {
                name: "google".to_string(),
                behavior: "domain".to_string(),
                file: None,
                metadata: None,
                errors: vec!["本地缓存文件不存在（内核首次拉取后可用）".to_string()],
            },
        ];

        // ---- DNS page -------------------------------------------------------
        state.editor.dns_nameservers = vec![
            "223.5.5.5".to_string(),
            "119.29.29.29".to_string(),
            "https://doh.pub/dns-query".to_string(),
        ];
        state.editor.dns_fallback_servers = vec!["8.8.8.8".to_string(), "1.1.1.1".to_string()];
        state.editor.dns_enhanced_mode = "fake-ip".to_string();
        state.editor.dns_form = DnsWorkbenchForm {
            switches: DnsCoreSwitches {
                enable: true,
                ipv6: true,
                cache: true,
                use_hosts: true,
                use_system_hosts: true,
                respect_rules: false,
            },
            nameserver: "223.5.5.5\n119.29.29.29\nhttps://doh.pub/dns-query".to_string(),
            fallback: "8.8.8.8\n1.1.1.1".to_string(),
            enhanced_mode: DnsEnhancedMode::FakeIp,
            fake_ip_range: "198.18.0.1/16".to_string(),
            fake_ip_filter: "*.lan\n*.local".to_string(),
            filter_mode: DnsFakeIpFilterMode::Blacklist,
            proxy_server_nameserver: "https://doh.pub/dns-query".to_string(),
            direct_nameserver: String::new(),
            ..DnsWorkbenchForm::default()
        };
        state.editor.fake_ip_form = FakeIpFormDraft {
            fake_ip_range: "198.18.0.1/16".to_string(),
            fake_ip_filter: "*.lan\n*.local".to_string(),
            store_fake_ip: true,
        };
        state.editor.tun_form = TunFormDraft {
            enable: false,
            stack: "gvisor".to_string(),
            mtu: "9001".to_string(),
            dns_hijack: "any:53".to_string(),
            auto_route: true,
            auto_detect_interface: true,
            strict_route: false,
        };
        state.editor.dns_json_cache = dns_json_fixture();
        state.editor.fake_ip_json_cache = fake_ip_json_fixture();
        state.editor.tun_json_cache = tun_json_fixture();
        state.editor.advanced_configs_loaded_once = true;
        state.editor.dns_heavy_ready = true;

        // ---- profiles page ---------------------------------------------------
        state.profile.profiles = demo_profiles();
        state.profile.subscription_profile_name = "机场订阅".to_string();
        state.profile.subscription_url =
            "https://sub.example.com/api/v1/client/subscribe?token=demo-token".to_string();
        state.profile.subscription_auto_update_enabled = true;
        state.profile.subscription_update_interval_hours = "24".to_string();
        // Per-profile subscription filter editor: prefilled from a fixture
        // spec so the Profiles page card shows a realistic working draft.
        let filter_draft = filter_spec_to_draft(&FilterSpec {
            include_keywords: vec!["香港".to_string(), "日本".to_string()],
            exclude_keywords: vec!["剩余流量".to_string(), "官网".to_string()],
            rename_rules: vec![RenameSpec {
                pattern: r"🇭🇰 香港-(\d+)".to_string(),
                replacement: "HK-$1".to_string(),
            }],
            exclude_types: vec!["trojan".to_string()],
            deduplication: FilterDedup::AppendIndex,
            ..Default::default()
        })
        .expect("explicit demo filter policy");
        let filter_observation = observation(
            "机场订阅",
            &state.editor.editor_content.text(),
            filter_draft,
        );
        state
            .editor
            .filter_editor
            .observe(filter_observation.map(Some));

        // ---- sync / settings page ---------------------------------------------
        state.profile.webdav_enabled = true;
        state.profile.webdav_url = "https://dav.jianguoyun.com/dav/".to_string();
        state.profile.webdav_user = "demo@example.com".to_string();
        state.profile.webdav_pass = "demo-app-password".to_string();
        state.profile.webdav_sync_interval_mins = "60".to_string();
        state.profile.webdav_sync_on_startup = false;
        // Sync-conflict key-level merge session: one conflict plus the
        // computed diff so the per-key picker renders on the Sync page.
        state.profile.sync_conflicts = vec![SyncConflict {
            profile: "机场订阅".to_string(),
            remote_path: PathBuf::from("/home/demo/.config/musicfrog-infiltrator/冲突副本.yaml"),
        }];
        state.profile.sync_diff = Some(SyncDiffState::new(SyncDiffBundle {
            profile: "机场订阅".to_string(),
            remote_path: PathBuf::from("/home/demo/.config/musicfrog-infiltrator/冲突副本.yaml"),
            added: vec!["dns".to_string()],
            removed: vec!["tun".to_string()],
            modified: vec![(
                "mixed-port".to_string(),
                "7890".to_string(),
                "7897".to_string(),
            )],
        }));
        // The merge session starts unresolved: every key keeps the local
        // value until the user picks the remote one.
        if let Some(diff) = &mut state.profile.sync_diff {
            diff.picks.clear();
        }
        state.runtime.installed_kernels = vec![
            InstalledCoreVersion {
                engine_id: EngineId::new("mihomo").unwrap(),
                version: "v1.19.12".to_string(),
                path: "/opt/musicfrog-infiltrator/engines/mihomo/versions/v1.19.12/mihomo"
                    .to_string(),
                is_default: true,
            },
            InstalledCoreVersion {
                engine_id: EngineId::new("mihomo").unwrap(),
                version: "v1.18.8".to_string(),
                path: "/opt/musicfrog-infiltrator/engines/mihomo/versions/v1.18.8/mihomo"
                    .to_string(),
                is_default: false,
            },
        ];
        // Admin entry stays consistent with the (never started) demo server:
        // settings show the default port 25210 but the server is not running.
        state.shell.admin_enabled = true;
        state.shell.admin_port = ADMIN_DEFAULT_PORT;
        state.shell.admin_port_input = ADMIN_DEFAULT_PORT.to_string();

        // ---- editor page --------------------------------------------------------
        state.editor.editor_path = Some(PathBuf::from(
            "/home/demo/.config/musicfrog-infiltrator/profiles/机场订阅.yaml",
        ));
        state.editor.editor_path_setting = String::new();
        state.editor.editor_content = Content::with_text(&profile_yaml_fixture());
        // Mixin pane fixture: the overlay document the pane edits, plus the
        // pane selected via the capture scenario (`mixin-*` rows).
        state.editor.editor_pane = env.pane;
        state.editor.mixin_loaded_for = Some("机场订阅".to_string());
        state.editor.mixin_content = Content::with_text(
            r#"# Mixin 覆写：深合并到当前 profile 之上
mode: rule
ipv6: true
mixed-port: 7897

dns:
  respect-rules: true

rules:
  prepend:
    - DOMAIN-SUFFIX,internal.example.com,DIRECT
  append:
    - MATCH,PROXIES
"#,
        );

        if let Some(feature) = env.scenario {
            // The capture scenario opens exactly one business of the shared
            // parity catalogue through the real surface.
            let task = capture_scenario::open_business(&mut state, feature);
            return (state, task);
        }
        (state, iced::Task::none())
    }
}

fn demo_network_roaming_snapshot() -> NetworkRoamingSnapshot {
    NetworkRoamingSnapshot {
        status: NetworkRoamingStatus::Stable,
        interfaces: vec![NetworkInterfaceSnapshot {
            name: "eth0".to_owned(),
            kind: NetworkInterfaceKind::Ethernet,
            is_up: true,
            is_default_gateway: true,
            gateway_ip: Some("192.168.1.1".to_owned()),
            ip_addresses: vec!["192.168.1.10/24".to_owned()],
            mtu: Some(1500),
            metric: Some(100),
            dns_servers: vec!["192.168.1.1".to_owned()],
        }],
        active_interface: Some("eth0".to_owned()),
        default_gateway: Some("192.168.1.1".to_owned()),
        tun_interface: Some("Meta".to_owned()),
        physical_mtu: Some(1500),
        recommended_tun_mtu: Some(1420),
        tcp_mss: Some(1380),
        last_event: Some(NetworkRoamingEvent::InitialObservation {
            interface: Some("eth0".to_owned()),
            gateway_ip: Some("192.168.1.1".to_owned()),
        }),
        revision: 1,
        ..NetworkRoamingSnapshot::default()
    }
}
