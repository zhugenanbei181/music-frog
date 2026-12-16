//! Mount the real home page. Only the product owner port is replaced.

use infiltrator_contract::capability::{Availability, CapabilityStatus};
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::public_ip::PublicIpProbeStatus;
use infiltrator_contract::shell_readout::ShellObservation;
use infiltrator_contract::snapshot::CoreSessionObservation;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::traffic_waveform::TrafficSample;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::capability::Capability;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::prelude::{Size, px};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::oneshot;

static SURFACE_MOUNT: Mutex<()> = Mutex::new(());
const WAIT: Duration = Duration::from_secs(4);

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    calls: Sender<Call>,
}

struct Call {
    scope: Option<CoreScope>,
    intent: CommandIntent,
    result: oneshot::Sender<CommandResult>,
}

impl Call {
    fn complete(self) {
        self.result
            .send(CommandResult::Completed {
                request_id: RequestId(1),
            })
            .unwrap();
    }

    fn refuse(self, reason: &str) {
        self.result
            .send(CommandResult::Rejected {
                request_id: RequestId(1),
                failure: Failure::new(ErrorCode::Network, reason, true),
            })
            .unwrap();
    }
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the home page must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let (result, terminal) = oneshot::channel();
        self.calls
            .send(Call {
                scope,
                intent,
                result,
            })
            .map_err(|error| PortError::Failed(error.to_string()))?;
        terminal
            .await
            .map_err(|error| PortError::Failed(error.to_string()))
    }
}

struct Fixture {
    app: Headless,
    owner: Arc<Owner>,
    calls: Receiver<Call>,
    _lane: MutexGuard<'static, ()>,
}

impl Fixture {
    fn new() -> Self {
        let _lane = SURFACE_MOUNT.lock().unwrap_or_else(|err| err.into_inner());
        let mut s = SurfaceSnapshot::unavailable(
            infiltrator_nsh::SURFACE,
            HostKind::Desktop,
            Failure::unsupported("this test owner has only lifecycle and telemetry"),
        );
        s.core.identity = Some(identity("home-pilot"));
        s.core.lifecycle = CoreLifecycle::Stopped;
        s.core.failure = None;
        s.core.generation = 41;
        s.capabilities.entries.push(CapabilityStatus {
            capability: Capability::CoreLifecycle,
            availability: Availability::Supported,
        });
        let (calls, echoed) = channel();
        let owner = Arc::new(Owner {
            snapshot: Mutex::new(s),
            calls,
        });
        queue_host(owner.clone());
        let mut app = Headless::start(EngineConfig::new(Root::of::<infiltrator_nsh::App>()))
            .expect("start NSH home");
        app.set_viewport(Size {
            width: px(1180.0),
            height: px(840.0),
        })
        .unwrap();
        Self {
            app,
            owner,
            calls: echoed,
            _lane,
        }
    }

    fn update(&self, edit: impl FnOnce(&mut SurfaceSnapshot)) {
        let mut s = self.owner.snapshot.lock().unwrap();
        edit(&mut s);
        s.revision += 1;
    }

    fn scope(&self) -> CoreScope {
        self.owner.snapshot.lock().unwrap().core.scope().unwrap()
    }

    fn call(&self, intent: CommandIntent, scope: &CoreScope) -> Call {
        let call = self
            .calls
            .recv_timeout(WAIT)
            .expect("one scoped owner request");
        assert_eq!(call.intent, intent);
        assert_eq!(call.scope.as_ref(), Some(scope));
        call
    }

    fn see_at(&mut self, selector: &str, text: &str) {
        self.app
            .wait_until(&format!("{selector} contains {text}"), WAIT, |screen| {
                screen
                    .accessibility(Some(selector))
                    .ok()
                    .flatten()
                    .is_some_and(|node| node.name.contains(text))
            })
            .unwrap();
    }

    fn absent(&mut self, selector: &str) {
        self.app.wait_for_gone(selector, WAIT).unwrap();
    }
}

fn identity(instance: &str) -> CoreIdentity {
    CoreIdentity::new(
        EngineId::new("concord").unwrap(),
        CoreInstanceId::new(instance).unwrap(),
        None,
    )
}

#[test]
fn overview_lifecycle_waits_for_owner_readback_and_retries_a_visible_stop_error() {
    const CONTROL: &str = "id:overview-lifecycle";
    const FEEDBACK: &str = "id:overview-control-feedback";
    let mut f = Fixture::new();
    f.see_at(CONTROL, "启动内核");
    let original = f.scope();
    f.app.press(CONTROL).unwrap();
    let start = f.call(CommandIntent::StartCore, &original);
    f.see_at(FEEDBACK, "正在向共享宿主提交请求");
    assert!(f.app.press(CONTROL).is_err());
    start.complete();

    // The terminal arrives before the owner publishes the new activation.
    // Neither a second Start nor a fabricated Stop is allowed in the gap.
    f.see_at(FEEDBACK, "请求已受理，等待宿主状态回读");
    assert!(f.app.press(CONTROL).is_err());
    f.app.press("id:overview-control-refresh").unwrap();
    assert!(
        f.calls.try_recv().is_err(),
        "refresh is a read, not an owner command"
    );

    f.update(|s| {
        s.core.lifecycle = CoreLifecycle::Running;
        s.core.revision += 1;
        s.core.generation += 1;
        s.core.session_token = Some(SessionToken::new(17));
    });
    f.absent(FEEDBACK);
    f.see_at(CONTROL, "停止内核");
    let running = f.scope();
    f.app.press(CONTROL).unwrap();
    f.call(CommandIntent::StopCore, &running)
        .refuse("owner could not stop the proxy");
    f.see_at(FEEDBACK, "owner could not stop the proxy");
    f.see_at(CONTROL, "重试");
    f.app.press(CONTROL).unwrap();
    let retry = f.call(CommandIntent::StopCore, &running);
    f.update(|s| {
        s.core.lifecycle = CoreLifecycle::Stopped;
        s.core.revision += 1;
        s.core.session_token = None;
    });
    retry.complete();
    f.absent(FEEDBACK);
    f.see_at(CONTROL, "启动内核");
    assert!(f.calls.try_recv().is_err());
}

#[test]
fn overview_shows_measured_hero_and_traffic_and_never_reuses_an_old_waveform() {
    let mut f = Fixture::new();
    f.see_at("id:overview-hero-egress", "—");
    f.see_at("id:overview-hero-uptime", "—");
    f.see_at("id:overview-traffic-up-meta", "峰值 — · 累计 —");
    f.absent("id:overview-wave-up");
    f.absent("id:overview-wave-down");

    f.update(|s| {
        s.core.lifecycle = CoreLifecycle::Running;
        s.core.sampled_at_epoch_ms = Some(150);
        s.core.session = CoreSessionObservation::Active {
            started_at_epoch_ms: 1,
            elapsed_ms: 62_000,
        };
        s.core.upload_bps = 2_000.0;
        s.core.download_bps = 4_000.0;
        s.core.active_connections = 3;
        s.shell_readout.generation = s.core.generation;
        s.shell_readout.upload_bps = ShellObservation::Current(2_000.0);
        s.shell_readout.download_bps = ShellObservation::Current(4_000.0);
        s.shell_readout.connections = ShellObservation::Current(3);
        s.public_ip.generation = s.core.generation;
        s.public_ip.status = PublicIpProbeStatus::Ready;
        s.public_ip.ip = Some("203.0.113.9".into());
        s.public_ip.country_code = Some("CN".into());
        s.public_ip.isp = Some("Fixture Transit".into());
        s.public_ip.checked_at_epoch_ms = Some(150);
        s.traffic_waveform.generation = s.core.generation;
        s.traffic_waveform.samples = vec![
            TrafficSample {
                sampled_at_epoch_ms: Some(100),
                upload_bps: 200.0,
                download_bps: 2_000.0,
            },
            TrafficSample {
                sampled_at_epoch_ms: Some(150),
                upload_bps: 2_000.0,
                download_bps: 4_000.0,
            },
        ];
        s.traffic_history.today_has_data = true;
        s.traffic_history.today_upload_bytes = 4_096;
        s.traffic_history.today_download_bytes = 8_192;
    });
    f.see_at("id:overview-hero-egress", "203.0.113.9 · CN");
    f.see_at("id:overview-hero-uptime", "00:01:02");
    f.see_at("id:overview-hero-organization", "Fixture Transit");
    f.see_at("id:overview-live-traffic", "连接数 3");
    f.see_at(
        "id:overview-traffic-up-meta",
        "峰值 2.0 KB/s · 累计 4.00 KB",
    );
    f.see_at(
        "id:overview-traffic-down-meta",
        "峰值 4.0 KB/s · 累计 8.00 KB",
    );
    f.app.wait_for("id:overview-wave-up").unwrap();
    f.app.wait_for("id:overview-wave-down").unwrap();
    f.app
        .set_viewport(Size {
            width: px(390.0),
            height: px(820.0),
        })
        .unwrap();

    // A warmed traffic history still belongs to today, but the rate
    // samples no longer belong to the new Core session.
    f.update(|s| {
        s.core.generation += 1;
        s.core.session = CoreSessionObservation::Inactive;
        s.core.sampled_at_epoch_ms = None;
        s.public_ip = Default::default();
    });
    f.absent("id:overview-wave-up");
    f.absent("id:overview-wave-down");
    f.see_at("id:overview-traffic-up-meta", "峰值 — · 累计 4.00 KB");
    f.see_at("id:overview-hero-egress", "—");
    f.see_at("id:overview-hero-uptime", "—");
    f.see_at("id:overview-live-traffic", "上传 — · 下载 — · 连接数 —");
    assert!(
        f.calls.try_recv().is_err(),
        "dashboard telemetry never dispatches a command"
    );
}
