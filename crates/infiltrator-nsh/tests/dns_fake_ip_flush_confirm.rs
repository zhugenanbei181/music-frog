//! test-intent: behavior
//! Drive the mounted NSH Fake-IP cache flush confirmation against a
//! synthetic owner: the shared actions model owns every phase, and the
//! page renders only the owner's published report. No real resolver,
//! core process or host cache is touched.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::dns_cache::{
    DnsCacheFlushReport, DnsCacheOperation, DnsCacheOperationId, DnsCacheSnapshot, DnsFlushOutcome,
};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{
    CoreIdentity, CoreInstanceId, CoreScope, CoreVersion, EngineId,
};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{px, size};
use nsh_core::time::Clock;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(5);
const SETTINGS: &str = "id:shell-side-settings";
const DNS_LINK: &str = "id:settings-link-cmd_nav_dns";
const DNS_VIEWPORT: &str = "id:dns-viewport";
const OPEN: &str = "role:button[Clear DNS cache]";
const CONFIRM: &str = "role:button[Confirm clearing]";
const RETRY: &str = "role:button[Retry clearing]";
const CLOSE: &str = "role:button[Close results]";
const CONFIRM_DETAIL: &str =
    "text:/Attempt to clear the core Fake-IP mappings and the host resolver cache/";
const WAITING: &str = "text:/Command finished; waiting for the shared report/";
const COMPLETED: &str = "text:/Clearing finished; see each target below/";
const UNSUPPORTED: &str = "text:/This host has no available cache clearing adapter/";
const NOT_REQUESTED: &str = "text:/Fake-IP mappings: not run yet/";

#[derive(Clone)]
enum Reply {
    Complete,
    Unsupported,
    Reject(Failure),
    Defer,
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    reply: Mutex<Reply>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
    reads: AtomicUsize,
}

impl Owner {
    fn observe(&self, edit: impl FnOnce(&mut SurfaceSnapshot)) {
        let mut snapshot = self.snapshot.lock().unwrap();
        edit(&mut snapshot);
    }

    fn complete(&self) {
        *self.reply.lock().unwrap() = Reply::Complete;
    }

    fn flush_operations(&self) -> Vec<DnsCacheOperationId> {
        self.submitted
            .lock()
            .unwrap()
            .iter()
            .filter_map(|(_, intent)| match intent {
                CommandIntent::ClearDnsCache { operation } => Some(*operation),
                _ => None,
            })
            .collect()
    }
}

fn report(
    snapshot: &SurfaceSnapshot,
    operation: DnsCacheOperationId,
    operation_kind: DnsCacheOperation,
    report: DnsCacheFlushReport,
) -> DnsCacheSnapshot {
    DnsCacheSnapshot {
        revision: snapshot.dns_cache.revision + 1,
        operation_id: Some(operation),
        report_id: Some(operation),
        operation: operation_kind,
        report,
        failure: None,
        auto_flush_generation: None,
    }
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the cache flush must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push((scope, intent.clone()));
        let CommandIntent::ClearDnsCache { operation } = intent else {
            panic!("the DNS cache page must only dispatch ClearDnsCache, got {intent:?}");
        };
        let reply = self.reply.lock().unwrap().clone();
        if let Reply::Reject(failure) = &reply {
            return Err(PortError::Rejected(failure.clone()));
        }
        match reply {
            Reply::Complete => {
                let mut snapshot = self.snapshot.lock().unwrap();
                let next = report(
                    &snapshot,
                    operation,
                    DnsCacheOperation::Completed,
                    DnsCacheFlushReport {
                        fake_ip: DnsFlushOutcome::Flushed,
                        os_cache: DnsFlushOutcome::Flushed,
                    },
                );
                snapshot.dns_cache = next;
                snapshot.revision += 1;
            }
            Reply::Unsupported => {
                let mut snapshot = self.snapshot.lock().unwrap();
                let next = report(
                    &snapshot,
                    operation,
                    DnsCacheOperation::Unsupported,
                    DnsCacheFlushReport {
                        fake_ip: DnsFlushOutcome::Unsupported {
                            reason: "host has no drivable Fake-IP cache".to_owned(),
                        },
                        os_cache: DnsFlushOutcome::Unsupported {
                            reason: "host has no drivable resolver cache".to_owned(),
                        },
                    },
                );
                snapshot.dns_cache = next;
                snapshot.revision += 1;
            }
            Reply::Defer | Reply::Reject(_) => {}
        }
        Ok(CommandResult::Completed {
            request_id: RequestId(1),
        })
    }
}

fn snapshot() -> SurfaceSnapshot {
    let mut state = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic DNS cache flush owner"),
    );
    state.failure = None;
    state.language_settings.preference = Some(LanguagePreference::English);
    state.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("dns-cache-flush-fixture").unwrap(),
        Some(CoreVersion::new("1.19.12").unwrap()),
    ));
    state.core.lifecycle = CoreLifecycle::Running;
    state.core.failure = None;
    state.core.generation = 24;
    state.core.session_token = Some(SessionToken::new(5));
    state.revision = 10;
    state
}

fn fixture(reply: Reply) -> Arc<Owner> {
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot()),
        reply: Mutex::new(reply),
        submitted: Mutex::new(Vec::new()),
        reads: AtomicUsize::new(0),
    })
}

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<App>());
    config.viewport = size(px(1180.0), px(900.0));
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    Headless::start(config).unwrap()
}

fn open_dns(app: &mut Headless) {
    app.wait_for(SETTINGS).unwrap();
    app.press(SETTINGS).unwrap();
    app.wait_for(DNS_LINK).unwrap();
    app.press(DNS_LINK).unwrap();
    app.wait_for(DNS_VIEWPORT).unwrap();
}

fn open_cache_confirm(app: &mut Headless) {
    app.wait_for(OPEN).unwrap();
    app.press(OPEN).unwrap();
    app.wait_for(CONFIRM_DETAIL).unwrap();
    app.wait_for(CONFIRM).unwrap();
}

fn wait_submitted(app: &mut Headless, owner: &Arc<Owner>, count: usize) {
    app.wait_until("the owner received the cache flush", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == count
    })
    .unwrap();
}

#[test]
fn mounted_dns_cache_flush_confirm_dispatches_and_shows_the_owner_report() {
    let owner = fixture(Reply::Complete);
    let expected_scope = owner.snapshot.lock().unwrap().core.scope().unwrap();
    let mut app = start(owner.clone());
    open_dns(&mut app);
    open_cache_confirm(&mut app);
    assert!(app.screen().matches("text:Close results").unwrap());

    app.press(CONFIRM).unwrap();
    wait_submitted(&mut app, &owner, 1);
    {
        let calls = owner.submitted.lock().unwrap();
        let (scope, intent) = calls[0].clone();
        assert_eq!(scope, Some(expected_scope));
        assert!(
            matches!(intent, CommandIntent::ClearDnsCache { .. }),
            "expected the shared cache flush intent, got {intent:?}"
        );
    }
    app.wait_for(COMPLETED).unwrap();
    app.wait_for("text:/Fake-IP mappings: flushed/").unwrap();
    app.wait_for("text:/System resolver cache: flushed/")
        .unwrap();

    app.press(CLOSE).unwrap();
    app.wait_for_gone(COMPLETED, WAIT).unwrap();
    app.wait_for_gone(CLOSE, WAIT).unwrap();
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}

#[test]
fn mounted_dns_cache_flush_cancel_closes_without_an_owner_write() {
    let owner = fixture(Reply::Complete);
    let mut app = start(owner.clone());
    open_dns(&mut app);
    open_cache_confirm(&mut app);

    app.press(CLOSE).unwrap();
    app.wait_for_gone(CONFIRM_DETAIL, WAIT).unwrap();
    app.wait_for_gone(CONFIRM, WAIT).unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());

    // A closed confirmation is reopened from the owner-backed clear action.
    open_cache_confirm(&mut app);
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_dns_cache_flush_refusal_offers_retry_and_retry_dispatches_again() {
    let owner = fixture(Reply::Reject(Failure::new(
        ErrorCode::Network,
        "fixture flush target refused",
        true,
    )));
    let expected_scope = owner.snapshot.lock().unwrap().core.scope().unwrap();
    let mut app = start(owner.clone());
    open_dns(&mut app);
    open_cache_confirm(&mut app);

    app.press(CONFIRM).unwrap();
    wait_submitted(&mut app, &owner, 1);
    app.wait_for("text:/Clearing did not complete: fixture flush target refused/")
        .unwrap();
    app.wait_for(RETRY).unwrap();
    assert!(app.screen().matches("text:Close results").unwrap());

    owner.complete();
    app.press(RETRY).unwrap();
    wait_submitted(&mut app, &owner, 2);
    let calls = owner.submitted.lock().unwrap();
    assert!(
        calls
            .iter()
            .all(|(scope, intent)| scope.as_ref() == Some(&expected_scope)
                && matches!(intent, CommandIntent::ClearDnsCache { .. }))
    );
    drop(calls);
    let operations = owner.flush_operations();
    assert_ne!(
        operations[0], operations[1],
        "retry must allocate a fresh operation identity"
    );
    app.wait_for(COMPLETED).unwrap();
    app.wait_for("text:/Fake-IP mappings: flushed/").unwrap();
    assert_eq!(owner.submitted.lock().unwrap().len(), 2);
}

#[test]
fn mounted_dns_cache_flush_shows_the_typed_unsupported_target() {
    let owner = fixture(Reply::Unsupported);
    let mut app = start(owner.clone());
    open_dns(&mut app);
    open_cache_confirm(&mut app);

    app.press(CONFIRM).unwrap();
    wait_submitted(&mut app, &owner, 1);
    app.wait_for(UNSUPPORTED).unwrap();
    app.wait_for("text:/Fake-IP mappings: Unsupported by this host/")
        .unwrap();
    app.wait_for("text:/no drivable Fake-IP cache/").unwrap();
    app.wait_for("text:/System resolver cache: Unsupported by this host/")
        .unwrap();
    app.wait_for("text:/no drivable resolver cache/").unwrap();
    assert!(!app.screen().matches("text:/flushed/").unwrap());
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}

#[test]
fn mounted_dns_cache_flush_keeps_its_facts_when_a_foreign_readback_arrives() {
    let owner = fixture(Reply::Defer);
    let mut app = start(owner.clone());
    open_dns(&mut app);
    open_cache_confirm(&mut app);

    app.press(CONFIRM).unwrap();
    wait_submitted(&mut app, &owner, 1);
    app.wait_for(WAITING).unwrap();
    app.wait_for(NOT_REQUESTED).unwrap();

    let operation = owner.flush_operations()[0];
    let reads = owner.reads.load(Ordering::SeqCst);
    owner.observe(|s| {
        let foreign = DnsCacheOperationId(operation.0 + 100);
        let next = report(
            s,
            foreign,
            DnsCacheOperation::Completed,
            DnsCacheFlushReport {
                fake_ip: DnsFlushOutcome::Flushed,
                os_cache: DnsFlushOutcome::Flushed,
            },
        );
        s.dns_cache = next;
        s.revision += 1;
    });
    // Move across two 500 ms mirror polls so the shared model observes and
    // judges the foreign readback before the panel is checked again.
    app.run_for(Duration::from_millis(1200)).unwrap();
    let after = owner.reads.load(Ordering::SeqCst);
    assert!(
        after > reads,
        "the mirror poll must read the foreign snapshot: reads {reads} -> {after}"
    );

    app.wait_for(WAITING).unwrap();
    app.wait_for(NOT_REQUESTED).unwrap();
    assert!(
        !app.screen()
            .matches("text:/Fake-IP mappings: flushed/")
            .unwrap()
    );
    assert!(!app.screen().matches(COMPLETED).unwrap());
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}
