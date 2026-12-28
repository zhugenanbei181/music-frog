//! test-intent: behavior
//! Exercise the shipped Settings → DNS pointer path with a synthetic owner
//! only. The fixture records and refuses writes; it opens no network, profile,
//! VPN, or resolver and executes none of the page's diagnostic actions.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::dns::{DnsCoreSwitches, DnsEnhancedMode, DnsSettingsPatch};
use infiltrator_contract::dns_hosts::DnsHostsProfile;
use infiltrator_contract::dns_query::DnsQuerySnapshot;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{DnsPageSnapshot, DnsServerSnapshot, SurfaceSnapshot};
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

#[test]
fn resolver_draft_survives_a_failed_read_from_the_same_core_and_profile() {
    const RESOLVER: &str = "id:dns_field_nameserver";
    const COMMITTED: &str = "192.0.2.53";
    const DRAFT: &str = "198.51.100.53";
    const PROFILE: &str = "fixture-dns-profile";

    let mut ready = authoritative_readback();
    ready
        .data
        .as_mut()
        .unwrap()
        .servers
        .push(DnsServerSnapshot {
            address: COMMITTED.into(),
            protocol: "udp".into(),
            latency_ms: None,
            is_fallback: false,
            tags: Vec::new(),
        });
    let mut snapshot = empty_readback();
    snapshot.pages.dns = ready.clone();
    snapshot.dns_hosts = PageData::ready(DnsHostsProfile {
        profile: PROFILE.into(),
        entries: Vec::new(),
        legacy_entries: Vec::new(),
    });

    let mut f = Fixture::mount(snapshot, true);
    f.app
        .wait_until("committed nameserver observed", WAIT, |screen| {
            screen.input_text(RESOLVER) == Ok(Some(COMMITTED))
        })
        .unwrap();
    // Real input's key/edit events, not a draft signal set by the test.
    f.app.clear(RESOLVER).unwrap();
    f.app.type_text(RESOLVER, DRAFT).unwrap();
    f.app
        .wait_until("unapplied nameserver typed into the form", WAIT, |screen| {
            screen.input_text(RESOLVER) == Ok(Some(DRAFT))
        })
        .unwrap();
    f.no_writes();

    f.owner.publish_dns(PageData::failed(Failure::new(
        ErrorCode::NotReady,
        "fixture resolver read interrupted",
        true,
    )));
    f.app
        .wait_for("无法读取DNS 配置：fixture resolver read interrupted")
        .unwrap();
    f.app.wait_for_gone(RESOLVER, WAIT).unwrap();
    assert!(!f.app.screen().matches(APPLY_RESOLVERS).unwrap());

    f.app.wait_for(READ_RETRY).unwrap();
    f.app.pause_clock().unwrap();
    let before = f.owner.reads.load(Ordering::SeqCst);
    f.owner.publish_dns(ready.clone());
    {
        let published = f.owner.snapshot.lock().unwrap();
        assert_eq!(published.core.scope().as_ref(), Some(&f.scope));
        assert_eq!(published.dns_hosts.data.as_ref().unwrap().profile, PROFILE);
        assert_eq!(published.pages.dns, ready);
    }
    f.app.press(READ_RETRY).unwrap();
    f.app.wait_for_gone(READ_STATUS, WAIT).unwrap();
    f.app
        .wait_until(
            "nameserver field reseeded after the same readback",
            WAIT,
            |screen| {
                screen
                    .input_text(RESOLVER)
                    .is_ok_and(|value| value.is_some_and(|text| !text.is_empty()))
            },
        )
        .unwrap();
    assert_eq!(f.owner.reads.load(Ordering::SeqCst), before + 1);
    f.no_writes();
    assert_eq!(
        f.app.screen().input_text(RESOLVER).unwrap(),
        Some(DRAFT),
        "same Core, profile, and committed readback must preserve the user's unapplied resolver draft"
    );
}

const RESOLVER_FIELD: &str = "id:dns_field_nameserver";
const LIVE_RESOLVER: &str = "192.0.2.53";
const UNSAVED_RESOLVER: &str = "198.51.100.53";
const PROFILE_A: &str = "fixture-profile-a";
const PROFILE_B: &str = "fixture-profile-b";
const SESSION_A: SessionToken = SessionToken::new(71);
const SESSION_B: SessionToken = SessionToken::new(72);

fn resolver_snapshot_with_sources(known_profile: bool) -> SurfaceSnapshot {
    let mut snapshot = empty_readback();
    snapshot.core.session_token = Some(SESSION_A);
    let mut ready = authoritative_readback();
    ready
        .data
        .as_mut()
        .unwrap()
        .servers
        .push(DnsServerSnapshot {
            address: LIVE_RESOLVER.into(),
            protocol: "udp".into(),
            latency_ms: None,
            is_fallback: false,
            tags: Vec::new(),
        });
    snapshot.pages.dns = ready;
    if known_profile {
        snapshot.dns_hosts = PageData::ready(DnsHostsProfile {
            profile: PROFILE_A.into(),
            entries: Vec::new(),
            legacy_entries: Vec::new(),
        });
    }
    snapshot
}

fn type_resolver_draft(f: &mut Fixture) {
    f.app
        .wait_until("original resolver published", WAIT, |screen| {
            screen.input_text(RESOLVER_FIELD) == Ok(Some(LIVE_RESOLVER))
        })
        .unwrap();
    f.app.clear(RESOLVER_FIELD).unwrap();
    f.app.type_text(RESOLVER_FIELD, UNSAVED_RESOLVER).unwrap();
    f.app
        .wait_until("real resolver input changed", WAIT, |screen| {
            screen.input_text(RESOLVER_FIELD) == Ok(Some(UNSAVED_RESOLVER))
        })
        .unwrap();
    assert!(f.app.screen().enabled(APPLY_RESOLVERS).unwrap());
}

fn observe_read_only(f: &mut Fixture, message: &str) {
    f.app
        .wait_for(&format!("{READ_STATUS} >> text:{message}"))
        .unwrap();
    f.app.wait_for_gone(RESOLVER_FIELD, WAIT).unwrap();
    assert!(!f.app.screen().matches(APPLY_RESOLVERS).unwrap());
    assert!(f.app.screen().enabled(QUERY).unwrap());
}

fn interrupted(reason: &str) -> PageData<DnsPageSnapshot> {
    PageData::failed(Failure::new(ErrorCode::NotReady, reason, true))
}

fn retry_and_check_new_clean_form(f: &mut Fixture) {
    f.app.press(READ_RETRY).unwrap();
    f.app.wait_for_gone(READ_STATUS, WAIT).unwrap();
    f.app
        .wait_until(
            "recovered resolver field now shows its owner baseline",
            WAIT,
            |screen| {
                screen
                    .input_text(RESOLVER_FIELD)
                    .is_ok_and(|value| value.is_some_and(|text| !text.is_empty()))
            },
        )
        .unwrap();
    assert_eq!(
        f.app.screen().input_text(RESOLVER_FIELD).unwrap(),
        Some(LIVE_RESOLVER),
        "an unrelated or unverified source inherited the previous draft"
    );
    assert!(!f.app.screen().enabled(APPLY_RESOLVERS).unwrap());
    f.no_writes();
}

#[derive(Clone, Copy)]
enum Replacement {
    Session,
    Profile,
}

fn check_replaced_resolver_source(replacement: Replacement) {
    let snapshot = resolver_snapshot_with_sources(true);
    let ready = snapshot.pages.dns.clone();
    let mut f = Fixture::mount(snapshot, true);
    type_resolver_draft(&mut f);

    f.owner.publish_dns(PageData::loading());
    observe_read_only(&mut f, "正在加载控件…");
    f.owner.publish_dns(empty_readback().pages.dns);
    observe_read_only(&mut f, "暂无已观测的设置。");
    f.owner.publish_dns(interrupted(
        "fixture resolver unavailable before replacement",
    ));
    observe_read_only(
        &mut f,
        "无法读取DNS 配置：fixture resolver unavailable before replacement",
    );

    f.app.pause_clock().unwrap();
    {
        let mut next = f.owner.snapshot.lock().unwrap();
        match replacement {
            Replacement::Session => {
                next.core.session_token = Some(SESSION_B);
                let new_scope = next.core.scope().unwrap();
                assert_eq!(new_scope.identity, f.scope.identity);
                assert_eq!(new_scope.generation, f.scope.generation);
                assert_ne!(new_scope.session_token, f.scope.session_token);
            }
            Replacement::Profile => {
                next.dns_hosts.data.as_mut().unwrap().profile = PROFILE_B.into();
                assert_eq!(next.core.scope().as_ref(), Some(&f.scope));
            }
        }
        next.pages.dns = ready;
        next.revision += 1;
    }
    retry_and_check_new_clean_form(&mut f);
}

#[test]
fn a_different_core_session_does_not_inherit_the_resolver_draft() {
    check_replaced_resolver_source(Replacement::Session);
}

#[test]
fn a_different_profile_does_not_inherit_the_resolver_draft() {
    check_replaced_resolver_source(Replacement::Profile);
}

#[test]
fn a_known_source_replacement_during_failure_retires_the_hidden_draft() {
    let snapshot = resolver_snapshot_with_sources(true);
    let ready = snapshot.pages.dns.clone();
    let mut f = Fixture::mount(snapshot, true);
    type_resolver_draft(&mut f);
    f.owner
        .publish_dns(interrupted("fixture first source lost its readback"));
    observe_read_only(
        &mut f,
        "无法读取DNS 配置：fixture first source lost its readback",
    );
    {
        let mut next = f.owner.snapshot.lock().unwrap();
        next.dns_hosts.data.as_mut().unwrap().profile = PROFILE_B.into();
        next.pages.dns = interrupted("fixture replacement profile still unavailable");
        next.revision += 1;
    }
    observe_read_only(
        &mut f,
        "无法读取DNS 配置：fixture replacement profile still unavailable",
    );

    // Even resuming the original profile/engine must not revive the
    // draft the intervening, positively identified source retired.
    f.app.pause_clock().unwrap();
    {
        let mut next = f.owner.snapshot.lock().unwrap();
        next.dns_hosts.data.as_mut().unwrap().profile = PROFILE_A.into();
        next.pages.dns = ready;
        next.revision += 1;
    }
    retry_and_check_new_clean_form(&mut f);
}

#[test]
fn an_unverified_profile_can_edit_while_ready_but_cannot_revive_a_suspended_draft() {
    let snapshot = resolver_snapshot_with_sources(false);
    let ready = snapshot.pages.dns.clone();
    let mut f = Fixture::mount(snapshot, true);
    type_resolver_draft(&mut f);
    let mut next_ready = ready.clone();
    next_ready.data.as_mut().unwrap().cache_entries = 321;
    f.owner.publish_dns(next_ready);
    f.app.wait_for("321").unwrap();
    assert_eq!(
        f.app.screen().input_text(RESOLVER_FIELD).unwrap(),
        Some(UNSAVED_RESOLVER)
    );

    f.owner
        .publish_dns(interrupted("fixture profile authority not observed"));
    observe_read_only(
        &mut f,
        "无法读取DNS 配置：fixture profile authority not observed",
    );
    f.app.pause_clock().unwrap();
    f.owner.publish_dns(ready);
    retry_and_check_new_clean_form(&mut f);
}

const PROXY_FIELD: &str = "id:dns_field_proxy_nameserver";
const DIRECT_FIELD: &str = "id:dns_field_direct_nameserver";

#[test]
fn resolver_proxy_and_direct_lists_submit_only_the_changed_fields() {
    const PROFILE: &str = "fixture-proxy-direct-profile";

    let mut ready = authoritative_readback();
    let data = ready.data.as_mut().unwrap();
    data.proxy_server_nameserver = vec!["1.1.1.1".into()];
    data.direct_nameserver = vec!["9.9.9.9".into()];
    let mut snapshot = empty_readback();
    snapshot.pages.dns = ready;
    snapshot.dns_hosts = PageData::ready(DnsHostsProfile {
        profile: PROFILE.into(),
        entries: Vec::new(),
        legacy_entries: Vec::new(),
    });

    let mut f = Fixture::mount(snapshot, true);
    f.app
        .wait_until("proxy and direct resolvers observed", WAIT, |screen| {
            screen.input_text(PROXY_FIELD) == Ok(Some("1.1.1.1"))
                && screen.input_text(DIRECT_FIELD) == Ok(Some("9.9.9.9"))
        })
        .unwrap();

    f.app.clear(PROXY_FIELD).unwrap();
    f.app.type_text(PROXY_FIELD, "1.1.1.1, 8.8.8.8").unwrap();
    f.app.clear(DIRECT_FIELD).unwrap();
    f.app.type_text(DIRECT_FIELD, "9.9.9.9, 223.5.5.5").unwrap();
    f.app
        .wait_until("edited proxy and direct lists observed", WAIT, |screen| {
            screen.input_text(PROXY_FIELD) == Ok(Some("1.1.1.1, 8.8.8.8"))
                && screen.input_text(DIRECT_FIELD) == Ok(Some("9.9.9.9, 223.5.5.5"))
        })
        .unwrap();
    assert!(f.app.screen().enabled(APPLY_RESOLVERS).unwrap());

    f.app.press(APPLY_RESOLVERS).unwrap();
    let (scope, intent) = f.calls.recv_timeout(WAIT).unwrap();
    assert_eq!(scope.as_ref(), Some(&f.scope));
    assert_eq!(
        intent,
        CommandIntent::ApplyDnsSettings {
            patch: DnsSettingsPatch {
                expected_profile: Some(PROFILE.into()),
                proxy_server_nameserver: Some(vec!["1.1.1.1".into(), "8.8.8.8".into()]),
                direct_nameserver: Some(vec!["9.9.9.9".into(), "223.5.5.5".into()]),
                ..DnsSettingsPatch::default()
            },
        }
    );
    f.app
        .wait_for("synthetic owner refuses DNS configuration changes")
        .unwrap();
}
