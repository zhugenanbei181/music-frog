//! test-intent: behavior
//! Replay the mounted Linux Settings switch. Only a synthetic owner may
//! record the attempts; no OS proxy settings, real Core, port, or device.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{SettingsPageSnapshot, SurfaceSnapshot};
use infiltrator_contract::system_proxy::{SystemProxySnapshot, SystemProxyStatus};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{Points, Size, px, size};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(5);
const COMPACT: Size<Points> = size(px(720.0), px(480.0));
const SETTINGS_NAV: &str = "id:shell-side-settings";
const PROXY: &str = "id:setting-system_proxy";
const NOTIFICATIONS: &str = "id:setting-settings_notifications";
const READ_FAILURE: &str = "fixture proxy observation failed";
const READ_UNSUPPORTED: &str = "fixture OS proxy observation unavailable";

struct FixtureOwner {
    snapshot: Mutex<SurfaceSnapshot>,
    calls: Mutex<Vec<CommandIntent>>,
}

impl FixtureOwner {
    fn publish(&self, status: SystemProxyStatus, notifications: bool) {
        let mut snapshot = self.snapshot.lock().unwrap();
        publish_readback(&mut snapshot, status);
        // A separate observed setting acknowledges that the actual Settings
        // frame consumed this sample, even on the old binary where the
        // proxy row wrongly stays unchanged.
        snapshot
            .pages
            .settings
            .data
            .as_mut()
            .unwrap()
            .notifications_enabled = Some(notifications);
    }

    fn calls(&self) -> Vec<CommandIntent> {
        self.calls.lock().unwrap().clone()
    }
}

fn publish_readback(snapshot: &mut SurfaceSnapshot, status: SystemProxyStatus) {
    snapshot.revision += 1;
    snapshot.system_proxy = SystemProxySnapshot {
        status,
        revision: snapshot.revision,
        ..Default::default()
    };
    // The real owner publishes the dedicated state and, in Ready Settings,
    // this lossy legacy scalar. Ready Settings does not make it a second
    // observation: is_enabled() yields false even on read failure.
    snapshot.pages.settings.data.as_mut().unwrap().system_proxy =
        snapshot.system_proxy.is_enabled();
}

#[async_trait]
impl NshHost for FixtureOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the Settings write must carry the rendered Core scope: {intent:?}");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let mut snapshot = self.snapshot.lock().unwrap();
        assert_eq!(scope, snapshot.core.scope());
        let mut calls = self.calls.lock().unwrap();
        calls.push(intent.clone());
        let request_id = RequestId(calls.len() as u64);
        let next = match (&snapshot.system_proxy.status, intent) {
            (SystemProxyStatus::Disabled, CommandIntent::SetSystemProxy { enabled: true }) => {
                SystemProxyStatus::Enabled
            }
            (SystemProxyStatus::Enabled, CommandIntent::SetSystemProxy { enabled: false }) => {
                SystemProxyStatus::Disabled
            }
            _ => {
                return Ok(CommandResult::Rejected {
                    request_id,
                    failure: Failure::new(ErrorCode::InvalidState, "fixture refused", false),
                });
            }
        };
        // Simulated readback only. No system bridge or persistence exists.
        publish_readback(&mut snapshot, next);
        Ok(CommandResult::Completed { request_id })
    }
}

fn owner() -> Arc<FixtureOwner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic Settings owner"),
    );
    snapshot.failure = None;
    snapshot.core.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("fixture-system-proxy-readback").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 5;
    snapshot.core.session_token = Some(SessionToken::new(1));
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.pages.settings = PageData::ready(SettingsPageSnapshot {
        close_to_tray: None,
        notifications_enabled: Some(false),
        language: "en-US".into(),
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
    });
    publish_readback(&mut snapshot, SystemProxyStatus::Disabled);
    Arc::new(FixtureOwner {
        snapshot: Mutex::new(snapshot),
        calls: Mutex::new(Vec::new()),
    })
}

fn window_size(screen: &Screen) -> Option<Size<Points>> {
    let nodes = screen.layout_nodes();
    let mut root = nodes
        .iter()
        .find(|node| node.test_id.as_deref() == Some("shell-workspace"))?;
    while let Some(parent) = nodes.iter().find(|node| node.id == root.parent) {
        root = parent;
    }
    Some(root.bounds.size)
}

fn reveal_proxy_switch(app: &mut Headless) {
    let geometry = |screen: &Screen| {
        let id = screen.id(PROXY).unwrap();
        let nodes = screen.layout_nodes();
        let switch = nodes.iter().find(|node| node.id == id).unwrap();
        let mut ancestor = switch;
        while let Some(parent) = nodes.iter().find(|node| node.id == ancestor.parent) {
            if parent.scroll.is_some() {
                return (parent.id, parent.bounds, switch.bounds.center());
            }
            ancestor = parent;
        }
        panic!("the proxy switch wasn't mounted inside Settings scroll");
    };
    let (scroll, bounds, center) = geometry(app.screen());
    if !bounds.contains(&center) {
        app.scroll(&format!("view:{scroll}"), center.y - bounds.center().y)
            .unwrap();
    }
    let (_, bounds, center) = geometry(app.screen());
    assert!(
        bounds.contains(&center),
        "the actual proxy switch is clipped at 720×480: {center:?} outside {bounds:?}"
    );
}

fn wait_for_confirmed(app: &mut Headless, label: &str) {
    app.wait_for(&format!("{PROXY} >> text:{label}")).unwrap();
    app.wait_until("confirmed proxy control is usable", WAIT, |screen| {
        screen.enabled(PROXY) == Ok(true)
            && screen
                .accessibility_state(PROXY)
                .is_ok_and(|state| !state.busy)
    })
    .unwrap();
}

#[derive(Debug, PartialEq, Eq)]
struct ReadOnlyResult {
    shows_unavailable_reason: bool,
    looks_off: bool,
    can_press: bool,
    extra_calls: Vec<CommandIntent>,
}

fn try_unobserved(app: &mut Headless, owner: &FixtureOwner, label: &str) -> ReadOnlyResult {
    reveal_proxy_switch(app);
    let screen = app.screen();
    let shows_unavailable_reason = screen.matches(&format!("{PROXY} >> text:{label}")).unwrap();
    let looks_off = screen
        .matches(&format!("{PROXY} >> text:Disabled"))
        .unwrap();
    let can_press = screen.enabled(PROXY).unwrap();
    let prior = owner.calls().len();
    let _ = app.press(PROXY);
    app.run_for(Duration::from_millis(160)).unwrap();
    let extra_calls = owner.calls()[prior..].to_vec();
    ReadOnlyResult {
        shows_unavailable_reason,
        looks_off,
        can_press,
        extra_calls,
    }
}

#[test]
fn mounted_system_proxy_switch_does_not_treat_failed_or_unsupported_readback_as_off() {
    let owner = owner();
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = size(px(1180.0), px(780.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for(SETTINGS_NAV).unwrap();
    app.press(SETTINGS_NAV).unwrap();
    app.wait_for(PROXY).unwrap();
    app.set_viewport(COMPACT).unwrap();
    app.wait_until("actual desktop root is 720×480", WAIT, |screen| {
        window_size(screen) == Some(COMPACT)
    })
    .unwrap();

    wait_for_confirmed(&mut app, "Disabled");
    reveal_proxy_switch(&mut app);
    app.press(PROXY).unwrap();
    wait_for_confirmed(&mut app, "Enabled");
    app.press(PROXY).unwrap();
    wait_for_confirmed(&mut app, "Disabled");
    assert_eq!(
        owner.calls(),
        [
            CommandIntent::SetSystemProxy { enabled: true },
            CommandIntent::SetSystemProxy { enabled: false },
        ],
        "valid observed controls invoke opposite intents and reflect fake owner readback"
    );

    owner.publish(
        SystemProxyStatus::Failed {
            failure: Failure::new(ErrorCode::Storage, READ_FAILURE, true),
        },
        true,
    );
    app.wait_for(&format!("{NOTIFICATIONS} >> text:Enabled"))
        .unwrap();
    let failed = try_unobserved(&mut app, &owner, &format!("Failed · {READ_FAILURE}"));

    owner.publish(
        SystemProxyStatus::Unsupported {
            failure: Failure::unsupported(READ_UNSUPPORTED),
        },
        false,
    );
    app.wait_for(&format!("{NOTIFICATIONS} >> text:Disabled"))
        .unwrap();
    let unsupported = try_unobserved(
        &mut app,
        &owner,
        &format!("Unavailable · {READ_UNSUPPORTED}"),
    );

    let expected = ReadOnlyResult {
        shows_unavailable_reason: true,
        looks_off: false,
        can_press: false,
        extra_calls: Vec::new(),
    };
    assert!(
        failed == expected && unsupported == expected,
        "a Ready Settings page cannot turn absent system proxy observations into OS commands; failed={failed:?}, unsupported={unsupported:?}",
    );
}
