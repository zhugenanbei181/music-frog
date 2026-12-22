//! test-intent: behavior
//! Drive the mounted NSH DNS leak cross-source probe. Only a synthetic owner:
//! no resolver, network, or real echo authority is contacted.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::dns_leak::{
    DnsLeakEchoRecord, DnsLeakObservation, DnsLeakOperation, DnsLeakProbeSource,
    DnsLeakProbeTransport, DnsLeakReport,
};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{
    CoreIdentity, CoreInstanceId, CoreScope, CoreVersion, EngineId,
};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{px, size};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const SETTINGS: &str = "id:shell-side-settings";
const DNS_LINK: &str = "id:settings-link-cmd_nav_dns";
const DNS_VIEWPORT: &str = "id:dns-viewport";
const RUN: &str = "role:button[发起交叉探测]";
const RETRY: &str = "role:button[重试交叉探测]";
const CONSISTENT: &str = "text:/交叉一致：2 个来源观测到同一解析器身份 198\\.51\\.100\\.7/";
// Each observation renders as its own authority/resolver/outcome nodes,
// keyed by its resolver so two probes of one authority stay distinct.
const FIRST_AUTHORITY: &str = "id:dns-leak-authority-1-1-1-1-53";
const FIRST_RESOLVER: &str = "id:dns-leak-resolver-1-1-1-1-53";
const SECOND_AUTHORITY: &str = "id:dns-leak-authority-8-8-8-8-53";

enum Reply {
    Accept,
    Reject(Failure),
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    reply: Mutex<Reply>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
}

impl Owner {
    fn observe(&self, edit: impl FnOnce(&mut SurfaceSnapshot)) {
        let mut snapshot = self.snapshot.lock().unwrap();
        edit(&mut snapshot);
    }

    fn accept(&self) {
        *self.reply.lock().unwrap() = Reply::Accept;
    }
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the surface must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push((scope, intent.clone()));
        let rejection = match &*self.reply.lock().unwrap() {
            Reply::Accept => None,
            Reply::Reject(failure) => Some(failure.clone()),
        };
        if let Some(failure) = rejection {
            return Err(PortError::Rejected(failure));
        }
        if intent == CommandIntent::TestDnsLeak {
            let mut snapshot = self.snapshot.lock().unwrap();
            snapshot.dns_leak.operation = DnsLeakOperation::Completed;
            snapshot.revision += 1;
        }
        Ok(CommandResult::Completed {
            request_id: RequestId(1),
        })
    }
}

fn observed_report() -> DnsLeakReport {
    let record = DnsLeakEchoRecord::TxtKeyedValue {
        key: "id".to_owned(),
    };
    let sources = vec![
        DnsLeakProbeSource::with_record("1.1.1.1:53", "echo.example.com", record.clone()),
        DnsLeakProbeSource::with_record("8.8.8.8:53", "echo.example.com", record),
    ];
    let observations = vec![
        DnsLeakObservation::observed(
            "1.1.1.1:53",
            "echo.example.com",
            "a1b2c3.echo.example.com",
            DnsLeakProbeTransport::Udp,
            "198.51.100.7",
        ),
        DnsLeakObservation::observed(
            "8.8.8.8:53",
            "echo.example.com",
            "d4e5f6.echo.example.com",
            DnsLeakProbeTransport::Doh,
            "198.51.100.7",
        ),
    ];
    DnsLeakReport::observed(sources, observations)
}

fn snapshot(report: DnsLeakReport) -> SurfaceSnapshot {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic DNS leak owner"),
    );
    snapshot.failure = None;
    snapshot.core.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("dns-leak-alert").unwrap(),
        Some(CoreVersion::new("1.19.12").unwrap()),
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 24;
    snapshot.core.session_token = Some(SessionToken::new(5));
    snapshot.language_settings.preference = Some(LanguagePreference::SimplifiedChinese);
    snapshot.dns_leak = report;
    snapshot
}

fn owner(snapshot: SurfaceSnapshot, reply: Reply) -> Arc<Owner> {
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        reply: Mutex::new(reply),
        submitted: Mutex::new(Vec::new()),
    })
}

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
    config.viewport = size(px(1180.0), px(780.0));
    Headless::start(config).unwrap()
}

fn open_dns(app: &mut Headless) {
    app.wait_for(SETTINGS).unwrap();
    app.press(SETTINGS).unwrap();
    app.wait_for(DNS_LINK).unwrap();
    app.press(DNS_LINK).unwrap();
    app.wait_for(DNS_VIEWPORT).unwrap();
}

fn reveal_in_scroll(app: &mut Headless, selector: &str) {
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
        panic!("{selector} is not inside the real DNS scroll view");
    };
    let (scroll, viewport, center) = actual_layout(app.screen());
    if !viewport.contains(&center) {
        app.scroll(&format!("view:{scroll}"), center.y - viewport.center().y)
            .unwrap();
    }
    let (_, viewport, center) = actual_layout(app.screen());
    assert!(
        viewport.contains(&center),
        "{selector} center {center:?} is still outside DNS viewport {viewport:?}"
    );
}

#[test]
fn dns_leak_probe_dispatches_and_projects_the_shared_conclusion() {
    let snapshot = snapshot(observed_report());
    let expected_scope = snapshot.core.scope().unwrap();
    let owner = owner(snapshot, Reply::Accept);
    let mut app = start(owner.clone());
    open_dns(&mut app);
    app.wait_for(RUN).unwrap();
    reveal_in_scroll(&mut app, RUN);
    app.wait_for(CONSISTENT).unwrap();
    app.wait_for("text:/已配置探测源 2 个/").unwrap();
    app.wait_for(FIRST_AUTHORITY).unwrap();
    app.wait_for(FIRST_RESOLVER).unwrap();
    app.wait_for("text:/观测身份：198\\.51\\.100\\.7/").unwrap();
    app.wait_for(SECOND_AUTHORITY).unwrap();
    app.wait_for("id:dns-leak-resolver-8-8-8-8-53").unwrap();
    app.wait_for(RUN).unwrap();
    assert!(!app.screen().matches("text:/交叉不一致/").unwrap());
    app.press(RUN).unwrap();
    app.wait_until("the owner received the DNS leak probe", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    let (scope, intent) = owner.submitted.lock().unwrap()[0].clone();
    assert_eq!(scope, Some(expected_scope));
    assert_eq!(intent, CommandIntent::TestDnsLeak);
    app.wait_for(CONSISTENT).unwrap();
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}

#[test]
fn dns_leak_refusal_keeps_previous_facts_and_unsupported_hides_the_probe() {
    let snapshot = snapshot(observed_report());
    let expected_scope = snapshot.core.scope().unwrap();
    let owner = owner(
        snapshot,
        Reply::Reject(Failure::new(
            ErrorCode::Permission,
            "the echo authority refused the probe",
            true,
        )),
    );
    let mut app = start(owner.clone());
    open_dns(&mut app);
    app.wait_for(RUN).unwrap();
    reveal_in_scroll(&mut app, RUN);
    app.wait_for(CONSISTENT).unwrap();
    app.press(RUN).unwrap();
    app.wait_until("the owner refused the DNS leak probe", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    let (scope, intent) = owner.submitted.lock().unwrap()[0].clone();
    assert_eq!(scope, Some(expected_scope.clone()));
    assert_eq!(intent, CommandIntent::TestDnsLeak);
    app.wait_for("text:/the echo authority refused the probe/")
        .unwrap();
    app.wait_for(CONSISTENT).unwrap();
    app.wait_for(SECOND_AUTHORITY).unwrap();
    assert!(!app.screen().matches("text:/交叉不一致/").unwrap());

    owner.observe(|s| {
        s.dns_leak.operation = DnsLeakOperation::Failed {
            failure: Failure::new(ErrorCode::Network, "fixture probe timed out", true),
        };
        s.revision += 1;
    });
    app.wait_for("text:/最近一次交叉探测失败：fixture probe timed out/")
        .unwrap();
    app.wait_for(CONSISTENT).unwrap();
    app.wait_for(RETRY).unwrap();

    owner.accept();
    reveal_in_scroll(&mut app, RETRY);
    app.press(RETRY).unwrap();
    app.wait_until("the owner received the retry", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 2
    })
    .unwrap();
    let (scope, intent) = owner.submitted.lock().unwrap()[1].clone();
    assert_eq!(scope, Some(expected_scope));
    assert_eq!(intent, CommandIntent::TestDnsLeak);
    app.wait_for_gone("text:/最近一次交叉探测失败：fixture probe timed out/", WAIT)
        .unwrap();
    app.wait_for(RUN).unwrap();

    owner.observe(|s| {
        s.dns_leak = DnsLeakReport::unsupported("no echo authority is configured");
        s.revision += 1;
    });
    app.wait_for("text:/宿主未提供泄漏探测事实源（no echo authority is configured）/")
        .unwrap();
    app.wait_for_gone(RUN, WAIT).unwrap();
    app.wait_for_gone(RETRY, WAIT).unwrap();
    assert!(!app.screen().matches("text:/发起交叉探测/").unwrap());
    assert!(!app.screen().matches("text:/重试交叉探测/").unwrap());
    assert_eq!(owner.submitted.lock().unwrap().len(), 2);
}
