//! Exercise the real Logs viewport against an in-memory host only.
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::logs::LogStreamState;
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::{LogSnapshot, LogsPageSnapshot, SurfaceSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::Failure;
use lurker_core_contract::page::{PageData, PageStatus};
use lurker_core_ports::error::PortError;
use nsh_core::prelude::px;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::Arc;

struct LogHost;

#[async_trait::async_trait]
impl NshHost for LogHost {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        let mut snapshot = SurfaceSnapshot::unavailable(
            SurfaceKind::NshDesktop,
            HostKind::Desktop,
            Failure::unsupported("test host"),
        );
        snapshot.pages.logs = PageData {
            status: PageStatus::Ready,
            data: Some(LogsPageSnapshot {
                stream: LogStreamState::Live,
                total_entries: 60,
                active_level: None,
                // Repeated messages must still occupy separate rows.
                entries: (1..=60)
                    .map(|id| LogSnapshot {
                        id,
                        raw: None,
                        timestamp: "12:00:00".into(),
                        level: "info".into(),
                        tag: "test".into(),
                        message: "tick".into(),
                    })
                    .collect(),
            }),
        };
        Ok(snapshot)
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        Err(PortError::Failed("read-only host".into()))
    }
}

#[test]
fn logs_follow_the_tail_unless_scrolled_away_or_locked() {
    let mut app = {
        queue_host(Arc::new(LogHost));
        Headless::start(EngineConfig::new(Root::of::<infiltrator_nsh::App>())).unwrap()
    };
    app.wait_for("核心概览").unwrap();
    app.press("运行日志").unwrap();
    app.wait_for("滚屏锁定").unwrap();
    let viewport = "id:log-viewport";
    app.scroll(viewport, px(-80.0)).unwrap();
    app.wait_for("恢复滚屏").unwrap();
    app.press("恢复滚屏").unwrap();
    app.wait_for("滚屏锁定").unwrap();
    let error = app.scroll(viewport, px(10.0)).unwrap_err();
    assert!(error.contains("cannot scroll by"), "{error}");

    app.press("滚屏锁定").unwrap();
    app.wait_for("恢复滚屏").unwrap();
    app.scroll(viewport, px(-80.0)).unwrap();
    app.scroll(viewport, px(100.0)).unwrap();
    app.wait_for("恢复滚屏").unwrap();
    app.press("恢复滚屏").unwrap();
    app.wait_for("滚屏锁定").unwrap();
}
