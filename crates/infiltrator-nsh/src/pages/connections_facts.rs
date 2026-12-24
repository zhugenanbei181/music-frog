//! One connection's observed facts: the labeled detail lines an
//! expanded row shows, and the headline chips that keep the chain and
//! the live rates in separate fields instead of one joined sentence.

use infiltrator_contract::surface_snapshot::ConnectionSnapshot;
use infiltrator_shared::byte_units::format_bytes;
use infiltrator_shared::locales::Lang;
use lurker_ui_presentation::copy::TextCatalog;

pub(super) fn detail_lines(lang: &Lang<'_>, connection: &ConnectionSnapshot) -> Vec<String> {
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
pub(super) fn join_endpoint(ip: &str, port: &str) -> String {
    let ip = ip.trim();
    let port = port.trim();
    match (ip.is_empty(), port.is_empty()) {
        (true, true) => String::new(),
        (false, true) => ip.to_owned(),
        (true, false) => format!(":{port}"),
        (false, false) => format!("{ip}:{port}"),
    }
}

/// The observed facts under a connection's headline. Each fact keeps its
/// own field so the row renders separate chips instead of one joined
/// sentence: the outbound chain, then the live upload and download rates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ConnectionFacts {
    /// The outbound chain, when the owner published one.
    pub(super) chain: Option<String>,
    pub(super) upload: String,
    pub(super) download: String,
}

impl ConnectionFacts {
    pub(super) fn of(connection: &ConnectionSnapshot) -> Self {
        let chain = if !connection.chains.is_empty() {
            connection.chains.join(" → ")
        } else {
            connection.chain.clone()
        };
        let rate = |bps: f64| format!("{}/s", format_bytes(bps.max(0.0) as u64));
        Self {
            chain: (!chain.trim().is_empty()).then_some(chain),
            upload: format!("↑ {}", rate(connection.upload_bps)),
            download: format!("↓ {}", rate(connection.download_bps)),
        }
    }
}
