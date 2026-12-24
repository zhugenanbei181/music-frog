//! test-intent: behavior
//! A late typed receipt from another Core must not mark the mounted Settings controller.
//! Neither the test nor its fake owner binds a port, pings, loads secrets,
//! changes proxy settings or starts a Core. Port numbers are just fixture data.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::controller::ControllerAuthStatus;
use infiltrator_contract::controller_policy::{
    ControllerBinding, ControllerEndpointIntent, ControllerEndpointObservation,
    ControllerEndpointState, ControllerEndpointWriteReceipt, ControllerPolicy,
    ControllerSecretIntent, ControllerSecretPolicy,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{SettingsPageSnapshot, SurfaceSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{Points, Size, px, size};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::atomic::{AtomicUsize, Ordering};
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
const SESSION_A: SessionToken = SessionToken::new(91);
const SESSION_B: SessionToken = SessionToken::new(92);
const UNSUBMITTED_PORT: u16 = 32187;
const VERIFIED: &str = "控制器策略已写回并完成读回";
const SCOPE_MARKER: &str = "id:setting-settings_notifications";
const POST_TERMINAL_DRAFT: u16 = 32189;

struct Pending {
    scope: Option<CoreScope>,
    intent: CommandIntent,
    terminal: oneshot::Sender<CommandResult>,
}

struct FixtureOwner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Sender<Pending>,
    delivered_receipts: AtomicUsize,
    completed_reads: AtomicUsize,
}

impl FixtureOwner {
    fn publish_latest(&self, session: SessionToken, revision: u64, port: u16) -> CoreScope {
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.core.session_token = Some(session);
        snapshot.pages.settings = PageData::ready(SettingsPageSnapshot {
            controller_port: Some(port),
            controller_revision: revision,
            // A harmless owner-published Settings observation distinguishes a
            // synthetic scope update even when the controller port is unchanged.
            notifications_enabled: Some(session == SESSION_A),
            ..settings()
        });
        snapshot.revision += 1;
        snapshot.core.scope().unwrap()
    }
}

#[async_trait]
impl NshHost for FixtureOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        let readback = self.snapshot.lock().unwrap().clone();
        self.completed_reads.fetch_add(1, Ordering::SeqCst);
        Ok(readback)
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
        let result = receipt
            .await
            .map_err(|error| PortError::Failed(error.to_string()))?;
        self.delivered_receipts.fetch_add(1, Ordering::SeqCst);
        Ok(result)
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
    snapshot.core.session_token = Some(SESSION_A);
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

fn fill_port(app: &mut Headless, observed: u16, edit: u16) {
    let original = observed.to_string();
    app.wait_until("observed controller port restored", WAIT, |screen| {
        screen.input_text(PORT) == Ok(Some(original.as_str()))
    })
    .unwrap();
    type_port_edit(app, edit);
}

fn type_port_edit(app: &mut Headless, edit: u16) {
    reveal_in_settings(app, PORT);
    app.clear(PORT).unwrap();
    let value = edit.to_string();
    app.type_text(PORT, &value).unwrap();
    assert_eq!(app.screen().input_text(PORT).unwrap(), Some(value.as_str()));
    reveal_in_settings(app, APPLY);
}

fn see_scope_marker(app: &mut Headless, expected: &str) {
    app.wait_until(
        &format!("owner scope marker is {expected}"),
        WAIT,
        |screen| {
            screen
                .accessibility(Some(SCOPE_MARKER))
                .ok()
                .flatten()
                .is_some_and(|value| {
                    value.name.contains(expected)
                        || value
                            .description
                            .as_deref()
                            .is_some_and(|description| description.contains(expected))
                })
        },
    )
    .unwrap();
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

fn late_receipt(intent: &CommandIntent) -> CommandResult {
    let CommandIntent::ApplyControllerEndpoint { intent } = intent else {
        panic!("a typed controller receipt needs its original intent");
    };
    let receipt = ControllerEndpointWriteReceipt {
        intent: intent.clone(),
        observation: ControllerEndpointObservation {
            revision: REVISION + 1,
            state: ControllerEndpointState::Observed {
                policy: ControllerPolicy {
                    binding: intent.binding.clone(),
                    secret: ControllerSecretPolicy::Required,
                },
                auth: ControllerAuthStatus::Secured,
            },
        },
    };
    CommandResult::Produced {
        request_id: RequestId(1),
        output: Box::new(CommandOutput::ControllerEndpointApplied(receipt)),
    }
}

#[test]
fn a_late_controller_receipt_does_not_mark_a_replacement_scope_as_written() {
    let snapshot = snapshot();
    let original = snapshot.core.scope().unwrap();
    let (submitted, calls) = channel();
    let owner = Arc::new(FixtureOwner {
        snapshot: Mutex::new(snapshot),
        submitted,
        delivered_receipts: AtomicUsize::new(0),
        completed_reads: AtomicUsize::new(0),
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
    .unwrap();
    fill_port(&mut app, OBSERVED_PORT, EDITED_PORT);
    app.press(APPLY).unwrap();
    let first = calls
        .recv_timeout(WAIT)
        .expect("only the original Apply was sent");
    verify_call(&first, &original);

    // The new owner deliberately reports the exact same revision and port
    // as the original owner's upcoming receipt. Only the session differs.
    let replacement = owner.publish_latest(SESSION_B, REVISION + 1, EDITED_PORT);
    assert_eq!(replacement.identity, original.identity);
    assert_eq!(replacement.generation, original.generation);
    assert_ne!(replacement.session_token, original.session_token);
    see_scope_marker(&mut app, "已关闭");
    fill_port(&mut app, EDITED_PORT, UNSUBMITTED_PORT);
    assert!(!app.screen().enabled(APPLY).unwrap());
    app.pause_clock().unwrap();
    let before_reads = owner.completed_reads.load(Ordering::SeqCst);
    assert_eq!(owner.delivered_receipts.load(Ordering::SeqCst), 0);
    assert!(first.terminal.send(late_receipt(&first.intent)).is_ok());
    app.wait_until(
        "typed fake terminal returned and made one explicit post-command read",
        WAIT,
        |_| {
            owner.delivered_receipts.load(Ordering::SeqCst) == 1
                && owner.completed_reads.load(Ordering::SeqCst) > before_reads
        },
    )
    .unwrap_or_else(|error| {
        panic!(
            "{error}; fake terminal deliveries={}, post-command reads={}",
            owner.delivered_receipts.load(Ordering::SeqCst),
            owner.completed_reads.load(Ordering::SeqCst) - before_reads,
        );
    });
    assert!(app.settle());
    assert_eq!(
        owner.completed_reads.load(Ordering::SeqCst),
        before_reads + 1
    );
    assert!(!app.screen().matches(VERIFIED).unwrap());

    // Check the echo before touching the draft again: typing itself
    // clears the success indicator and cannot prove it was never cached.
    app.resume_clock().unwrap();
    assert_eq!(
        owner.publish_latest(SESSION_A, REVISION + 1, EDITED_PORT),
        original
    );
    see_scope_marker(&mut app, "已开启");
    assert!(!app.screen().matches(VERIFIED).unwrap());

    // A readback can reseed the local port to its observed value, so an
    // unchanged field is not evidence of a stuck latch. Make a fresh,
    // unsent B draft after the independently verified terminal.
    assert_eq!(
        owner.publish_latest(SESSION_B, REVISION + 1, EDITED_PORT),
        replacement
    );
    see_scope_marker(&mut app, "已关闭");
    type_port_edit(&mut app, POST_TERMINAL_DRAFT);
    app.wait_until(
        "valid unsent B draft becomes actionable after the first terminal",
        WAIT,
        |screen| screen.enabled(APPLY) == Ok(true),
    )
    .unwrap_or_else(|error| {
        panic!(
            "{error}; typed terminal and its readback were confirmed, input={:?}, Apply={:?}",
            app.screen().input_text(PORT),
            app.screen().enabled(APPLY),
        );
    });
    assert!(!app.screen().matches(VERIFIED).unwrap());
    assert!(matches!(
        calls.recv_timeout(Duration::from_millis(250)),
        Err(RecvTimeoutError::Timeout)
    ));
}
