use super::facts::join_endpoint;
use super::*;
use infiltrator_contract::connection::ConnectionRateObservation;
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::ConnectionsPageSnapshot;
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
use lurker_core_contract::page::{PageData, PageStatus};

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
    let rows = rows_for(
        "zh-CN",
        Some(&snapshot),
        "",
        None,
        ConnectionSortKey::default(),
        ConnectionGroupingMode::Flat,
    );
    assert_eq!(rows.len(), 2);
    match &rows[0] {
        Row::Connection {
            connection_id,
            label,
            process,
            facts,
            ..
        } => {
            assert_eq!(connection_id, "c1");
            assert_eq!(label, "a.example");
            assert_eq!(process.as_deref(), Some("chrome"));
            assert_eq!(facts.chain.as_deref(), Some("PROXY → DIRECT"));
            assert!(facts.upload.contains("KB"), "{}", facts.upload);
            assert!(facts.download.contains("KB"), "{}", facts.download);
        }
        other => panic!("first row must be the first connection: {other:?}"),
    }
    // No host and no process observed: the destination host is the label.
    match &rows[1] {
        Row::Connection { label, .. } => assert_eq!(label, "dest.example"),
        other => panic!("second row must be the second connection: {other:?}"),
    }
    let header = header_facts("zh-CN", Some(&snapshot));
    assert_eq!(header.active, "2");
    assert!(header.upload.contains("KB"), "{}", header.upload);
    assert!(header.download.contains("KB"), "{}", header.download);
    assert!(header.failure.is_empty());
}

#[test]
fn close_intents_carry_the_snapshot_row_id() {
    let mut snapshot = fixture_snapshot();
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("fixture-connections").unwrap(),
        None,
    ));
    let scope = snapshot.core.scope().unwrap();
    let mut row = connection("c1", "a.example", "chrome");
    assert!(CloseTarget::rendered(&scope, &row).is_none());
    row.start = "2026-12-16T02:00:00Z".into();
    assert_eq!(
        CloseTarget::rendered(&scope, &row).unwrap().intent(),
        CommandIntent::CloseConnection {
            id: "c1".to_owned()
        }
    );
    assert_eq!(close_all_intent(), CommandIntent::CloseAllConnections);
}

#[test]
fn without_a_snapshot_the_page_is_honestly_empty() {
    assert!(
        rows_for(
            "zh-CN",
            None,
            "",
            None,
            ConnectionSortKey::default(),
            ConnectionGroupingMode::Flat,
        )
        .is_empty()
    );
    let header = header_facts("zh-CN", None);
    assert_eq!(header.active, Lang("zh-CN").text("shell_readout_unknown"));
    assert_eq!(header.upload, Lang("zh-CN").text("shell_readout_unknown"));
    assert!(header.failure.is_empty());
}

#[test]
fn search_keeps_only_matching_connections() {
    let snapshot = fixture_snapshot();
    let rows = rows_for(
        "zh-CN",
        Some(&snapshot),
        "chrome",
        None,
        ConnectionSortKey::default(),
        ConnectionGroupingMode::Flat,
    );
    assert_eq!(rows.len(), 1, "{rows:?}");
    match &rows[0] {
        Row::Connection { connection_id, .. } => assert_eq!(connection_id, "c1"),
        other => panic!("the match must be the chrome connection: {other:?}"),
    }
    // The shared fold searches the destination host, not the
    // display host this page prefers for its label.
    assert_eq!(
        rows_for(
            "zh-CN",
            Some(&snapshot),
            "dest.example",
            None,
            ConnectionSortKey::default(),
            ConnectionGroupingMode::Flat,
        )
        .len(),
        2
    );
    assert!(
        rows_for(
            "zh-CN",
            Some(&snapshot),
            "zzz-nothing",
            None,
            ConnectionSortKey::default(),
            ConnectionGroupingMode::Flat,
        )
        .is_empty()
    );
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
    let rows = rows_for(
        "zh-CN",
        Some(&snapshot),
        "",
        None,
        ConnectionSortKey::default(),
        ConnectionGroupingMode::Flat,
    );
    assert_eq!(rows.len(), 4, "{rows:?}");
    assert!(matches!(rows[2], Row::Section { .. }));
    match &rows[3] {
        Row::Closed {
            id,
            label,
            outbound,
            rule,
            upload,
            download,
        } => {
            assert_eq!(id, "x1");
            assert_eq!(label, "old.example");
            assert_eq!(outbound.as_deref(), Some("PROXY"));
            assert_eq!(rule.as_deref(), Some("DOMAIN-SUFFIX"));
            assert!(upload.contains("KB"), "{upload}");
            assert!(download.contains("KB"), "{download}");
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
    let selected = DetailKey::rendered(
        snapshot.core.scope().as_ref(),
        &snapshot
            .pages
            .connections
            .data
            .as_ref()
            .unwrap()
            .connections[0],
    );
    let rows = rows_for(
        "zh-CN",
        Some(&snapshot),
        "",
        Some(&selected),
        ConnectionSortKey::default(),
        ConnectionGroupingMode::Flat,
    );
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
    let first = DetailKey::rendered(None, &connection("c1", "a.example", "chrome"));
    let second = DetailKey::rendered(None, &connection("c2", "b.example", "chrome"));
    assert_eq!(toggled_selection(None, &first), Some(first.clone()));
    assert_eq!(
        toggled_selection(Some(&second), &first),
        Some(first.clone())
    );
    assert_eq!(toggled_selection(Some(&first), &first), None);
}

#[test]
fn endpoint_joining_keeps_whichever_half_was_published() {
    assert_eq!(join_endpoint("10.0.0.1", "443"), "10.0.0.1:443");
    assert_eq!(join_endpoint("10.0.0.1", ""), "10.0.0.1");
    assert_eq!(join_endpoint("", "443"), ":443");
    assert_eq!(join_endpoint("", ""), "");
}

#[test]
fn rows_follow_the_selected_shared_sort_key() {
    fn ids_of(rows: &[Row]) -> Vec<&str> {
        rows.iter()
            .filter_map(|row| match row {
                Row::Connection { connection_id, .. } => Some(connection_id.as_str()),
                _ => None,
            })
            .collect()
    }
    let mut snapshot = fixture_snapshot();
    if let Some(data) = snapshot.pages.connections.data.as_mut() {
        // c1 uploaded most; c2 downloaded most.
        data.connections[0].upload_total = 99_999;
        data.connections[0].download_total = 1;
        data.connections[1].upload_total = 1;
        data.connections[1].download_total = 99_999;
    }
    let by_download = rows_for(
        "zh-CN",
        Some(&snapshot),
        "",
        None,
        ConnectionSortKey::DownloadDesc,
        ConnectionGroupingMode::Flat,
    );
    assert_eq!(ids_of(&by_download), ["c2", "c1"]);
    let by_upload = rows_for(
        "zh-CN",
        Some(&snapshot),
        "",
        None,
        ConnectionSortKey::UploadDesc,
        ConnectionGroupingMode::Flat,
    );
    assert_eq!(ids_of(&by_upload), ["c1", "c2"]);
}

#[test]
fn grouped_by_process_renders_headers_then_their_members() {
    let snapshot = fixture_snapshot();
    let rows = rows_for(
        "zh-CN",
        Some(&snapshot),
        "",
        None,
        ConnectionSortKey::default(),
        ConnectionGroupingMode::ByProcess,
    );
    assert_eq!(rows.len(), 4, "{rows:?}");
    match &rows[0] {
        Row::Group {
            key, label, count, ..
        } => {
            assert_eq!(key, "chrome");
            assert_eq!(label, "chrome");
            assert_eq!(*count, 1);
        }
        other => panic!("first row must be the chrome group: {other:?}"),
    }
    match &rows[1] {
        Row::Connection { connection_id, .. } => assert_eq!(connection_id, "c1"),
        other => panic!("second row must be the chrome member: {other:?}"),
    }
    match &rows[2] {
        Row::Group { key, .. } => assert_eq!(key, "unknown"),
        other => panic!("third row must be the unknown-process group: {other:?}"),
    }
    match &rows[3] {
        Row::Connection { connection_id, .. } => assert_eq!(connection_id, "c2"),
        other => panic!("fourth row must be the unknown member: {other:?}"),
    }
}

#[test]
fn grouped_by_host_collects_every_member_under_one_header() {
    let snapshot = fixture_snapshot();
    let rows = rows_for(
        "zh-CN",
        Some(&snapshot),
        "",
        None,
        ConnectionSortKey::default(),
        ConnectionGroupingMode::ByHost,
    );
    assert_eq!(rows.len(), 3, "{rows:?}");
    match &rows[0] {
        Row::Group { key, count, .. } => {
            assert_eq!(key, "dest.example");
            assert_eq!(*count, 2);
        }
        other => panic!("first row must be the shared host group: {other:?}"),
    }
}

#[test]
fn group_key_uses_the_shared_domain_key_functions() {
    let mut conn = connection("c9", "a.example", "/opt/Chrome/chrome.exe");
    assert_eq!(
        group_key(&conn, ConnectionGroupingMode::ByProcess),
        "chrome"
    );
    conn.process = String::new();
    assert_eq!(
        group_key(&conn, ConnectionGroupingMode::ByProcess),
        "unknown"
    );
    // The fixture's destination host wins over the display host.
    assert_eq!(
        group_key(&conn, ConnectionGroupingMode::ByHost),
        "dest.example"
    );
}

fn sample_row(id: &str) -> Row {
    Row::Connection {
        connection_id: id.to_owned(),
        target: Box::new(None),
        detail_key: Arc::new(DetailKey::rendered(None, &connection(id, id, ""))),
        label: id.to_owned(),
        process: None,
        endpoint_marks: Vec::new(),
        facts: ConnectionFacts {
            chain: None,
            upload: "↑ 0 B/s".to_owned(),
            download: "↓ 0 B/s".to_owned(),
        },
        expanded: false,
        detail_lines: Vec::new(),
    }
}

#[test]
fn pause_freezes_the_rendered_rows_and_resume_returns_to_live() {
    let header = HeaderFacts {
        active: "2".to_owned(),
        upload: "1 KB".to_owned(),
        download: "3 KB".to_owned(),
        failure: String::new(),
    };
    let frozen = toggled_phase(
        &FeedPhase::Live,
        vec![sample_row("c1")],
        header.clone(),
        "search".to_owned(),
    );
    assert!(frozen.is_paused());
    // Newer live rows never leak into a paused render.
    assert_eq!(
        rows_at(&frozen, vec![sample_row("c2"), sample_row("c3")]),
        vec![sample_row("c1")]
    );
    match &frozen {
        FeedPhase::Paused {
            header: frozen_header,
            search,
            ..
        } => {
            assert_eq!(*frozen_header, header);
            assert_eq!(search, "search");
        }
        FeedPhase::Live => panic!("the toggle from live must freeze"),
    }
    let resumed = toggled_phase(&frozen, vec![sample_row("c9")], header, String::new());
    assert_eq!(resumed, FeedPhase::Live);
    assert_eq!(
        rows_at(&resumed, vec![sample_row("c9")]),
        vec![sample_row("c9")]
    );
}
