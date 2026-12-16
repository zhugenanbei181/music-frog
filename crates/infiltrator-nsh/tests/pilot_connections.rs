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
use nsh_core::prelude::{Size, px};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

const WAIT: Duration = Duration::from_secs(5);
const FEED: &str = "id:connections-feed-toggle";
const CLOSE: &str = "id:connections-disconnect-reused";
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
    id: String,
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
        let CommandIntent::CloseConnection { id } = intent else {
            panic!("only a single row close is permitted in this fixture: {intent:?}");
        };
        assert_eq!(scope, self.snapshot.lock().unwrap().core.scope());
        let (result, terminal) = oneshot::channel();
        self.calls.send(Call { scope, id, result }).unwrap();
        let result = terminal
            .await
            .map_err(|error| PortError::Failed(error.to_string()));
        self.terminals.fetch_add(1, Ordering::SeqCst);
        result
    }
}

struct Fixture {
    app: Headless,
    owner: Arc<Owner>,
    calls: Receiver<Call>,
    _mount: MutexGuard<'static, ()>,
}

impl Fixture {
    fn mount() -> Self {
        let _mount = MOUNT.lock().unwrap_or_else(|err| err.into_inner());
        let (calls, observed) = channel();
        let owner = Arc::new(Owner {
            snapshot: Mutex::new(snapshot()),
            read_revision: AtomicU64::new(0),
            terminals: AtomicU64::new(0),
            calls,
        });
        queue_host(owner.clone());
        let mut app = Headless::start(EngineConfig::new(Root::of::<App>())).unwrap();
        app.set_viewport(Size {
            width: px(1180.),
            height: px(900.),
        })
        .unwrap();
        app.wait_for("连接审计").unwrap();
        app.press("连接审计").unwrap();
        app.wait_for("id:connections-viewport").unwrap();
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
        assert_eq!(call.id, "reused");
        call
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
    let mut f = Fixture::mount();
    f.see(CLOSE, "断开");
    let scope = f.scope();
    f.app.press(CLOSE).unwrap();
    let first = f.call(&scope);
    f.see(FEEDBACK, "正在向共享宿主提交请求");
    assert!(
        f.app.press(CLOSE).is_err(),
        "do not repeat an outstanding command"
    );
    first.refuse("fixture owner refused the close");
    f.see(FEEDBACK, "fixture owner refused the close");
    f.see(CLOSE, "重试");

    f.app.press(CLOSE).unwrap();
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
