//! Synthetic GTK/Wayland host for full-page NSH visual verification.
//! Mounts the exact production `infiltrator_nsh::App` with a rich read-only
//! snapshot covering all 18 routes, zero network access, and zero Core process.
//!
//! Launch via `scripts/capture-nsh-matrix.sh` inside a private headless
//! Wayland compositor (`weston --backend=headless` + `grim`).

#[cfg(all(
    target_os = "linux",
    feature = "desktop-backend",
    feature = "capture-tools"
))]
mod linux {
    use infiltrator_contract::command::{CommandIntent, CommandResult};
    use infiltrator_contract::language::LanguagePreference;
    use infiltrator_contract::rule_snapshot::RuleSnapshot;
    use infiltrator_contract::surface::HostKind;
    use infiltrator_contract::surface_snapshot::{
        ConnectionSnapshot, ConnectionsPageSnapshot, LogSnapshot, LogsPageSnapshot,
        OverviewPageSnapshot, ProfileSnapshot, ProfilesPageSnapshot, RulesPageSnapshot,
        SurfaceSnapshot,
    };
    use infiltrator_contract::theme::{
        AppearanceMode, SystemAppearance, ThemePreference, ThemeSkin,
    };
    use infiltrator_contract::theme_palette::{ResolvedThemePalette, SystemDynamicColor};
    use infiltrator_nsh::route::Route;
    use infiltrator_nsh::store::{NshHost, queue_host};
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
    use lurker_core_contract::lifecycle::CoreLifecycle;
    use lurker_core_contract::outbound::details::{
        OutboundDetailsSnapshot, OutboundDetailsState, OutboundSnapshot,
    };
    use lurker_core_contract::outbound::identity::{OutboundId, SnapshotRevision};
    use lurker_core_contract::outbound::inventory::{
        OutboundInventorySnapshot, OutboundInventoryState, OutboundSelectionSet,
        OutboundSelectionState, SelectionAvailability,
    };
    use lurker_core_contract::outbound::preferences::{
        OutboundLayout, OutboundSortOrder, OutboundUiPreferencesSnapshot,
        OutboundUiPreferencesValues,
    };
    use lurker_core_contract::page::PageData;
    use lurker_core_contract::session::SessionToken;
    use lurker_core_ports::error::PortError;
    use nsh_platform_linux::{AppOptions, AppSource, Root, run_app};
    use std::env;
    use std::process::{self, Termination};
    use std::sync::Arc;

    struct CaptureHost {
        snapshot: SurfaceSnapshot,
    }

    #[async_trait::async_trait]
    impl NshHost for CaptureHost {
        async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
            Ok(self.snapshot.clone())
        }

        async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
            Err(PortError::Rejected(Failure::unsupported(
                "read-only NSH visual capture fixture",
            )))
        }

        async fn submit_rendered(
            &self,
            _: Option<CoreScope>,
            _: CommandIntent,
        ) -> Result<CommandResult, PortError> {
            Err(PortError::Rejected(Failure::unsupported(
                "read-only NSH visual capture fixture",
            )))
        }
    }

    fn parse_route(raw: &str) -> Route {
        match raw.trim().to_ascii_lowercase().as_str() {
            "overview" => Route::Overview,
            "proxies" => Route::Proxies,
            "profiles" => Route::Profiles,
            "rules" => Route::Rules,
            "connections" => Route::Connections,
            "logs" => Route::Logs,
            "traffic" => Route::Traffic,
            "dns" => Route::Dns,
            "doctor" => Route::Doctor,
            "app-routing" | "approuting" => Route::AppRouting,
            "sync" => Route::Sync,
            "settings" => Route::Settings,
            "tools" => Route::Tools,
            "about" => Route::About,
            "disclaimer" => Route::Disclaimer,
            "licenses" => Route::Licenses,
            "editor" => Route::Editor,
            "runtime" => Route::Runtime,
            other => {
                eprintln!("unknown NSH capture route: {other}");
                process::exit(2);
            }
        }
    }

    fn parse_skin(raw: &str) -> ThemeSkin {
        match raw.trim().to_ascii_lowercase().as_str() {
            "dark" => ThemeSkin::Dark,
            "light" => ThemeSkin::Light,
            "forest" => ThemeSkin::Forest,
            "amoled" => ThemeSkin::Amoled,
            other => {
                eprintln!("unknown NSH capture skin: {other}");
                process::exit(2);
            }
        }
    }

    fn parse_size(raw: &str) -> (i32, i32) {
        let Some((w, h)) = raw.split_once('x') else {
            return (1180, 780);
        };
        let width = w.parse::<i32>().unwrap_or(1180);
        let height = h.parse::<i32>().unwrap_or(780);
        (width, height)
    }

    fn outbound_id(name: &str) -> OutboundId {
        OutboundId::new(EngineId::concord(), name).expect("valid synthetic outbound id")
    }

    fn rule(id: usize, raw: &str, kind: &str, payload: &str, proxy: &str) -> RuleSnapshot {
        RuleSnapshot {
            id,
            raw: raw.into(),
            rule_type: kind.into(),
            payload: payload.into(),
            proxy: proxy.into(),
            is_enabled: true,
            ..Default::default()
        }
    }

    fn connection(
        id: &str,
        host: &str,
        chain: &str,
        upload: u64,
        download: u64,
    ) -> ConnectionSnapshot {
        ConnectionSnapshot {
            id: id.into(),
            start: "2026-12-19T09:00:00Z".into(),
            destination_host: host.into(),
            host: format!("{host}:443"),
            process: "firefox".into(),
            rule: "DOMAIN-SUFFIX".into(),
            rule_payload: host.into(),
            chain: chain.into(),
            chains: vec![chain.into(), "PROXY".into()],
            network: "tcp".into(),
            source_ip: "127.0.0.1".into(),
            source_port: "52410".into(),
            destination_ip: "198.51.100.10".into(),
            destination_port: "443".into(),
            destination_geo_ip: None,
            destination_ip_asn: String::new(),
            rate_observation: Default::default(),
            upload_bps: upload as f64,
            download_bps: download as f64,
            upload_total: upload,
            download_total: download,
        }
    }

    fn profile(
        id: &str,
        name: &str,
        url: &str,
        is_active: bool,
        has_backup: bool,
    ) -> ProfileSnapshot {
        ProfileSnapshot {
            id: id.into(),
            name: name.into(),
            url: url.into(),
            updated_at: "2026-12-19T09:00:00Z".into(),
            upload_bytes: Some(128 * 1024 * 1024),
            download_bytes: Some(1024 * 1024 * 1024),
            total_bytes: Some(100 * 1024 * 1024 * 1024),
            is_active,
            user_agent: String::new(),
            has_backup,
            update_interval_hours: Some(24),
            insecure_skip_verify: false,
            cron_expression: None,
            next_update: None,
            auto_reload_core: true,
            filter: Default::default(),
            filter_source: Err(Failure::unsupported("synthetic capture fixture")),
            etag: None,
            last_modified: None,
            auto_update_enabled: true,
            write_protection: Default::default(),
        }
    }

    fn build_snapshot(skin: ThemeSkin, lang: LanguagePreference) -> SurfaceSnapshot {
        let mut state = SurfaceSnapshot::unavailable(
            infiltrator_nsh::SURFACE,
            HostKind::Desktop,
            Failure::unsupported("synthetic capture fixture; no running Core"),
        );
        let instance = CoreInstanceId::new("nsh-visual-capture").expect("valid core instance id");
        let identity = CoreIdentity::new(EngineId::concord(), instance, None);
        let token = SessionToken::new(1);
        let scope = CoreScope {
            identity: identity.clone(),
            generation: 1u64.into(),
            session_token: Some(token),
        };
        state.core.identity = Some(identity);
        state.core.generation = 1;
        state.core.lifecycle = CoreLifecycle::Running;
        state.core.session_token = Some(token);
        state.core.failure = None;
        state.failure = None;
        state.language_settings.preference = Some(lang);
        let appearance = if skin.is_dark() {
            AppearanceMode::Dark
        } else {
            AppearanceMode::Light
        };
        state.theme_readback = ResolvedThemePalette::resolve(
            ThemePreference::Fixed(skin),
            SystemAppearance::Observed(appearance),
            SystemDynamicColor::default(),
        );

        state.pages.overview = PageData::ready(OverviewPageSnapshot {
            routing_intent: Default::default(),
            upload_bps: 512.0 * 1024.0,
            download_bps: 4.0 * 1024.0 * 1024.0,
            active_connections: 14,
            core_version: Some("concord-0.81.0".into()),
        });

        let inventory = OutboundInventorySnapshot::new(
            scope.clone(),
            SnapshotRevision::new(3),
            OutboundInventoryState::Ready {
                entries: [
                    ("hk-01", "香港 01 · BGP"),
                    ("jp-02", "日本 02 · IEPL"),
                    ("sg-03", "新加坡 03 · 专线"),
                    ("us-04", "美国 04 · 硅谷"),
                ]
                .into_iter()
                .map(|(id, label)| OutboundSnapshot {
                    id: outbound_id(id),
                    display_name: Some(label.into()),
                })
                .collect(),
                collections: vec![OutboundSelectionSet {
                    id: outbound_id("proxy-group"),
                    member_ids: ["hk-01", "jp-02", "sg-03", "us-04"]
                        .into_iter()
                        .map(outbound_id)
                        .collect(),
                    availability: SelectionAvailability::Selectable,
                    selection: OutboundSelectionState::Ready {
                        selected: outbound_id("hk-01"),
                    },
                    hidden: Default::default(),
                    preferred: Default::default(),
                }],
            },
        )
        .expect("valid synthetic inventory");
        let details = OutboundDetailsSnapshot::new(
            scope.clone(),
            SnapshotRevision::new(1),
            OutboundDetailsState::Unknown,
        )
        .expect("valid synthetic details");
        let prefs = OutboundUiPreferencesSnapshot::new(
            scope,
            SnapshotRevision::new(1),
            OutboundUiPreferencesValues {
                layout: OutboundLayout::Grid,
                sort_order: OutboundSortOrder::NameAscending,
                ..Default::default()
            },
        )
        .expect("valid synthetic preferences");
        state.outbound_inventory = PageData::ready(inventory);
        state.outbound_details = PageData::ready(details);
        state.outbound_ui_preferences = PageData::ready(prefs);

        state.pages.profiles = PageData::ready(ProfilesPageSnapshot {
            profiles: vec![
                profile(
                    "main-office",
                    "主力订阅 · 办公",
                    "https://example.invalid/main.yaml",
                    true,
                    true,
                ),
                profile("backup-home", "备用配置 · 家庭", "", false, false),
            ],
            auto_update_interval_hours: 24,
            updating: false,
            aggregation: None,
            aggregation_templates: Vec::new(),
            aggregation_templates_available: false,
            snapshot_history: None,
            apply_transaction: None,
            named_overrides: Default::default(),
        });

        state.pages.rules = PageData::ready(RulesPageSnapshot {
            document: None,
            total_rules: 5,
            default_action: "DIRECT".into(),
            providers: Vec::new(),
            rules: vec![
                rule(
                    1,
                    "DOMAIN-SUFFIX,github.com,PROXY",
                    "DOMAIN-SUFFIX",
                    "github.com",
                    "PROXY",
                ),
                rule(
                    2,
                    "DOMAIN-SUFFIX,google.com,PROXY",
                    "DOMAIN-SUFFIX",
                    "google.com",
                    "PROXY",
                ),
                rule(
                    3,
                    "DOMAIN-SUFFIX,cn,DIRECT",
                    "DOMAIN-SUFFIX",
                    "cn",
                    "DIRECT",
                ),
                rule(4, "GEOIP,CN,DIRECT", "GEOIP", "CN", "DIRECT"),
                rule(5, "MATCH,PROXY", "MATCH", "", "PROXY"),
            ],
            tracer: Default::default(),
            mrs_acceleration: Default::default(),
            hit_audit: None,
            rule_publish_limit: 5,
            provider_cache: Default::default(),
            etag_support: Default::default(),
            json_documents: Vec::new(),
        });

        let connections = vec![
            connection("c1", "api.github.com", "香港 01 · BGP", 24_500, 182_000),
            connection("c2", "static.crates.io", "日本 02 · IEPL", 12_200, 940_000),
            connection(
                "c3",
                "registry.npmjs.org",
                "新加坡 03 · 专线",
                8_100,
                410_000,
            ),
        ];
        state.pages.connections = PageData::ready(ConnectionsPageSnapshot {
            total_connections: connections.len(),
            total_upload_bytes: 44_800,
            total_download_bytes: 1_532_000,
            connections,
        });

        let entries = vec![
            LogSnapshot {
                id: 1,
                raw: None,
                timestamp: "09:00:01".into(),
                level: "info".into(),
                tag: "core".into(),
                message: "Concord core ready on synthetic capture host".into(),
            },
            LogSnapshot {
                id: 2,
                raw: None,
                timestamp: "09:00:02".into(),
                level: "info".into(),
                tag: "tcp".into(),
                message: "[TCP] 127.0.0.1:52410 --> api.github.com:443 match DOMAIN-SUFFIX".into(),
            },
            LogSnapshot {
                id: 3,
                raw: None,
                timestamp: "09:00:03".into(),
                level: "warning".into(),
                tag: "dns".into(),
                message: "Synthetic fixture: DNS upstream probe skipped".into(),
            },
        ];
        state.pages.logs = PageData::ready(LogsPageSnapshot {
            stream: Default::default(),
            total_entries: entries.len(),
            active_level: None,
            entries,
        });

        state
    }

    pub fn main() -> impl Termination {
        let route = parse_route(
            &env::var("INFILTRATOR_NSH_CAPTURE_ROUTE").unwrap_or_else(|_| "overview".into()),
        );
        let skin =
            parse_skin(&env::var("INFILTRATOR_NSH_CAPTURE_SKIN").unwrap_or_else(|_| "dark".into()));
        let size = parse_size(
            &env::var("INFILTRATOR_NSH_CAPTURE_SIZE").unwrap_or_else(|_| "1180x780".into()),
        );
        let lang = match env::var("INFILTRATOR_NSH_CAPTURE_LANG")
            .unwrap_or_else(|_| "zh-CN".into())
            .as_str()
        {
            "en-US" | "en" => LanguagePreference::English,
            _ => LanguagePreference::SimplifiedChinese,
        };
        queue_host(Arc::new(CaptureHost {
            snapshot: build_snapshot(skin, lang),
        }));
        infiltrator_nsh::queue_initial_route(route);
        run_app(
            AppSource::Rust(Root::of::<infiltrator_nsh::App>()),
            AppOptions {
                title: format!("NSH capture: {route:?}"),
                app_id: "com.musicfrog.capture.nsh".into(),
                size,
                ..Default::default()
            },
        )
    }
}

#[cfg(all(
    target_os = "linux",
    feature = "desktop-backend",
    feature = "capture-tools"
))]
use std::process::Termination;

#[cfg(all(
    target_os = "linux",
    feature = "desktop-backend",
    feature = "capture-tools"
))]
fn main() -> impl Termination {
    linux::main()
}

#[cfg(not(all(
    target_os = "linux",
    feature = "desktop-backend",
    feature = "capture-tools"
)))]
use std::process::ExitCode;

#[cfg(not(all(
    target_os = "linux",
    feature = "desktop-backend",
    feature = "capture-tools"
)))]
fn main() -> ExitCode {
    eprintln!(
        "native_full_page_capture requires Linux with features: desktop-backend,capture-tools"
    );
    ExitCode::from(2)
}
