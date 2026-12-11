//! The Connections page: live connections from the host's connections
//! snapshot. Closing one connection or all of them goes through the
//! typed `CloseConnection` / `CloseAllConnections` intents carrying the
//! snapshot's own row ids. Search visibility comes from the shared
//! connection search fold over the live list, and the closed-history
//! records render below with their own clear/delete intents. A live
//! row expands in place to its detail facts (matched rule, local and
//! remote endpoints, transport, cumulative traffic) when its headline
//! is pressed. Pause is not wired yet and is deliberately absent.

use infiltrator_contract::command::{ClosedConnectionId, CommandIntent};
use infiltrator_contract::surface_snapshot::{ConnectionSnapshot, SurfaceSnapshot};
use infiltrator_contract::traffic_history::ClosedConnectionSnapshot;
use infiltrator_presentation::connection_page_model::ConnectionsPageModel;
use infiltrator_shared::byte_units::format_bytes;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, input, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::store;

pub(crate) fn connections() -> NavPage {
    let heading = store::tr("nav_connections");
    let query = signal(String::new());
    let selected = signal(None::<String>);
    let rows = computed(move || {
        let snapshot = store::snapshot();
        rows_for(
            &store::locale(),
            snapshot.as_ref(),
            &query.get(),
            selected.get().as_deref(),
        )
    });
    let has_data = computed(move || {
        store::snapshot().is_some_and(|snapshot| snapshot.pages.connections.data.is_some())
    });
    let has_closed = computed(move || {
        store::snapshot().is_some_and(|snapshot| !snapshot.closed_connections.records.is_empty())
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
                    text(move || store::tr("nav_connections"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
                    when(
                        move || has_data.get(),
                        move || {
                            let mut action = button()
                                .px_3()
                                .py_1()
                                .rounded(move || theme().radius)
                                .child(
                                    text(store::tr("connections_close_all_action"))
                                        .text_color(move || theme().foreground),
                                );
                            action = action.on_press(|| {
                                spawn(async move {
                                    if let Err(error) = store::dispatch(close_all_intent()).await {
                                        log::warn!("nsh connections: dispatch failed: {error}");
                                    }
                                });
                            });
                            action
                        },
                    )
                    .otherwise(view),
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
                        traffic_line(&store::locale(), snapshot.as_ref())
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(
                    input()
                        .value(move || query.get())
                        .on_change(move |text: &str| query.set(text.to_owned()))
                        .placeholder(store::tr("connections_search_placeholder"))
                        .px_3()
                        .py_2(),
                )
                .child(
                    text(move || {
                        let snapshot = store::snapshot();
                        search_summary_line(&store::locale(), snapshot.as_ref(), &query.get())
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(
                    when(
                        move || has_closed.get(),
                        move || {
                            button()
                                .on_press(|| dispatch_intent(clear_closed_intent()))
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
                .child(each(
                    move || rows.get(),
                    |row: &Row| row.key(),
                    move |row, _depth| match row.get_untracked() {
                        Row::Connection {
                            connection_id,
                            label,
                            detail,
                            expanded,
                            detail_lines,
                        } => view().child(connection_row(
                            connection_id,
                            label,
                            detail,
                            expanded,
                            detail_lines,
                            selected,
                        )),
                        Row::Section { title } => view().child(
                            text(title)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        ),
                        Row::Closed { id, label, detail } => view()
                            .flex_row()
                            .items_center()
                            .gap_3()
                            .px_3()
                            .py_2()
                            .child(
                                view()
                                    .flex_col()
                                    .gap_1()
                                    .flex_1()
                                    .child(text(label).text_color(move || theme().foreground))
                                    .child(
                                        text(detail).text_color(move || theme().muted_foreground),
                                    ),
                            )
                            .child(closed_delete_button(id)),
                    },
                )),
        )
}

/// One rendered line: a live connection with its own snapshot id for
/// the close intent, a section header, or one closed-history record
/// with its retained id for the delete intent.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Connection {
        connection_id: String,
        label: String,
        detail: String,
        expanded: bool,
        detail_lines: Vec<String>,
    },
    Section {
        title: String,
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
            Self::Closed { id, .. } => format!("closed:{id}"),
        }
    }
}

/// The selection a headline press produces: pressing the expanded
/// row collapses it, pressing any other row expands exactly that one.
fn toggled_selection(current: Option<&str>, connection_id: &str) -> Option<String> {
    if current == Some(connection_id) {
        None
    } else {
        Some(connection_id.to_owned())
    }
}

fn connection_row(
    connection_id: String,
    label: String,
    detail: String,
    expanded: bool,
    detail_lines: Vec<String>,
    selected: Signal<Option<String>>,
) -> impl IntoElement {
    let headline_id = connection_id.clone();
    let mut column = view().flex_col().gap_1().child(
        view()
            .flex_row()
            .items_center()
            .gap_3()
            .px_3()
            .py_2()
            .child(
                button()
                    .selected(expanded)
                    .on_press(move || {
                        let next = toggled_selection(selected.get().as_deref(), &headline_id);
                        selected.set(next);
                    })
                    .px_3()
                    .py_1()
                    .rounded(move || theme().radius)
                    .bg(move || theme().sidebar_accent)
                    .child(
                        view()
                            .flex_col()
                            .gap_1()
                            .child(text(label).text_color(move || theme().foreground))
                            .child(text(detail).text_color(move || theme().muted_foreground)),
                    ),
            )
            .child(
                button()
                    .on_press(move || {
                        let intent = close_intent(&connection_id);
                        spawn(async move {
                            if let Err(error) = store::dispatch(intent).await {
                                log::warn!("nsh connections: dispatch failed: {error}");
                            }
                        });
                    })
                    .px_3()
                    .py_1()
                    .rounded(move || theme().radius)
                    .child(
                        text(store::tr("connections_disconnect_action"))
                            .text_color(move || theme().foreground),
                    ),
            ),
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

/// The typed intent that closes exactly this snapshot row.
fn close_intent(connection_id: &str) -> CommandIntent {
    CommandIntent::CloseConnection {
        id: connection_id.to_owned(),
    }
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

fn dispatch_intent(intent: CommandIntent) {
    spawn(async move {
        if let Err(error) = store::dispatch(intent).await {
            log::warn!("nsh connections: dispatch failed: {error}");
        }
    });
}

/// One closed record's delete button, carrying its retained id.
fn closed_delete_button(id: String) -> impl IntoElement {
    button()
        .on_press(move || {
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

/// Every visible live connection row in snapshot order — the shared
/// search fold decides visibility — followed by the closed-history
/// section when the owner retained any records. The selected live
/// row (if any) carries its expanded detail facts.
fn rows_for(
    locale: &str,
    snapshot: Option<&SurfaceSnapshot>,
    query: &str,
    selected: Option<&str>,
) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    if let Some(data) = snapshot.pages.connections.data.as_ref() {
        let model = folded_search(&data.connections, query);
        for connection in &data.connections {
            let visible = model
                .search_row(&connection.id)
                .is_some_and(|row| row.visible);
            if visible {
                let expanded = selected == Some(connection.id.as_str());
                rows.push(Row::Connection {
                    connection_id: connection.id.clone(),
                    label: row_label(connection),
                    detail: row_detail(connection),
                    expanded,
                    detail_lines: if expanded {
                        detail_lines(&lang, connection)
                    } else {
                        Vec::new()
                    },
                });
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

fn row_label(connection: &ConnectionSnapshot) -> String {
    let endpoint = if !connection.host.trim().is_empty() {
        connection.host.trim()
    } else {
        connection.destination_host.trim()
    };
    if connection.process.trim().is_empty() {
        endpoint.to_owned()
    } else {
        format!("{endpoint} · {}", connection.process.trim())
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
mod tests {
    use super::*;
    use infiltrator_contract::connection::ConnectionRateObservation;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use infiltrator_contract::surface_snapshot::ConnectionsPageSnapshot;
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::page::PageData;

    fn connection(id: &str, host: &str, process: &str) -> ConnectionSnapshot {
        ConnectionSnapshot {
            id: id.to_owned(),
            start: String::new(),
            destination_host: "dest.example".to_owned(),
            host: host.to_owned(),
            process: process.to_owned(),
            rule: String::new(),
            rule_payload: String::new(),
            chain: "DIRECT".to_owned(),
            chains: vec!["PROXY".to_owned(), "DIRECT".to_owned()],
            network: "tcp".to_owned(),
            source_ip: String::new(),
            source_port: String::new(),
            destination_ip: String::new(),
            destination_port: String::new(),
            destination_geo_ip: None,
            destination_ip_asn: String::new(),
            rate_observation: ConnectionRateObservation::Measured,
            upload_bps: 1024.0,
            download_bps: 2048.0,
            upload_total: 4096,
            download_total: 8192,
        }
    }

    fn fixture_snapshot() -> SurfaceSnapshot {
        let mut snapshot = SurfaceSnapshot::unavailable(
            SurfaceKind::NshDesktop,
            HostKind::Desktop,
            Failure::unsupported("test host"),
        );
        snapshot.pages.connections = PageData {
            status: PageStatus::Ready,
            data: Some(ConnectionsPageSnapshot {
                total_connections: 2,
                total_upload_bytes: 4096,
                total_download_bytes: 8192,
                connections: vec![
                    connection("c1", "a.example", "chrome"),
                    connection("c2", "", ""),
                ],
            }),
        };
        snapshot
    }

    #[test]
    fn rows_carry_endpoint_process_chain_and_rates() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot), "", None);
        assert_eq!(rows.len(), 2);
        match &rows[0] {
            Row::Connection {
                connection_id,
                label,
                detail,
                ..
            } => {
                assert_eq!(connection_id, "c1");
                assert_eq!(label, "a.example · chrome");
                assert!(detail.contains("PROXY → DIRECT"), "{detail}");
                assert!(detail.contains("KB"), "{detail}");
            }
            other => panic!("first row must be the first connection: {other:?}"),
        }
        // No host and no process observed: the destination host is the label.
        match &rows[1] {
            Row::Connection { label, .. } => assert_eq!(label, "dest.example"),
            other => panic!("second row must be the second connection: {other:?}"),
        }
        assert!(summary_line("zh-CN", Some(&snapshot)).contains('2'));
        assert!(traffic_line("zh-CN", Some(&snapshot)).contains("KB"));
    }

    #[test]
    fn close_intents_carry_the_snapshot_row_id() {
        assert_eq!(
            close_intent("c1"),
            CommandIntent::CloseConnection {
                id: "c1".to_owned()
            }
        );
        assert_eq!(close_all_intent(), CommandIntent::CloseAllConnections);
    }

    #[test]
    fn without_a_snapshot_the_page_is_honestly_empty() {
        assert!(rows_for("zh-CN", None, "", None).is_empty());
        assert_eq!(
            summary_line("zh-CN", None),
            Lang("zh-CN").text("shell_readout_unknown")
        );
    }

    #[test]
    fn search_keeps_only_matching_connections() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot), "chrome", None);
        assert_eq!(rows.len(), 1, "{rows:?}");
        match &rows[0] {
            Row::Connection { connection_id, .. } => assert_eq!(connection_id, "c1"),
            other => panic!("the match must be the chrome connection: {other:?}"),
        }
        // The shared fold searches the destination host, not the
        // display host this page prefers for its label.
        assert_eq!(
            rows_for("zh-CN", Some(&snapshot), "dest.example", None).len(),
            2
        );
        assert!(rows_for("zh-CN", Some(&snapshot), "zzz-nothing", None).is_empty());
        let line = search_summary_line("zh-CN", Some(&snapshot), "chrome");
        assert!(line.contains('1'), "{line}");
        assert_eq!(search_summary_line("zh-CN", Some(&snapshot), ""), "");
    }

    #[test]
    fn closed_history_renders_after_live_rows_with_its_intents() {
        use infiltrator_contract::traffic_history::ClosedConnectionsSnapshot;
        let mut snapshot = fixture_snapshot();
        snapshot.closed_connections = ClosedConnectionsSnapshot {
            records: vec![ClosedConnectionSnapshot {
                id: "x1".to_owned(),
                destination: "old.example".to_owned(),
                duration_ms: 1500,
                upload_bytes: 1024,
                download_bytes: 2048,
                rule: "DOMAIN-SUFFIX".to_owned(),
                outbound: "PROXY".to_owned(),
                closed_at: String::new(),
            }],
            total_closed: 1,
        };
        let rows = rows_for("zh-CN", Some(&snapshot), "", None);
        assert_eq!(rows.len(), 4, "{rows:?}");
        assert!(matches!(rows[2], Row::Section { .. }));
        match &rows[3] {
            Row::Closed { id, label, detail } => {
                assert_eq!(id, "x1");
                assert_eq!(label, "old.example");
                assert!(detail.contains("PROXY"), "{detail}");
                assert!(detail.contains("KB"), "{detail}");
            }
            other => panic!("last row must be the closed record: {other:?}"),
        }
        match delete_closed_intent("x1").unwrap() {
            CommandIntent::DeleteClosedConnection { id } => {
                assert_eq!(id, ClosedConnectionId::new("x1").unwrap())
            }
            other => panic!("expected a delete-closed intent: {other:?}"),
        }
        assert_eq!(
            delete_closed_intent(""),
            None,
            "an identity the contract rejects cannot be deleted"
        );
        assert_eq!(clear_closed_intent(), CommandIntent::ClearClosedConnections);
    }

    #[test]
    fn expanded_row_carries_labeled_detail_facts() {
        let mut snapshot = fixture_snapshot();
        if let Some(data) = snapshot.pages.connections.data.as_mut() {
            data.connections[0].rule = "DOMAIN-SUFFIX".to_owned();
            data.connections[0].rule_payload = "a.example".to_owned();
            data.connections[0].source_ip = "192.168.1.2".to_owned();
            data.connections[0].source_port = "51000".to_owned();
            data.connections[0].destination_ip = "93.184.216.34".to_owned();
            data.connections[0].destination_port = "443".to_owned();
        }
        let rows = rows_for("zh-CN", Some(&snapshot), "", Some("c1"));
        match &rows[0] {
            Row::Connection {
                expanded,
                detail_lines,
                ..
            } => {
                assert!(*expanded);
                let joined = detail_lines.join(" · ");
                assert!(joined.contains("DOMAIN-SUFFIX"), "{joined}");
                assert!(joined.contains("a.example"), "{joined}");
                assert!(joined.contains("192.168.1.2:51000"), "{joined}");
                assert!(joined.contains("93.184.216.34:443"), "{joined}");
                assert!(joined.contains("tcp"), "{joined}");
                assert!(joined.contains("KB"), "{joined}");
            }
            other => panic!("first row must be the expanded connection: {other:?}"),
        }
        match &rows[1] {
            Row::Connection {
                expanded,
                detail_lines,
                ..
            } => {
                assert!(!*expanded);
                assert!(detail_lines.is_empty(), "collapsed rows carry no detail");
            }
            other => panic!("second row must stay collapsed: {other:?}"),
        }
    }

    #[test]
    fn headline_press_toggles_only_the_selection() {
        assert_eq!(toggled_selection(None, "c1"), Some("c1".to_owned()));
        assert_eq!(toggled_selection(Some("c2"), "c1"), Some("c1".to_owned()));
        assert_eq!(toggled_selection(Some("c1"), "c1"), None);
    }

    #[test]
    fn endpoint_joining_keeps_whichever_half_was_published() {
        assert_eq!(join_endpoint("10.0.0.1", "443"), "10.0.0.1:443");
        assert_eq!(join_endpoint("10.0.0.1", ""), "10.0.0.1");
        assert_eq!(join_endpoint("", "443"), ":443");
        assert_eq!(join_endpoint("", ""), "");
    }
}
