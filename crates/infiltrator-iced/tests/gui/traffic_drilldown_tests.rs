//! The cross-dimensional drilldown panel draws the owner's answer and
//! publishes the two typed intents it offers (TRAFFICAUDIT-001).
//! test-intent: behavior

use super::*;
use crate::state::traffic::TrafficDrilldownSelection;
use crate::types::message::traffic_page_intent::TrafficPageIntent;
use infiltrator_application::traffic_audit_application::TrafficAuditApplication;
use infiltrator_domain::connection_rate::{ConnectionRate, ConnectionRates};
use infiltrator_domain::runtime::{Connection, ConnectionMetadata};
use infiltrator_domain::traffic_audit::TrafficWindow;
use infiltrator_domain::traffic_audit_readback::TrafficDrilldownBranch;
use infiltrator_shared::locales::Lang;

/// The instant every observation in this file is stamped against.
const NOW_SECS: u64 = 1_700_000_000;

fn make_test_conn(
    id: &str,
    host: &str,
    source_ip: &str,
    process: &str,
    chains: Vec<String>,
) -> Connection {
    Connection {
        id: id.to_string(),
        metadata: ConnectionMetadata {
            network: "tcp".to_string(),
            connection_type: "TLS".to_string(),
            source_ip: source_ip.to_string(),
            destination_ip: "1.1.1.1".to_string(),
            source_port: "50000".to_string(),
            destination_port: "443".to_string(),
            host: host.to_string(),
            dns_mode: "fake-ip".to_string(),
            process_path: process.to_string(),
            special_proxy: String::new(),
            destination_geo_ip: None,
            destination_ip_asn: String::new(),
        },
        start: "2026-09-01T12:00:00Z".to_string(),
        rule: "Match".to_string(),
        rule_payload: String::new(),
        chains,
        ..Connection::default()
    }
}

fn rates_for(pairs: &[(&str, u64, u64)]) -> ConnectionRates {
    ConnectionRates::from_pairs(pairs.iter().map(|(id, up, down)| {
        (
            (*id).to_string(),
            ConnectionRate {
                upload_delta_bytes: *up,
                download_delta_bytes: *down,
                ..ConnectionRate::default()
            },
        )
    }))
}

/// A state whose shared audit owner has published one observation.
fn observed_state() -> AppState {
    let (mut state, _) = AppState::new();
    state
        .diag
        .traffic_audit
        .attach_shared_audit(TrafficAuditApplication::new());
    let conns = vec![make_test_conn(
        "c1",
        "google.com",
        "10.0.0.1",
        "/bin/git",
        vec!["ProxyGroup".into()],
    )];
    let rates = rates_for(&[("c1", 100, 900)]);
    state.diag.traffic_audit.observe(NOW_SECS, &conns, &rates);
    state
}

/// Without an owner answer there is no drilldown to draw, so the panel
/// answers `None` rather than inventing an empty tree.
#[test]
fn the_panel_has_no_answer_before_the_owner_published_one() {
    let (state, _) = AppState::new();
    assert!(drilldown_section(&state, Lang(&state.shell.lang)).is_none());
}

/// The owner's answer is the only source of the panel: once the shared
/// owner published a tree, the panel draws it.
#[test]
fn the_panel_draws_the_owner_answer_once_it_published_one() {
    let state = observed_state();
    assert!(drilldown_section(&state, Lang(&state.shell.lang)).is_some());

    // The tree is the owner's: process -> domain/device -> outbound.
    let readback = state
        .diag
        .traffic_audit
        .drilldown_readback(DRILLDOWN_PROCESS_LIMIT)
        .expect("observed");
    assert_eq!(readback.processes.len(), 1);
    let process = &readback.processes[0];
    assert_eq!(process.process, "git");
    let domain = process
        .branches
        .iter()
        .find(|branch| branch.branch == TrafficDrilldownBranch::Domain)
        .expect("the owner records the host branch");
    assert_eq!(domain.entity, "google.com");
    assert_eq!(domain.outbounds.len(), 1);
    assert_eq!(domain.outbounds[0].entity, "ProxyGroup");
    let device = process
        .branches
        .iter()
        .find(|branch| branch.branch == TrafficDrilldownBranch::Device)
        .expect("the owner records the device branch");
    assert_eq!(device.entity, "10.0.0.1");

    // The projection draws the owner's names and shares, nothing else.
    let tree = project_traffic_drilldown(&readback, "git").expect("known process");
    assert_eq!(tree.branches.len(), 2);
    assert_eq!(tree.branches[0].branch_label_key, "traffic_dim_domains");
}

/// The two intents the panel offers are the only way its selection moves:
/// opening names one process, closing collapses it again.
#[test]
fn the_typed_intents_move_the_drilldown_selection() {
    let mut state = observed_state();

    let _ = state.update(Message::TrafficPage(TrafficPageIntent::OpenDrilldown(
        "git".to_string(),
    )));
    assert_eq!(
        state.diag.traffic_audit.drilldown,
        TrafficDrilldownSelection::Process("git".to_string())
    );

    let _ = state.update(Message::TrafficPage(TrafficPageIntent::CloseDrilldown));
    assert_eq!(
        state.diag.traffic_audit.drilldown,
        TrafficDrilldownSelection::Closed
    );
}

/// The window is the reader's own selection, so the panel's answer follows
/// it rather than a fixed range of its own.
#[test]
fn the_panel_follows_the_readers_window() {
    let mut state = observed_state();

    let _ = state.update(Message::TrafficPage(TrafficPageIntent::SetWindow(
        TrafficWindow::LastMonth,
    )));
    assert_eq!(state.diag.traffic_audit.window, TrafficWindow::LastMonth);
    assert!(drilldown_section(&state, Lang(&state.shell.lang)).is_some());
}

/// Clearing the history empties the owner, so no drilldown survives it.
#[test]
fn clearing_the_history_closes_the_drilldown() {
    let mut state = observed_state();
    let _ = state.update(Message::TrafficPage(TrafficPageIntent::OpenDrilldown(
        "git".to_string(),
    )));
    state.diag.traffic_audit.clear();
    assert_eq!(
        state.diag.traffic_audit.drilldown,
        TrafficDrilldownSelection::Closed
    );
    assert!(drilldown_section(&state, Lang(&state.shell.lang)).is_none());
}
