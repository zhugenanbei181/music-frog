//! test-intent: behavior
//! Drive the mounted NSH Overview live-traffic readout against a synthetic
//! owner: the owner's folded shell observation reaches the page copy without
//! inventing zeros or translating stale, failure or locale facts.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::shell_readout::{ShellObservation, ShellReadoutSnapshot};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_core::time::Clock;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(5);
const LIVE: &str = "id:overview-live-traffic";
const GENERATION: u64 = 12;
const SESSION: u128 = 33;

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
}

impl Owner {
    fn observe(&self, edit: impl FnOnce(&mut SurfaceSnapshot)) {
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

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the telemetry readout must not submit a command");
    }
}

fn folded(
    upload: ShellObservation<f64>,
    download: ShellObservation<f64>,
    connections: ShellObservation<usize>,
    failure: Option<Failure>,
) -> ShellReadoutSnapshot {
    ShellReadoutSnapshot {
        generation: GENERATION,
        session_token: Some(SessionToken::new(SESSION)),
        connections,
        upload_bps: upload,
        download_bps: download,
        rate_failure: failure,
        ..Default::default()
    }
}

fn fixture(language: LanguagePreference, readout: ShellReadoutSnapshot) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic telemetry owner"),
    );
    snapshot.failure = None;
    snapshot.language_settings.preference = Some(language);
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("runtime-telemetry-fixture").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = GENERATION;
    snapshot.core.session_token = Some(SessionToken::new(SESSION));
    snapshot.core.failure = None;
    snapshot.revision = 4;
    snapshot.shell_readout = readout;
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
    })
}

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = size(px(1100.0), px(900.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_until("the owner snapshot is published", WAIT, |screen| {
        screen
            .accessibility_state("id:overview-card-down-traffic")
            .is_ok_and(|state| !state.disabled)
    })
    .unwrap();
    app.wait_for(LIVE).unwrap();
    app
}

fn live_text(app: &Headless) -> String {
    app.screen()
        .accessibility(Some(LIVE))
        .unwrap()
        .expect("the mounted live-traffic readout is accessible")
        .name
}

fn wait_live(app: &mut Headless, expected: &str) {
    app.wait_until(
        &format!("the live-traffic readout shows {expected:?}"),
        WAIT,
        |screen: &Screen| {
            screen
                .accessibility(Some(LIVE))
                .ok()
                .flatten()
                .is_some_and(|node| node.name.contains(expected))
        },
    )
    .unwrap_or_else(|error| panic!("{error}; live text: {:?}", live_text(app)));
}

/// One traffic series' own live rate, read from the card that owns it.
fn wait_rate(app: &mut Headless, id: &str, expected: &str) {
    app.wait_until(
        &format!("the {id} rate shows {expected:?}"),
        WAIT,
        |screen: &Screen| {
            screen
                .accessibility(Some(id))
                .ok()
                .flatten()
                .is_some_and(|node| node.name.contains(expected))
        },
    )
    .unwrap_or_else(|error| panic!("{error}; live text: {:?}", live_text(app)));
}

const UP_RATE: &str = "id:overview-traffic-up-rate";
const DOWN_RATE: &str = "id:overview-traffic-down-rate";

#[test]
fn mounted_live_traffic_keeps_unknown_distinct_from_a_measured_zero() {
    let owner = fixture(
        LanguagePreference::SimplifiedChinese,
        folded(
            ShellObservation::Unobserved,
            ShellObservation::Unobserved,
            ShellObservation::Unobserved,
            None,
        ),
    );
    let mut app = start(owner.clone());
    wait_live(&mut app, "连接数 —");
    wait_rate(&mut app, UP_RATE, "—");
    wait_rate(&mut app, DOWN_RATE, "—");
    let unknown = live_text(&app);
    assert!(!unknown.contains('0'), "{unknown}");

    owner.observe(|snapshot| {
        snapshot.shell_readout = folded(
            ShellObservation::Current(0.0),
            ShellObservation::Current(0.0),
            ShellObservation::Current(0),
            None,
        );
    });
    app.run_for(Duration::from_millis(1200)).unwrap();
    wait_live(&mut app, "连接数 0");
    wait_rate(&mut app, UP_RATE, "0 B/s");
    wait_rate(&mut app, DOWN_RATE, "0 B/s");
}

#[test]
fn mounted_live_traffic_refreshes_to_the_owner_published_rates() {
    let owner = fixture(
        LanguagePreference::SimplifiedChinese,
        folded(
            ShellObservation::Current(1024.0),
            ShellObservation::Current(2048.0),
            ShellObservation::Current(2),
            None,
        ),
    );
    let mut app = start(owner.clone());
    wait_live(&mut app, "连接数 2");
    wait_rate(&mut app, UP_RATE, "1.00 KB/s");
    wait_rate(&mut app, DOWN_RATE, "2.00 KB/s");

    owner.observe(|snapshot| {
        snapshot.shell_readout = folded(
            ShellObservation::Current(3_145_728.0),
            ShellObservation::Current(512.0),
            ShellObservation::Current(7),
            None,
        );
    });
    app.run_for(Duration::from_millis(1200)).unwrap();
    wait_live(&mut app, "连接数 7");
    wait_rate(&mut app, UP_RATE, "3.00 MB/s");
    wait_rate(&mut app, DOWN_RATE, "512 B/s");
    assert!(!live_text(&app).contains("1.00 KB/s"));
}

#[test]
fn mounted_live_traffic_keeps_stale_values_with_the_rate_failure() {
    let owner = fixture(
        LanguagePreference::SimplifiedChinese,
        folded(
            ShellObservation::Stale(1024.0),
            ShellObservation::Stale(2048.0),
            ShellObservation::Stale(3),
            Some(Failure::new(
                ErrorCode::Network,
                "fixture rate socket closed",
                true,
            )),
        ),
    );
    let mut app = start(owner.clone());
    wait_live(&mut app, "连接数 3（已失效）");
    wait_rate(&mut app, UP_RATE, "1.00 KB/s（已失效）");
    wait_rate(&mut app, DOWN_RATE, "2.00 KB/s（已失效）");
    wait_live(&mut app, "速率观测不可用：fixture rate socket closed");
}

#[test]
fn mounted_live_traffic_uses_the_published_language_for_rates_and_failures() {
    let owner = fixture(
        LanguagePreference::English,
        folded(
            ShellObservation::Stale(1024.0),
            ShellObservation::Stale(2048.0),
            ShellObservation::Current(4),
            Some(Failure::new(
                ErrorCode::Network,
                "fixture rate socket closed",
                true,
            )),
        ),
    );
    let mut app = start(owner.clone());
    wait_live(&mut app, "Connections 4");
    wait_rate(&mut app, UP_RATE, "1.00 KB/s (stale)");
    wait_rate(&mut app, DOWN_RATE, "2.00 KB/s (stale)");
    wait_live(
        &mut app,
        "Rate observation unavailable: fixture rate socket closed",
    );

    owner.observe(|snapshot| {
        snapshot.language_settings.preference = Some(LanguagePreference::SimplifiedChinese);
    });
    app.run_for(Duration::from_millis(1200)).unwrap();
    wait_live(&mut app, "连接数 4");
    wait_rate(&mut app, UP_RATE, "1.00 KB/s（已失效）");
    wait_rate(&mut app, DOWN_RATE, "2.00 KB/s（已失效）");
    wait_live(&mut app, "速率观测不可用：fixture rate socket closed");
}
