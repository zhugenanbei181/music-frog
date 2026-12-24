//! The Logs page: the ring-buffer entries from the host's logs
//! snapshot, with the stream state line above them. Search matches
//! through the shared regex fold over the snapshot's entries; the
//! level switcher writes the owner's level filter back as a typed
//! intent and reads the selection from the owner's active-level
//! readback (the snapshot's entries already arrive level-filtered
//! by the owner). Export runs the shared log-export actions state
//! machine behind an inline panel. The shared follow policy drives
//! the scroll viewport on content or viewport size changes.
//! Entries render in snapshot order, newest observations last
//! exactly as the owner published them.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::logs::{LogLevel, LogStreamState};
use infiltrator_contract::surface_snapshot::{LogSnapshot, SurfaceSnapshot};
use infiltrator_presentation::log_page_model::{LogLevelFilter, LogsPageModel};
use infiltrator_presentation::log_search::LogSearchOutcome;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use lurker_ui_presentation::log_follow::LogFollowState;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};
use std::collections::HashSet;

use crate::components::field::bare_input;
use crate::components::page_body::{CardHeight, list_body, list_card, page_body_frame};
use crate::components::ui;
use crate::components::ui_widgets;
use crate::store;

#[path = "logs_export.rs"]
mod log_export;

pub(crate) fn logs() -> NavPage {
    let heading = store::tr("nav_logs");
    let viewport = element_ref();
    let follow = signal_with(LogFollowState::default(), SignalEquals::Never);
    let query = signal(String::new());
    let export = log_export::ExportWorkbench::new();
    let rows = computed(move || {
        let snapshot = store::snapshot();
        rows_for(&store::locale(), snapshot.as_ref(), &query.get())
    });
    let current_level =
        computed(move || store::snapshot().and_then(|snapshot| published_level(&snapshot)));
    let has_data = computed(move || {
        store::snapshot().is_some_and(|snapshot| snapshot.pages.logs.data.is_some())
    });
    nav_page().title(heading.clone()).child(
        page_body_frame()
            .gap_0()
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
            .child(search_controls(query))
            .child(level_switcher(current_level))
            .child(
                text(move || {
                    let locale = store::locale();
                    let pattern = query.get();
                    store::read(|snapshot| search_status_line(&locale, snapshot, &pattern))
                })
                .text_color(move || theme().muted_foreground),
            )
            .child(
                when(
                    move || has_data.get(),
                    move || {
                        view()
                            .flex_row()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                button()
                                    .test_id("logs-follow-toggle")
                                    .on_press(move || {
                                        follow.update(LogFollowState::toggle_follow);
                                        follow_tail(viewport, follow);
                                    })
                                    .px_3()
                                    .py(px(5.0))
                                    .rounded(px(999.0))
                                    .bg(|| theme().card)
                                    .border_1()
                                    .border_color(|| theme().border)
                                    .child(ui_widgets::action_label(
                                        if follow.with(LogFollowState::should_follow) {
                                            IconSemantic::ChevronDown
                                        } else {
                                            IconSemantic::Pin
                                        },
                                        TextRole::Caption,
                                        || theme().foreground,
                                        move || store::tr(follow.with(LogFollowState::label_key)),
                                    )),
                            )
                            .child(export.control())
                            .child(
                                button()
                                    .test_id("logs-clear")
                                    .on_press(|| dispatch_intent(clear_intent()))
                                    .px_3()
                                    .py(px(5.0))
                                    .rounded(px(999.0))
                                    .bg(|| ui::tint(ui::Tone::Danger))
                                    .border_1()
                                    .border_color(|| ui::tone_border(ui::Tone::Danger))
                                    .child(ui_widgets::action_label(
                                        IconSemantic::Delete,
                                        TextRole::Caption,
                                        || ui::tone_ink(ui::Tone::Danger),
                                        || store::tr("logs_clear_buffer"),
                                    )),
                            )
                    },
                )
                .otherwise(view),
            )
            .child(export.panel())
            .child(
                // The list is the page body: the card fills what the
                // controls above leave, and entries scroll inside it.
                list_card(CardHeight::PageBody).child(
                    list_body("log-viewport")
                        .element_ref(&viewport)
                        .on_scroll(move |event: &ScrollEvent| {
                            follow.update(|state| {
                                state.observe_viewport(
                                    event.offset.y.0,
                                    event.content_size.height.0,
                                    event.size.height.0,
                                )
                            });
                        })
                        .on_layout(move |_: &Bounds<Points>| follow_tail(viewport, follow))
                        .child(
                            view()
                                .flex_col()
                                .on_layout(move |_: &Bounds<Points>| follow_tail(viewport, follow))
                                .child(each(
                                    move || rows.get(),
                                    |row: &Row| row.key(),
                                    |row, _depth| {
                                        let Row { label, detail, .. } = row.get_untracked();
                                        let mut parts = label.split_whitespace();
                                        let ts = parts.next().unwrap_or_default().to_owned();
                                        let lvl = parts.next().unwrap_or_default().to_owned();
                                        let tag = parts.collect::<Vec<_>>().join(" ");
                                        let tone = ui::log_level_tone(&lvl);
                                        let mut meta =
                                            view().flex_row().flex_wrap().items_center().gap_2();
                                        if !ts.is_empty() {
                                            meta = meta.child(
                                                text(ts)
                                                    .text_size(ui::role_size(TextRole::Micro))
                                                    .text_color(move || theme().muted_foreground),
                                            );
                                        }
                                        if !lvl.is_empty() {
                                            meta = meta.child(ui::badge(lvl.to_uppercase(), tone));
                                        }
                                        if !tag.is_empty() {
                                            meta = meta.child(
                                                text(tag)
                                                    .text_size(ui::role_size(TextRole::Micro))
                                                    .text_color(move || theme().muted_foreground),
                                            );
                                        }
                                        view()
                                            .flex_col()
                                            .gap_1()
                                            .px_3()
                                            .py_2()
                                            .border_b_1()
                                            .border_b_color(move || theme().border)
                                            .child(meta)
                                            .child(when(
                                                {
                                                    let has_detail = !detail.is_empty();
                                                    move || has_detail
                                                },
                                                {
                                                    let detail = detail.clone();
                                                    move || {
                                                        text(detail.clone())
                                                            .text_color(move || theme().foreground)
                                                    }
                                                },
                                            ))
                                    },
                                )),
                        ),
                ),
            ),
    )
}

fn follow_tail(viewport: ElementRef, follow: Signal<LogFollowState>) {
    if follow.with_untracked(LogFollowState::should_follow) {
        viewport.scroll_to_end(false);
    }
}

/// A local reset sits next to the query and hands typing focus back. The
/// separate buffer action is the only control here that submits ClearLogs.
fn search_controls(query: Signal<String>) -> impl IntoElement {
    let field = element_ref();
    let label = || store::tr("logs_search_input_label");
    view()
        .flex_col()
        .gap_1()
        .min_w(px(0.0))
        .child(
            text(label)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(ui_widgets::search_capsule(
                    bare_input()
                        .test_id("logs-search")
                        .element_ref(&field)
                        .label(label)
                        .value(move || query.get())
                        .on_change(move |text: &str| query.set(text.to_owned()))
                        .placeholder(|| store::tr("logs_regex_placeholder"))
                        .min_w(px(0.0))
                        .py_2(),
                ))
                .child(when(
                    move || query.with(|value| !value.is_empty()),
                    move || {
                        button()
                            .on_press(move || {
                                query.set(String::new());
                                field.focus();
                            })
                            .rounded(|| theme().radius)
                            .bg(|| theme().sidebar_accent)
                            .focus_visible(|style| {
                                style.ring(px(2.0)).ring_color(|| theme().foreground)
                            })
                            .px_3()
                            .py_2()
                            .child(
                                text(|| store::tr("logs_search_clear"))
                                    .text_color(|| theme().foreground),
                            )
                    },
                )),
        )
}

/// One log entry line: time/level/tag header plus the message (or the
/// retained raw line when the owner published no parsed message).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    id: Option<u64>,
    label: String,
    detail: String,
}

impl Row {
    fn key(&self) -> String {
        format!("log:{:?}:{}:{}", self.id, self.label, self.detail)
    }
}

/// The level choices; the owner's published filter is selected and
/// a press writes exactly that choice back as a typed intent.
/// "All" is the absence of a level, never a guessed one.
fn level_switcher(current_level: Memo<Option<LogLevel>>) -> impl IntoElement {
    let mut switcher = ui_widgets::segmented_track();
    switcher = switcher.child(level_button(None, current_level));
    for level in LogLevel::ALL {
        switcher = switcher.child(level_button(Some(level), current_level));
    }
    switcher
}

fn level_button(
    choice: Option<LogLevel>,
    current_level: Memo<Option<LogLevel>>,
) -> impl IntoElement {
    ui_widgets::segmented_item(
        move || match choice {
            Some(level) => level.label().to_owned(),
            None => store::tr("logs_level_all"),
        },
        move || current_level.get() == choice,
        || false,
        move || dispatch_intent(level_intent(choice)),
    )
}

fn dispatch_intent(intent: CommandIntent) {
    spawn(async move {
        if let Err(error) = store::dispatch(intent).await {
            log::warn!("nsh logs: dispatch failed: {error}");
        }
    });
}

/// The typed intent that clears the retained log buffer.
fn clear_intent() -> CommandIntent {
    CommandIntent::ClearLogs
}

/// The typed level-filter intent for one switcher press. The wire
/// value is the level's own label, exactly what the owner parses
/// back on readback.
fn level_intent(choice: Option<LogLevel>) -> CommandIntent {
    CommandIntent::SetLogLevelFilter {
        level: choice.map(|level| level.label().to_string()),
    }
}

/// The owner's published level filter, read back from the snapshot.
/// An identifier naming no level is no filter, never a guessed one.
fn published_level(snapshot: &SurfaceSnapshot) -> Option<LogLevel> {
    let data = snapshot.pages.logs.data.as_ref()?;
    LogLevelFilter::from_active_level(data.active_level.as_deref()).level()
}

/// The shared search fold over exactly the page this snapshot
/// carries, fenced by the snapshot's own generation and token.
fn folded_search(snapshot: Option<&SurfaceSnapshot>, query: &str) -> LogsPageModel {
    let mut model = LogsPageModel::default();
    if let Some(snapshot) = snapshot {
        model.observe(
            snapshot.core.generation,
            snapshot.core.session_token,
            &snapshot.pages.logs,
        );
    }
    model.edit_query(query);
    model
}

/// The search status line: the shared fold's typed outcome in the
/// shared copy. An empty query renders nothing.
fn search_status_line(locale: &str, snapshot: Option<&SurfaceSnapshot>, query: &str) -> String {
    let lang = Lang(locale);
    if query.trim().is_empty() {
        return String::new();
    }
    match folded_search(snapshot, query).search_outcome() {
        LogSearchOutcome::InvalidPattern { reason } => interpolate(
            lang.text("logs_search_invalid_detail").as_ref(),
            &[("reason", &reason)],
        ),
        LogSearchOutcome::Results { matched, source } => interpolate(
            lang.text("logs_search_results").as_ref(),
            &[
                ("matched", &matched.to_string()),
                ("count", &source.to_string()),
            ],
        ),
        LogSearchOutcome::NoMatches { .. } => lang.text("logs_search_no_matches").into_owned(),
        LogSearchOutcome::NoRecords => lang.text("logs_no_realtime_records").into_owned(),
        LogSearchOutcome::SourceUnavailable => lang.text("logs_search_unavailable").into_owned(),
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

/// Every visible entry row in snapshot order: the shared search
/// fold decides visibility, this page only renders the surviving
/// entries. An empty buffer says so with the shared empty copy.
fn rows_for(locale: &str, snapshot: Option<&SurfaceSnapshot>, query: &str) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let Some(data) = snapshot.pages.logs.data.as_ref() else {
        return Vec::new();
    };
    if data.entries.is_empty() {
        return if query.trim().is_empty() {
            vec![Row {
                id: None,
                label: lang.text("logs_no_realtime_records").into_owned(),
                detail: String::new(),
            }]
        } else {
            Vec::new()
        };
    }
    let visible: HashSet<u64> = folded_search(Some(snapshot), query)
        .rows()
        .iter()
        .filter(|row| row.visible)
        .map(|row| row.id)
        .collect();
    data.entries
        .iter()
        .filter(|entry| visible.contains(&entry.id))
        .map(row_for)
        .collect()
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
        id: Some(entry.id),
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

    fn entry_at(id: u64, level: &str, message: &str) -> LogSnapshot {
        LogSnapshot {
            level: level.to_owned(),
            ..entry(id, message)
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
        let rows = rows_for("zh-CN", Some(&snapshot), "");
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
        assert!(rows_for("zh-CN", None, "").is_empty());
        assert_eq!(
            summary_line("zh-CN", None),
            Lang("zh-CN").text("shell_readout_unknown")
        );
    }

    #[test]
    fn search_keeps_only_matching_entries() {
        let mut snapshot = fixture_snapshot();
        if let Some(data) = snapshot.pages.logs.data.as_mut() {
            data.entries.push(entry_at(3, "error", "connect failed"));
            data.total_entries = 3;
        }
        let rows = rows_for("zh-CN", Some(&snapshot), "connect");
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].detail, "connect failed");
        assert_eq!(rows_for("zh-CN", Some(&snapshot), "core").len(), 3);
        assert_eq!(
            rows_for("zh-CN", Some(&snapshot), "started|connect").len(),
            2
        );
        assert!(rows_for("zh-CN", Some(&snapshot), "zzz-nothing").is_empty());
    }

    #[test]
    fn invalid_pattern_matches_nothing_and_the_status_says_why() {
        let snapshot = fixture_snapshot();
        assert!(rows_for("zh-CN", Some(&snapshot), "(").is_empty());
        let line = search_status_line("zh-CN", Some(&snapshot), "(");
        assert!(line.contains("正则表达式"), "{line}");
        let none = search_status_line("zh-CN", Some(&snapshot), "zzz-nothing");
        assert_eq!(none, Lang("zh-CN").text("logs_search_no_matches"));
        let matched = search_status_line("zh-CN", Some(&snapshot), "started");
        assert!(matched.contains('1'), "{matched}");
        assert_eq!(search_status_line("zh-CN", Some(&snapshot), ""), "");
    }

    #[test]
    fn log_ui_intents_carry_the_owner_identifier() {
        assert_eq!(clear_intent(), CommandIntent::ClearLogs);
        match level_intent(None) {
            CommandIntent::SetLogLevelFilter { level } => assert_eq!(level, None),
            other => panic!("expected a level-filter intent: {other:?}"),
        }
        match level_intent(Some(LogLevel::Warn)) {
            CommandIntent::SetLogLevelFilter { level } => {
                assert_eq!(level.as_deref(), Some("WARN"))
            }
            other => panic!("expected a level-filter intent: {other:?}"),
        }
    }

    #[test]
    fn published_level_reads_back_only_named_levels() {
        assert_eq!(published_level(&fixture_snapshot()), None);
        let mut warned = fixture_snapshot();
        if let Some(data) = warned.pages.logs.data.as_mut() {
            data.active_level = Some("warn".to_owned());
        }
        assert_eq!(published_level(&warned), Some(LogLevel::Warn));
        let mut bogus = fixture_snapshot();
        if let Some(data) = bogus.pages.logs.data.as_mut() {
            data.active_level = Some("bogus".to_owned());
        }
        assert_eq!(
            published_level(&bogus),
            None,
            "an identifier naming no level is no filter"
        );
    }
}
