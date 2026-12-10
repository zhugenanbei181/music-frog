//! The Connections page: live connections from the host's connections
//! snapshot. Closing one connection or all of them goes through the
//! typed `CloseConnection` / `CloseAllConnections` intents carrying the
//! snapshot's own row ids. Search, pause and the detail drawer are not
//! wired yet and are deliberately absent.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::surface_snapshot::{ConnectionSnapshot, SurfaceSnapshot};
use infiltrator_shared::byte_units::format_bytes;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::store;

pub(crate) fn connections() -> NavPage {
    let heading = store::tr("nav_connections");
    let rows = computed(move || {
        let snapshot = store::snapshot();
        rows_for(snapshot.as_ref())
    });
    let has_data = computed(move || {
        store::snapshot().is_some_and(|snapshot| snapshot.pages.connections.data.is_some())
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
                .child(each(
                    move || rows.get(),
                    |row: &Row| row.key(),
                    |row, _depth| {
                        let Row {
                            connection_id,
                            label,
                            detail,
                        } = row.get_untracked();
                        connection_row(connection_id, label, detail)
                    },
                )),
        )
}

/// One live connection row: its own snapshot id for the close intent,
/// the endpoint/process label, and its chain plus live rates.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    connection_id: String,
    label: String,
    detail: String,
}

impl Row {
    fn key(&self) -> String {
        format!("connection:{}", self.connection_id)
    }
}

fn connection_row(connection_id: String, label: String, detail: String) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .child(
            view()
                .flex_col()
                .gap_1()
                .child(text(label).text_color(move || theme().foreground))
                .child(text(detail).text_color(move || theme().muted_foreground)),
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
        )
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

/// Every live connection row in snapshot order.
fn rows_for(snapshot: Option<&SurfaceSnapshot>) -> Vec<Row> {
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let Some(data) = snapshot.pages.connections.data.as_ref() else {
        return Vec::new();
    };
    data.connections
        .iter()
        .map(|connection| Row {
            connection_id: connection.id.clone(),
            label: row_label(connection),
            detail: row_detail(connection),
        })
        .collect()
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
        let rows = rows_for(Some(&snapshot));
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].connection_id, "c1");
        assert_eq!(rows[0].label, "a.example · chrome");
        assert!(
            rows[0].detail.contains("PROXY → DIRECT"),
            "{}",
            rows[0].detail
        );
        assert!(rows[0].detail.contains("KB"), "{}", rows[0].detail);
        // No host and no process observed: the destination host is the label.
        assert_eq!(rows[1].label, "dest.example");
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
        assert!(rows_for(None).is_empty());
        assert_eq!(
            summary_line("zh-CN", None),
            Lang("zh-CN").text("shell_readout_unknown")
        );
    }
}
