//! test-intent: behavior
//! Drive the mounted NSH Proxies custom-node dialog against a synthetic
//! owner: prepare and save are typed intents fenced to the rendered Core
//! scope, the dialog renders the owner's published draft and saved-node
//! readback, cancel closes with zero write, and a refusal keeps the fields
//! for retry.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::protocol_fidelity::ProtocolStudioSnapshot;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{px, size};
use nsh_core::platform::{Idiom, Os};
use nsh_core::time::Clock;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(5);
const NAV: &str = "id:shell-side-proxies";
const OPEN: &str = "id:proxies-custom-node-open";
const MODAL: &str = "id:proxies-custom-node-modal";
const NAME: &str = "id:proxies-custom-node-name";
const SERVER: &str = "id:proxies-custom-node-server";
const TYPE: &str = "id:proxies-custom-node-type";
const PORT: &str = "id:proxies-custom-node-port";
const PREPARE: &str = "id:proxies-custom-node-prepare";
const SAVE: &str = "id:proxies-custom-node-save";
const CANCEL: &str = "id:proxies-custom-node-cancel";
const DRAFT: &str = "id:proxies-custom-node-draft";
const PREVIEW: &str = "id:proxies-custom-node-preview";
static BOOT: Mutex<()> = Mutex::new(());

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
    refusals: Mutex<VecDeque<Failure>>,
}

fn fixture() -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic custom-node owner"),
    );
    snapshot.failure = None;
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("proxies-custom-node-modal").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.session_token = Some(SessionToken::new(11));
    snapshot.core.failure = None;
    snapshot.revision = 40;
    snapshot.protocol_studio = PageData::ready(ProtocolStudioSnapshot::default());
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
        refusals: Mutex::new(VecDeque::new()),
    })
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the custom-node dialog must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted
            .lock()
            .unwrap()
            .push((scope.clone(), intent.clone()));
        if scope != self.snapshot.lock().unwrap().core.scope() {
            return Err(PortError::Rejected(Failure::new(
                ErrorCode::InvalidState,
                "rendered scope does not match the owner scope",
                false,
            )));
        }
        if let Some(failure) = self.refusals.lock().unwrap().pop_front() {
            return Err(PortError::Rejected(failure));
        }
        let mut snapshot = self.snapshot.lock().unwrap();
        match intent {
            CommandIntent::PrepareCustomNodeDraft { draft } => {
                let preview = format!(
                    "vless://preview@{}/{}:{}#{}",
                    "owner", draft.server, draft.port, draft.name
                );
                snapshot.protocol_studio = PageData::ready(ProtocolStudioSnapshot::from_draft(
                    (*draft).clone(),
                    Some(preview),
                    Vec::new(),
                ));
            }
            CommandIntent::SaveCustomNodeDraft { draft } => {
                let preview = snapshot
                    .protocol_studio
                    .data
                    .as_ref()
                    .and_then(|studio| studio.uri_preview.clone());
                let mut studio =
                    ProtocolStudioSnapshot::from_draft((*draft).clone(), preview, Vec::new());
                studio.last_saved_node = Some(draft.name.trim().to_owned());
                snapshot.protocol_studio = PageData::ready(studio);
            }
            other => panic!("unexpected owner command: {other:?}"),
        }
        snapshot.revision += 1;
        let request_id = RequestId::new(snapshot.revision);
        Ok(CommandResult::Produced {
            request_id,
            output: Box::new(CommandOutput::Unit),
        })
    }
}

struct Fixture {
    app: Headless,
    _boot: MutexGuard<'static, ()>,
}

fn start(owner: Arc<Owner>) -> Fixture {
    let boot = BOOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = size(px(1180.0), px(900.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for(NAV).unwrap();
    app.press(NAV).unwrap();
    app.wait_for(OPEN).unwrap();
    Fixture { app, _boot: boot }
}

fn screen_has(screen: &Screen, needle: &str) -> bool {
    screen.texts().iter().any(|text| text.contains(needle))
}

fn wait_for_text(app: &mut Headless, what: &str, needle: &str) {
    app.wait_until(what, WAIT, |screen| screen_has(screen, needle))
        .unwrap();
}

fn open_dialog(app: &mut Headless) {
    app.press(OPEN).unwrap();
    app.wait_for(MODAL).unwrap();
    app.wait_for(NAME).unwrap();
}

fn fill_fields(app: &mut Headless) {
    app.type_text(NAME, "Edge Node").unwrap();
    app.type_text(SERVER, "edge.example.test").unwrap();
    app.clear(PORT).unwrap();
    app.type_text(PORT, "8443").unwrap();
}

#[test]
fn mounted_custom_node_modal_prepares_and_saves_owner_draft() {
    let owner = fixture();
    let expected_scope = owner.snapshot.lock().unwrap().core.scope();
    let mut fixture = start(owner.clone());
    open_dialog(&mut fixture.app);
    fill_fields(&mut fixture.app);
    fixture.app.press(PREPARE).unwrap();
    fixture
        .app
        .wait_until("owner received the prepared draft", WAIT, |_| {
            owner.submitted.lock().unwrap().len() == 1
        })
        .unwrap();
    {
        let calls = owner.submitted.lock().unwrap();
        assert_eq!(calls[0].0, expected_scope);
        let CommandIntent::PrepareCustomNodeDraft { draft } = &calls[0].1 else {
            panic!("expected PrepareCustomNodeDraft");
        };
        assert_eq!(draft.name, "Edge Node");
        assert_eq!(draft.server, "edge.example.test");
        assert_eq!(draft.node_type, "vless");
        assert_eq!(draft.port, 8443);
    }
    wait_for_text(
        &mut fixture.app,
        "the prepared owner draft is rendered",
        "Custom node draft prepared by the host",
    );
    wait_for_text(
        &mut fixture.app,
        "the draft summary shows the owner readback",
        "vless · Edge Node · edge.example.test:8443",
    );
    wait_for_text(
        &mut fixture.app,
        "the owner share-link preview is rendered",
        "vless://preview@owner/edge.example.test:8443#Edge Node",
    );
    assert!(fixture.app.screen().matches(DRAFT).unwrap());
    assert!(fixture.app.screen().matches(PREVIEW).unwrap());
    assert!(fixture.app.screen().enabled(SAVE).unwrap());

    fixture.app.press(SAVE).unwrap();
    fixture
        .app
        .wait_until("owner received the save intent", WAIT, |_| {
            owner.submitted.lock().unwrap().len() == 2
        })
        .unwrap();
    {
        let calls = owner.submitted.lock().unwrap();
        assert_eq!(calls[1].0, expected_scope);
        let CommandIntent::SaveCustomNodeDraft { draft } = &calls[1].1 else {
            panic!("expected SaveCustomNodeDraft");
        };
        assert_eq!(draft.name, "Edge Node");
        assert_eq!(draft.server, "edge.example.test");
        assert_eq!(draft.port, 8443);
    }
    wait_for_text(
        &mut fixture.app,
        "the saved owner readback reaches the dialog",
        "Custom node saved: Edge Node",
    );
    let saved_name = owner
        .snapshot
        .lock()
        .unwrap()
        .protocol_studio
        .data
        .as_ref()
        .and_then(|studio| studio.last_saved_node.clone());
    assert_eq!(saved_name.as_deref(), Some("Edge Node"));
}

#[test]
fn mounted_custom_node_modal_cancel_discards_fields_without_a_write() {
    let owner = fixture();
    let mut fixture = start(owner.clone());
    open_dialog(&mut fixture.app);
    fill_fields(&mut fixture.app);
    fixture
        .app
        .wait_until("the edited fields are rendered", WAIT, |screen| {
            screen.input_text(NAME).unwrap() == Some("Edge Node")
                && screen.input_text(PORT).unwrap() == Some("8443")
        })
        .unwrap();
    fixture.app.press(CANCEL).unwrap();
    fixture.app.wait_for_gone(MODAL, WAIT).unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());

    open_dialog(&mut fixture.app);
    assert_eq!(fixture.app.screen().input_text(NAME).unwrap(), Some(""));
    assert_eq!(fixture.app.screen().input_text(SERVER).unwrap(), Some(""));
    assert_eq!(
        fixture.app.screen().input_text(TYPE).unwrap(),
        Some("vless")
    );
    assert_eq!(fixture.app.screen().input_text(PORT).unwrap(), Some("443"));
    wait_for_text(
        &mut fixture.app,
        "the prompt returns after reopening",
        "Fill node fields, then prepare the draft.",
    );
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_custom_node_modal_error_keeps_fields_and_retries() {
    let owner = fixture();
    owner.refusals.lock().unwrap().push_back(Failure::new(
        ErrorCode::Permission,
        "fixture custom-node refusal",
        false,
    ));
    let mut fixture = start(owner.clone());
    open_dialog(&mut fixture.app);
    fill_fields(&mut fixture.app);
    fixture.app.press(PREPARE).unwrap();
    fixture
        .app
        .wait_until("owner received the refused prepare", WAIT, |_| {
            owner.submitted.lock().unwrap().len() == 1
        })
        .unwrap();
    wait_for_text(
        &mut fixture.app,
        "the owner refusal reaches the dialog",
        "Custom node draft was not prepared: fixture custom-node refusal",
    );
    assert_eq!(
        fixture.app.screen().input_text(NAME).unwrap(),
        Some("Edge Node")
    );
    assert_eq!(
        fixture.app.screen().input_text(SERVER).unwrap(),
        Some("edge.example.test")
    );
    assert!(fixture.app.screen().enabled(PREPARE).unwrap());
    assert!(screen_has(fixture.app.screen(), "Retry"));
    assert!(
        owner
            .snapshot
            .lock()
            .unwrap()
            .protocol_studio
            .data
            .as_ref()
            .is_some_and(|studio| studio.draft.is_none())
    );

    fixture.app.press(PREPARE).unwrap();
    fixture
        .app
        .wait_until("owner received the retried prepare", WAIT, |_| {
            owner.submitted.lock().unwrap().len() == 2
        })
        .unwrap();
    wait_for_text(
        &mut fixture.app,
        "the retried prepare publishes the owner draft",
        "Custom node draft prepared by the host",
    );
}
