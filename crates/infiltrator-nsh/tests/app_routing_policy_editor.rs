//! test-intent: behavior
//! Drive the mounted NSH App Routing policy editor against a synthetic owner:
//! mode and app rules travel through the typed owner intents and follow the
//! readback, a staged rule draft is cancelled without an owner write, a
//! refusal keeps the draft visible for retry, an explicit refresh asks the
//! owner for a fresh read, and an unsupported host publishes its typed reason
//! without offering policy writes.

use async_trait::async_trait;
use infiltrator_contract::app_routing::{AppRoutingMode, AppRoutingRule};
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{
    AppRoutingPageSnapshot, AppSnapshot, SurfaceSnapshot,
};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::{PageData, PageStatus};
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(5);
const MODE_ALL: &str = "id:routing-mode-all";
const MODE_PROXY: &str = "id:routing-mode-proxy";
const MODE_BYPASS: &str = "id:routing-mode-bypass";
const CHAT_BLOCK: &str = "id:routing-rule-com.example.chat-block";
const CHAT_DIRECT: &str = "id:routing-rule-com.example.chat-direct";
const RULE_DRAFT: &str = "id:routing-rule-draft";
const RULE_APPLY: &str = "id:routing-rule-apply";
const RULE_CANCEL: &str = "id:routing-rule-cancel";
const REFRESH: &str = "id:routing-refresh";
static BOOT: Mutex<()> = Mutex::new(());

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
    refusals: Mutex<VecDeque<Failure>>,
    reads: AtomicUsize,
}

fn app(id: &str, name: &str, process: &str, rule: AppRoutingRule) -> AppSnapshot {
    AppSnapshot {
        id: id.to_owned(),
        name: name.to_owned(),
        process_name: process.to_owned(),
        rule,
        is_system: false,
    }
}

fn routing_page(mode: AppRoutingMode) -> AppRoutingPageSnapshot {
    AppRoutingPageSnapshot {
        mode,
        include_system: false,
        apps: vec![
            app(
                "com.example.browser",
                "Example Browser",
                "example-browser",
                AppRoutingRule::Proxy,
            ),
            app(
                "com.example.chat",
                "Example Chat",
                "example-chat",
                AppRoutingRule::Direct,
            ),
        ],
        uwp_loopback: Default::default(),
    }
}

fn fixture() -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic app routing owner"),
    );
    snapshot.failure = None;
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("app-routing-policy-editor").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.session_token = Some(SessionToken::new(3));
    snapshot.core.failure = None;
    snapshot.revision = 21;
    snapshot.pages.app_routing = PageData::ready(routing_page(AppRoutingMode::ProxySelected));
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
        refusals: Mutex::new(VecDeque::new()),
        reads: AtomicUsize::new(0),
    })
}

fn unsupported_fixture() -> Arc<Owner> {
    let owner = fixture();
    {
        let mut snapshot = owner.snapshot.lock().unwrap();
        snapshot.pages.app_routing =
            PageData::unavailable(Failure::unsupported("this host cannot route applications"));
        snapshot.revision += 1;
    }
    owner
}

impl Owner {
    fn publish_policy(&self, mode: AppRoutingMode, rule: AppRoutingRule) {
        let mut snapshot = self.snapshot.lock().unwrap();
        let data = snapshot
            .pages
            .app_routing
            .data
            .as_mut()
            .expect("fixture routing page");
        data.mode = mode;
        data.apps
            .iter_mut()
            .find(|app| app.id == "com.example.chat")
            .expect("fixture chat app")
            .rule = rule;
        snapshot.revision += 1;
    }

    fn publish_ready(&self) {
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.pages.app_routing = PageData::ready(routing_page(AppRoutingMode::ProxySelected));
        snapshot.revision += 1;
    }
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        let snapshot = self.snapshot.lock().unwrap().clone();
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(snapshot)
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the app routing policy editor must submit the rendered Core scope");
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
        let observed_scope = self.snapshot.lock().unwrap().core.scope();
        if scope != observed_scope {
            return Err(PortError::Rejected(Failure::new(
                ErrorCode::InvalidState,
                "rendered scope does not match the owner scope",
                false,
            )));
        }
        if let Some(failure) = self.refusals.lock().unwrap().pop_front() {
            return Err(PortError::Rejected(failure));
        }
        match intent {
            CommandIntent::SetAppRoutingMode { mode } => {
                let mut snapshot = self.snapshot.lock().unwrap();
                let page = &mut snapshot.pages.app_routing;
                if !matches!(page.status, PageStatus::Ready | PageStatus::Empty) {
                    return Err(PortError::Rejected(Failure::unsupported(
                        "this host cannot route applications",
                    )));
                }
                let Some(data) = page.data.as_mut() else {
                    return Err(PortError::Rejected(Failure::new(
                        ErrorCode::InvalidState,
                        "routing page has no payload",
                        false,
                    )));
                };
                data.mode = mode;
                snapshot.revision += 1;
                Ok(CommandResult::Completed {
                    request_id: RequestId::new(snapshot.revision),
                })
            }
            CommandIntent::SetAppRule { app_id, rule } => {
                let mut snapshot = self.snapshot.lock().unwrap();
                let page = &mut snapshot.pages.app_routing;
                if !matches!(page.status, PageStatus::Ready | PageStatus::Empty) {
                    return Err(PortError::Rejected(Failure::unsupported(
                        "this host cannot route applications",
                    )));
                }
                let Some(data) = page.data.as_mut() else {
                    return Err(PortError::Rejected(Failure::new(
                        ErrorCode::InvalidState,
                        "routing page has no payload",
                        false,
                    )));
                };
                let Some(app) = data.apps.iter_mut().find(|app| app.id == app_id) else {
                    return Err(PortError::Rejected(Failure::new(
                        ErrorCode::InvalidInput,
                        "unknown application",
                        false,
                    )));
                };
                app.rule = rule;
                snapshot.revision += 1;
                Ok(CommandResult::Completed {
                    request_id: RequestId::new(snapshot.revision),
                })
            }
            other => panic!("unexpected owner command: {other:?}"),
        }
    }
}

struct Fixture {
    app: Headless,
    _boot: MutexGuard<'static, ()>,
}

fn start(owner: Arc<Owner>) -> Fixture {
    let boot = BOOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = Size {
        width: px(1180.),
        height: px(900.),
    };
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:shell-side-settings").unwrap();
    app.press("id:shell-side-settings").unwrap();
    app.wait_for("id:settings-link-cmd_nav_app_routing")
        .unwrap();
    app.press("id:settings-link-cmd_nav_app_routing").unwrap();
    app.wait_for("id:routing-summary").unwrap();
    app.wait_for("id:routing-feedback").unwrap();
    Fixture { app, _boot: boot }
}

fn screen_has(screen: &Screen, needle: &str) -> bool {
    screen.texts().iter().any(|text| text.contains(needle))
}

fn wait_for_text(app: &mut Headless, what: &str, needle: &str) {
    app.wait_until(what, WAIT, |screen| screen_has(screen, needle))
        .unwrap();
}

#[test]
fn mounted_app_routing_policy_editor_success_path() {
    let owner = fixture();
    let expected_scope = owner.snapshot.lock().unwrap().core.scope();
    let mut fixture = start(owner.clone());
    let screen = fixture.app.screen();
    assert!(screen.selected(MODE_PROXY).unwrap());
    assert!(screen_has(screen, "Routing policy observed from the host"));
    assert!(screen_has(
        screen,
        "App routing · Proxy selected apps only (2 configured apps)"
    ));

    fixture.app.press(MODE_ALL).unwrap();
    fixture
        .app
        .wait_until("owner received the mode intent", WAIT, |_| {
            owner.submitted.lock().unwrap().len() == 1
        })
        .unwrap();
    {
        let calls = owner.submitted.lock().unwrap();
        assert_eq!(calls[0].0, expected_scope);
        assert_eq!(
            calls[0].1,
            CommandIntent::SetAppRoutingMode {
                mode: AppRoutingMode::ProxyAll
            }
        );
    }
    wait_for_text(
        &mut fixture.app,
        "mode update reaches the feedback line",
        "Routing policy updated: Global Routing (All Apps Proxied)",
    );
    fixture
        .app
        .wait_until("owner mode readback is rendered", WAIT, |screen| {
            screen.selected(MODE_ALL).unwrap_or(false)
        })
        .unwrap();
    assert!(screen_has(
        fixture.app.screen(),
        "App routing · Global Routing (All Apps Proxied) (2 configured apps)"
    ));

    fixture.app.press(CHAT_BLOCK).unwrap();
    fixture.app.wait_for(RULE_DRAFT).unwrap();
    wait_for_text(
        &mut fixture.app,
        "staged rule names the app and rule",
        "Pending rule: Example Chat",
    );
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
    fixture.app.press(RULE_APPLY).unwrap();
    fixture
        .app
        .wait_until("owner received the rule intent", WAIT, |_| {
            owner.submitted.lock().unwrap().len() == 2
        })
        .unwrap();
    {
        let calls = owner.submitted.lock().unwrap();
        assert_eq!(calls[1].0, expected_scope);
        assert_eq!(
            calls[1].1,
            CommandIntent::SetAppRule {
                app_id: "com.example.chat".to_owned(),
                rule: AppRoutingRule::Block
            }
        );
    }
    fixture.app.wait_for_gone(RULE_DRAFT, WAIT).unwrap();
    wait_for_text(
        &mut fixture.app,
        "rule update reaches the feedback line",
        "Routing policy updated: Block",
    );
    fixture
        .app
        .wait_until("owner rule readback is rendered", WAIT, |screen| {
            screen.selected(CHAT_BLOCK).unwrap_or(false)
                && !screen.selected(CHAT_DIRECT).unwrap_or(true)
        })
        .unwrap();
}

#[test]
fn mounted_app_routing_policy_editor_cancel_path() {
    let owner = fixture();
    let mut fixture = start(owner.clone());
    assert!(fixture.app.screen().selected(CHAT_DIRECT).unwrap());

    fixture.app.press(CHAT_BLOCK).unwrap();
    fixture.app.wait_for(RULE_DRAFT).unwrap();
    wait_for_text(&mut fixture.app, "staged rule renders", "Pending rule:");
    fixture.app.press(RULE_CANCEL).unwrap();
    fixture.app.wait_for_gone(RULE_DRAFT, WAIT).unwrap();
    wait_for_text(
        &mut fixture.app,
        "cancel reports that nothing was written",
        "Draft rule discarded; no change was written",
    );
    assert!(fixture.app.screen().selected(CHAT_DIRECT).unwrap());
    assert!(!fixture.app.screen().selected(CHAT_BLOCK).unwrap());
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_app_routing_policy_editor_error_path() {
    let owner = fixture();
    owner.refusals.lock().unwrap().push_back(Failure::new(
        ErrorCode::Permission,
        "fixture routing write refused",
        false,
    ));
    let mut fixture = start(owner.clone());

    fixture.app.press(CHAT_BLOCK).unwrap();
    fixture.app.wait_for(RULE_DRAFT).unwrap();
    fixture.app.press(RULE_APPLY).unwrap();
    fixture
        .app
        .wait_until("owner received the refused rule write", WAIT, |_| {
            owner.submitted.lock().unwrap().len() == 1
        })
        .unwrap();
    wait_for_text(
        &mut fixture.app,
        "owner refusal reaches the feedback line",
        "Routing policy was not updated: fixture routing write refused",
    );
    assert!(fixture.app.screen().matches(RULE_DRAFT).unwrap());
    assert!(fixture.app.screen().enabled(RULE_APPLY).unwrap());
    assert!(fixture.app.screen().selected(CHAT_DIRECT).unwrap());
    assert!(!fixture.app.screen().selected(CHAT_BLOCK).unwrap());
    assert_eq!(
        owner.submitted.lock().unwrap()[0].1,
        CommandIntent::SetAppRule {
            app_id: "com.example.chat".to_owned(),
            rule: AppRoutingRule::Block
        }
    );

    fixture.app.press(RULE_APPLY).unwrap();
    fixture
        .app
        .wait_until("the retained draft retries the rule write", WAIT, |_| {
            owner.submitted.lock().unwrap().len() == 2
        })
        .unwrap();
    fixture.app.wait_for_gone(RULE_DRAFT, WAIT).unwrap();
    wait_for_text(
        &mut fixture.app,
        "the retried rule write succeeds",
        "Routing policy updated: Block",
    );
}

#[test]
fn mounted_app_routing_policy_editor_refresh_path() {
    let owner = fixture();
    let mut fixture = start(owner.clone());
    fixture.app.pause_clock().unwrap();
    let before = owner.reads.load(Ordering::SeqCst);

    owner.publish_policy(AppRoutingMode::BypassSelected, AppRoutingRule::Block);
    fixture.app.press(REFRESH).unwrap();
    wait_for_text(
        &mut fixture.app,
        "explicit refresh reports the fresh read",
        "Routing policy refreshed from the host",
    );
    fixture
        .app
        .wait_until("refreshed mode readback is selected", WAIT, |screen| {
            screen.selected(MODE_BYPASS).unwrap_or(false)
        })
        .unwrap();
    fixture
        .app
        .wait_until("refreshed rule readback is selected", WAIT, |screen| {
            screen.selected(CHAT_BLOCK).unwrap_or(false)
        })
        .unwrap();
    assert_eq!(owner.reads.load(Ordering::SeqCst), before + 1);
    assert!(owner.submitted.lock().unwrap().is_empty());
    assert!(screen_has(
        fixture.app.screen(),
        "App routing · Bypass selected apps; proxy the rest (2 configured apps)"
    ));
}

#[test]
fn mounted_app_routing_policy_editor_unsupported_path() {
    let owner = unsupported_fixture();
    let mut fixture = start(owner.clone());
    wait_for_text(
        &mut fixture.app,
        "unsupported reason is rendered",
        "this host cannot route applications",
    );
    assert!(screen_has(
        fixture.app.screen(),
        "Host unavailable · this host cannot route applications"
    ));
    assert!(!fixture.app.screen().matches(MODE_ALL).unwrap());
    assert!(!fixture.app.screen().matches(CHAT_BLOCK).unwrap());
    assert!(fixture.app.screen().matches(REFRESH).unwrap());
    assert!(fixture.app.screen().enabled(REFRESH).unwrap());
    assert!(owner.submitted.lock().unwrap().is_empty());

    owner.publish_ready();
    fixture.app.press(REFRESH).unwrap();
    fixture.app.wait_for(MODE_ALL).unwrap();
    wait_for_text(
        &mut fixture.app,
        "refresh recovers the published policy",
        "Routing policy refreshed from the host",
    );
    assert!(fixture.app.screen().selected(MODE_PROXY).unwrap());
    assert!(owner.submitted.lock().unwrap().is_empty());
}
