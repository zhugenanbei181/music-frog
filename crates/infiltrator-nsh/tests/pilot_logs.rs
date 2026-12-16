//! Native log-tail replay: the installed host publishes new observations
//! while the real page is active. Mounted text is not enough: Headless
//! matches off-screen scroll content, so assert actual viewport geometry.
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::logs::LogStreamState;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{LogSnapshot, LogsPageSnapshot, SurfaceSnapshot};
use infiltrator_nsh::App;
use infiltrator_nsh::SURFACE;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::Failure;
use lurker_core_contract::page::PageData;
use lurker_core_ports::error::PortError;
use nsh_core::prelude::px;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const VIEWPORT: &str = "id:log-viewport";
const LOCK: &str = "滚屏锁定";
const RESUME: &str = "恢复滚屏";
const FIRST_TAIL: u64 = 60;
const NEXT_TAIL: u64 = 76;
const DEADLINE: Duration = Duration::from_secs(3);
static BOOT: Mutex<()> = Mutex::new(());

struct LiveOwner {
    entries: Mutex<Vec<LogSnapshot>>,
}

impl LiveOwner {
    fn append_through(&self, newest: u64) {
        let mut entries = self.entries.lock().unwrap();
        let start = entries.last().map_or(1, |entry| entry.id + 1);
        entries.extend((start..=newest).map(|id| LogSnapshot {
            id,
            raw: None,
            timestamp: "12:00:00".into(),
            level: "info".into(),
            tag: "headless".into(),
            message: label(id),
        }));
    }
}

#[async_trait::async_trait]
impl NshHost for LiveOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        let mut snapshot =
            SurfaceSnapshot::unavailable(SURFACE, HostKind::Desktop, Failure::unsupported("test"));
        let entries = self.entries.lock().unwrap().clone();
        snapshot.pages.logs = PageData::ready(LogsPageSnapshot {
            stream: LogStreamState::Live,
            total_entries: entries.len(),
            active_level: None,
            entries,
        });
        Ok(snapshot)
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("viewing, scrolling and following must not submit to the owner: {intent:?}")
    }
}

fn label(id: u64) -> String {
    format!("native-log-{id:03}")
}

fn row(id: u64) -> String {
    format!("text:{}", label(id))
}

fn start() -> (MutexGuard<'static, ()>, Headless, Arc<LiveOwner>) {
    let lock = BOOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let host = Arc::new(LiveOwner {
        entries: Mutex::new(Vec::new()),
    });
    host.append_through(FIRST_TAIL);
    queue_host(host.clone());
    let mut app = Headless::start(EngineConfig::new(Root::of::<App>())).unwrap();
    app.wait_for("核心概览").unwrap();
    app.press("运行日志").unwrap();
    app.wait_for("● 日志流 · 实时").unwrap();
    wait_for_tail(&mut app, FIRST_TAIL);
    assert!(app.shows(LOCK));
    (lock, app, host)
}

fn wait_for_tail(app: &mut Headless, id: u64) {
    let selector = row(id);
    app.wait_until(
        "the last published log is inside the viewport",
        DEADLINE,
        |screen| {
            screen.layout(&selector).unwrap().is_some_and(|layout| {
                !layout.hidden && !layout.clipped && layout.bounds.size.height.0 > 0.0
            })
        },
    )
    .unwrap();
    // A layout check and the scroll boundary jointly rule out simply
    // mounting the new view, or scrolling just near the end.
    let error = app.scroll(VIEWPORT, px(10.0)).unwrap_err();
    assert!(error.contains("cannot scroll by"), "{error}");
}

fn position(app: &Headless, id: u64) -> f32 {
    app.screen()
        .layout(&row(id))
        .unwrap()
        .unwrap()
        .bounds
        .origin
        .y
        .0
}

fn append_and_observe(app: &mut Headless, host: &LiveOwner, tail: u64) {
    host.append_through(tail);
    app.wait_for_within(&format!("运行日志 · 环形缓冲区共 {tail} 行日志"), DEADLINE)
        .unwrap();
    app.wait_for_within(&row(tail), DEADLINE).unwrap();
}

fn assert_stayed(app: &Headless, previous: f32) {
    let current = position(app, FIRST_TAIL);
    assert!(
        (previous - current).abs() < 0.5,
        "viewport jumped from {previous} to {current}"
    );
    assert!(
        app.screen()
            .layout(&row(NEXT_TAIL))
            .unwrap()
            .unwrap()
            .clipped
    );
    assert!(app.shows(RESUME));
}

#[test]
fn logs_scroll_lock_follows_real_stream_growth() {
    let (_boot, mut app, host) = start();
    let before = position(&app, FIRST_TAIL);
    append_and_observe(&mut app, &host, NEXT_TAIL);
    wait_for_tail(&mut app, NEXT_TAIL);
    assert!(app.shows(LOCK));
    assert!(position(&app, FIRST_TAIL) < before - 200.0);
}

#[test]
fn logs_scroll_lock_keeps_history_on_growth_and_resume_catches_the_tail() {
    let (_boot, mut app, host) = start();
    let at_end = position(&app, FIRST_TAIL);
    app.scroll(VIEWPORT, px(-260.0)).unwrap();
    app.wait_for(RESUME).unwrap();
    let away = position(&app, FIRST_TAIL);
    assert!(away > at_end + 100.0);
    append_and_observe(&mut app, &host, NEXT_TAIL);
    assert_stayed(&app, away);

    app.press(RESUME).unwrap();
    wait_for_tail(&mut app, NEXT_TAIL);
    assert!(app.shows(LOCK));
    append_and_observe(&mut app, &host, NEXT_TAIL + 8);
    wait_for_tail(&mut app, NEXT_TAIL + 8);
}

#[test]
fn logs_scroll_lock_explicitly_holds_the_old_tail_through_growth() {
    let (_boot, mut app, host) = start();
    app.press(LOCK).unwrap();
    app.wait_for(RESUME).unwrap();
    let locked = position(&app, FIRST_TAIL);
    append_and_observe(&mut app, &host, NEXT_TAIL);
    assert_stayed(&app, locked);

    // Arriving at the end manually must not unlock an explicit lock.
    app.scroll(VIEWPORT, px(1800.0)).unwrap();
    wait_for_tail(&mut app, NEXT_TAIL);
    assert!(app.shows(RESUME));
    let locked_again = position(&app, NEXT_TAIL);
    append_and_observe(&mut app, &host, NEXT_TAIL + 8);
    assert!((position(&app, NEXT_TAIL) - locked_again).abs() < 0.5);
    assert!(
        app.screen()
            .layout(&row(NEXT_TAIL + 8))
            .unwrap()
            .unwrap()
            .clipped
    );

    app.press(RESUME).unwrap();
    wait_for_tail(&mut app, NEXT_TAIL + 8);
    assert!(app.shows(LOCK));
}
