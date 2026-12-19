//! test-intent: behavior
//! A real Settings/Controller journey with a synthetic owner and layout.
//! Neither the test nor its fake owner binds a port, pings, loads secrets,
//! changes proxy settings or starts a Core. Port numbers are just fixture data.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::controller_policy::{
    ControllerBinding, ControllerEndpointIntent, ControllerSecretIntent,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{SettingsPageSnapshot, SurfaceSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{Points, Size, px, size};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tokio::sync::oneshot;

const VIEWPORT: Size<Points> = size(px(1180.0), px(780.0));
const WAIT: Duration = Duration::from_secs(5);
const SETTINGS: &str = "id:shell-side-settings";
const PORT: &str = "id:controller-port";
const APPLY: &str = "id:controller-apply";
const OBSERVED_PORT: u16 = 32179;
const EDITED_PORT: u16 = 32183;
const REVISION: u64 = 27;
const REFUSAL: &str = "fixture controller policy rejected without a write";

struct Pending {
    scope: Option<CoreScope>,
    intent: CommandIntent,
    terminal: oneshot::Sender<CommandResult>,
}

struct FixtureOwner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Sender<Pending>,
}

impl FixtureOwner {
    fn publish_settings(&self, settings: PageData<SettingsPageSnapshot>) {
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.pages.settings = settings;
        snapshot.revision += 1;
    }
}

#[async_trait]
impl NshHost for FixtureOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("controller policy must carry its rendered Core scope: {intent:?}");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let (terminal, receipt) = oneshot::channel();
        self.submitted
            .send(Pending {
                scope,
                intent,
                terminal,
            })
            .unwrap();
        receipt
            .await
            .map_err(|error| PortError::Failed(error.to_string()))
    }
}

fn settings() -> SettingsPageSnapshot {
    SettingsPageSnapshot {
        close_to_tray: None,
        notifications_enabled: None,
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
        controller_port: Some(OBSERVED_PORT),
        controller_revision: REVISION,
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

fn snapshot() -> SurfaceSnapshot {
    let mut snapshot =
        SurfaceSnapshot::unavailable(SURFACE, HostKind::Desktop, Failure::unsupported("fixture"));
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("fixture-controller-recovery").unwrap(),
        None,
    ));
    snapshot.core.generation = 15;
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.failure = None;
    snapshot.pages.settings = PageData::ready(settings());
    snapshot
}

fn window_size(screen: &Screen) -> Option<Size<Points>> {
    let nodes = screen.layout_nodes();
    let mut window = nodes
        .iter()
        .find(|node| node.test_id.as_deref() == Some("shell-workspace"))?;
    while let Some(parent) = nodes.iter().find(|node| node.id == window.parent) {
        window = parent;
    }
    Some(window.bounds.size)
}

fn reveal_in_settings(app: &mut Headless, selector: &str) {
    let actual_layout = |screen: &Screen| {
        let id = screen.id(selector).unwrap();
        let nodes = screen.layout_nodes();
        let field = nodes.iter().find(|node| node.id == id).unwrap();
        let mut ancestor = field;
        while let Some(parent) = nodes.iter().find(|node| node.id == ancestor.parent) {
            if parent.scroll.is_some() {
                return (parent.id, parent.bounds, field.bounds.center());
            }
            ancestor = parent;
        }
        panic!("{selector} is not inside the real Settings scroll view");
    };
    let (scroll, viewport, center) = actual_layout(app.screen());
    if !viewport.contains(&center) {
        app.scroll(&format!("view:{scroll}"), center.y - viewport.center().y)
            .unwrap();
    }
    let (_, viewport, center) = actual_layout(app.screen());
    assert!(
        viewport.contains(&center),
        "{selector} center {center:?} is still outside Settings viewport {viewport:?}"
    );
}

fn fill_port(app: &mut Headless) {
    let original = OBSERVED_PORT.to_string();
    app.wait_until("observed controller port restored", WAIT, |screen| {
        screen.input_text(PORT) == Ok(Some(original.as_str()))
    })
    .unwrap();
    reveal_in_settings(app, PORT);
    app.clear(PORT).unwrap();
    let value = EDITED_PORT.to_string();
    app.type_text(PORT, &value).unwrap();
    assert_eq!(app.screen().input_text(PORT).unwrap(), Some(value.as_str()));
    reveal_in_settings(app, APPLY);
}

fn verify_call(call: &Pending, scope: &CoreScope) {
    assert_eq!(call.scope.as_ref(), Some(scope));
    assert_eq!(
        call.intent,
        CommandIntent::ApplyControllerEndpoint {
            intent: ControllerEndpointIntent {
                expected_revision: REVISION,
                binding: ControllerBinding::HttpLoopback { port: EDITED_PORT },
                secret: ControllerSecretIntent::Preserve,
            },
        }
    );
}

fn reject(request: u64) -> CommandResult {
    CommandResult::Rejected {
        request_id: RequestId(request),
        failure: Failure::new(ErrorCode::NotReady, REFUSAL, true),
    }
}

#[test]
fn controller_apply_can_retry_after_settings_readback_interrupts_its_controls() {
    let snapshot = snapshot();
    let scope = snapshot.core.scope().unwrap();
    let (submitted, calls) = channel();
    let owner = Arc::new(FixtureOwner {
        snapshot: Mutex::new(snapshot),
        submitted,
    });
    queue_host(owner.clone());

    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = VIEWPORT;
    let mut app = Headless::start(config).unwrap();
    app.wait_for(SETTINGS).unwrap();
    app.press(SETTINGS).unwrap();
    app.wait_for(PORT).unwrap();
    app.wait_until("actual Linux window is 1180×780", WAIT, |screen| {
        window_size(screen) == Some(VIEWPORT)
    })
    .unwrap_or_else(|error| panic!("{error}; actual root: {:?}", window_size(app.screen())));
    fill_port(&mut app);
    assert!(app.screen().enabled(APPLY).unwrap());
    app.press(APPLY).unwrap();
    let first = calls
        .recv_timeout(WAIT)
        .expect("first real Apply reached the fake owner");
    verify_call(&first, &scope);

    owner.publish_settings(PageData::failed(Failure::new(
        ErrorCode::NotReady,
        "fixture Settings read temporarily failed",
        true,
    )));
    app.wait_for("无法读取系统设置：fixture Settings read temporarily failed")
        .unwrap();
    app.wait_for_gone(PORT, WAIT).unwrap();
    app.wait_for_gone(APPLY, WAIT).unwrap();

    owner.publish_settings(PageData::ready(settings()));
    app.wait_for(PORT).unwrap();
    fill_port(&mut app);
    assert!(
        app.press(APPLY).is_err(),
        "returning controls cannot submit while the first fake owner action has no terminal"
    );
    assert!(matches!(
        calls.recv_timeout(Duration::from_millis(250)),
        Err(RecvTimeoutError::Timeout)
    ));

    // The first operation reached the fake exactly once. The connection
    // to its result may already have been lost when the controls disappeared;
    // still require the real page to become operable after the fake terminates.
    let reply_reached_waiter = first.terminal.send(reject(1)).is_ok();
    app.wait_until("same Settings can retry after first terminal", WAIT, |screen| {
        screen.enabled(APPLY) == Ok(true)
    })
    .unwrap_or_else(|error| {
        panic!(
            "{error}; first Apply already reached fake owner with revision {REVISION};              terminal waiter still present={reply_reached_waiter};              live input={:?}, Apply enabled={:?}",
            app.screen().input_text(PORT),
            app.screen().enabled(APPLY),
        );
    });
    reveal_in_settings(&mut app, APPLY);
    app.press(APPLY).unwrap();
    let retry = calls
        .recv_timeout(WAIT)
        .expect("real Retry reached the fake owner");
    verify_call(&retry, &scope);
    assert!(retry.terminal.send(reject(2)).is_ok());
}
