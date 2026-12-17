//! test-intent: behavior
//! Render the real main Overview with read-only, synthetic owner observations.
//! Nothing drives a Core, observes a real VPN, triggers a retry, or runs a UI
//! countdown. The page sees only the successive published watchdog facts.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::reconnect_mask::ReconnectMaskSnapshot;
use infiltrator_contract::shell_readout::ShellObservation;
use infiltrator_contract::snapshot::{
    CoreSessionObservation, CoreWatchdogSnapshot, CoreWatchdogState,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use infiltrator_presentation::doctor_projection::watchdog_status_text;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use lurker_ui_presentation::core_status_projection::{failure_copy, lifecycle_copy};
use nsh_core::geometry::{Points, Size, px, size};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const VIEWPORT: Size<Points> = size(px(1180.0), px(780.0));
const WAIT: Duration = Duration::from_secs(4);
const WATCHDOG: &str = "id:overview-reconnect-status";
const TRAFFIC: &str = "id:overview-live-traffic";
const SESSION_A: SessionToken = SessionToken::new(81);
const SESSION_B: SessionToken = SessionToken::new(82);
const FAILURE: &str = "fixture Core process failed";

struct ReadOnlyOwner {
    snapshot: Mutex<SurfaceSnapshot>,
    commands: Sender<CommandIntent>,
}

impl ReadOnlyOwner {
    fn publish(&self, update: impl FnOnce(&mut SurfaceSnapshot)) {
        let mut current = self.snapshot.lock().unwrap();
        update(&mut current);
        current.revision += 1;
        current.core.revision += 1;
    }
}

#[async_trait]
impl NshHost for ReadOnlyOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        self.commands.send(intent).unwrap();
        Err(PortError::Rejected(Failure::unsupported(
            "the synthetic Overview owner is read-only",
        )))
    }

    async fn submit_rendered(
        &self,
        _: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submit(intent).await
    }
}

fn ready_snapshot() -> SurfaceSnapshot {
    let mut current =
        SurfaceSnapshot::unavailable(SURFACE, HostKind::Desktop, Failure::unsupported("fixture"));
    current.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("fixture-overview-watchdog").unwrap(),
        None,
    ));
    current.core.lifecycle = CoreLifecycle::Running;
    current.core.generation = 41;
    current.core.session_token = Some(SESSION_A);
    current.core.session = CoreSessionObservation::Active {
        started_at_epoch_ms: 100,
        elapsed_ms: 62_000,
    };
    current.core.failure = None;
    current.core.active_connections = 8;
    current.shell_readout.generation = current.core.generation;
    current.shell_readout.session_token = current.core.session_token;
    current.shell_readout.connections = ShellObservation::Current(8);
    current.shell_readout.upload_bps = ShellObservation::Current(2_000.0);
    current.shell_readout.download_bps = ShellObservation::Current(4_000.0);
    current.reconnect_mask = ReconnectMaskSnapshot::normal();
    current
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

fn see_text_at(app: &mut Headless, selector: &str, copy: &str) {
    app.wait_until(&format!("{selector} shows {copy:?}"), WAIT, |screen| {
        screen
            .accessibility(Some(selector))
            .ok()
            .flatten()
            .is_some_and(|node| node.name.contains(copy))
    })
    .unwrap();
}

fn assert_projected_watchdog(app: &mut Headless, expected: &str) {
    app.wait_until(
        "real Overview displays the owner's watchdog copy",
        WAIT,
        |s| {
            s.accessibility(Some(WATCHDOG))
                .ok()
                .flatten()
                .is_some_and(|node| node.name == expected)
        },
    )
    .unwrap_or_else(|error| {
        panic!(
            "{error}; expected shared projection {expected:?}, actual status {:?}",
            app.screen().accessibility(Some(WATCHDOG)),
        );
    });
}

#[test]
fn overview_distinguishes_waiting_and_restarting_and_clears_the_old_reconnect_alert() {
    let locale = Lang("zh-CN");
    let (commands, unexpected) = channel();
    let owner = Arc::new(ReadOnlyOwner {
        snapshot: Mutex::new(ready_snapshot()),
        commands,
    });
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.viewport = VIEWPORT;
    let mut app = Headless::start(config).unwrap();
    app.wait_for(TRAFFIC).unwrap();
    app.wait_until("actual mounted Linux desktop 1180×780", WAIT, |screen| {
        window_size(screen) == Some(VIEWPORT)
    })
    .unwrap_or_else(|error| panic!("{error}; actual root {:?}", window_size(app.screen())));
    app.wait_for(&lifecycle_copy(&CoreLifecycle::Running, &locale))
        .unwrap();
    see_text_at(&mut app, TRAFFIC, "连接数 8");
    assert!(!app.screen().matches(WATCHDOG).unwrap());

    let failure = Failure::new(ErrorCode::NotReady, FAILURE, true);
    let waiting = CoreWatchdogSnapshot {
        state: CoreWatchdogState::Waiting {
            attempt: 2,
            retry_in_ms: 3000,
        },
        session_token: Some(SESSION_A),
        consecutive_failures: 2,
        last_error: Some(failure.clone()),
    };
    let waiting_text = watchdog_status_text(&waiting, &locale);
    owner.publish(|s| {
        s.core.lifecycle = CoreLifecycle::Failed;
        s.core.session = CoreSessionObservation::Inactive;
        s.core.failure = Some(failure);
        s.core.watchdog = waiting;
        s.reconnect_mask =
            ReconnectMaskSnapshot::reconnecting(2, 3000, "看门狗重连中，保留上一帧快照");
        s.shell_readout.connections = ShellObservation::Stale(8);
        s.shell_readout.upload_bps = ShellObservation::Stale(2_000.0);
        s.shell_readout.download_bps = ShellObservation::Stale(4_000.0);
    });
    let failed = format!(
        "{}: {}",
        lifecycle_copy(&CoreLifecycle::Failed, &locale),
        failure_copy(&CoreLifecycle::Failed, Some(FAILURE), &locale)
    );
    app.wait_for(&failed).unwrap();
    see_text_at(&mut app, TRAFFIC, "连接数 8（已失效）");
    assert_projected_watchdog(&mut app, &waiting_text);
    assert!(matches!(
        unexpected.recv_timeout(Duration::from_millis(250)),
        Err(RecvTimeoutError::Timeout)
    ));

    let restarting_text = {
        let mut restarting = owner.snapshot.lock().unwrap().core.watchdog.clone();
        restarting.state = CoreWatchdogState::Restarting { attempt: 2 };
        let expected = watchdog_status_text(&restarting, &locale);
        owner.publish(|s| {
            s.core.lifecycle = CoreLifecycle::Starting;
            s.core.failure = None;
            s.core.watchdog = restarting;
            // The shared mask uses 0 here as a sentinel, not a countdown.
            s.reconnect_mask = ReconnectMaskSnapshot::reconnecting(2, 0, "核心重启中，平滑重连");
        });
        expected
    };
    assert_projected_watchdog(&mut app, &restarting_text);
    assert!(
        !app.screen()
            .matches(&format!("text:{waiting_text}"))
            .unwrap()
    );
    see_text_at(&mut app, TRAFFIC, "连接数 8（已失效）");

    owner.publish(|s| {
        s.core.lifecycle = CoreLifecycle::Running;
        s.core.generation += 1;
        s.core.session_token = Some(SESSION_B);
        s.core.session = CoreSessionObservation::Active {
            started_at_epoch_ms: 200,
            elapsed_ms: 20,
        };
        s.core.active_connections = 11;
        s.core.watchdog = CoreWatchdogSnapshot {
            state: CoreWatchdogState::Recovered { attempts: 2 },
            session_token: Some(SESSION_B),
            consecutive_failures: 0,
            last_error: None,
        };
        s.reconnect_mask = ReconnectMaskSnapshot::normal();
        s.shell_readout.generation = s.core.generation;
        s.shell_readout.session_token = s.core.session_token;
        s.shell_readout.connections = ShellObservation::Current(11);
        s.shell_readout.upload_bps = ShellObservation::Current(5_000.0);
        s.shell_readout.download_bps = ShellObservation::Current(7_000.0);
    });
    app.wait_for(&lifecycle_copy(&CoreLifecycle::Running, &locale))
        .unwrap();
    see_text_at(&mut app, TRAFFIC, "连接数 11");
    app.wait_for_gone(&format!("text:{restarting_text}"), WAIT)
        .unwrap();
    assert!(
        !app.screen()
            .matches(&format!("text:{waiting_text}"))
            .unwrap()
    );
    assert!(!app.screen().matches(&format!("text:{failed}")).unwrap());
    assert!(matches!(
        unexpected.recv_timeout(Duration::from_millis(250)),
        Err(RecvTimeoutError::Timeout)
    ));
}
