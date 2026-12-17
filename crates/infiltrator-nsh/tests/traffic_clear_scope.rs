//! test-intent: behavior
//! Exercise Clear through the mounted NSH Traffic page; this owner holds
//! synthetic snapshots only. No desktop host, engine, histories, or files.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::navigation_capability::{
    NavigationCapabilitySnapshot, NavigationEntry, NavigationFeatureState,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::traffic_history::{TrafficBarSnapshot, TrafficHistorySnapshot};
use infiltrator_contract::traffic_waveform::TrafficSample;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{px, size};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const CLEAR: &str = "role:button[清空]";
const CONFIRM: &str = "role:button[确认]";
const WAIT: Duration = Duration::from_secs(4);
const NONE: Duration = Duration::from_millis(150);
static MOUNT: Mutex<()> = Mutex::new(());

struct Call {
    scope: Option<CoreScope>,
    intent: CommandIntent,
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    calls: Sender<Call>,
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        self.submit_rendered(None, intent).await
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.calls.send(Call { scope, intent }).unwrap();
        Ok(CommandResult::Completed {
            request_id: RequestId::new(1),
        })
    }
}

struct Fixture {
    app: Headless,
    owner: Arc<Owner>,
    calls: Receiver<Call>,
    _mount: MutexGuard<'static, ()>,
}

impl Fixture {
    fn new(history: TrafficHistorySnapshot) -> Self {
        let lock = MOUNT.lock().unwrap_or_else(|error| error.into_inner());
        let mut snapshot = SurfaceSnapshot::unavailable(
            SURFACE,
            HostKind::Desktop,
            Failure::unsupported("synthetic Traffic owner"),
        );
        snapshot.core.identity = Some(CoreIdentity::new(
            EngineId::mihomo(),
            CoreInstanceId::new("traffic-fixture").unwrap(),
            None,
        ));
        snapshot.core.generation = 7;
        snapshot.core.session_token = Some(SessionToken::new(1));
        snapshot.core.lifecycle = CoreLifecycle::Running;
        snapshot.core.failure = None;
        snapshot.revision = 1;
        snapshot.traffic_waveform.generation = 7;
        snapshot.traffic_waveform.revision = 4;
        snapshot.traffic_waveform.samples = vec![
            TrafficSample {
                sampled_at_epoch_ms: Some(1),
                upload_bps: 0.0,
                download_bps: 10.0,
            },
            TrafficSample {
                sampled_at_epoch_ms: Some(2),
                upload_bps: 10.0,
                download_bps: 20.0,
            },
        ];
        snapshot.traffic_history = history;
        let mut nav = NavigationCapabilitySnapshot::resolve(
            SURFACE,
            NavigationFeatureState::default(),
            "overview",
        );
        nav.tool_entries = vec![NavigationEntry::new("traffic", &[])];
        snapshot.navigation_capability = PageData::ready(nav);
        let (calls, received) = channel();
        let owner = Arc::new(Owner {
            snapshot: Mutex::new(snapshot),
            calls,
        });
        queue_host(owner.clone());
        let mut config = EngineConfig::new(Root::of::<App>());
        config.environment.os = Os::Linux;
        config.environment.idiom = Idiom::Desktop;
        config.viewport = size(px(1100.), px(740.));
        let mut app = Headless::start(config).unwrap();
        app.wait_for("id:shell-side-settings").unwrap();
        app.press("id:shell-side-settings").unwrap();
        app.wait_for("id:settings-link-cmd_nav_tools").unwrap();
        app.press("id:settings-link-cmd_nav_tools").unwrap();
        app.wait_for("id:tools-link-nav_traffic").unwrap();
        app.press("id:tools-link-nav_traffic").unwrap();
        app.wait_for("id:traffic-waveform").unwrap();
        Self {
            app,
            owner,
            calls: received,
            _mount: lock,
        }
    }

    fn update(&self, change: impl FnOnce(&mut SurfaceSnapshot)) {
        let mut s = self.owner.snapshot.lock().unwrap();
        change(&mut s);
        s.revision += 1;
    }

    fn expect_clear(&self) -> Call {
        let command = self.calls.recv_timeout(WAIT).expect("typed clear command");
        assert_eq!(
            command.scope,
            self.owner.snapshot.lock().unwrap().core.scope()
        );
        assert_eq!(command.intent, CommandIntent::ClearTrafficHistory);
        command
    }

    fn quiet(&self) {
        if let Ok(unexpected) = self.calls.recv_timeout(NONE) {
            panic!(
                "unexpected command {:?} for {:?}",
                unexpected.intent, unexpected.scope
            );
        }
    }

    fn arm(&mut self) {
        self.app.press(CLEAR).unwrap();
        self.app.wait_for(CONFIRM).unwrap();
    }
}

fn history(label: &str, upload: u64) -> TrafficHistorySnapshot {
    TrafficHistorySnapshot {
        today_has_data: true,
        week_has_data: true,
        today_upload_bytes: upload,
        week_upload_bytes: upload,
        today_bars: vec![TrafficBarSnapshot {
            label: label.into(),
            upload_bytes: upload,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn empty_hours() -> TrafficHistorySnapshot {
    TrafficHistorySnapshot {
        today_bars: (0..24)
            .map(|hour| TrafficBarSnapshot {
                label: format!("{hour:02}:00"),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn old_review_cannot_clear_a_new_activation_with_history() {
    let mut f = Fixture::new(history("Cedar original hourly sample", 1024));
    f.app.wait_for("Cedar original hourly sample").unwrap();
    f.arm();
    f.update(|s| {
        // Same engine, instance and generation; a new session token.
        s.core.session_token = Some(SessionToken::new(2));
        s.traffic_history = history("Birch replacement hourly sample", 2048);
    });
    f.app.wait_for("Birch replacement hourly sample").unwrap();
    let _ = f.app.press(CONFIRM);
    f.quiet();
    f.app.wait_for(CLEAR).unwrap();
    f.arm();
    f.app.press(CONFIRM).unwrap();
    f.expect_clear();
}

#[test]
fn observed_empty_then_repopulation_retires_review_even_with_the_same_scope() {
    let mut f = Fixture::new(history("Cedar original hourly sample", 1024));
    f.app.wait_for("Cedar original hourly sample").unwrap();
    f.arm();
    f.update(|s| s.traffic_history = empty_hours());
    f.app.wait_for("text:暂无流量分析统计").unwrap();
    f.app.wait_for_gone(CONFIRM, WAIT).unwrap();
    f.update(|s| s.traffic_history = history("Birch newly recorded sample", 4096));
    f.app.wait_for("Birch newly recorded sample").unwrap();
    let _ = f.app.press(CONFIRM);
    f.quiet();
    f.app.wait_for(CLEAR).unwrap();
}

#[test]
fn ordinary_publications_at_the_same_scope_do_not_eat_the_review() {
    let mut f = Fixture::new(history("Cedar original hourly sample", 1024));
    f.arm();
    f.update(|s| s.traffic_history = history("Cedar new measurement", 2048));
    f.app.wait_for("Cedar new measurement").unwrap();
    f.app.wait_for(CONFIRM).unwrap();
    f.app.press(CONFIRM).unwrap();
    f.expect_clear();
}
