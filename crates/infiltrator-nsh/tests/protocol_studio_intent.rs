//! test-intent: behavior
//! The custom-node studio submits only typed intents and renders the owner's
//! published draft, report and trust facts.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::protocol_fidelity::{ProtocolDraft, ProtocolStudioSnapshot};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::App;
use infiltrator_nsh::store::{EDITABLE_PROTOCOL_FIELDS, NshHost, queue_host};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageData;
use lurker_core_ports::error::PortError;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
static BOOT: Mutex<()> = Mutex::new(());

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<CommandIntent>>,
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
        _scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push(intent);
        Ok(CommandResult::Completed {
            request_id: RequestId(1),
        })
    }
}

fn fixture(with_draft: bool) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic protocol studio owner"),
    );
    snapshot.failure = None;
    if with_draft {
        let mut draft = ProtocolDraft::new("vless");
        draft.name = "owner-node".into();
        draft.server = "node.example.test".into();
        draft.port = 443;
        draft.dialer_proxy = "owner-hop".into();
        snapshot.protocol_studio =
            PageData::ready(ProtocolStudioSnapshot::from_draft(draft, None, Vec::new()));
    }
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
    })
}

struct Fixture {
    app: Headless,
    owner: Arc<Owner>,
    _boot: MutexGuard<'static, ()>,
}

fn start(owner: Arc<Owner>) -> Fixture {
    let boot = BOOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    queue_host(owner.clone());
    let mut app = Headless::start(EngineConfig::new(Root::of::<App>())).unwrap();
    app.wait_for("核心概览").unwrap();
    app.press("配置订阅").unwrap();
    app.wait_for("id:protocol-studio-uri").unwrap();
    Fixture {
        app,
        owner,
        _boot: boot,
    }
}

fn wait_submitted(fixture: &mut Fixture, count: usize) {
    fixture
        .app
        .wait_until("the owner received the studio intent", WAIT, |_| {
            fixture.owner.submitted.lock().unwrap().len() == count
        })
        .unwrap();
}

#[test]
fn import_prepare_and_save_submit_typed_intents() {
    let mut fixture = start(fixture(false));
    fixture
        .app
        .type_text("id:protocol-studio-uri", "vless://owner-example")
        .unwrap();
    fixture.app.press("id:protocol-studio-import").unwrap();
    wait_submitted(&mut fixture, 1);
    assert_eq!(
        fixture.owner.submitted.lock().unwrap()[0],
        CommandIntent::ImportCustomNodeUri {
            uri: "vless://owner-example".to_owned(),
        }
    );

    fixture
        .app
        .type_text("id:protocol-studio-name", "Prepared")
        .unwrap();
    fixture
        .app
        .type_text("id:protocol-studio-server", "node.example.test")
        .unwrap();
    fixture.app.press("id:protocol-studio-prepare").unwrap();
    wait_submitted(&mut fixture, 2);
    let CommandIntent::PrepareCustomNodeDraft { draft } =
        &fixture.owner.submitted.lock().unwrap()[1]
    else {
        panic!("expected a prepared draft");
    };
    assert_eq!(draft.name, "Prepared");
    assert_eq!(draft.server, "node.example.test");
    assert_eq!(draft.port, 443);
}

#[test]
fn only_whitelisted_draft_fields_are_editable() {
    let allowed: BTreeSet<&str> = EDITABLE_PROTOCOL_FIELDS.into_iter().collect();
    assert_eq!(
        allowed,
        ["dialer-proxy", "ca-path", "ca-str", "ca-fingerprint",]
            .into_iter()
            .collect()
    );
    assert!(!allowed.contains("password"));
}

#[test]
fn scan_and_save_are_typed_owner_commands() {
    let mut fixture = start(fixture(true));
    fixture.app.wait_for("id:protocol-studio-save").unwrap();
    fixture.app.press("id:protocol-studio-scan-chains").unwrap();
    wait_submitted(&mut fixture, 1);
    assert_eq!(
        fixture.owner.submitted.lock().unwrap()[0],
        CommandIntent::ScanDialerChains
    );
    fixture.app.press("id:protocol-studio-save").unwrap();
    wait_submitted(&mut fixture, 2);
    let CommandIntent::SaveCustomNodeDraft { draft } = &fixture.owner.submitted.lock().unwrap()[1]
    else {
        panic!("expected a save intent");
    };
    assert_eq!(draft.name, "owner-node");
    assert_eq!(draft.dialer_proxy, "owner-hop");
}
