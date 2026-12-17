//! test-intent: behavior
// Temporary independent headless review; only fake owner state, no files or network.
use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::outbound::identity::SnapshotRevision;
use lurker_core_contract::outbound::preferences::{
    OutboundLayout, OutboundUiPreferenceIntent, OutboundUiPreferencesSnapshot,
    OutboundUiPreferencesValues,
};
use lurker_core_contract::page::PageData;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::oneshot;

const WAIT: Duration = Duration::from_secs(5);
const GRID: &str = "text:网格视图";
const COMPACT: &str = "text:紧凑视图";

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    calls: Sender<Call>,
}
struct Call {
    scope: Option<CoreScope>,
    revision: SnapshotRevision,
    layout: OutboundLayout,
    terminal: oneshot::Sender<CommandResult>,
}
#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the UI must dispatch the rendered Scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let CommandIntent::ApplyOutboundUiPreference { request } = intent else {
            panic!("expected the typed layout request");
        };
        let OutboundUiPreferenceIntent::SetLayout(layout) = request.intent() else {
            panic!("a layout control dispatched a different preference");
        };
        let (terminal, response) = oneshot::channel();
        self.calls
            .send(Call {
                scope,
                revision: request.expected_revision(),
                layout: *layout,
                terminal,
            })
            .unwrap();
        response
            .await
            .map_err(|error| PortError::Failed(error.to_string()))
    }
}
fn preferences(
    scope: CoreScope,
    revision: u64,
    layout: OutboundLayout,
) -> OutboundUiPreferencesSnapshot {
    OutboundUiPreferencesSnapshot::new(
        scope,
        SnapshotRevision::new(revision),
        OutboundUiPreferencesValues {
            layout,
            ..Default::default()
        },
    )
    .unwrap()
}
fn start() -> (Headless, Arc<Owner>, Receiver<Call>, CoreScope) {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic layout review"),
    );
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("safe-layout-fixture").unwrap(),
        None,
    ));
    snapshot.core.generation = 4;
    snapshot.core.lifecycle = CoreLifecycle::Running;
    let scope = snapshot.core.scope().unwrap();
    snapshot.outbound_ui_preferences =
        PageData::ready(preferences(scope.clone(), 41, OutboundLayout::Grid));
    let (calls, received) = channel();
    let owner = Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        calls,
    });
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    app.set_viewport(Size {
        width: px(1040.),
        height: px(780.),
    })
    .unwrap();
    app.wait_for("id:shell-side-proxies").unwrap();
    app.press("id:shell-side-proxies").unwrap();
    app.wait_for(GRID).unwrap();
    (app, owner, received, scope)
}
fn assert_call(call: &Call, scope: &CoreScope, revision: u64, layout: OutboundLayout) {
    assert_eq!(call.scope.as_ref(), Some(scope));
    assert_eq!(call.revision, SnapshotRevision::new(revision));
    assert_eq!(call.layout, layout);
}
#[test]
fn mounted_layout_button_uses_scope_revision_and_owner_readback() {
    let (mut app, owner, received, scope) = start();
    app.press(GRID).unwrap();
    let first = received.recv_timeout(WAIT).unwrap();
    assert_call(&first, &scope, 41, OutboundLayout::CompactList);
    app.wait_for(GRID).unwrap();
    assert!(!app.screen().matches(COMPACT).unwrap());

    let current = preferences(scope.clone(), 42, OutboundLayout::CompactList);
    let mut snapshot = owner.snapshot.lock().unwrap();
    snapshot.outbound_ui_preferences = PageData::ready(current.clone());
    snapshot.revision += 1;
    drop(snapshot);
    first
        .terminal
        .send(CommandResult::Produced {
            request_id: RequestId(1),
            output: Box::new(CommandOutput::OutboundUiPreferencesApplied(current)),
        })
        .unwrap();
    app.wait_for(COMPACT).unwrap();
    app.press(COMPACT).unwrap();
    let second = received.recv_timeout(WAIT).unwrap();
    assert_call(&second, &scope, 42, OutboundLayout::Grid);
}

#[test]
fn second_press_of_mounted_layout_button_before_owner_reply_is_one_request() {
    let (mut app, _owner, received, scope) = start();
    app.press(GRID).unwrap();
    let first = received.recv_timeout(WAIT).unwrap();
    assert_call(&first, &scope, 41, OutboundLayout::CompactList);
    app.press(GRID).unwrap();
    if let Ok(second) = received.recv_timeout(Duration::from_millis(500)) {
        assert_call(&second, &scope, 41, OutboundLayout::CompactList);
        panic!("one pending grid gesture submitted two identical revision-41 writes");
    }
}

fn refusal(message: &str) -> CommandResult {
    CommandResult::Rejected {
        request_id: RequestId(1),
        failure: Failure::new(ErrorCode::Storage, message, true),
    }
}

fn no_call(calls: &Receiver<Call>) {
    if let Ok(unexpected) = calls.recv_timeout(Duration::from_millis(250)) {
        panic!(
            "unexpected layout request {:?} at revision {}",
            unexpected.layout,
            unexpected.revision.value(),
        );
    }
}

#[test]
fn a_typed_layout_receipt_alone_does_not_rearm_the_old_rendered_layout() {
    let (mut app, owner, received, scope) = start();
    app.press(GRID).unwrap();
    let first = received.recv_timeout(WAIT).unwrap();
    assert_call(&first, &scope, 41, OutboundLayout::CompactList);
    let applied = preferences(scope.clone(), 42, OutboundLayout::CompactList);
    // Prove the future handles this legitimate receipt, but leave the owner's
    // separately published preference on the old grid and revision.
    first
        .terminal
        .send(CommandResult::Produced {
            request_id: RequestId(1),
            output: Box::new(CommandOutput::OutboundUiPreferencesApplied(applied.clone())),
        })
        .unwrap();
    app.wait_for("id:proxies-layout-feedback >> text:请求已受理，等待宿主状态回读")
        .unwrap();
    app.wait_for(GRID).unwrap();
    app.press(GRID).unwrap();
    no_call(&received);

    {
        let mut snapshot = owner.snapshot.lock().unwrap();
        snapshot.outbound_ui_preferences = PageData::ready(applied);
        snapshot.revision += 1;
    }
    app.wait_for(COMPACT).unwrap();
    app.press(COMPACT).unwrap();
    let reverse = received.recv_timeout(WAIT).unwrap();
    assert_call(&reverse, &scope, 42, OutboundLayout::Grid);
}

#[test]
fn an_owner_layout_refusal_preserves_the_view_and_can_be_retried() {
    let (mut app, _owner, received, scope) = start();
    app.press(GRID).unwrap();
    let first = received.recv_timeout(WAIT).unwrap();
    assert_call(&first, &scope, 41, OutboundLayout::CompactList);
    first
        .terminal
        .send(refusal("fixture layout refused"))
        .unwrap();
    app.wait_for("id:proxies-layout-feedback >> text:fixture layout refused")
        .unwrap();
    app.wait_for(GRID).unwrap();
    assert!(!app.screen().matches(COMPACT).unwrap());
    no_call(&received);
    app.press(GRID).unwrap();
    let retry = received.recv_timeout(WAIT).unwrap();
    assert_call(&retry, &scope, 41, OutboundLayout::CompactList);
}

#[test]
fn the_old_core_layout_terminal_cannot_rearm_or_pollute_the_new_owner() {
    let (mut app, owner, received, scope_a) = start();
    app.press(GRID).unwrap();
    let first = received.recv_timeout(WAIT).unwrap();
    assert_call(&first, &scope_a, 41, OutboundLayout::CompactList);

    let scope_b = {
        let mut snapshot = owner.snapshot.lock().unwrap();
        snapshot.core.identity = Some(CoreIdentity::new(
            EngineId::concord(),
            CoreInstanceId::new("safe-layout-replacement").unwrap(),
            None,
        ));
        let scope = snapshot.core.scope().unwrap();
        snapshot.outbound_ui_preferences =
            PageData::ready(preferences(scope.clone(), 41, OutboundLayout::CompactList));
        snapshot.revision += 1;
        scope
    };
    assert_ne!(scope_a, scope_b);
    app.wait_for(COMPACT).unwrap();
    app.press(COMPACT).unwrap();
    let second = received.recv_timeout(WAIT).unwrap();
    assert_call(&second, &scope_b, 41, OutboundLayout::Grid);

    first
        .terminal
        .send(refusal("obsolete layout reply"))
        .unwrap();
    app.press(COMPACT).unwrap();
    no_call(&received);
    assert!(!app.screen().matches("text:obsolete layout reply").unwrap());
    assert!(app.screen().matches("id:proxies-layout-feedback").unwrap());
    second.terminal.send(refusal("live layout reply")).unwrap();
    app.wait_for("id:proxies-layout-feedback >> text:live layout reply")
        .unwrap();
}
