//! The Connections page: live connections from the host's connections
//! snapshot. Closing one connection or all of them goes through the
//! typed `CloseConnection` / `CloseAllConnections` intents. Single-row
//! controls are bound to the rendered activation and connection identity.
//! Search visibility comes from the shared
//! connection search fold over the live list, and the closed-history
//! records render below with their own clear/delete intents. A live
//! row expands in place to its detail facts (matched rule, local and
//! remote endpoints, transport, cumulative traffic) when its headline
//! is pressed. The sort switcher selects the shared model's sort key
//! (a surface-local selection, as on the other surfaces), and the
//! grouping switcher selects the shared model's grouping mode:
//! flat rows, or aggregate header rows over their member rows. The
//! feed toggle freezes a read-only view until pressed again.

use infiltrator_contract::command::{ClosedConnectionId, CommandIntent};
use infiltrator_contract::surface_snapshot::{ConnectionSnapshot, SurfaceSnapshot};
use infiltrator_contract::traffic_history::ClosedConnectionSnapshot;
use infiltrator_domain::connection_view::{
    ConnectionGroupingMode, ConnectionSortKey, connection_host, process_display_name,
};
use infiltrator_presentation::connection_page_model::ConnectionsPageModel;
use infiltrator_presentation::connection_search::ConnectionSearchRow;
use infiltrator_shared::byte_units::format_bytes;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};
use std::ops::Range;
use std::sync::Arc;

use crate::components::ui::{self, Tone};
use crate::store;
use infiltrator_contract::design_resources::TextRole;

#[path = "connections_bulk_close.rs"]
mod bulk_close;
#[path = "connections_close.rs"]
mod close;
#[path = "connections_details.rs"]
mod details;
#[path = "connections_highlight.rs"]
mod highlight;
#[path = "connections_view_controls.rs"]
mod view_controls;
use bulk_close::CloseAll;
use close::{CloseActions, CloseTarget};
use details::DetailKey;

pub(crate) fn connections() -> NavPage {
    let heading = store::tr("nav_connections");
    let query = signal(String::new());
    let selected = details::selection();
    let sort_key = signal(ConnectionSortKey::default());
    let grouping = signal(ConnectionGroupingMode::default());
    let phase = signal(FeedPhase::Live);
    let paused = computed(move || phase.with(FeedPhase::is_paused));
    let close = CloseActions::new(phase, paused);
    let close_all = CloseAll::new(phase, paused);
    let rows = computed(move || {
        phase.with(|current| {
            let live = match current {
                FeedPhase::Live => {
                    let locale = store::locale();
                    store::read(|snapshot| {
                        rows_for(
                            &locale,
                            snapshot,
                            &query.get(),
                            selected.get().as_ref(),
                            sort_key.get(),
                            grouping.get(),
                        )
                    })
                }
                FeedPhase::Paused { .. } => Vec::new(),
            };
            rows_at(current, live)
        })
    });
    let has_data = computed(move || {
        store::read(|snapshot| snapshot.is_some_and(|s| s.pages.connections.data.is_some()))
    });
    let has_closed = computed(move || {
        store::read(|snapshot| snapshot.is_some_and(|s| !s.closed_connections.records.is_empty()))
    });
    nav_page()
        .title(heading.clone())
        .child(
            scroll().test_id("connections-viewport").flex_1().child(
                view()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                view()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        text(move || match phase.get() {
                                            FeedPhase::Paused { summary, .. } => summary,
                                            FeedPhase::Live => {
                                                let snapshot = store::snapshot();
                                                summary_line(&store::locale(), snapshot.as_ref())
                                            }
                                        })
                                        .text_size(ui::role_size(TextRole::Caption))
                                        .text_color(move || theme().muted_foreground),
                                    )
                                    .child(
                                        text(move || match phase.get() {
                                            FeedPhase::Paused { traffic, .. } => traffic,
                                            FeedPhase::Live => {
                                                let snapshot = store::snapshot();
                                                traffic_line(&store::locale(), snapshot.as_ref())
                                            }
                                        })
                                        .text_size(ui::role_size(TextRole::Caption))
                                        .text_color(move || theme().muted_foreground),
                                    ),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_2()
                                    .child(close_all.control())
                                    .child(
                                        when(
                                            move || paused.get() || has_data.get(),
                                            move || {
                                                button()
                                                    .test_id("connections-feed-toggle")
                                                    .selected(move || paused.get())
                                                    .on_press(move || {
                                                        let locale = store::locale();
                                                        let snapshot = store::snapshot();
                                                        let live_rows = rows_for(
                                                            &locale,
                                                            snapshot.as_ref(),
                                                            &query.get(),
                                                            selected.get().as_ref(),
                                                            sort_key.get(),
                                                            grouping.get(),
                                                        );
                                                        let next = toggled_phase(
                                                            &phase.get(),
                                                            live_rows,
                                                            summary_line(
                                                                &locale,
                                                                snapshot.as_ref(),
                                                            ),
                                                            traffic_line(
                                                                &locale,
                                                                snapshot.as_ref(),
                                                            ),
                                                            search_summary_line(
                                                                &locale,
                                                                snapshot.as_ref(),
                                                                &query.get(),
                                                            ),
                                                        );
                                                        phase.set(next);
                                                    })
                                                    .px_3()
                                                    .py(px(5.0))
                                                    .rounded(px(999.0))
                                                    .bg(move || {
                                                        if paused.get() {
                                                            ui::tint(Tone::Warning)
                                                        } else {
                                                            theme().card
                                                        }
                                                    })
                                                    .border_1()
                                                    .border_color(move || {
                                                        if paused.get() {
                                                            ui::tone_border(Tone::Warning)
                                                        } else {
                                                            theme().border
                                                        }
                                                    })
                                                    .child(
                                                        text(move || {
                                                            store::tr(if paused.get() {
                                                                "connections_resume_action"
                                                            } else {
                                                                "connections_pause_action"
                                                            })
                                                        })
                                                        .text_size(ui::role_size(TextRole::Caption))
                                                        .text_color(move || {
                                                            if paused.get() {
                                                                ui::tone_ink(Tone::Warning)
                                                            } else {
                                                                theme().foreground
                                                            }
                                                        }),
                                                    )
                                            },
                                        )
                                        .otherwise(view),
                                    ),
                            ),
                    )
                    .child(close_all.feedback())
                    .child(
                        ui::surface_card()
                            .gap_2()
                            .p_3()
                            .child(view_controls::search_control(query, paused))
                            .child(
                                text(move || match phase.get() {
                                    FeedPhase::Paused { search, .. } => search,
                                    FeedPhase::Live => {
                                        let locale = store::locale();
                                        let query = query.get();
                                        store::read(|snapshot| {
                                            search_summary_line(&locale, snapshot, &query)
                                        })
                                    }
                                })
                                .text_size(ui::role_size(TextRole::Caption))
                                .text_color(move || theme().muted_foreground),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_2()
                                    .child(view_controls::sort_switcher(sort_key, paused))
                                    .child(view_controls::grouping_switcher(grouping, paused)),
                            )
                            .child(view_controls::connection_view_controls(paused)),
                    )
                    .child(
                        when(
                            move || has_closed.get() && !paused.get(),
                            move || {
                                button()
                                    .test_id("connections-clear-history")
                                    .on_press(move || {
                                        if !phase.with_untracked(FeedPhase::is_paused) {
                                            dispatch_intent(clear_closed_intent());
                                        }
                                    })
                                    .px_3()
                                    .py_1()
                                    .rounded(move || theme().radius)
                                    .bg(move || theme().sidebar_accent)
                                    .child(
                                        text(store::tr("common_clear"))
                                            .text_color(move || theme().foreground),
                                    )
                            },
                        )
                        .otherwise(view),
                    )
                    .child(
                        view()
                            .test_id("connections-rows")
                            .w_full()
                            .flex_col()
                            .gap_2()
                            .child(each(
                                move || rows.get(),
                                |row: &Row| row.key(),
                                move |row, _depth| {
                                    dynamic(move || match row.get() {
                                        live @ Row::Connection { .. } => {
                                            view().child(connection_row(live, selected, close))
                                        }
                                        Row::Section { title } => view().child(
                                            text(title)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(move || theme().foreground),
                                        ),
                                        Row::Group { label, detail, .. } => view()
                                            .flex_col()
                                            .gap_1()
                                            .px_3()
                                            .py_2()
                                            .child(
                                                text(label)
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(move || theme().foreground),
                                            )
                                            .child(
                                                text(detail)
                                                    .text_color(move || theme().muted_foreground),
                                            ),
                                        Row::Closed { id, label, detail } => ui::row_card()
                                            .flex_row()
                                            .flex_wrap()
                                            .items_center()
                                            .gap_3()
                                            .px_3()
                                            .py_2()
                                            .child(
                                                view()
                                                    .flex_col()
                                                    .gap_1()
                                                    .flex_1()
                                                    .child(
                                                        text(label)
                                                            .text_color(move || theme().foreground),
                                                    )
                                                    .child(text(detail).text_color(move || {
                                                        theme().muted_foreground
                                                    })),
                                            )
                                            .child(when(
                                                move || !paused.get(),
                                                move || closed_delete_button(id.clone(), phase),
                                            )),
                                    })
                                },
                            )),
                    ),
            ),
        )
        .child(close_all.dialog())
}

/// One rendered line: a live connection with its own snapshot id for
/// the close intent, a section header, or one closed-history record
/// with its retained id for the delete intent.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Connection {
        connection_id: String,
        target: Option<CloseTarget>,
        detail_key: Arc<DetailKey>,
        label: String,
        endpoint_marks: Vec<Range<usize>>,
        detail: String,
        expanded: bool,
        detail_lines: Vec<String>,
    },
    Section {
        title: String,
    },
    Group {
        key: String,
        label: String,
        detail: String,
    },
    Closed {
        id: String,
        label: String,
        detail: String,
    },
}

impl Row {
    fn key(&self) -> String {
        match self {
            Self::Connection { connection_id, .. } => {
                format!("connection:{connection_id}")
            }
            Self::Section { title } => format!("section:{title}"),
            Self::Group { key, .. } => format!("group:{key}"),
            Self::Closed { id, .. } => format!("closed:{id}"),
        }
    }
}

/// The selection a headline press produces: pressing the expanded
/// row collapses it, pressing any other row expands exactly that one.
fn toggled_selection(current: Option<&DetailKey>, headline: &DetailKey) -> Option<DetailKey> {
    (!current.is_some_and(|current| current.matches(headline))).then(|| headline.clone())
}

fn connection_row(
    row: Row,
    selected: Signal<Option<DetailKey>>,
    close: CloseActions,
) -> impl IntoElement {
    let Row::Connection {
        connection_id,
        target,
        detail_key,
        label,
        endpoint_marks,
        detail,
        expanded,
        detail_lines,
    } = row
    else {
        return view();
    };
    let label_id = format!("connections-row-{connection_id}");
    let mut column = view()
        .flex_col()
        .gap_1()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_3()
                .px_3()
                .py_2()
                .child(
                    button()
                        .flex_1()
                        .min_w(px(0.0))
                        .max_w(relative(1.0))
                        .selected(expanded)
                        .disabled(move || close.paused())
                        .on_press(move || {
                            if close.paused()
                                || !store::read(|snapshot| detail_key.observed(snapshot))
                            {
                                return;
                            }
                            let next = selected.with_untracked(|current| {
                                toggled_selection(current.as_ref(), &detail_key)
                            });
                            selected.set(next);
                        })
                        .child(
                            view()
                                .flex_col()
                                .w_full()
                                .min_w(px(0.0))
                                .gap_1()
                                .child(
                                    highlight::headline(label, endpoint_marks).test_id(&label_id),
                                )
                                .child(text(detail).text_color(move || theme().muted_foreground)),
                        ),
                )
                .child(close.control(connection_id, target)),
        );
    if expanded {
        let mut lines = view().flex_col().gap_1().px_3().py_1();
        for line in detail_lines {
            lines = lines.child(text(line).text_color(move || theme().muted_foreground));
        }
        column = column.child(lines);
    }
    column
}

/// The typed intent that closes every live connection.
fn close_all_intent() -> CommandIntent {
    CommandIntent::CloseAllConnections
}

/// The typed intent that clears the whole closed-history list.
fn clear_closed_intent() -> CommandIntent {
    CommandIntent::ClearClosedConnections
}

/// The typed intent that deletes one retained closed record. An
/// identity the contract rejects cannot be deleted, so no intent
/// is built for it.
fn delete_closed_intent(id: &str) -> Option<CommandIntent> {
    ClosedConnectionId::new(id)
        .ok()
        .map(|id| CommandIntent::DeleteClosedConnection { id })
}

pub(super) fn dispatch_intent(intent: CommandIntent) {
    let command = store::dispatch(intent);
    spawn(async move {
        if let Err(error) = command.await {
            log::warn!("nsh connections: dispatch failed: {error}");
        }
    });
}

/// One closed record's delete button, carrying its retained id.
fn closed_delete_button(id: String, phase: Signal<FeedPhase>) -> impl IntoElement {
    button()
        .test_id(&format!("connections-delete-history-{id}"))
        .on_press(move || {
            if phase.with_untracked(FeedPhase::is_paused) {
                return;
            }
            let Some(intent) = delete_closed_intent(&id) else {
                return;
            };
            dispatch_intent(intent);
        })
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(text(move || store::tr("delete")).text_color(move || theme().foreground))
}

/// The sealed pause phase of the connections feed, mirroring the
/// other surfaces: live rows follow the snapshot; paused rows are
/// exactly the rows and summary lines frozen at the press.
#[derive(Clone, Debug, PartialEq, Eq)]
enum FeedPhase {
    Live,
    Paused {
        frozen: Vec<Row>,
        summary: String,
        traffic: String,
        search: String,
    },
}

impl FeedPhase {
    fn is_paused(&self) -> bool {
        matches!(self, Self::Paused { .. })
    }
}

/// The phase a feed-toggle press produces: live freezes the rows
/// and lines just rendered; paused returns to live and the next
/// snapshot read takes over again.
fn toggled_phase(
    current: &FeedPhase,
    live_rows: Vec<Row>,
    summary: String,
    traffic: String,
    search: String,
) -> FeedPhase {
    match current {
        FeedPhase::Live => FeedPhase::Paused {
            frozen: live_rows,
            summary,
            traffic,
            search,
        },
        FeedPhase::Paused { .. } => FeedPhase::Live,
    }
}

/// The rows to render for a phase: the frozen rows while paused,
/// the freshly folded live rows while live.
fn rows_at(phase: &FeedPhase, live_rows: Vec<Row>) -> Vec<Row> {
    match phase {
        FeedPhase::Live => live_rows,
        FeedPhase::Paused { frozen, .. } => frozen.clone(),
    }
}

/// The shared search fold over exactly the live list this snapshot
/// carries, with the page's query applied.
fn folded_search(
    connections: &[ConnectionSnapshot],
    query: &str,
) -> ConnectionsPageModel<ConnectionSnapshot> {
    let mut model = ConnectionsPageModel::default();
    model.observe(connections);
    model.edit_query(query);
    model
}

/// The search match-count line; an empty query renders nothing.
fn search_summary_line(locale: &str, snapshot: Option<&SurfaceSnapshot>, query: &str) -> String {
    let lang = Lang(locale);
    if query.trim().is_empty() {
        return String::new();
    }
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let Some(data) = snapshot.pages.connections.data.as_ref() else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let model = folded_search(&data.connections, query);
    interpolate(
        lang.text("conn_search_results").as_ref(),
        &[
            ("matched", &model.matched_count().to_string()),
            ("total", &model.source_count().to_string()),
        ],
    )
}

fn summary_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let page = &snapshot.pages.connections;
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
        lang.text("connections_active_summary").as_ref(),
        &[("count", &data.total_connections.to_string())],
    )
}

/// Cumulative traffic from the snapshot totals, shared byte ladder.
fn traffic_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let Some(data) = snapshot.pages.connections.data.as_ref() else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    interpolate(
        lang.text("connections_traffic_summary").as_ref(),
        &[
            ("upload", &format_bytes(data.total_upload_bytes)),
            ("download", &format_bytes(data.total_download_bytes)),
        ],
    )
}

/// One live connection as a renderable row, expanded exactly when
/// it is the selected one.
fn connection_data(
    lang: &Lang<'_>,
    connection: &ConnectionSnapshot,
    selected: Option<&DetailKey>,
    scope: Option<&CoreScope>,
    search: Option<&ConnectionSearchRow>,
) -> Row {
    let endpoint = visible_endpoint(connection);
    let detail_key = DetailKey::rendered(scope, connection);
    let expanded = selected.is_some_and(|selected| selected.matches(&detail_key));
    Row::Connection {
        connection_id: connection.id.clone(),
        target: scope.and_then(|scope| CloseTarget::rendered(scope, connection)),
        detail_key: Arc::new(detail_key),
        label: row_label(endpoint, &connection.process),
        endpoint_marks: highlight::endpoint_ranges(endpoint, search),
        detail: row_detail(connection),
        expanded,
        detail_lines: if expanded {
            detail_lines(lang, connection)
        } else {
            Vec::new()
        },
    }
}

/// The aggregate bucket one connection belongs to in a grouped
/// mode, by the shared domain key functions. Flat mode has no
/// buckets and never asks.
fn group_key(connection: &ConnectionSnapshot, mode: ConnectionGroupingMode) -> String {
    match mode {
        ConnectionGroupingMode::ByProcess => {
            let name = process_display_name(&connection.process);
            if name.is_empty() {
                "unknown".to_owned()
            } else {
                name
            }
        }
        ConnectionGroupingMode::ByHost => connection_host(connection).to_owned(),
        ConnectionGroupingMode::Flat => String::new(),
    }
}

/// Every visible live connection row in the selected shared sort
/// order — the shared search fold decides visibility — followed by
/// the closed-history section when the owner retained any records.
/// The selected live row (if any) carries its expanded detail facts.
fn rows_for(
    locale: &str,
    snapshot: Option<&SurfaceSnapshot>,
    query: &str,
    selected: Option<&DetailKey>,
    sort: ConnectionSortKey,
    mode: ConnectionGroupingMode,
) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let scope = snapshot.core.scope();
    let mut rows = Vec::new();
    if let Some(data) = snapshot.pages.connections.data.as_ref() {
        let mut model = folded_search(&data.connections, query);
        model.select_sort(sort);
        model.select(mode);
        let mut ordered: Vec<ConnectionSnapshot> =
            model.visible_rows().into_iter().cloned().collect();
        model.sort_rows(&mut ordered);
        let to_row = |connection: &ConnectionSnapshot| {
            connection_data(
                &lang,
                connection,
                selected,
                scope.as_ref(),
                model.search_row(&connection.id),
            )
        };
        if mode.is_flat() {
            for connection in &ordered {
                rows.push(to_row(connection));
            }
        } else {
            for group in model.rows() {
                rows.push(Row::Group {
                    key: group.key.clone(),
                    label: group.key.clone(),
                    detail: format!("{} · {}", group.count, group.traffic),
                });
                for connection in ordered
                    .iter()
                    .filter(|connection| group_key(connection, mode) == group.key)
                {
                    rows.push(to_row(connection));
                }
            }
        }
    }
    let closed = &snapshot.closed_connections;
    if !closed.records.is_empty() {
        rows.push(Row::Section {
            title: lang.text("conn_status_closed").into_owned(),
        });
        for record in &closed.records {
            rows.push(Row::Closed {
                id: record.id.clone(),
                label: closed_label(record),
                detail: closed_detail(record),
            });
        }
    }
    rows
}

fn closed_label(record: &ClosedConnectionSnapshot) -> String {
    if record.destination.trim().is_empty() {
        record.id.clone()
    } else {
        record.destination.trim().to_owned()
    }
}

fn closed_detail(record: &ClosedConnectionSnapshot) -> String {
    let mut parts: Vec<String> = Vec::new();
    for part in [&record.outbound, &record.rule] {
        let part = part.trim();
        if !part.is_empty() {
            parts.push(part.to_owned());
        }
    }
    parts.push(format!(
        "↑ {} · ↓ {}",
        format_bytes(record.upload_bytes),
        format_bytes(record.download_bytes)
    ));
    parts.join(" · ")
}

/// One expanded row's labeled detail facts. A fact line appears
/// only when the snapshot published its value; totals are always
/// published counters, so they always render.
fn detail_lines(lang: &Lang<'_>, connection: &ConnectionSnapshot) -> Vec<String> {
    let mut lines = Vec::new();
    let labeled = |lines: &mut Vec<String>, key: &str, value: &str| {
        let value = value.trim();
        if !value.is_empty() {
            lines.push(format!("{}: {value}", lang.text(key)));
        }
    };
    labeled(&mut lines, "conn_drawer_matched_rule", &connection.rule);
    labeled(
        &mut lines,
        "conn_drawer_rule_payload",
        &connection.rule_payload,
    );
    let local = join_endpoint(&connection.source_ip, &connection.source_port);
    labeled(&mut lines, "conn_drawer_local_addr", &local);
    let remote = join_endpoint(&connection.destination_ip, &connection.destination_port);
    labeled(&mut lines, "conn_drawer_remote_addr", &remote);
    labeled(&mut lines, "conn_drawer_network", &connection.network);
    lines.push(format!(
        "{}: {}",
        lang.text("conn_drawer_total_upload"),
        format_bytes(connection.upload_total)
    ));
    lines.push(format!(
        "{}: {}",
        lang.text("conn_drawer_total_download"),
        format_bytes(connection.download_total)
    ));
    lines
}

/// `ip:port` endpoint text from whichever halves were published.
fn join_endpoint(ip: &str, port: &str) -> String {
    let ip = ip.trim();
    let port = port.trim();
    match (ip.is_empty(), port.is_empty()) {
        (true, true) => String::new(),
        (false, true) => ip.to_owned(),
        (true, false) => format!(":{port}"),
        (false, false) => format!("{ip}:{port}"),
    }
}

fn visible_endpoint(connection: &ConnectionSnapshot) -> &str {
    let host = connection.host.trim();
    if host.is_empty() {
        connection.destination_host.trim()
    } else {
        host
    }
}

fn row_label(endpoint: &str, process: &str) -> String {
    let process = process.trim();
    if process.is_empty() {
        endpoint.to_owned()
    } else {
        format!("{endpoint} · {process}")
    }
}

fn row_detail(connection: &ConnectionSnapshot) -> String {
    let chain = if !connection.chains.is_empty() {
        connection.chains.join(" → ")
    } else {
        connection.chain.clone()
    };
    let upload = format!("{}/s", format_bytes(connection.upload_bps.max(0.0) as u64));
    let download = format!(
        "{}/s",
        format_bytes(connection.download_bps.max(0.0) as u64)
    );
    let rates = format!("↑ {upload} ↓ {download}");
    if chain.trim().is_empty() {
        rates
    } else {
        format!("{chain} · {rates}")
    }
}

#[cfg(test)]
#[path = "connections_tests.rs"]
mod tests;
