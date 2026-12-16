//! test-intent: behavior
//! Replay the mounted Logs page. Only the owner is replaced; no network,
//! proxy process, external log file, or filesystem export is involved.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::logs::LogStreamState;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{LogSnapshot, LogsPageSnapshot, SurfaceSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::Command;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::{Size, px};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

const WAIT: Duration = Duration::from_secs(4);
const FIELD_PLACEHOLDER: &str = "text:/正则.*过滤/";
const DNS: &str = "DNS cache primed";
const WARN: &str = "upstream queue slow";
const TLS: &str = "TLS peer refused";
const FRESH: &str = "DNS next owner initialized";
static BOOT: Mutex<()> = Mutex::new(());

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    calls: Sender<Call>,
    terminals: AtomicU64,
}

struct Call {
    scope: Option<CoreScope>,
    intent: CommandIntent,
    reply: oneshot::Sender<CommandResult>,
}

impl Call {
    fn complete(self) {
        self.reply
            .send(CommandResult::Completed {
                request_id: RequestId(1),
            })
            .unwrap();
    }
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the Logs workbench must use the installed host and rendered scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        assert!(matches!(
            intent,
            CommandIntent::SetLogLevelFilter { .. } | CommandIntent::ClearLogs
        ));
        let (reply, result) = oneshot::channel();
        self.calls
            .send(Call {
                scope,
                intent,
                reply,
            })
            .unwrap();
        let result = result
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
    field: String,
    _boot: MutexGuard<'static, ()>,
}

impl Fixture {
    fn open() -> Self {
        let _boot = BOOT.lock().unwrap_or_else(|error| error.into_inner());
        let (calls, submitted) = channel();
        let owner = Arc::new(Owner {
            snapshot: Mutex::new(snapshot()),
            calls,
            terminals: AtomicU64::new(0),
        });
        queue_host(owner.clone());
        let mut config = EngineConfig::new(Root::of::<App>());
        config.environment.os = Os::Linux;
        config.environment.idiom = Idiom::Desktop;
        let mut app = Headless::start(config).unwrap();
        app.set_viewport(Size {
            width: px(1160.),
            height: px(840.),
        })
        .unwrap();
        app.wait_for("运行日志").unwrap();
        app.press("运行日志").unwrap();
        app.wait_for("● 日志流 · 实时").unwrap();
        app.wait_for(FIELD_PLACEHOLDER).unwrap();
        let field = format!("view:{}", app.screen().id(FIELD_PLACEHOLDER).unwrap());
        Self {
            app,
            owner,
            calls: submitted,
            field,
            _boot,
        }
    }

    fn set(&self, update: impl FnOnce(&mut SurfaceSnapshot)) {
        let mut s = self.owner.snapshot.lock().unwrap();
        update(&mut s);
        s.revision += 1;
    }

    fn publish_logs(&self, page: PageData<LogsPageSnapshot>) {
        self.set(|s| s.pages.logs = page);
    }

    fn search(&mut self, pattern: &str) {
        self.app.clear(&self.field).unwrap();
        self.app.type_text(&self.field, pattern).unwrap();
        assert_eq!(
            self.app.screen().input_field_text(&self.field).unwrap(),
            Some(pattern)
        );
    }

    fn see(&mut self, selector: &str) {
        self.app.wait_for_within(selector, WAIT).unwrap();
    }

    fn gone(&mut self, selector: &str) {
        self.app.wait_for_gone(selector, WAIT).unwrap();
    }

    fn selected(&self, selector: &str) -> bool {
        self.app
            .screen()
            .accessibility(Some(selector))
            .unwrap()
            .unwrap()
            .selected
    }

    fn owner_call(&self, intent: CommandIntent) -> Call {
        let call = self.calls.recv_timeout(WAIT).expect("one owner command");
        assert_eq!(call.intent, intent);
        assert_eq!(call.scope, self.owner.snapshot.lock().unwrap().core.scope());
        call
    }

    fn wait_for_owner_terminals(&mut self, count: u64) {
        // A reply with no new snapshot is not supposed to redraw the screen.
        let deadline = Instant::now() + WAIT;
        while self.owner.terminals.load(Ordering::SeqCst) < count {
            assert!(
                Instant::now() < deadline,
                "owner did not return {count} results"
            );
            self.app.next_change(Duration::from_millis(20)).unwrap();
        }
        let _ = self.app.settle();
    }

    fn no_calls(&self) {
        assert!(
            self.calls.try_recv().is_err(),
            "a local interaction submitted an owner command"
        );
    }
}

fn snapshot() -> SurfaceSnapshot {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("fixture provides logs only"),
    );
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::concord(),
        CoreInstanceId::new("logs-headless").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 2;
    snapshot.core.session_token = Some(SessionToken::new(7));
    snapshot.pages.logs = initial(None);
    snapshot
}

fn row(id: u64, level: &str, message: &str) -> LogSnapshot {
    LogSnapshot {
        id,
        raw: None,
        timestamp: "12:00:00".into(),
        level: level.into(),
        tag: "fixture".into(),
        message: message.into(),
    }
}

fn page(level: Option<&str>, total: usize, rows: Vec<LogSnapshot>) -> LogsPageSnapshot {
    LogsPageSnapshot {
        stream: LogStreamState::Live,
        total_entries: total,
        active_level: level.map(str::to_owned),
        entries: rows,
    }
}

fn initial(level: Option<&str>) -> PageData<LogsPageSnapshot> {
    let mut entries = vec![row(2, "warn", WARN), row(3, "error", TLS)];
    if level.is_none() {
        entries.insert(0, row(1, "info", DNS));
    }
    PageData::ready(page(level, 3, entries))
}

#[test]
fn logs_level_selection_waits_for_owner_readback_and_follow_controls_stay_local() {
    const ALL: &str = "role:button[全部]";
    const WARNING: &str = "role:button[WARN]";
    let mut fixture = Fixture::open();
    fixture.see(DNS);
    fixture.see(WARN);
    fixture.see(TLS);
    assert!(fixture.selected(ALL));
    assert!(!fixture.selected(WARNING));

    fixture.app.press(WARNING).unwrap();
    let request = fixture.owner_call(CommandIntent::SetLogLevelFilter {
        level: Some("WARN".into()),
    });
    assert!(fixture.selected(ALL), "pressing does not confirm a filter");
    request.complete();
    fixture.wait_for_owner_terminals(1);
    assert!(
        fixture.selected(ALL),
        "a command receipt is not owner readback"
    );
    fixture.see(DNS);
    fixture.publish_logs(initial(Some("warn")));
    fixture.gone(DNS);
    fixture.see(WARN);
    fixture.see(TLS);
    assert!(
        fixture.selected(WARNING),
        "the owner publishes the selection"
    );

    // The scroll lock controls the view, not the owner's log buffer.
    fixture.app.press("滚屏锁定").unwrap();
    fixture.see("恢复滚屏");
    fixture.app.press("恢复滚屏").unwrap();
    fixture.see("滚屏锁定");
    fixture.no_calls();
}

#[test]
fn logs_keyboard_clears_search_and_returns_to_typing_without_clearing_the_buffer() {
    let mut fixture = Fixture::open();
    fixture.search("dNs");
    fixture.see("匹配 1 条，共 3 条日志");
    fixture.see(DNS);
    fixture.gone(WARN);
    fixture.gone(TLS);
    fixture.no_calls();

    fixture.app.press_key("Tab").unwrap();
    fixture.see("role:button[清除搜索]");
    fixture.see("role:button[清空日志]");
    let field = fixture.app.screen().id(&fixture.field).unwrap();
    let start = fixture.app.screen().commands().len();
    fixture.app.press_key("Enter").unwrap();
    fixture.gone("role:button[清除搜索]");
    fixture.see(DNS);
    fixture.see(WARN);
    fixture.see(TLS);
    assert_eq!(
        fixture
            .app
            .screen()
            .input_field_text(&fixture.field)
            .unwrap(),
        Some("")
    );
    assert!(
        fixture.app.screen().commands()[start..]
            .iter()
            .any(|(node, command)| { *node == field && matches!(command, Command::Focus) }),
        "the Clear control must hand the keyboard back to the search field"
    );
    fixture.app.press_key("d").unwrap();
    assert_eq!(
        fixture
            .app
            .screen()
            .input_field_text(&fixture.field)
            .unwrap(),
        Some("d")
    );
    fixture.no_calls();
}

#[test]
fn logs_search_distinguishes_no_match_invalid_pattern_and_an_empty_buffer() {
    let mut fixture = Fixture::open();
    fixture.search("neverfixture");
    fixture.see("没有匹配的日志");
    fixture.gone(DNS);
    fixture.gone(WARN);
    fixture.gone(TLS);

    fixture.search("[unclosed");
    fixture.see("text:/无法应用正则表达式.*regex parse error/s");
    fixture.gone("没有匹配的日志");
    fixture.gone(DNS);
    fixture.search("neverfixture");
    fixture.see("没有匹配的日志");

    fixture.publish_logs(PageData::empty(page(None, 0, Vec::new())));
    fixture.see("暂无实时日志记录");
    fixture.gone("没有匹配的日志");
    assert_eq!(
        fixture
            .app
            .screen()
            .input_field_text(&fixture.field)
            .unwrap(),
        Some("neverfixture"),
    );
    fixture.no_calls();
}

#[test]
fn logs_search_shows_an_unavailable_source_instead_of_a_match_miss() {
    let mut fixture = Fixture::open();
    fixture.search("dNs");
    fixture.see(DNS);
    fixture.publish_logs(PageData::failed(Failure::new(
        ErrorCode::Network,
        "fixture log owner offline",
        true,
    )));
    fixture.gone(DNS);
    fixture.see("text:/fixture log owner offline/");
    fixture.see("日志观测已失效");
    fixture.gone("没有匹配的日志");
    fixture.no_calls();
}

#[test]
fn logs_search_survives_refresh_locale_and_source_changes_without_old_rows() {
    let mut fixture = Fixture::open();
    fixture.search("dNs|tLs");
    fixture.see("匹配 2 条，共 3 条日志");
    fixture.see(DNS);
    fixture.see(TLS);
    fixture.gone(WARN);
    fixture.publish_logs(PageData::ready(page(
        None,
        4,
        vec![
            row(1, "info", DNS),
            row(2, "warn", WARN),
            row(3, "error", TLS),
            row(4, "warn", "unmatched new observation"),
        ],
    )));
    fixture.see("匹配 2 条，共 4 条日志");
    fixture.gone("unmatched new observation");

    fixture.set(|snapshot| {
        snapshot.language_settings.preference = Some(LanguagePreference::English);
    });
    fixture.see("2 matches in 4 log records");
    fixture.see(DNS);
    fixture.see(TLS);
    fixture.set(|s| {
        s.core.generation += 1;
        s.core.session_token = Some(SessionToken::new(8));
        s.pages.logs = PageData::ready(page(None, 1, vec![row(1, "info", FRESH)]));
    });
    fixture.see(FRESH);
    fixture.see("1 matches in 1 log records");
    fixture.gone(DNS);
    fixture.gone(TLS);
    assert_eq!(
        fixture
            .app
            .screen()
            .input_field_text(&fixture.field)
            .unwrap(),
        Some("dNs|tLs"),
    );
    fixture.no_calls();
}
