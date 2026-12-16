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

use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::logs::{LogLevel, LogStreamState};
use infiltrator_contract::surface_snapshot::{LogSnapshot, SurfaceSnapshot};
use infiltrator_presentation::log_export_actions::{LogExportActions, LogExportPending};
use infiltrator_presentation::log_export_projection::project_log_export;
use infiltrator_presentation::log_page_model::{LogLevelFilter, LogsPageModel};
use infiltrator_presentation::log_search::LogSearchOutcome;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::page::PageStatus;
use lurker_core_ports::error::PortError;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use lurker_ui_presentation::log_follow::LogFollowState;
use nsh_base::{button, input, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};
use std::collections::HashSet;

use crate::store;

pub(crate) fn logs() -> NavPage {
    let heading = store::tr("nav_logs");
    let viewport = element_ref();
    let follow = signal_with(LogFollowState::default(), SignalEquals::Never);
    let query = signal(String::new());
    let export = signal(LogExportActions::default());
    let page = Owner::current();
    let rows = computed(move || {
        let snapshot = store::snapshot();
        rows_for(&store::locale(), snapshot.as_ref(), &query.get())
    });
    let current_level =
        computed(move || store::snapshot().and_then(|snapshot| published_level(&snapshot)));
    let has_data = computed(move || {
        store::snapshot().is_some_and(|snapshot| snapshot.pages.logs.data.is_some())
    });
    nav_page()
        .title(heading.clone())
        .header(
            view()
                .flex_row()
                .flex_wrap()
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
                                        .on_press(move || {
                                            follow.update(LogFollowState::toggle_follow);
                                            follow_tail(viewport, follow);
                                        })
                                        .px_3()
                                        .py_1()
                                        .rounded(move || theme().radius)
                                        .bg(move || theme().sidebar_accent)
                                        .child(
                                            text(move || {
                                                store::tr(follow.with(LogFollowState::label_key))
                                            })
                                            .text_color(move || theme().foreground),
                                        ),
                                )
                                .child(
                                    button()
                                        .on_press(move || {
                                            page.run(|| transition(export, LogExportActions::show))
                                        })
                                        .px_3()
                                        .py_1()
                                        .rounded(move || theme().radius)
                                        .bg(move || theme().sidebar_accent)
                                        .child(
                                            text(move || store::tr("logs_export_action"))
                                                .text_color(move || theme().foreground),
                                        ),
                                )
                                .child(
                                    button()
                                        .on_press(|| dispatch_intent(clear_intent()))
                                        .px_3()
                                        .py_1()
                                        .rounded(move || theme().radius)
                                        .bg(move || theme().sidebar_accent)
                                        .child(
                                            text(move || store::tr("logs_clear_buffer"))
                                                .text_color(move || theme().foreground),
                                        ),
                                )
                        },
                    )
                    .otherwise(view),
                )
                .child(
                    when(
                        move || export.get().is_open(),
                        move || dynamic(move || export_panel(export, page)),
                    )
                    .otherwise(view),
                )
                .child(
                    scroll()
                        .element_ref(&viewport)
                        .test_id("log-viewport")
                        .flex_1()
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
                                .gap_2()
                                .on_layout(move |_: &Bounds<Points>| follow_tail(viewport, follow))
                                .child(each(
                                    move || rows.get(),
                                    |row: &Row| row.key(),
                                    |row, _depth| {
                                        let Row { label, detail, .. } = row.get_untracked();
                                        view()
                                            .flex_col()
                                            .gap_1()
                                            .px_3()
                                            .py_1()
                                            .child(
                                                text(label)
                                                    .text_color(move || theme().muted_foreground),
                                            )
                                            .child(
                                                text(detail).text_color(move || theme().foreground),
                                            )
                                    },
                                )),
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
                .child(
                    input()
                        .element_ref(&field)
                        .label(label)
                        .value(move || query.get())
                        .on_change(move |text: &str| query.set(text.to_owned()))
                        .placeholder(|| store::tr("logs_regex_placeholder"))
                        .style_with(|style| style.placeholder_color(|| theme().card_foreground))
                        .bg(|| theme().card)
                        .text_color(|| theme().card_foreground)
                        .border_1()
                        .border_color(|| theme().muted_foreground)
                        .rounded(|| theme().radius)
                        .focus_visible(|style| {
                            style.ring(px(2.0)).ring_color(|| theme().card_foreground)
                        })
                        .flex_1()
                        .min_w(px(0.0))
                        .px_3()
                        .py_2(),
                )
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
    let mut switcher = view().flex_row().flex_wrap().gap_2();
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
    button()
        .selected(move || current_level.get() == choice)
        .on_press(move || dispatch_intent(level_intent(choice)))
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(
            text(move || match choice {
                Some(level) => level.label().to_owned(),
                None => store::tr("logs_level_all"),
            })
            .text_color(move || theme().foreground),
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

/// Fold one dispatch result into the output the shared export
/// state machine validates. A rejection carries its typed failure
/// through; any other host failure, or a result with no produced
/// output, becomes an honest failure instead of a guessed success.
fn output_of(result: Result<CommandResult, PortError>) -> Result<CommandOutput, Failure> {
    match result {
        Err(PortError::Rejected(failure)) => Err(failure),
        Err(other) => Err(Failure::new(ErrorCode::NotReady, other.to_string(), true)),
        Ok(CommandResult::Produced { output, .. }) => Ok(*output),
        Ok(_) => Err(Failure::new(
            ErrorCode::NotReady,
            "command produced no output",
            true,
        )),
    }
}

/// Drive one pending export step: dispatch its intent, then fold
/// the typed result back into the shared actions state machine.
fn run_pending(export: Signal<LogExportActions>, pending: LogExportPending) {
    spawn(async move {
        let result = output_of(store::dispatch(pending.intent.clone()).await);
        export.update(|actions| {
            actions.finish(pending.operation, result);
        });
    });
}

/// Apply one shared transition (show/confirm/cancel/retry) and run
/// the pending intent it produced, if any.
fn transition(
    export: Signal<LogExportActions>,
    step: fn(&mut LogExportActions) -> Option<LogExportPending>,
) {
    let mut pending = None;
    export.update(|actions| {
        pending = step(actions);
    });
    if let Some(pending) = pending {
        run_pending(export, pending);
    }
}

/// The inline export panel: the shared projection's status,
/// details and receipt path, with its confirm/retry/cancel-close
/// availability. Pending phases render no action buttons.
fn export_panel(export: Signal<LogExportActions>, page: Owner) -> impl IntoElement {
    let model = export.get();
    let projection = project_log_export(&model, &Lang(&store::locale()));
    let has_receipt = model.receipt().is_some();
    let mut panel = view()
        .flex_col()
        .gap_2()
        .px_3()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(
            text(move || store::tr("logs_export_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(text(projection.status).text_color(move || theme().foreground));
    if !projection.details.is_empty() {
        panel = panel.child(text(projection.details).text_color(move || theme().muted_foreground));
    }
    if !projection.path.is_empty() {
        panel = panel.child(text(projection.path).text_color(move || theme().muted_foreground));
    }
    let mut actions = view().flex_row().flex_wrap().gap_2();
    if projection.close {
        let label_key = if has_receipt {
            "logs_export_close"
        } else {
            "logs_export_cancel"
        };
        actions = actions.child(
            button()
                .on_press(move || page.run(|| transition(export, LogExportActions::cancel)))
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .child(text(move || store::tr(label_key)).text_color(move || theme().foreground)),
        );
    }
    if projection.confirm {
        actions = actions.child(
            button()
                .on_press(move || page.run(|| transition(export, LogExportActions::confirm)))
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(
                    text(move || store::tr("logs_export_confirm"))
                        .text_color(move || theme().foreground),
                ),
        );
    }
    if projection.retry {
        actions = actions.child(
            button()
                .on_press(move || page.run(|| transition(export, LogExportActions::retry)))
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(
                    text(move || store::tr("logs_export_retry"))
                        .text_color(move || theme().foreground),
                ),
        );
    }
    panel.child(actions)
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
    use infiltrator_contract::log_export::LogExportIdentity;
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
    fn level_intent_carries_the_owner_identifier() {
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

    fn export_identity() -> LogExportIdentity {
        use infiltrator_contract::logs::LogSession;
        use lurker_core_contract::session::SessionToken;
        LogExportIdentity {
            session: LogSession::new(7, SessionToken::new(52)),
            sequence: 1,
            sha256: "a".repeat(64),
        }
    }

    #[test]
    fn dispatch_results_fold_into_typed_export_outputs() {
        use infiltrator_contract::command::RequestId;
        use infiltrator_contract::log_export::LogExportSummary;

        assert_eq!(clear_intent(), CommandIntent::ClearLogs);

        let summary = LogExportSummary {
            identity: export_identity(),
            records: 2,
            bytes: 40,
            first_record: Some(1),
            last_record: Some(2),
        };
        let produced = output_of(Ok(CommandResult::Produced {
            request_id: RequestId::new(19),
            output: Box::new(CommandOutput::LogExportPrepared(summary.clone())),
        }));
        assert_eq!(produced.unwrap(), CommandOutput::LogExportPrepared(summary));

        let failure = Failure::unsupported("no export owner");
        assert_eq!(
            output_of(Err(PortError::Rejected(failure.clone()))),
            Err(failure)
        );
        assert!(
            output_of(Ok(CommandResult::Accepted {
                request_id: RequestId::new(19),
            }))
            .is_err(),
            "a result without produced output is no success"
        );
        assert!(
            output_of(Err(PortError::Failed("host gone".to_owned()))).is_err(),
            "a host failure must not pose as an export output"
        );
    }

    #[test]
    fn export_actions_walk_prepare_review_save_through_the_shared_machine() {
        use infiltrator_contract::log_export::LogExportSummary;

        let mut actions = LogExportActions::default();
        let pending = actions.show().unwrap();
        assert_eq!(pending.intent, CommandIntent::PrepareLogExport);
        let summary = LogExportSummary {
            identity: export_identity(),
            records: 2,
            bytes: 40,
            first_record: Some(1),
            last_record: Some(2),
        };
        assert!(actions.finish(
            pending.operation,
            Ok(CommandOutput::LogExportPrepared(summary.clone())),
        ));
        assert!(actions.can_confirm());
        let saving = actions.confirm().unwrap();
        assert_eq!(
            saving.intent,
            CommandIntent::SaveLogExport {
                identity: export_identity(),
            }
        );
    }
}
