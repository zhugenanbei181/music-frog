//! test-intent: behavior
//! Exercise the shipped Settings → DNS pointer path with a synthetic owner
//! only. The fixture records and refuses writes; it opens no network, profile,
//! VPN, or resolver and executes none of the page's diagnostic actions.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::dns::{DnsCoreSwitches, DnsEnhancedMode, DnsSettingsPatch};
use infiltrator_contract::dns_query::DnsQuerySnapshot;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{DnsPageSnapshot, SurfaceSnapshot};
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
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

const VIEWPORT: Size<Points> = size(px(1180.0), px(780.0));
const WAIT: Duration = Duration::from_secs(5);
const SETTINGS: &str = "id:shell-side-settings";
const DNS_LINK: &str = "id:settings-link-cmd_nav_dns";
const DNS_PAGE: &str = "id:dns-viewport";
const FAKE_IP: &str = "role:button[虚拟 IP (Fake-IP)]";
const REDIR_HOST: &str = "role:button[真实 IP (Redir-Host)]";
const READ_STATUS: &str = "id:dns-settings-observation";
const READ_RETRY: &str = "id:dns-settings-observation >> id:workspace-read-retry";
const APPLY_RESOLVERS: &str = "id:dns-resolvers-apply";
const QUERY: &str = "id:dns-query-open";
const STUN: &str = "role:button[STUN 出网探测]";
const ENABLE_VALUE: &str = "enable（启用 DNS 服务）";
static MOUNT: Mutex<()> = Mutex::new(());

type Submission = (Option<CoreScope>, CommandIntent);

struct FixtureOwner {
    snapshot: Mutex<SurfaceSnapshot>,
    reads: AtomicUsize,
    submitted: Sender<Submission>,
}

impl FixtureOwner {
    fn publish_dns(&self, readback: PageData<DnsPageSnapshot>) {
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.pages.dns = readback;
        snapshot.revision += 1;
    }
}

#[async_trait]
impl NshHost for FixtureOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("NSH must submit the rendered scope, not unscoped {intent:?}");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.send((scope, intent)).unwrap();
        Err(PortError::Rejected(Failure::unsupported(
            "synthetic owner refuses DNS configuration changes",
        )))
    }
}

fn empty_readback() -> SurfaceSnapshot {
    let mut snapshot =
        SurfaceSnapshot::unavailable(SURFACE, HostKind::Desktop, Failure::unsupported("fixture"));
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("dns-settings-observation").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 24;
    snapshot.core.failure = None;
    snapshot.dns_query = DnsQuerySnapshot::default();
    // build_dns_page emits this legitimate Empty shape when the profile-backed
    // config was not read and the runtime has Unreported nameserver metadata.
    snapshot.pages.dns = PageData::empty(DnsPageSnapshot {
        enhanced_mode: DnsEnhancedMode::Unmapped,
        ..DnsPageSnapshot::default()
    });
    assert!(snapshot.dns_hosts.data.is_none());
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

struct Fixture {
    app: Headless,
    owner: Arc<FixtureOwner>,
    calls: Receiver<Submission>,
    scope: CoreScope,
    _lane: MutexGuard<'static, ()>,
}

impl Fixture {
    fn mount(snapshot: SurfaceSnapshot, manual_clock: bool) -> Self {
        let lane = MOUNT.lock().unwrap_or_else(|error| error.into_inner());
        let scope = snapshot.core.scope().unwrap();
        let (submitted, calls) = channel();
        let owner = Arc::new(FixtureOwner {
            snapshot: Mutex::new(snapshot),
            reads: AtomicUsize::new(0),
            submitted,
        });
        queue_host(owner.clone());
        let mut config = EngineConfig::new(Root::of::<App>());
        config.environment.os = Os::Linux;
        config.environment.idiom = Idiom::Desktop;
        config.viewport = VIEWPORT;
        if manual_clock {
            config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
        }
        let mut app = Headless::start(config).unwrap();
        app.wait_for(SETTINGS).unwrap();
        app.press(SETTINGS).unwrap();
        app.wait_for(DNS_LINK).unwrap();
        app.press(DNS_LINK).unwrap();
        app.wait_for(DNS_PAGE).unwrap();
        app.wait_until("actual Linux desktop root is 1180×780", WAIT, |screen| {
            window_size(screen) == Some(VIEWPORT)
        })
        .unwrap_or_else(|error| panic!("{error}; actual root: {:?}", window_size(app.screen())));
        Self {
            app,
            owner,
            calls,
            scope,
            _lane: lane,
        }
    }

    fn exact_fake_ip(&self, (scope, intent): &Submission) {
        assert_eq!(scope.as_ref(), Some(&self.scope));
        assert_eq!(
            *intent,
            CommandIntent::ApplyDnsSettings {
                patch: DnsSettingsPatch {
                    enhanced_mode: Some(DnsEnhancedMode::FakeIp),
                    ..DnsSettingsPatch::default()
                },
            }
        );
    }

    fn no_writes(&self) {
        assert_eq!(
            self.calls.recv_timeout(Duration::from_millis(250)),
            Err(RecvTimeoutError::Timeout),
            "an unavailable settings gesture or read-only retry wrote to the owner"
        );
    }
}

#[test]
fn empty_runtime_dns_observation_does_not_authorize_a_fake_ip_write() {
    let mut f = Fixture::mount(empty_readback(), false);
    let fake_ip_was_enabled =
        f.app.screen().matches(FAKE_IP).unwrap() && f.app.screen().enabled(FAKE_IP).unwrap();
    let press = f.app.press(FAKE_IP);
    match f.calls.recv_timeout(Duration::from_secs(1)) {
        Ok(submission) => {
            f.exact_fake_ip(&submission);
            let (_, intent) = submission;
            panic!(
                "Empty DNS readback submitted {intent:?} through the real Fake-IP button: {press:?}"
            );
        }
        Err(RecvTimeoutError::Timeout) => {}
        Err(error) => panic!("synthetic owner unexpectedly went away: {error}"),
    }
    assert!(
        !fake_ip_was_enabled && press.is_err(),
        "an Empty DNS readback still offers Fake-IP as a writable setting"
    );
    f.app.wait_for("暂无已观测的设置。").unwrap();
    assert!(!f.app.screen().matches(ENABLE_VALUE).unwrap());
    assert!(!f.app.screen().matches(APPLY_RESOLVERS).unwrap());
    assert!(f.app.screen().enabled(QUERY).unwrap());
    assert!(f.app.screen().enabled(STUN).unwrap());
}

fn authoritative_readback() -> PageData<DnsPageSnapshot> {
    PageData::ready(DnsPageSnapshot {
        enhanced_mode: DnsEnhancedMode::RedirHost,
        switches: DnsCoreSwitches {
            enable: true,
            ..DnsCoreSwitches::default()
        },
        ..DnsPageSnapshot::default()
    })
}

#[test]
fn ready_dns_can_submit_but_a_failed_read_retires_its_controls_until_read_retry() {
    let mut snapshot = empty_readback();
    snapshot.pages.dns = authoritative_readback();
    let mut f = Fixture::mount(snapshot, true);
    f.app.wait_for(FAKE_IP).unwrap();
    assert!(f.app.screen().selected(REDIR_HOST).unwrap());
    f.app.press(FAKE_IP).unwrap();
    f.exact_fake_ip(&f.calls.recv_timeout(WAIT).unwrap());
    f.app
        .wait_for("synthetic owner refuses DNS configuration changes")
        .unwrap();
    assert!(f.app.screen().selected(REDIR_HOST).unwrap());

    f.owner.publish_dns(PageData::failed(Failure::new(
        ErrorCode::NotReady,
        "fixture DNS configuration read failed",
        true,
    )));
    f.app
        .wait_for("无法读取DNS 配置：fixture DNS configuration read failed")
        .unwrap();
    f.app.wait_for_gone(FAKE_IP, WAIT).unwrap();
    assert!(f.app.press(FAKE_IP).is_err());
    assert!(!f.app.screen().matches(APPLY_RESOLVERS).unwrap());
    assert!(f.app.screen().enabled(QUERY).unwrap());
    f.no_writes();

    // Pause the clock: reading the next synthetic snapshot proves it was
    // this real Retry gesture and not the automatic owner poll.
    f.app.wait_for(READ_RETRY).unwrap();
    f.app.pause_clock().unwrap();
    let previous = f.owner.reads.load(Ordering::SeqCst);
    f.owner.publish_dns(authoritative_readback());
    f.app.press(READ_RETRY).unwrap();
    f.app.wait_for(FAKE_IP).unwrap();
    f.app.wait_for_gone(READ_STATUS, WAIT).unwrap();
    assert_eq!(f.owner.reads.load(Ordering::SeqCst), previous + 1);
    f.no_writes();
}
