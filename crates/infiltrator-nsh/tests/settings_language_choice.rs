//! test-intent: behavior
//! Drive the mounted NSH Settings language switcher against a synthetic
//! owner: the typed SetLanguage intent reaches the rendered Core scope,
//! failure/refresh/retry follow the owner readback, and Tab focus gives the
//! unselected language option a visible affordance that Enter activates.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{px, size};
use nsh_core::platform::{Idiom, Os};
use nsh_core::time::Clock;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(5);
const SETTINGS: &str = "id:shell-side-settings";
const ENGLISH_ZH: &str = "role:button[英语]";
const ENGLISH_EN: &str = "role:button[English]";
const SIMPLIFIED_ZH: &str = "role:button[简体中文]";
const FAILURE_LINE: &str = "text:未观测: fixture language store refused";
const FAILURE_REASON: &str = "fixture language store refused";

#[derive(Clone)]
enum Reply {
    Accept,
    Reject(Failure),
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    calls: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
    reply: Mutex<Reply>,
}

impl Owner {
    fn recover_language(&self) {
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.language_settings.preference = Some(LanguagePreference::SimplifiedChinese);
        snapshot.language_settings.can_persist = true;
        snapshot.language_settings.failure = None;
        snapshot.revision += 1;
    }
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("language choices must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.calls
            .lock()
            .unwrap()
            .push((scope.clone(), intent.clone()));
        let CommandIntent::SetLanguage { preference } = intent else {
            panic!("the language switcher must only set the language, got {intent:?}");
        };
        let reply = self.reply.lock().unwrap().clone();
        let mut snapshot = self.snapshot.lock().unwrap();
        assert_eq!(scope, snapshot.core.scope());
        match reply {
            Reply::Reject(failure) => {
                snapshot.language_settings.preference = None;
                snapshot.language_settings.can_persist = false;
                snapshot.language_settings.failure = Some(failure.clone());
                snapshot.revision += 1;
                Ok(CommandResult::Rejected {
                    request_id: RequestId(snapshot.revision),
                    failure,
                })
            }
            Reply::Accept => {
                snapshot.language_settings.preference = Some(preference);
                snapshot.language_settings.can_persist = true;
                snapshot.language_settings.failure = None;
                snapshot.revision += 1;
                Ok(CommandResult::Completed {
                    request_id: RequestId(snapshot.revision),
                })
            }
        }
    }
}

fn fixture(reply: Reply) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic language settings owner"),
    );
    snapshot.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("language-choice-fixture").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 30;
    snapshot.core.session_token = Some(SessionToken::new(9));
    snapshot.core.failure = None;
    snapshot.revision = 12;
    snapshot.language_settings.preference = Some(LanguagePreference::SimplifiedChinese);
    snapshot.language_settings.can_persist = true;
    snapshot.language_settings.failure = None;
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        calls: Mutex::new(Vec::new()),
        reply: Mutex::new(reply),
    })
}

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = size(px(1180.0), px(860.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for(SETTINGS).unwrap();
    app.press(SETTINGS).unwrap();
    app.wait_until(
        "the published language readback is enabled",
        WAIT,
        |screen| {
            screen
                .accessibility_state(ENGLISH_ZH)
                .is_ok_and(|state| !state.disabled)
        },
    )
    .unwrap();
    app
}

fn reveal_in_settings(app: &mut Headless, selector: &str) {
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
        panic!("{selector} is not inside the real Settings scroll view");
    };
    let (scroll, viewport, center) = actual_layout(app.screen());
    if !viewport.contains(&center) {
        app.scroll(&format!("view:{scroll}"), center.y - viewport.center().y)
            .unwrap();
    }
    let (_, viewport, center) = actual_layout(app.screen());
    assert!(
        viewport.contains(&center),
        "{selector} center {center:?} is still outside Settings viewport {viewport:?}"
    );
}

fn press_visible(app: &mut Headless, selector: &str) {
    reveal_in_settings(app, selector);
    app.press(selector).unwrap();
}

fn call_count(owner: &Owner) -> usize {
    owner.calls.lock().unwrap().len()
}

#[test]
fn mounted_language_choice_dispatches_the_typed_preference_and_renders_the_new_locale() {
    let owner = fixture(Reply::Accept);
    let expected_scope = owner.snapshot.lock().unwrap().core.scope();
    let mut app = start(owner.clone());
    assert!(
        app.screen()
            .accessibility_state(SIMPLIFIED_ZH)
            .unwrap()
            .selected
    );

    press_visible(&mut app, ENGLISH_ZH);
    app.wait_until("the owner received the language choice", WAIT, |_| {
        call_count(&owner) == 1
    })
    .unwrap();
    {
        let calls = owner.calls.lock().unwrap();
        assert_eq!(calls[0].0, expected_scope);
        assert_eq!(
            calls[0].1,
            CommandIntent::SetLanguage {
                preference: LanguagePreference::English,
            }
        );
    }
    app.wait_for("text:Interface language").unwrap();
    app.wait_until("the English option is selected", WAIT, |screen| {
        screen
            .accessibility_state(ENGLISH_EN)
            .is_ok_and(|state| state.selected)
    })
    .unwrap();
}

#[test]
fn mounted_language_choice_failure_refreshes_then_retries_the_same_choice() {
    let owner = fixture(Reply::Reject(Failure::new(
        ErrorCode::Network,
        FAILURE_REASON,
        true,
    )));
    let expected_scope = owner.snapshot.lock().unwrap().core.scope();
    let mut app = start(owner.clone());

    press_visible(&mut app, ENGLISH_ZH);
    app.wait_until("the owner received the refused choice", WAIT, |_| {
        call_count(&owner) == 1
    })
    .unwrap();
    assert_eq!(
        owner.calls.lock().unwrap()[0].1,
        CommandIntent::SetLanguage {
            preference: LanguagePreference::English,
        }
    );
    app.wait_for(FAILURE_LINE).unwrap();
    assert!(
        app.screen()
            .accessibility_state(ENGLISH_ZH)
            .unwrap()
            .disabled
    );

    owner.recover_language();
    app.run_for(Duration::from_millis(1200)).unwrap();
    app.wait_for_gone(FAILURE_LINE, WAIT).unwrap();
    app.wait_until(
        "the recovered readback re-enables the choice",
        WAIT,
        |screen| {
            screen
                .accessibility_state(ENGLISH_ZH)
                .is_ok_and(|state| !state.disabled)
        },
    )
    .unwrap();

    *owner.reply.lock().unwrap() = Reply::Accept;
    press_visible(&mut app, ENGLISH_ZH);
    app.wait_until("the owner received the retried choice", WAIT, |_| {
        call_count(&owner) == 2
    })
    .unwrap();
    {
        let calls = owner.calls.lock().unwrap();
        assert_eq!(calls[1].0, expected_scope);
        assert_eq!(
            calls[1].1,
            CommandIntent::SetLanguage {
                preference: LanguagePreference::English,
            }
        );
    }
    app.wait_for("text:Interface language").unwrap();
    app.wait_for_gone(&format!("text:{FAILURE_REASON}"), WAIT)
        .unwrap();
    app.wait_until("the retried English option is selected", WAIT, |screen| {
        screen
            .accessibility_state(ENGLISH_EN)
            .is_ok_and(|state| state.selected)
    })
    .unwrap();
}

#[test]
fn mounted_language_choice_tab_focus_shows_a_visible_ring_and_enter_applies_it() {
    let owner = fixture(Reply::Accept);
    let mut app = start(owner.clone());
    let initial = app
        .screen()
        .view_style(ENGLISH_ZH)
        .unwrap()
        .unwrap()
        .background_color;
    let mut reached = false;
    for _ in 0..128 {
        app.press_key("Tab").unwrap();
        let background = app
            .screen()
            .view_style(ENGLISH_ZH)
            .unwrap()
            .unwrap()
            .background_color;
        if background != initial {
            reached = true;
            break;
        }
    }
    assert!(
        reached,
        "Tab never gave the unselected language option a visible focus affordance"
    );
    app.press_key("Enter").unwrap();
    app.wait_until(
        "the owner received the keyboard language choice",
        WAIT,
        |_| call_count(&owner) == 1,
    )
    .unwrap();
    assert_eq!(
        owner.calls.lock().unwrap()[0].1,
        CommandIntent::SetLanguage {
            preference: LanguagePreference::English,
        }
    );
    app.wait_for("text:Interface language").unwrap();
}
