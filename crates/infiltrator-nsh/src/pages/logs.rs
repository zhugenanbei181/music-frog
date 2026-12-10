//! The Logs page: the ring-buffer entries from the host's logs
//! snapshot, with the stream state line above them. Read-only in this
//! slice: level filtering, search, pause and export are not wired yet
//! and are deliberately absent. Entries render in snapshot order,
//! newest observations last exactly as the owner published them.

use infiltrator_contract::logs::LogStreamState;
use infiltrator_contract::surface_snapshot::{LogSnapshot, SurfaceSnapshot};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::store;

pub(crate) fn logs() -> NavPage {
    let heading = store::tr("nav_logs");
    let rows = computed(move || {
        let snapshot = store::snapshot();
        rows_for(&store::locale(), snapshot.as_ref())
    });
    nav_page()
        .title(heading.clone())
        .header(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .p_3()
                .border_b_1()
                .border_b_color(move || theme().border)
                .child(
                    text(move || store::tr("nav_logs"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                ),
        )
        .child(
            view()
                .flex_1()
                .gap_2()
                .p_4()
                .child(
                    text(move || {
                        let snapshot = store::snapshot();
                        summary_line(&store::locale(), snapshot.as_ref())
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(
                    text(move || {
                        let snapshot = store::snapshot();
                        stream_line(&store::locale(), snapshot.as_ref())
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(each(
                    move || rows.get(),
                    |row: &Row| row.key(),
                    |row, _depth| {
                        let Row { label, detail } = row.get_untracked();
                        view()
                            .flex_col()
                            .gap_1()
                            .px_3()
                            .py_1()
                            .child(text(label).text_color(move || theme().muted_foreground))
                            .child(text(detail).text_color(move || theme().foreground))
                    },
                )),
        )
}

/// One log entry line: time/level/tag header plus the message (or the
/// retained raw line when the owner published no parsed message).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    label: String,
    detail: String,
}

impl Row {
    fn key(&self) -> String {
        format!("log:{}:{}", self.label, self.detail)
    }
}

/// Buffer summary from the snapshot's own entry count.
fn summary_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let page = &snapshot.pages.logs;
    let Some(data) = page.data.as_ref() else {
        return match &page.status {
            PageStatus::Failed { failure } => {
                format!(
                    "{}: {}",
                    lang.text("shell_readout_unknown"),
                    failure.message
                )
            }
            _ => lang.text("shell_readout_unknown").into_owned(),
        };
    };
    interpolate(
        lang.text("logs_buffer_summary").as_ref(),
        &[("count", &data.total_entries.to_string())],
    )
}

/// The stream state line, with the owner's failure reason appended
/// verbatim on the states that carry one.
fn stream_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let Some(data) = snapshot.pages.logs.data.as_ref() else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    match &data.stream {
        LogStreamState::Live => lang.text("logs_stream_live").into_owned(),
        LogStreamState::Connecting => lang.text("logs_stream_connecting").into_owned(),
        LogStreamState::Reconnecting(failure) => {
            format!(
                "{}: {}",
                lang.text("logs_stream_reconnecting"),
                failure.message
            )
        }
        LogStreamState::Failed(failure) | LogStreamState::Unsupported(failure) => {
            format!(
                "{}: {}",
                lang.text("logs_stream_unavailable"),
                failure.message
            )
        }
        LogStreamState::Idle | LogStreamState::Cancelled => {
            lang.text("logs_stream_idle").into_owned()
        }
    }
}

/// Every entry row in snapshot order; an empty buffer says so with
/// the shared empty copy.
fn rows_for(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let Some(data) = snapshot.pages.logs.data.as_ref() else {
        return Vec::new();
    };
    if data.entries.is_empty() {
        return vec![Row {
            label: lang.text("logs_no_realtime_records").into_owned(),
            detail: String::new(),
        }];
    }
    data.entries.iter().map(row_for).collect()
}

fn row_for(entry: &LogSnapshot) -> Row {
    let mut header_parts: Vec<&str> = Vec::new();
    for part in [&entry.timestamp, &entry.level, &entry.tag] {
        let part = part.trim();
        if !part.is_empty() {
            header_parts.push(part);
        }
    }
    let detail = if !entry.message.trim().is_empty() {
        entry.message.clone()
    } else {
        entry.raw.clone().unwrap_or_default()
    };
    Row {
        label: header_parts.join(" "),
        detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use infiltrator_contract::surface_snapshot::LogsPageSnapshot;
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::page::PageData;

    fn entry(id: u64, message: &str) -> LogSnapshot {
        LogSnapshot {
            id,
            raw: None,
            timestamp: "12:00:00".to_owned(),
            level: "info".to_owned(),
            tag: "core".to_owned(),
            message: message.to_owned(),
        }
    }

    fn fixture_snapshot() -> SurfaceSnapshot {
        let mut snapshot = SurfaceSnapshot::unavailable(
            SurfaceKind::NshDesktop,
            HostKind::Desktop,
            Failure::unsupported("test host"),
        );
        snapshot.pages.logs = PageData {
            status: PageStatus::Ready,
            data: Some(LogsPageSnapshot {
                stream: LogStreamState::Live,
                total_entries: 2,
                active_level: None,
                entries: vec![entry(1, "started"), entry(2, "ready")],
            }),
        };
        snapshot
    }

    #[test]
    fn rows_carry_time_level_tag_and_message_in_order() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot));
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].label, "12:00:00 info core");
        assert_eq!(rows[0].detail, "started");
        assert_eq!(rows[1].detail, "ready");
        assert!(summary_line("zh-CN", Some(&snapshot)).contains('2'));
        assert_eq!(
            stream_line("zh-CN", Some(&snapshot)),
            Lang("zh-CN").text("logs_stream_live")
        );
    }

    #[test]
    fn a_failed_stream_reports_its_failure_reason() {
        let mut snapshot = fixture_snapshot();
        if let Some(data) = snapshot.pages.logs.data.as_mut() {
            data.stream = LogStreamState::Failed(Failure::unsupported("controller gone"));
        }
        let line = stream_line("zh-CN", Some(&snapshot));
        assert!(line.contains("controller gone"), "{line}");
    }

    #[test]
    fn without_a_snapshot_the_page_is_honestly_empty() {
        assert!(rows_for("zh-CN", None).is_empty());
        assert_eq!(
            summary_line("zh-CN", None),
            Lang("zh-CN").text("shell_readout_unknown")
        );
    }
}
