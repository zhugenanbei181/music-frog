//! test-intent: behavior
//! Exercise the mounted NSH App with user presses, resize, native Back and
//! keyboard focus. Only the owner observations and receipts are fixtures.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::navigation_capability::{
    NavigationCapabilitySnapshot, NavigationFeatureState,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{SettingsPageSnapshot, SurfaceSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::page::PageData;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(5);
const SETTINGS_LINK_DNS: &str = "id:settings-link-cmd_nav_dns";
const SETTINGS_LINK_ABOUT: &str = "id:settings-link-cmd_nav_about";
const SETTINGS_LINK_TOOLS: &str = "id:settings-link-cmd_nav_tools";
const NOTIFICATIONS: &str = "id:setting-settings_notifications";

fn mounted_app() -> Headless {
    let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = Size {
        width: px(1100.),
        height: px(740.),
    };
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:shell-side-settings").unwrap();
    app
}

fn resize(app: &mut Headless, width: f32) {
    app.set_viewport(Size {
        width: px(width),
        height: px(740.),
    })
    .unwrap();
}

fn open_settings(app: &mut Headless) {
    app.press("id:shell-side-settings").unwrap();
    app.wait_for(SETTINGS_LINK_DNS).unwrap();
}

#[test]
fn desktop_back_and_native_back_give_the_keyboard_to_the_settings_opener() {
    let mut app = mounted_app();
    open_settings(&mut app);
    app.press(SETTINGS_LINK_DNS).unwrap();
    app.wait_for("返回 系统设置").unwrap();

    app.press_key("Alt+Left").unwrap();
    app.wait_for(SETTINGS_LINK_DNS).unwrap();
    app.press_key("Enter").unwrap();
    app.wait_for("返回 系统设置").unwrap();

    app.back().unwrap();
    app.wait_for(SETTINGS_LINK_DNS).unwrap();
    app.press_key("Enter").unwrap();
    app.wait_for("返回 系统设置").unwrap();

    app.press("id:shell-back").unwrap();
    app.wait_for(SETTINGS_LINK_DNS).unwrap();
    app.wait_for_gone("返回 系统设置", WAIT).unwrap();
}

#[test]
fn going_from_disclaimer_back_to_about_does_not_duplicate_the_page() {
    let mut app = mounted_app();
    open_settings(&mut app);
    app.press(SETTINGS_LINK_ABOUT).unwrap();
    app.wait_for("id:about-link-nav_disclaimer").unwrap();
    app.press("id:about-link-nav_disclaimer").unwrap();
    app.wait_for("id:disclaimer-open-about").unwrap();

    app.press("id:disclaimer-open-about").unwrap();
    app.wait_for("id:about-viewport").unwrap();
    app.wait_for("返回 系统设置").unwrap();
    app.press("id:shell-back").unwrap();
    app.wait_for(SETTINGS_LINK_ABOUT).unwrap();
    app.wait_for_gone("id:about-viewport", WAIT).unwrap();
}

#[test]
fn compact_observations_are_reachable_without_losing_the_open_settings_path() {
    let mut app = mounted_app();
    open_settings(&mut app);
    app.press(SETTINGS_LINK_DNS).unwrap();
    app.wait_for("返回 系统设置").unwrap();
    resize(&mut app, 390.);
    app.wait_for("id:shell-dock-settings").unwrap();
    app.press("id:shell-observations-toggle").unwrap();
    app.wait_for("id:shell-observation-logs").unwrap();
    app.press("id:shell-observation-logs").unwrap();
    app.wait_for("运行日志").unwrap();
    app.wait_for("返回 域名解析").unwrap();

    app.press("id:shell-back").unwrap();
    app.wait_for("返回 系统设置").unwrap();
    app.press("id:shell-back").unwrap();
    app.wait_for(SETTINGS_LINK_DNS).unwrap();
    app.press_key("Enter").unwrap();
    app.wait_for("返回 系统设置").unwrap();
}

struct FixtureOwner {
    snapshot: Mutex<SurfaceSnapshot>,
    reads: AtomicUsize,
    submitted: Mutex<Vec<CommandIntent>>,
}

impl FixtureOwner {
    fn open(settings: PageData<SettingsPageSnapshot>) -> (Headless, Arc<Self>) {
        let mut snapshot = SurfaceSnapshot::unavailable(
            infiltrator_nsh::SURFACE,
            HostKind::Desktop,
            Failure::unsupported("the workspace fixture doesn't own a live Core"),
        );
        snapshot.core.identity = Some(CoreIdentity::new(
            EngineId::concord(),
            CoreInstanceId::new("workspace-fixture").unwrap(),
            None,
        ));
        snapshot.core.generation = 3;
        snapshot.pages.settings = settings;
        let mut tools = NavigationCapabilitySnapshot::resolve(
            infiltrator_nsh::SURFACE,
            NavigationFeatureState::default(),
            "settings",
        );
        tools.tool_entries.clear();
        snapshot.navigation_capability = PageData::ready(tools);
        let owner = Arc::new(Self {
            snapshot: Mutex::new(snapshot),
            reads: AtomicUsize::new(0),
            submitted: Mutex::new(Vec::new()),
        });
        queue_host(owner.clone());
        let mut app = mounted_app();
        app.wait_until("first owner read", WAIT, |_| owner.read_count() > 0)
            .unwrap();
        (app, owner)
    }

    fn read_count(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl NshHost for FixtureOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        let snapshot = self.snapshot.lock().unwrap().clone();
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(snapshot)
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("a settings write must carry the rendered owner scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let mut snapshot = self.snapshot.lock().unwrap();
        assert_eq!(scope, snapshot.core.scope());
        let CommandIntent::UpdateSetting { key, value } = &intent else {
            panic!("unexpected mutation: {intent:?}");
        };
        assert_eq!(key, "notifications_enabled");
        let enabled = value.parse::<bool>().unwrap();
        let settings = snapshot.pages.settings.data.as_mut().unwrap();
        assert_ne!(settings.notifications_enabled, Some(enabled));
        settings.notifications_enabled = Some(enabled);
        snapshot.revision += 1;
        let mut writes = self.submitted.lock().unwrap();
        writes.push(intent);
        Ok(CommandResult::Completed {
            request_id: RequestId(writes.len() as u64),
        })
    }
}

fn observed_settings() -> SettingsPageSnapshot {
    SettingsPageSnapshot {
        close_to_tray: None,
        notifications_enabled: Some(false),
        language: "zh-CN".into(),
        theme: "system".into(),
        autostart: None,
        system_proxy: false,
        lan_sharing: None,
        lan_security: None,
        ipv6_routing: None,
        pac: Default::default(),
        tun_enabled: None,
        tun_stack: None,
        tun_auto_route: None,
        tun_strict_route: None,
        controller_port: None,
        controller_revision: 0,
        log_level: None,
        core_channel: String::new(),
        mini_hud: Default::default(),
        refresh_current_profile_on_start: false,
        custom_accent_color: None,
        tray_icon_color_mode: Default::default(),
        sidebar_expansion: Default::default(),
        connection_view: Default::default(),
        core_channel_selection: None,
        webdav_credentials: None,
    }
}

#[test]
fn workspace_error_retry_reads_the_owner_without_disabling_local_navigation() {
    let (mut app, owner) = FixtureOwner::open(PageData::failed(Failure::new(
        ErrorCode::Network,
        "fixture read failed",
        true,
    )));
    open_settings(&mut app);
    app.wait_for("无法读取系统设置：fixture read failed")
        .unwrap();
    assert!(!app.screen().matches(NOTIFICATIONS).unwrap());
    app.press(SETTINGS_LINK_DNS).unwrap();
    app.wait_for("返回 系统设置").unwrap();
    app.press("id:shell-back").unwrap();
    app.wait_for("id:workspace-read-retry").unwrap();

    app.pause_clock().unwrap();
    let previous = owner.read_count();
    owner.snapshot.lock().unwrap().pages.settings = PageData::ready(observed_settings());
    app.press("id:workspace-read-retry").unwrap();
    app.wait_for(NOTIFICATIONS).unwrap();
    app.wait_for_gone("id:settings-observation", WAIT).unwrap();
    assert_eq!(
        owner.read_count(),
        previous + 1,
        "the retry did not need the poll timer"
    );
    assert!(
        owner.submitted.lock().unwrap().is_empty(),
        "a read wasn't a settings write"
    );
}

#[test]
fn an_empty_tools_workspace_explains_what_is_missing_and_can_go_back() {
    let (mut app, owner) = FixtureOwner::open(PageData::empty(observed_settings()));
    open_settings(&mut app);
    app.wait_for("暂无已观测的设置。").unwrap();
    app.press(SETTINGS_LINK_TOOLS).unwrap();
    app.wait_for("当前工作区没有可用工具。").unwrap();
    assert!(!app.screen().matches("id:workspace-read-retry").unwrap());
    app.press("id:shell-back").unwrap();
    app.wait_for(SETTINGS_LINK_TOOLS).unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn a_settings_switch_keeps_its_keyboard_target_after_owner_readback() {
    let (mut app, owner) = FixtureOwner::open(PageData::ready(observed_settings()));
    open_settings(&mut app);
    app.wait_for(&format!("{NOTIFICATIONS} >> text:已关闭"))
        .unwrap();
    let node = app.screen().id(NOTIFICATIONS).unwrap();
    let unfocused = notification_background(&app);
    // On desktop a pointer press doesn't necessarily move keyboard focus.
    // Use actual Tab navigation and the visible focus affordance, not a ref.
    assert!(
        (0..64).any(|_| {
            app.press_key("Tab").unwrap();
            notification_background(&app) != unfocused
        }),
        "Tab never gave the notifications control visible keyboard focus"
    );
    let focused = notification_background(&app);
    app.press_key("Enter").unwrap();
    app.wait_for(&format!("{NOTIFICATIONS} >> text:已开启"))
        .unwrap();
    app.wait_until("the notification write has settled", WAIT, |app| {
        !app.accessibility_state(NOTIFICATIONS).unwrap().busy
    })
    .unwrap();
    assert_eq!(app.screen().id(NOTIFICATIONS).unwrap(), node);
    assert_eq!(notification_background(&app), focused);

    // Return again without moving focus; this must invert the fresh state.
    app.press_key("Enter").unwrap();
    app.wait_for(&format!("{NOTIFICATIONS} >> text:已关闭"))
        .unwrap();

    let writes = owner.submitted.lock().unwrap();
    assert_eq!(
        writes.as_slice(),
        [
            CommandIntent::UpdateSetting {
                key: "notifications_enabled".into(),
                value: "true".into(),
            },
            CommandIntent::UpdateSetting {
                key: "notifications_enabled".into(),
                value: "false".into(),
            },
        ]
    );
}

fn notification_background(app: &Headless) -> Option<u32> {
    app.screen()
        .view_style(NOTIFICATIONS)
        .unwrap()
        .unwrap()
        .background_color
}
