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
use infiltrator_contract::design_resources::IconSemantic;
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
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};
use std::ops::Range;
use std::sync::Arc;

use crate::components::page_body::{CardHeight, list_body, list_card, page_body_frame};
use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::store;
use infiltrator_contract::design_resources::TextRole;

#[path = "connections_bulk_close.rs"]
mod bulk_close;
#[path = "connections_close.rs"]
mod close;
#[path = "connections_details.rs"]
mod details;
#[path = "connections_facts.rs"]
mod facts;
#[path = "connections_header.rs"]
mod header;
#[path = "connections_highlight.rs"]
mod highlight;
#[path = "connections_view_controls.rs"]
mod view_controls;
use bulk_close::CloseAll;
use close::{CloseActions, CloseTarget};
use details::DetailKey;
use facts::{ConnectionFacts, detail_lines};
use header::{HeaderFacts, header_facts};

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
            page_body_frame().child(
                list_card(CardHeight::PageBody).child(
                    list_body("connections-viewport").child(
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
                                    .child(header::header_cards(phase))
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
                                                                    header_facts(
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
                                                                .text_size(ui::role_size(
                                                                    TextRole::Caption,
                                                                ))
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
                                        .test_id("connections-search-summary")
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
                                            .child(view_controls::grouping_switcher(
                                                grouping, paused,
                                            )),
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
                                                live @ Row::Connection { .. } => view()
                                                    .child(connection_row(live, selected, close)),
                                                Row::Section { title } => view().child(
                                                    text(title)
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(move || theme().foreground),
                                                ),
                                                Row::Group {
                                                    label,
                                                    count,
                                                    traffic,
                                                    ..
                                                } => view()
                                                    .flex_row()
                                                    .flex_wrap()
                                                    .items_center()
                                                    .gap_2()
                                                    .px_3()
                                                    .py_2()
                                                    .child(
                                                        text(label)
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(move || theme().foreground),
                                                    )
                                                    .child(ui::badge(
                                                        count.to_string(),
                                                        ui::Tone::Neutral,
                                                    ))
                                                    .child(
                                                        text(traffic)
                                                            .text_size(ui::role_size(
                                                                TextRole::Micro,
                                                            ))
                                                            .text_color(move || {
                                                                theme().muted_foreground
                                                            }),
                                                    ),
                                                Row::Closed {
                                                    id,
                                                    label,
                                                    outbound,
                                                    rule,
                                                    upload,
                                                    download,
                                                } => {
                                                    let mut facts = view()
                                                        .flex_row()
                                                        .flex_wrap()
                                                        .items_center()
                                                        .gap_2();
                                                    if let Some(outbound) = outbound {
                                                        facts =
                                                            facts.child(ui_widgets::action_label(
                                                                IconSemantic::Network,
                                                                TextRole::Micro,
                                                                || theme().muted_foreground,
                                                                move || outbound.clone(),
                                                            ));
                                                    }
                                                    if let Some(rule) = rule {
                                                        facts =
                                                            facts.child(ui_widgets::action_label(
                                                                IconSemantic::Shield,
                                                                TextRole::Micro,
                                                                || theme().muted_foreground,
                                                                move || rule.clone(),
                                                            ));
                                                    }
                                                    facts = facts
                                                        .child(ui_widgets::numeric_action_label(
                                                            IconSemantic::ArrowUp,
                                                            TextRole::Micro,
                                                            || theme().muted_foreground,
                                                            move || upload.clone(),
                                                        ))
                                                        .child(ui_widgets::numeric_action_label(
                                                            IconSemantic::ArrowDown,
                                                            TextRole::Micro,
                                                            || theme().muted_foreground,
                                                            move || download.clone(),
                                                        ));
                                                    ui::row_card()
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
                                                                .child(text(label).text_color(
                                                                    move || theme().foreground,
                                                                ))
                                                                .child(facts),
                                                        )
                                                        .child(when(
                                                            move || !paused.get(),
                                                            move || {
                                                                closed_delete_button(
                                                                    id.clone(),
                                                                    phase,
                                                                )
                                                            },
                                                        ))
                                                }
                                            })
                                        },
                                    )),
                            ),
                    ),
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
        target: Box<Option<CloseTarget>>,
        detail_key: Arc<DetailKey>,
        label: String,
        process: Option<String>,
        endpoint_marks: Vec<Range<usize>>,
        facts: ConnectionFacts,
        expanded: bool,
        detail_lines: Vec<String>,
    },
    Section {
        title: String,
    },
    Group {
        key: String,
        label: String,
        count: usize,
        traffic: String,
    },
    Closed {
        id: String,
        label: String,
        outbound: Option<String>,
        rule: Option<String>,
        upload: String,
        download: String,
    },
}

impl Row {
    fn key(&self) -> String {
        match self {
            // The keys carry the rows' own rendered facts: a connection,
            // group or closed record whose facts changed must be remade,
            // or the list keeps the values it first rendered.
            Self::Connection {
                connection_id,
                label,
                facts,
                expanded,
                ..
            } => format!(
                "connection:{connection_id}:{label}:{}:{}:{expanded}",
                facts.chain.as_deref().unwrap_or_default(),
                facts.upload
            ),
            Self::Section { title } => format!("section:{title}"),
            Self::Group {
                key,
                label,
                count,
                traffic,
                ..
            } => format!("group:{key}:{label}:{count}:{traffic}"),
            Self::Closed {
                id,
                label,
                outbound,
                rule,
                upload,
                download,
            } => format!(
                "closed:{id}:{label}:{}:{}:{upload}:{download}",
                outbound.as_deref().unwrap_or_default(),
                rule.as_deref().unwrap_or_default()
            ),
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
        process,
        endpoint_marks,
        facts,
        expanded,
        detail_lines,
    } = row
    else {
        return view();
    };
    let label_id = format!("connections-row-{connection_id}");
    let mut fact_row = view().flex_row().flex_wrap().items_center().gap_2();
    if let Some(chain) = facts.chain {
        fact_row = fact_row.child(ui_widgets::action_label(
            IconSemantic::Network,
            TextRole::Micro,
            || theme().muted_foreground,
            move || chain.clone(),
        ));
    }
    let upload = facts.upload;
    let download = facts.download;
    let fact_row = fact_row
        .child(ui_widgets::numeric_action_label(
            IconSemantic::ArrowUp,
            TextRole::Micro,
            || theme().muted_foreground,
            move || upload.clone(),
        ))
        .child(ui_widgets::numeric_action_label(
            IconSemantic::ArrowDown,
            TextRole::Micro,
            || theme().muted_foreground,
            move || download.clone(),
        ));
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
                        .test_id("connections-details-drawer")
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
                                .child(when(
                                    {
                                        let process = process.clone();
                                        move || process.is_some()
                                    },
                                    move || {
                                        text(process.clone().unwrap_or_default())
                                            .text_size(ui::role_size(TextRole::Micro))
                                            .text_color(move || theme().muted_foreground)
                                    },
                                ))
                                .child(fact_row),
                        ),
                )
                .child(close.control(connection_id, *target)),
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
/// exactly the rows and header facts frozen at the press.
#[derive(Clone, Debug, PartialEq, Eq)]
enum FeedPhase {
    Live,
    Paused {
        frozen: Vec<Row>,
        header: HeaderFacts,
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
    header: HeaderFacts,
    search: String,
) -> FeedPhase {
    match current {
        FeedPhase::Live => FeedPhase::Paused {
            frozen: live_rows,
            header,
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
        target: Box::new(scope.and_then(|scope| CloseTarget::rendered(scope, connection))),
        detail_key: Arc::new(detail_key),
        label: endpoint.to_owned(),
        process: non_empty(&connection.process),
        endpoint_marks: highlight::endpoint_ranges(endpoint, search),
        facts: ConnectionFacts::of(connection),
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
                    count: group.count,
                    traffic: group.traffic.clone(),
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
                outbound: non_empty(&record.outbound),
                rule: non_empty(&record.rule),
                upload: format_bytes(record.upload_bytes),
                download: format_bytes(record.download_bytes),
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

/// One trimmed fact, or none when the owner published no value for it.
fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// One expanded row's labeled detail facts. A fact line appears
/// only when the snapshot published its value; totals are always
/// published counters, so they always render.
fn visible_endpoint(connection: &ConnectionSnapshot) -> &str {
    let host = connection.host.trim();
    if host.is_empty() {
        connection.destination_host.trim()
    } else {
        host
    }
}

#[cfg(test)]
#[path = "connections_tests.rs"]
mod tests;
