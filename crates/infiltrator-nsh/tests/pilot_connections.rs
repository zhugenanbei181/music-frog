//! test-intent: behavior
//! Exercise the real NSH Connections page with only its owner replaced.
//! No sockets, VPN, process, or network action is started.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::core_capabilities::{
    AdapterCapabilityDecision, AdapterRevision, ConnectionOperation, CoreCapabilityEntry,
    CoreCapabilityMatrix, CoreCapabilityScope, CoreCapabilitySnapshot, CoreOperation,
    EngineCapabilityDecision, HostCapabilityDecision,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{
    ConnectionSnapshot, ConnectionsPageSnapshot, SurfaceSnapshot,
};
use infiltrator_contract::traffic_history::{ClosedConnectionSnapshot, ClosedConnectionsSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{
    CoreIdentity, CoreInstanceId, CoreScope, CoreVersion, EngineId,
};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{Points, size};
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::{Size, px};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

const WAIT: Duration = Duration::from_secs(5);
const STANDARD: Size<Points> = size(px(1180.0), px(780.0));
const COMPACT: Size<Points> = size(px(720.0), px(480.0));
const NARROW: Size<Points> = size(px(390.0), px(844.0));
const VIEWPORT: &str = "id:connections-viewport";
const LONG_REFUSAL: &str = concat!(
    "fixture owner refused the close because the connection still appeared in its active table. ",
    "No closure was confirmed. The existing row stays visible so the same scoped request can be retried."
);
const FEED: &str = "id:connections-feed-toggle";
const CLOSE: &str = "id:connections-disconnect-reused";
const BULK: &str = "id:connections-close-all";
const BULK_DIALOG: &str = "id:connections-close-all-dialog";
const BULK_CANCEL: &str = "id:connections-close-all-cancel";
const BULK_CONFIRM: &str = "id:connections-close-all-confirm";
const BULK_FEEDBACK: &str = "id:connections-close-all-feedback";
const ROW: &str = "id:connections-row-reused";
const FEEDBACK: &str = "id:connections-close-feedback-reused";
const START: &str = "2026-12-16T05:00:00Z";
const LATER: &str = "2026-12-16T05:05:00Z";
static MOUNT: Mutex<()> = Mutex::new(());

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    read_revision: AtomicU64,
    terminals: AtomicU64,
    calls: Sender<Call>,
}

struct Call {
    scope: Option<CoreScope>,
    intent: CommandIntent,
    result: oneshot::Sender<CommandResult>,
}

impl Call {
    fn answer(self, result: CommandResult) {
        self.result.send(result).unwrap();
    }

    fn refuse(self, reason: &str) {
        self.answer(CommandResult::Rejected {
            request_id: RequestId(1),
            failure: Failure::new(ErrorCode::Network, reason, true),
        });
    }
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        let snapshot = self.snapshot.lock().unwrap().clone();
        self.read_revision
            .store(snapshot.revision, Ordering::SeqCst);
        Ok(snapshot)
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("Connections must use the rendered scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        assert!(
            matches!(
                intent,
                CommandIntent::CloseConnection { .. } | CommandIntent::CloseAllConnections
            ),
            "only synthetic close observations are permitted in this fixture: {intent:?}"
        );
        assert_eq!(scope, self.snapshot.lock().unwrap().core.scope());
        let (result, terminal) = oneshot::channel();
        self.calls
            .send(Call {
                scope,
                intent,
                result,
            })
            .unwrap();
        let result = terminal
            .await
            .map_err(|error| PortError::Failed(error.to_string()));
        self.terminals.fetch_add(1, Ordering::SeqCst);
        result
    }
}

fn desktop_layout_size(screen: &Screen) -> Option<Size<Points>> {
    let nodes = screen.layout_nodes();
    let mut root = nodes
        .iter()
        .find(|node| node.test_id.as_deref() == Some("shell-workspace"))?;
    while let Some(parent) = nodes.iter().find(|node| node.id == root.parent) {
        root = parent;
    }
    Some(root.bounds.size)
}

struct Fixture {
    app: Headless,
    owner: Arc<Owner>,
    calls: Receiver<Call>,
    _mount: MutexGuard<'static, ()>,
}

impl Fixture {
    fn mount() -> Self {
        Self::mount_at(STANDARD)
    }

    fn mount_at(viewport: Size<Points>) -> Self {
        let _mount = MOUNT.lock().unwrap_or_else(|err| err.into_inner());
        let (calls, observed) = channel();
        let owner = Arc::new(Owner {
            snapshot: Mutex::new(snapshot()),
            read_revision: AtomicU64::new(0),
            terminals: AtomicU64::new(0),
            calls,
        });
        queue_host(owner.clone());
        // Headless defaults to a phone and does not give its dialogs desktop keyboard focus.
        let mut config = EngineConfig::new(Root::of::<App>());
        config.environment.os = Os::Linux;
        config.environment.idiom = Idiom::Desktop;
        config.viewport = STANDARD;
        let mut app = Headless::start(config).unwrap();
        app.wait_for("id:shell-workspace").unwrap();
        app.wait_for("连接审计").unwrap();
        app.press("连接审计").unwrap();
        app.wait_for(VIEWPORT).unwrap();
        // Resize only after the real native-window root and page are mounted.
        // The environment alone can report a new size before the root has it.
        app.set_viewport(viewport).unwrap();
        app.wait_until(
            &format!("laid out desktop window {viewport:?}"),
            WAIT,
            |screen| desktop_layout_size(screen) == Some(viewport),
        )
        .unwrap_or_else(|error| {
            panic!(
                "{error}; actual layout: {:?}",
                desktop_layout_size(app.screen())
            );
        });
        assert_eq!(desktop_layout_size(app.screen()), Some(viewport));
        Self {
            app,
            owner,
            calls: observed,
            _mount,
        }
    }

    fn publish(&mut self, update: impl FnOnce(&mut SurfaceSnapshot)) {
        let revision = {
            let mut snapshot = self.owner.snapshot.lock().unwrap();
            update(&mut snapshot);
            snapshot.revision += 1;
            snapshot.revision
        };
        self.await_owner(&format!("read snapshot revision {revision}"), |owner| {
            owner.read_revision.load(Ordering::SeqCst) == revision
        });
    }

    fn await_owner(&mut self, action: &str, did: impl Fn(&Owner) -> bool) {
        // Headless wait_until wakes on a screen batch. Our owner may read
        // behind a frozen feed or return a retired receipt without painting.
        let deadline = Instant::now() + WAIT;
        while !did(&self.owner) {
            assert!(Instant::now() < deadline, "owner did not {action}");
            self.app.next_change(Duration::from_millis(20)).unwrap();
        }
        let _ = self.app.settle();
    }

    fn scope(&self) -> CoreScope {
        self.owner.snapshot.lock().unwrap().core.scope().unwrap()
    }

    fn call(&self, scope: &CoreScope) -> Call {
        let call = self.calls.recv_timeout(WAIT).expect("one scoped close");
        assert_eq!(call.scope.as_ref(), Some(scope));
        assert_eq!(
            call.intent,
            CommandIntent::CloseConnection {
                id: "reused".into()
            }
        );
        call
    }

    fn bulk_call(&self, scope: &CoreScope) -> Call {
        let call = self
            .calls
            .recv_timeout(WAIT)
            .expect("one confirmed close-all");
        assert_eq!(call.scope.as_ref(), Some(scope));
        assert_eq!(call.intent, CommandIntent::CloseAllConnections);
        call
    }

    fn open_bulk_review(&mut self) {
        self.app.wait_for(BULK).unwrap();
        self.app.press(BULK).unwrap();
        self.quiet("opening confirmation");
        self.app.wait_for(BULK_DIALOG).unwrap();
    }

    fn quiet(&self, during: &str) {
        if let Ok(call) = self.calls.recv_timeout(Duration::from_millis(250)) {
            panic!("{during}: unexpectedly submitted {:?}", call.intent);
        }
    }

    fn see(&mut self, id: &str, copy: &str) {
        self.app
            .wait_until(&format!("{id} contains {copy}"), WAIT, |screen| {
                screen
                    .accessibility(Some(id))
                    .ok()
                    .flatten()
                    .is_some_and(|node| node.name.contains(copy))
            })
            .unwrap();
    }

    #[track_caller]
    fn gone(&mut self, id: &str) {
        self.app.wait_for_gone(id, WAIT).unwrap();
    }

    fn no_calls(&self) {
        assert!(self.calls.try_recv().is_err(), "unexpected call to owner");
    }
}

fn snapshot() -> SurfaceSnapshot {
    let host = HostKind::Desktop;
    let mut s = SurfaceSnapshot::unavailable(SURFACE, host, Failure::unsupported("fixture"));
    let engine = EngineId::mihomo();
    let version = CoreVersion::new("1.19.34").unwrap();
    s.core.identity = Some(CoreIdentity::new(
        engine.clone(),
        CoreInstanceId::new("connections-pilot").unwrap(),
        Some(version.clone()),
    ));
    s.core.lifecycle = CoreLifecycle::Running;
    s.core.failure = None;
    s.core.generation = 9;
    s.core.session_token = Some(SessionToken::new(11));
    let scope = CoreCapabilityScope::new(engine, Some(version), host, AdapterRevision::new(2));
    let matrix = CoreCapabilityMatrix::new(
        scope,
        vec![CoreCapabilityEntry {
            operation: CoreOperation::Connection(ConnectionOperation::Close),
            engine: EngineCapabilityDecision::Supported,
            host: HostCapabilityDecision::Supported,
            adapter: AdapterCapabilityDecision::Supported,
        }],
    )
    .unwrap();
    s.core_capability_snapshot = PageData::ready(CoreCapabilitySnapshot::from_matrix(&matrix));
    s.pages.connections = active("old.example", START);
    s.closed_connections = ClosedConnectionsSnapshot {
        records: vec![ClosedConnectionSnapshot {
            id: "history".into(),
            destination: "closed.example".into(),
            duration_ms: 10,
            upload_bytes: 0,
            download_bytes: 0,
            rule: String::new(),
            outbound: String::new(),
            closed_at: String::new(),
        }],
        total_closed: 1,
    };
    s
}

fn active(host: &str, start: &str) -> PageData<ConnectionsPageSnapshot> {
    PageData::ready(ConnectionsPageSnapshot {
        total_connections: 1,
        total_upload_bytes: 0,
        total_download_bytes: 0,
        connections: vec![ConnectionSnapshot {
            id: "reused".into(),
            start: start.into(),
            host: host.into(),
            destination_host: host.into(),
            process: String::new(),
            rule: String::new(),
            rule_payload: String::new(),
            chain: "DIRECT".into(),
            chains: vec!["DIRECT".into()],
            network: "tcp".into(),
            source_ip: String::new(),
            source_port: String::new(),
            destination_ip: String::new(),
            destination_port: String::new(),
            destination_geo_ip: None,
            destination_ip_asn: String::new(),
            rate_observation: Default::default(),
            upload_bps: 0.,
            download_bps: 0.,
            upload_total: 0,
            download_total: 0,
        }],
    })
}

fn observed_empty() -> PageData<ConnectionsPageSnapshot> {
    PageData::empty(ConnectionsPageSnapshot {
        total_connections: 0,
        total_upload_bytes: 0,
        total_download_bytes: 0,
        connections: Vec::new(),
    })
}

#[test]
fn connections_pause_keeps_old_rows_read_only_even_when_the_id_is_reused() {
    let mut f = Fixture::mount();
    f.see(ROW, "old.example");
    f.see(CLOSE, "断开");
    f.app.wait_for("id:connections-close-all").unwrap();
    f.app
        .wait_for("id:connections-delete-history-history")
        .unwrap();
    f.app.press(FEED).unwrap();
    f.see(FEED, "继续");
    f.gone(CLOSE);
    f.gone("id:connections-close-all");
    f.gone("id:connections-clear-history");
    f.gone("id:connections-delete-history-history");
    assert!(f.app.press(CLOSE).is_err());

    f.publish(|s| s.pages.connections = PageData::failed(Failure::unsupported("offline")));
    // A lost live observation must not hide the only way to unpause.
    f.see(FEED, "继续");
    f.see(ROW, "old.example");
    f.publish(|s| s.pages.connections = active("new.example", ""));
    f.see(ROW, "old.example");
    f.gone(CLOSE);
    f.no_calls();

    f.app.press(FEED).unwrap();
    f.see(ROW, "new.example");
    f.see(CLOSE, "不可用");
    assert!(
        f.app.press(CLOSE).is_err(),
        "a row with no start is not actionable"
    );
    f.no_calls();
    f.publish(|s| s.pages.connections = active("new.example", LATER));
    f.see(CLOSE, "断开");
    f.app.press(CLOSE).unwrap();
    f.call(&f.scope()).answer(CommandResult::Completed {
        request_id: RequestId(1),
    });
    f.see(FEEDBACK, "等待宿主状态回读");
    f.publish(|s| s.pages.connections = observed_empty());
    f.gone(ROW);
    f.no_calls();
}

#[test]
fn connections_disconnect_stays_single_flight_until_observed_absent_and_can_retry() {
    let mut f = Fixture::mount_at(NARROW);
    f.see(CLOSE, "断开");
    let scope = f.scope();
    f.app.press(CLOSE).unwrap();
    let first = f.call(&scope);
    f.see(FEEDBACK, "正在向共享宿主提交请求");
    assert!(
        f.app.press(CLOSE).is_err(),
        "do not repeat an outstanding command"
    );
    first.refuse(LONG_REFUSAL);
    f.see(FEEDBACK, LONG_REFUSAL);
    f.see(CLOSE, "重试");

    let nodes = f.app.screen().layout_nodes();
    let bounds = |selector: &str| {
        let id = selector.strip_prefix("id:").unwrap();
        nodes
            .iter()
            .find(|node| node.test_id.as_deref() == Some(id))
            .unwrap_or_else(|| panic!("no layout for {selector}"))
            .bounds
    };
    let (viewport, retry, feedback) = (bounds(VIEWPORT), bounds(CLOSE), bounds(FEEDBACK));
    f.app.press(CLOSE).unwrap_or_else(|err| {
        panic!("{err}; viewport={viewport:?}, retry={retry:?}, feedback={feedback:?}");
    });
    for (label, rect) in [("Retry", retry), ("failure", feedback)] {
        assert!(
            viewport.origin.x <= rect.origin.x
                && rect.origin.x + rect.size.width < viewport.origin.x + viewport.size.width,
            "{label} overflows the actual narrow page: {rect:?} versus {viewport:?}"
        );
    }
    f.call(&scope).answer(CommandResult::Accepted {
        request_id: RequestId(1),
    });
    f.see(FEEDBACK, "等待宿主状态回读");
    f.see(ROW, "old.example");
    assert!(
        f.app.press(CLOSE).is_err(),
        "an acknowledgement is not a readback"
    );
    f.publish(|s| s.pages.connections = PageData::failed(Failure::unsupported("read failed")));
    f.gone(ROW);
    f.publish(|s| s.pages.connections = active("old.example", START));
    f.see(FEEDBACK, "等待宿主状态回读");
    assert!(
        f.app.press(CLOSE).is_err(),
        "a failed observation is not an empty list"
    );
    f.no_calls();

    f.publish(|s| s.pages.connections = observed_empty());
    f.gone(ROW);
    f.gone(FEEDBACK);
    f.publish(|s| s.pages.connections = active("next.example", LATER));
    f.see(ROW, "next.example");
    f.see(CLOSE, "断开");
    f.gone(FEEDBACK);
    f.no_calls();
}

#[test]
fn connections_discards_late_feedback_after_scope_change_with_repeated_ids() {
    let mut f = Fixture::mount();
    f.see(CLOSE, "断开");
    let old_scope = f.scope();
    f.app.press(CLOSE).unwrap();
    let old = f.call(&old_scope);
    f.see(FEEDBACK, "正在向共享宿主提交请求");
    f.publish(|s| {
        s.core.generation += 1;
        s.core.session_token = Some(SessionToken::new(12));
        s.pages.connections = active("replacement.example", START);
    });
    f.see(ROW, "replacement.example");
    f.gone(FEEDBACK);
    let new_scope = f.scope();
    assert_ne!(old_scope, new_scope);
    f.app.press(CLOSE).unwrap();
    let replacement = f.call(&new_scope);
    old.refuse("old owner refusal must not reach the replacement row");
    f.await_owner("return the old result", |owner| {
        owner.terminals.load(Ordering::SeqCst) == 1
    });
    f.see(FEEDBACK, "正在向共享宿主提交请求");
    assert!(f.app.press(CLOSE).is_err());
    replacement.answer(CommandResult::Completed {
        request_id: RequestId(1),
    });
    f.see(FEEDBACK, "等待宿主状态回读");
    f.publish(|s| s.pages.connections = observed_empty());
    f.gone(ROW);
    f.no_calls();
}

#[test]
fn connections_close_all_only_sends_after_confirm_and_waits_for_owner_readback() {
    bulk_review_flow(STANDARD);
}

#[test]
fn connections_close_all_review_is_actionable_in_compact_desktop() {
    bulk_review_flow(COMPACT);
}

fn bulk_review_flow(viewport: Size<Points>) {
    let mut f = Fixture::mount_at(viewport);
    f.see(ROW, "old.example");
    let scope = f.scope();

    f.open_bulk_review();
    f.app.press(BULK_CANCEL).unwrap();
    f.gone(BULK_DIALOG);
    f.quiet("explicit Cancel");

    f.open_bulk_review();
    f.app.press_key("Escape").unwrap();
    f.gone(BULK_DIALOG);
    f.quiet("Escape");

    // The natural focused action on opening is the safe one. Do not
    // use test-driven focus; Enter with no prior move must cancel.
    f.open_bulk_review();
    f.app.press_key("Enter").unwrap();
    f.gone(BULK_DIALOG);
    f.quiet("default Enter");

    f.open_bulk_review();
    f.app.press(BULK_CONFIRM).unwrap();
    let request = f.bulk_call(&scope);
    f.gone(BULK_DIALOG);
    f.see(BULK_FEEDBACK, "正在向共享宿主提交请求");
    assert!(
        f.app.press(BULK).is_err(),
        "do not allow a second unresolved bulk close"
    );
    f.quiet("an outstanding close-all");

    request.answer(CommandResult::Completed {
        request_id: RequestId(1),
    });
    f.see(BULK_FEEDBACK, "等待宿主状态回读");
    f.see(ROW, "old.example");
    assert!(
        f.app.press(BULK).is_err(),
        "a receipt does not prove the rows disappeared"
    );
    f.publish(|s| s.pages.connections = PageData::failed(Failure::unsupported("read failed")));
    f.gone(ROW);
    f.publish(|s| s.pages.connections = active("old.example", START));
    f.see(BULK_FEEDBACK, "等待宿主状态回读");
    assert!(
        f.app.press(BULK).is_err(),
        "a failed read is not an empty list"
    );
    f.quiet("owner readback pending");

    f.publish(|s| s.pages.connections = observed_empty());
    f.gone(ROW);
    f.gone(BULK_FEEDBACK);
    f.quiet("after the owner published zero active connections");
}

#[test]
fn connections_close_all_never_rebinds_the_open_review_and_is_absent_when_paused() {
    let mut f = Fixture::mount();
    let old_scope = f.scope();
    f.open_bulk_review();
    f.publish(|s| {
        let identity = s.core.identity.as_mut().unwrap();
        identity.instance = CoreInstanceId::new("replacement-connections-pilot").unwrap();
        s.pages.connections = active("replacement.invalid", START);
    });
    let new_scope = f.scope();
    assert_ne!(
        old_scope, new_scope,
        "use a different Core even with the same engine and row"
    );
    f.see(ROW, "replacement.invalid");
    f.gone(BULK_DIALOG);
    assert!(f.app.press(BULK_CONFIRM).is_err());
    f.quiet("retired Core's review");

    f.app.press(FEED).unwrap();
    f.see(FEED, "继续");
    f.gone(BULK);
    assert!(f.app.press(BULK).is_err());
    assert!(f.app.press(BULK_CONFIRM).is_err());
    f.quiet("paused feed");

    f.app.press(FEED).unwrap();
    f.see(ROW, "replacement.invalid");
    f.open_bulk_review();
    f.app.press(BULK_CONFIRM).unwrap();
    f.bulk_call(&new_scope).answer(CommandResult::Completed {
        request_id: RequestId(2),
    });
    f.see(BULK_FEEDBACK, "等待宿主状态回读");
    f.quiet("the current Core got exactly one new confirmation");
}

#[test]
fn connections_close_all_refusal_needs_a_new_review_and_only_old_connections_hold_the_latch() {
    let mut f = Fixture::mount();
    let scope = f.scope();
    f.open_bulk_review();
    f.app.press(BULK_CONFIRM).unwrap();
    f.bulk_call(&scope)
        .refuse("fixture owner refused the bulk close");
    f.see(BULK_FEEDBACK, "fixture owner refused the bulk close");
    f.see(ROW, "old.example");
    f.see(BULK, "重试");
    f.open_bulk_review();
    f.app.press(BULK_CONFIRM).unwrap();
    f.bulk_call(&scope).answer(CommandResult::Accepted {
        request_id: RequestId(2),
    });
    f.see(BULK_FEEDBACK, "等待宿主状态回读");

    // Version evidence alone does not start a new activation or release the
    // single flight for the old connection.
    f.publish(|s| {
        s.core.identity.as_mut().unwrap().version = Some(CoreVersion::new("1.19.35").unwrap());
    });
    f.see(BULK_FEEDBACK, "等待宿主状态回读");
    assert!(f.app.press(BULK).is_err());
    f.quiet("same activation still shows the originally observed connection");

    // The owner has replaced the old row with a later connection reusing the
    // same identifier. No need to wait for that new traffic to reach zero.
    f.publish(|s| s.pages.connections = active("fresh.invalid", LATER));
    f.see(ROW, "fresh.invalid");
    f.gone(BULK_FEEDBACK);
    f.open_bulk_review();
    f.app.press(BULK_CANCEL).unwrap();
    f.gone(BULK_DIALOG);
    f.quiet("new traffic did not cause an automatic repeat");
}

#[test]
fn connections_details_remain_readable_without_close_capability_and_across_search() {
    const SEARCH: &str = "text:按域名/IP/进程即时搜索连接";
    const FACT: &str = "text:本地地址: 192.0.2.46:51100";

    let mut f = Fixture::mount();
    f.publish(|s| {
        s.core_capability_snapshot =
            PageData::unavailable(Failure::unsupported("fixture cannot close connections"));
        s.pages.connections = active("readonly.fixture.test", START);
        let row = &mut s.pages.connections.data.as_mut().unwrap().connections[0];
        row.source_ip = "192.0.2.46".into();
        row.source_port = "51100".into();
    });
    f.see(ROW, "readonly.fixture.test");
    f.see(CLOSE, "不可用");
    f.gone(FACT);
    f.app.press(ROW).unwrap();
    f.app.wait_for(FACT).unwrap();

    f.app
        .type_text(SEARCH, "does-not-match.fixture.test")
        .unwrap();
    f.gone(ROW);
    f.gone(FACT);
    f.app.clear("text:does-not-match.fixture.test").unwrap();
    f.see(ROW, "readonly.fixture.test");
    f.app.wait_for(FACT).unwrap();
    f.quiet("reading details and filtering without a Close capability");
}

#[path = "pilot_connections/detail_selection.rs"]
mod detail_selection;
