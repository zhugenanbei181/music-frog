//! test-intent: behavior
//! Drive the mounted NSH desktop command palette over the shared catalogue.
//! The palette only lists page destinations and opens local routes; it sends
//! no owner command and renders only the published language copy.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::command_catalogue::ShellPage;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_core::time::Clock;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(5);
const OPEN: &str = "id:shell-navigation-search";
const PREVIEW: &str = "id:shell-navigation-preview";
const QUERY: &str = "id:shell-navigation-query";
const EMPTY: &str = "id:shell-navigation-empty";
const LOGS_RESULT: &str = "id:shell-navigation-result-nav.logs";

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    reads: AtomicUsize,
    writes: AtomicUsize,
}

impl Owner {
    fn observe(&self, edit: impl FnOnce(&mut SurfaceSnapshot)) {
        let mut snapshot = self.snapshot.lock().unwrap();
        edit(&mut snapshot);
    }
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        Err(PortError::PermissionDenied(
            "synthetic command palette is read-only".into(),
        ))
    }
}

fn snapshot(language: LanguagePreference) -> SurfaceSnapshot {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("the local command palette fixture has no real runtime"),
    );
    snapshot.language_settings.preference = Some(language);
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("command-palette-fixture").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.session_token = Some(SessionToken::new(1));
    snapshot
}

fn mount(language: LanguagePreference) -> (Headless, Arc<Owner>) {
    let owner = Arc::new(Owner {
        snapshot: Mutex::new(snapshot(language)),
        reads: AtomicUsize::new(0),
        writes: AtomicUsize::new(0),
    });
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.viewport = Size {
        width: px(1180.0),
        height: px(780.0),
    };
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:shell-workspace").unwrap();
    app.wait_until("synthetic owner was read", WAIT, |_| {
        owner.reads.load(Ordering::SeqCst) > 0
    })
    .unwrap();
    (app, owner)
}

fn open_palette(app: &mut Headless) {
    app.wait_for(OPEN).unwrap();
    app.press(OPEN).unwrap();
    app.wait_for(PREVIEW).unwrap();
    app.wait_for(QUERY).unwrap();
}

#[test]
fn mounted_command_palette_lists_every_page_destination() {
    let (mut app, owner) = mount(LanguagePreference::English);
    open_palette(&mut app);
    app.wait_for("id:shell-navigation-result-nav.licenses")
        .unwrap();

    let nodes = app.screen().layout_nodes();
    let mut listed: Vec<String> = nodes
        .iter()
        .filter(|node| !node.hidden)
        .filter_map(|node| node.test_id.as_deref().map(str::to_owned))
        .filter(|id| id.starts_with("shell-navigation-result-"))
        .collect();
    listed.sort();
    let mut expected: Vec<String> = ShellPage::ALL
        .iter()
        .map(|page| format!("shell-navigation-result-nav.{}", page.id()))
        .collect();
    expected.sort();
    assert_eq!(
        listed, expected,
        "the palette lists exactly the shared page destinations"
    );
    assert!(
        listed
            .iter()
            .all(|id| !id.contains("action.") && !id.contains("theme.")),
        "mutations and appearance commands must never be palette destinations"
    );

    // A real mutation command name leaves the palette empty.
    app.type_text(QUERY, "Restart Core Service").unwrap();
    app.wait_for(EMPTY).unwrap();
    app.wait_for("text:No matching pages").unwrap();
    assert_eq!(owner.writes.load(Ordering::SeqCst), 0);
}

#[test]
fn mounted_command_palette_uses_the_published_language_copy() {
    let (mut app, owner) = mount(LanguagePreference::SimplifiedChinese);
    open_palette(&mut app);
    app.wait_for("text:页面导航").unwrap();
    app.wait_for("text:前往 运行日志").unwrap();

    app.type_text(QUERY, "zz-no-page").unwrap();
    app.wait_for(EMPTY).unwrap();
    app.wait_for("text:没有匹配的页面").unwrap();

    app.press_key("Ctrl+a").unwrap();
    app.type_text(QUERY, "运行日志").unwrap();
    app.wait_for(LOGS_RESULT).unwrap();
    app.wait_for("text:前往 运行日志").unwrap();
    assert_eq!(owner.writes.load(Ordering::SeqCst), 0);
}

#[test]
fn mounted_command_palette_refreshes_labels_without_stale_rows() {
    let (mut app, owner) = mount(LanguagePreference::English);
    open_palette(&mut app);
    app.wait_for("text:Page navigation").unwrap();
    app.type_text(QUERY, "zz-no-page").unwrap();
    app.wait_for("text:No matching pages").unwrap();

    owner.observe(|snapshot| {
        snapshot.language_settings.preference = Some(LanguagePreference::SimplifiedChinese);
        snapshot.revision += 1;
    });
    // Cross the owner mirror poll while the palette stays open.
    app.run_for(Duration::from_millis(1200)).unwrap();
    app.wait_for("text:页面导航").unwrap();
    app.wait_for("text:没有匹配的页面").unwrap();
    assert_eq!(app.screen().input_text(QUERY).unwrap(), Some("zz-no-page"));
    assert!(!app.screen().matches("text:No matching pages").unwrap());

    // Editing after the refresh matches the new locale rather than stale rows.
    app.press_key("Ctrl+a").unwrap();
    app.type_text(QUERY, "运行日志").unwrap();
    app.wait_for(LOGS_RESULT).unwrap();
    app.wait_for("text:前往 运行日志").unwrap();
    assert_eq!(owner.writes.load(Ordering::SeqCst), 0);
}
