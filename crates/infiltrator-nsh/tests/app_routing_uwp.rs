//! test-intent: behavior
//! Mounted NSH App Routing UWP controls: scan, bulk exemptions, per-package
//! toggles and search dispatch only typed intents on the rendered Core scope.
//! Synthetic owner only; no Windows host, registry, file or process.

use async_trait::async_trait;
use infiltrator_contract::app_routing::AppRoutingMode;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{AppRoutingPageSnapshot, SurfaceSnapshot};
use infiltrator_contract::uwp::{UwpLoopbackSnapshot, UwpPackageSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(5);
const SCAN: &str = "id:uwp-scan";
const EXEMPT_ALL: &str = "id:uwp-exempt-all";
const CLEAR_ALL: &str = "id:uwp-clear-all";
const SEARCH: &str = "id:uwp-search";
const PACKAGE_ONE: &str = "id:uwp-package-SID-1";
const PACKAGE_TWO: &str = "id:uwp-package-SID-2";
static BOOT: Mutex<()> = Mutex::new(());

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
}

fn package(sid: &str, name: &str, family: &str, exempt: bool) -> UwpPackageSnapshot {
    UwpPackageSnapshot {
        sid: sid.into(),
        display_name: name.into(),
        package_family_name: family.into(),
        loopback_exempt: exempt,
    }
}

fn fixture(loopback: UwpLoopbackSnapshot) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic UWP owner"),
    );
    snapshot.failure = None;
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("app-routing-uwp").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.session_token = Some(SessionToken::new(3));
    snapshot.core.failure = None;
    snapshot.revision = 21;
    snapshot.pages.app_routing = PageData::ready(AppRoutingPageSnapshot {
        mode: AppRoutingMode::ProxySelected,
        include_system: false,
        apps: Vec::new(),
        uwp_loopback: loopback,
    });
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
    })
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("UWP controls must submit the rendered Core scope");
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
        let observed = self.snapshot.lock().unwrap().core.scope();
        if scope != observed {
            return Err(PortError::Rejected(Failure::new(
                ErrorCode::InvalidState,
                "rendered scope does not match the owner scope",
                false,
            )));
        }
        Ok(CommandResult::Completed {
            request_id: RequestId::new(1),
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
    Fixture { app, _boot: boot }
}

fn wait_for_submissions(app: &mut Headless, owner: &Arc<Owner>, count: usize) {
    app.wait_until("owner received the expected UWP command", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == count
    })
    .unwrap();
}

fn assert_scope(scope: Option<CoreScope>, expected: &Option<CoreScope>) {
    assert_eq!(scope.as_ref(), expected.as_ref());
}

#[test]
fn mounted_uwp_controls_dispatch_scan_bulk_and_package_intents() {
    let owner = fixture(UwpLoopbackSnapshot::supported(
        7,
        vec![
            package("SID-1", "Example Player", "org.example.player", false),
            package("SID-2", "Example Reader", "org.example.reader", true),
        ],
    ));
    let expected_scope = owner.snapshot.lock().unwrap().core.scope();
    let mut fixture = start(owner.clone());
    let screen = fixture.app.screen();
    assert!(screen.matches(SCAN).unwrap());
    assert!(screen.matches(EXEMPT_ALL).unwrap());
    assert!(screen.matches(CLEAR_ALL).unwrap());
    assert!(screen.matches(PACKAGE_ONE).unwrap());
    assert!(screen.matches(PACKAGE_TWO).unwrap());

    fixture.app.press(SCAN).unwrap();
    wait_for_submissions(&mut fixture.app, &owner, 1);
    fixture.app.press(EXEMPT_ALL).unwrap();
    wait_for_submissions(&mut fixture.app, &owner, 2);
    fixture.app.press(CLEAR_ALL).unwrap();
    wait_for_submissions(&mut fixture.app, &owner, 3);
    fixture.app.press(PACKAGE_ONE).unwrap();
    wait_for_submissions(&mut fixture.app, &owner, 4);
    fixture.app.press(PACKAGE_TWO).unwrap();
    wait_for_submissions(&mut fixture.app, &owner, 5);

    let submitted = owner.submitted.lock().unwrap().clone();
    assert_eq!(submitted.len(), 5);
    let intents: Vec<_> = submitted.iter().map(|(_, intent)| intent.clone()).collect();
    assert_eq!(
        intents,
        vec![
            CommandIntent::ScanUwpApps,
            CommandIntent::SetAllUwpExemptions { exempt: true },
            CommandIntent::SetAllUwpExemptions { exempt: false },
            CommandIntent::SetUwpAppExemption {
                sid: "SID-1".into(),
                exempt: true,
            },
            CommandIntent::SetUwpAppExemption {
                sid: "SID-2".into(),
                exempt: false,
            },
        ]
    );
    for (scope, _) in submitted {
        assert_scope(scope, &expected_scope);
    }
}

#[test]
fn mounted_uwp_search_filters_the_visible_packages_without_an_owner_write() {
    let owner = fixture(UwpLoopbackSnapshot::supported(
        7,
        vec![
            package("SID-1", "Example Player", "org.example.player", false),
            package("SID-2", "Example Reader", "org.example.reader", true),
        ],
    ));
    let mut fixture = start(owner.clone());
    fixture.app.clear(SEARCH).unwrap();
    fixture.app.type_text(SEARCH, "reader").unwrap();
    fixture
        .app
        .wait_until("search narrows the UWP package list", WAIT, |screen| {
            screen.matches(PACKAGE_TWO).unwrap() && !screen.matches(PACKAGE_ONE).unwrap()
        })
        .unwrap();
    fixture.app.clear(SEARCH).unwrap();
    fixture
        .app
        .wait_until("clearing search restores all packages", WAIT, |screen| {
            screen.matches(PACKAGE_ONE).unwrap() && screen.matches(PACKAGE_TWO).unwrap()
        })
        .unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_uwp_controls_are_hidden_when_the_owner_reports_unsupported() {
    let owner = fixture(UwpLoopbackSnapshot::unsupported(
        2,
        "UWP loopback is unavailable in this fixture",
    ));
    let fixture = start(owner.clone());
    let screen = fixture.app.screen();
    assert!(!screen.matches(SCAN).unwrap());
    assert!(!screen.matches(EXEMPT_ALL).unwrap());
    assert!(!screen.matches(CLEAR_ALL).unwrap());
    assert!(!screen.matches(PACKAGE_ONE).unwrap());
    assert!(owner.submitted.lock().unwrap().is_empty());
}
