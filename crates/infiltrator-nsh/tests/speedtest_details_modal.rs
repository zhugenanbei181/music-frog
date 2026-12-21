//! test-intent: behavior
//! Drive the mounted NSH Runtime speedtest details and history modals against
//! a synthetic owner: both consume owner-published shared projections, close
//! locally, and never submit a business write.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::speedtest::SpeedtestSnapshot;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{Size, px};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(5);

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<CommandIntent>>,
}

impl Owner {
    fn publish(&self, edit: impl FnOnce(&mut SurfaceSnapshot)) {
        let mut snapshot = self.snapshot.lock().unwrap();
        edit(&mut snapshot);
        snapshot.revision += 1;
    }
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push(intent);
        Err(PortError::Rejected(Failure::unsupported(
            "the synthetic runtime owner is read-only",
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

fn owner(speedtest: SpeedtestSnapshot) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic runtime speedtest owner"),
    );
    snapshot.failure = None;
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.core.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("runtime-speedtest-fixture").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 7;
    snapshot.speedtest = speedtest;
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
    })
}

fn mount(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = Size {
        width: px(1180.),
        height: px(1320.),
    };
    Headless::start(config).unwrap()
}

fn forms(screen: &nsh_testing::Screen, needle: &str) -> bool {
    screen.texts().iter().any(|text| text.contains(needle))
}

fn wait_text(app: &mut Headless, description: &str, needle: &str) {
    app.wait_until(description, WAIT, |screen| forms(screen, needle))
        .unwrap();
}

fn open_runtime(app: &mut Headless) {
    app.wait_for("id:workspace-open-runtime").unwrap();
    app.press("id:workspace-open-runtime").unwrap();
    app.wait_for("id:runtime-check").unwrap();
    app.wait_for("id:runtime-speedtest-details-open").unwrap();
    app.wait_for("id:runtime-speedtest-history-open").unwrap();
}

#[test]
fn mounted_speedtest_details_modal_shows_owner_rows_and_closes_without_a_write() {
    let owner = owner(SpeedtestSnapshot::demo_fixture());
    let mut app = mount(owner.clone());
    open_runtime(&mut app);

    app.press("id:runtime-speedtest-details-open").unwrap();
    app.wait_for("id:runtime-speedtest-details").unwrap();
    wait_text(&mut app, "details title", "Multi-round Probe Details");
    wait_text(&mut app, "owner result row", "香港 01");
    wait_text(&mut app, "owner result detail", "Delay");

    app.press("id:runtime-speedtest-dialog-close").unwrap();
    app.wait_for_gone("id:runtime-speedtest-details", WAIT)
        .unwrap();
    assert!(
        owner.submitted.lock().unwrap().is_empty(),
        "opening and closing the details modal never writes to the owner"
    );
}

#[test]
fn mounted_speedtest_details_modal_reports_owner_unavailable_and_follows_refresh() {
    let owner = owner(SpeedtestSnapshot::unavailable(Failure::unsupported(
        "fixture probe source unavailable",
    )));
    let mut app = mount(owner.clone());
    open_runtime(&mut app);

    app.press("id:runtime-speedtest-details-open").unwrap();
    app.wait_for("id:runtime-speedtest-details").unwrap();
    wait_text(&mut app, "unavailable phase", "Probe unavailable");
    wait_text(
        &mut app,
        "owner unavailable reason",
        "fixture probe source unavailable",
    );

    owner.publish(|snapshot| {
        snapshot.speedtest = SpeedtestSnapshot::demo_fixture();
    });
    wait_text(&mut app, "refreshed owner result", "香港 01");

    app.press("id:runtime-speedtest-dialog-close").unwrap();
    app.wait_for_gone("id:runtime-speedtest-details", WAIT)
        .unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_speedtest_history_modal_lists_owner_runs_and_closes_without_a_write() {
    let owner = owner(SpeedtestSnapshot::demo_fixture());
    let mut app = mount(owner.clone());
    open_runtime(&mut app);

    app.press("id:runtime-speedtest-history-open").unwrap();
    app.wait_for("id:runtime-speedtest-history").unwrap();
    wait_text(&mut app, "history title", "Probe History");
    wait_text(&mut app, "history scope", "All outbounds");
    wait_text(&mut app, "owner run latency", "50.5 ms");
    wait_text(&mut app, "owner run jitter", "1.5 ms");

    app.press("id:runtime-speedtest-dialog-close").unwrap();
    app.wait_for_gone("id:runtime-speedtest-history", WAIT)
        .unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_speedtest_history_modal_shows_the_owner_empty_state() {
    let mut speedtest = SpeedtestSnapshot::demo_fixture();
    speedtest.recent_history.clear();
    let owner = owner(speedtest);
    let mut app = mount(owner.clone());
    open_runtime(&mut app);

    app.press("id:runtime-speedtest-history-open").unwrap();
    app.wait_for("id:runtime-speedtest-history").unwrap();
    wait_text(&mut app, "empty history copy", "No history yet");

    app.press("id:runtime-speedtest-dialog-close").unwrap();
    app.wait_for_gone("id:runtime-speedtest-history", WAIT)
        .unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());
}
