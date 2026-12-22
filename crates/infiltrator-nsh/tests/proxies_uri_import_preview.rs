//! test-intent: behavior
//! Drive the mounted NSH Proxies share-link preview dialog against a
//! synthetic owner: import is a typed intent fenced to the rendered Core
//! scope, the dialog renders the owner's published preview and draft,
//! cancel closes with zero write, and a refusal keeps the input for retry.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::protocol_fidelity::{ProtocolDraft, ProtocolStudioSnapshot};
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
const OPEN: &str = "id:proxies-uri-import-open";
const MODAL: &str = "id:proxies-uri-import-modal";
const INPUT: &str = "id:proxies-uri-import-input";
const SUBMIT: &str = "id:proxies-uri-import-submit";
const CANCEL: &str = "id:proxies-uri-import-cancel";
const PREVIEW: &str = "id:proxies-uri-import-preview";
const DRAFT: &str = "id:proxies-uri-import-draft";
const URI: &str =
    "vless://b831381d-6324-4d53-ad4f-8cda48b30811@node.example.test:443?security=tls#Imported-Node";
static BOOT: Mutex<()> = Mutex::new(());

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
    refusals: Mutex<VecDeque<Failure>>,
}

fn owner_draft() -> ProtocolDraft {
    let mut draft = ProtocolDraft::new("vless");
    draft.name = "Imported-Node".into();
    draft.server = "node.example.test".into();
    draft.port = 443;
    draft.uuid = "b831381d-6324-4d53-ad4f-8cda48b30811".into();
    draft.tls = true;
    draft
}

fn fixture() -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic uri import owner"),
    );
    snapshot.failure = None;
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("proxies-uri-import-preview").unwrap(),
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
        panic!("the uri import dialog must submit the rendered Core scope");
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
        let CommandIntent::ImportCustomNodeUri { uri } = intent else {
            panic!("unexpected owner command: {intent:?}");
        };
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.protocol_studio = PageData::ready(ProtocolStudioSnapshot::from_draft(
            owner_draft(),
            Some(uri),
            Vec::new(),
        ));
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
    app.wait_for(INPUT).unwrap();
}

#[test]
fn mounted_uri_import_preview_success_renders_owner_readback() {
    let owner = fixture();
    let expected_scope = owner.snapshot.lock().unwrap().core.scope();
    let mut fixture = start(owner.clone());
    open_dialog(&mut fixture.app);
    fixture.app.type_text(INPUT, URI).unwrap();
    fixture.app.press(SUBMIT).unwrap();
    fixture
        .app
        .wait_until("owner received the import intent", WAIT, |_| {
            owner.submitted.lock().unwrap().len() == 1
        })
        .unwrap();
    {
        let calls = owner.submitted.lock().unwrap();
        assert_eq!(calls[0].0, expected_scope);
        assert_eq!(
            calls[0].1,
            CommandIntent::ImportCustomNodeUri {
                uri: URI.to_owned(),
            }
        );
    }
    wait_for_text(
        &mut fixture.app,
        "the owner preview status is rendered",
        "Share link preview published by the host",
    );
    wait_for_text(
        &mut fixture.app,
        "the owner share-link preview is rendered",
        URI,
    );
    wait_for_text(
        &mut fixture.app,
        "the owner draft summary is rendered",
        "vless · Imported-Node · node.example.test:443",
    );
    assert!(fixture.app.screen().matches(PREVIEW).unwrap());
    assert!(fixture.app.screen().matches(DRAFT).unwrap());
    assert!(screen_has(
        fixture.app.screen(),
        "Protocol validation passed"
    ));
}

#[test]
fn mounted_uri_import_preview_cancel_discards_input_without_a_write() {
    let owner = fixture();
    let mut fixture = start(owner.clone());
    open_dialog(&mut fixture.app);
    fixture.app.type_text(INPUT, URI).unwrap();
    fixture
        .app
        .wait_until("the typed uri is rendered", WAIT, |screen| {
            screen.input_text(INPUT).unwrap() == Some(URI)
        })
        .unwrap();
    fixture.app.press(CANCEL).unwrap();
    fixture.app.wait_for_gone(MODAL, WAIT).unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());

    open_dialog(&mut fixture.app);
    assert_eq!(fixture.app.screen().input_text(INPUT).unwrap(), Some(""));
    wait_for_text(
        &mut fixture.app,
        "the prompt returns after reopening",
        "Paste a share link to preview the decoded draft.",
    );
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_uri_import_preview_error_keeps_input_and_retries() {
    let owner = fixture();
    owner.refusals.lock().unwrap().push_back(Failure::new(
        ErrorCode::InvalidInput,
        "fixture share-link refusal",
        false,
    ));
    let mut fixture = start(owner.clone());
    open_dialog(&mut fixture.app);
    fixture.app.type_text(INPUT, URI).unwrap();
    fixture.app.press(SUBMIT).unwrap();
    fixture
        .app
        .wait_until("owner received the refused import", WAIT, |_| {
            owner.submitted.lock().unwrap().len() == 1
        })
        .unwrap();
    wait_for_text(
        &mut fixture.app,
        "the owner refusal reaches the dialog",
        "Share link was not decoded: fixture share-link refusal",
    );
    assert_eq!(fixture.app.screen().input_text(INPUT).unwrap(), Some(URI));
    assert!(fixture.app.screen().enabled(SUBMIT).unwrap());
    assert!(screen_has(fixture.app.screen(), "Retry"));
    assert!(
        owner
            .snapshot
            .lock()
            .unwrap()
            .protocol_studio
            .data
            .as_ref()
            .is_some_and(|studio| studio.uri_preview.is_none())
    );

    fixture.app.press(SUBMIT).unwrap();
    fixture
        .app
        .wait_until("owner received the retried import", WAIT, |_| {
            owner.submitted.lock().unwrap().len() == 2
        })
        .unwrap();
    wait_for_text(
        &mut fixture.app,
        "the retried import publishes the owner preview",
        "Share link preview published by the host",
    );
    wait_for_text(
        &mut fixture.app,
        "the retried preview shows the owner uri",
        URI,
    );
}
