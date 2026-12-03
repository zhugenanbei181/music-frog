use super::*;
use crate::state::diagnostics::ConnectionFeedState;
use infiltrator_contract::connection::ConnectionRateObservation;
use infiltrator_contract::connection_view_preference::{
    ConnectionColumn, ConnectionColumnWidthDelta, ConnectionViewIntent, ConnectionViewMode,
};
use infiltrator_domain::connection_observation::ConnectionObservationInstant;
use infiltrator_domain::connection_observation::ObservedConnections;
use infiltrator_domain::connection_rate::{
    ConnectionRate, ConnectionRates, HIGH_THROUGHPUT_THRESHOLD_BPS, PULSE_MAX_INTENSITY,
    PULSE_MIN_INTENSITY,
};
use infiltrator_domain::connection_view::matches_search;
use infiltrator_domain::connection_view::{ConnectionSortKey, aggregate_connections, route_chain};
use infiltrator_domain::runtime::ConnectionSnapshot;
use infiltrator_domain::runtime::{Connection, ConnectionMetadata};
use infiltrator_presentation::connection_page_chrome::grouping_control_mounted;
use infiltrator_presentation::connection_page_model::ConnectionsPageModel;
use infiltrator_presentation::connection_view_projection::{
    CONNECTION_VIEW_MODE_LIST_KEY, CONNECTION_VIEW_MODE_TABLE_KEY,
    CONNECTION_VIEW_RESET_COLUMNS_KEY, CONNECTION_VIEW_TITLE_KEY,
    project_connection_column_choices,
};
use infiltrator_shared::locales::{Lang, Localizer};

/// The row order the shared connections page model publishes for one sort key.
fn ordered_ids(
    model: &mut ConnectionsPageModel<Connection>,
    key: ConnectionSortKey,
    rates: &ConnectionRates,
) -> Vec<String> {
    model.select_sort(key);
    model
        .ordered_rated_rows(rates)
        .iter()
        .map(|row| row.row.id.clone())
        .collect()
}

fn make_test_conn(id: &str, host: &str, process: &str, up: u64, down: u64) -> Connection {
    Connection {
        id: id.to_string(),
        metadata: ConnectionMetadata {
            network: "tcp".to_string(),
            connection_type: "TLS".to_string(),
            source_ip: "192.168.1.50".to_string(),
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
        upload: up,
        download: down,
        start: "2026-09-01T12:00:00Z".to_string(),
        rule: "DomainSuffix".to_string(),
        rule_payload: "example.com".to_string(),
        chains: vec!["DMIT".to_string(), "PROXY".to_string()],
    }
}

fn observed(upload_total: u64) -> ObservedConnections {
    ObservedConnections::new(
        ConnectionSnapshot {
            upload_total,
            ..Default::default()
        },
        ConnectionObservationInstant::unobserved(),
    )
}

#[test]
fn a_paused_connection_feed_keeps_only_the_newest_owner_frame() {
    let mut feed = ConnectionFeedState::default();
    assert_eq!(
        feed.accept(observed(1))
            .map(|frame| { frame.snapshot().upload_total }),
        Some(1)
    );

    assert!(feed.toggle().is_none());
    assert!(feed.is_paused());
    assert!(feed.accept(observed(2)).is_none());
    assert!(feed.accept(observed(3)).is_none());

    let resumed = feed.toggle().expect("the newest paused frame");
    assert_eq!(resumed.snapshot().upload_total, 3);
    assert!(!feed.is_paused());
}

#[test]
fn test_extract_process_name() {
    assert_eq!(extract_process_name("/usr/bin/firefox"), "firefox");
    assert_eq!(
        extract_process_name("C:\\Program Files\\Zed\\zed-editor.exe"),
        "zed-editor"
    );
    assert_eq!(extract_process_name("zed-editor"), "zed-editor");
    assert_eq!(extract_process_name(""), "");
    assert_eq!(extract_process_name("   "), "");
}

#[test]
fn test_outbound_target_info() {
    let mut conn = make_test_conn("1", "google.com", "", 100, 200);
    let (target, kind) = outbound_target_info(&conn);
    assert_eq!(target, "DMIT");
    assert_eq!(kind, BadgeKind::Accent);

    conn.chains = vec!["DIRECT".to_string()];
    let (target, kind) = outbound_target_info(&conn);
    assert_eq!(target, "DIRECT");
    assert_eq!(kind, BadgeKind::Success);

    conn.chains = vec!["REJECT".to_string()];
    let (target, kind) = outbound_target_info(&conn);
    assert_eq!(target, "REJECT");
    assert_eq!(kind, BadgeKind::Danger);
}

#[test]
fn test_filter_connection() {
    let conn = make_test_conn("c1", "api.openai.com", "/usr/bin/chromium", 100, 200);
    assert!(matches_search(&conn, ""));
    assert!(matches_search(&conn, "openai"));
    assert!(matches_search(&conn, "chromium"));
    assert!(matches_search(&conn, "DMIT"));
    assert!(!matches_search(&conn, "nonexistent"));
}

#[test]
fn test_sort_connections() {
    let conns = vec![
        make_test_conn("1", "b.com", "", 100, 500),
        make_test_conn("2", "a.com", "", 900, 200),
        make_test_conn("3", "c.com", "", 500, 800),
    ];

    // Cumulative keys keep the original ordering through the shared reduction.
    let empty = ConnectionRates::default();
    let mut model = ConnectionsPageModel::<Connection>::default();
    model.observe(&conns);
    assert_eq!(
        ordered_ids(&mut model, ConnectionSortKey::DownloadDesc, &empty),
        vec!["3", "1", "2"]
    );
    assert_eq!(
        ordered_ids(&mut model, ConnectionSortKey::UploadDesc, &empty),
        vec!["2", "3", "1"]
    );
    assert_eq!(
        ordered_ids(&mut model, ConnectionSortKey::HostAsc, &empty),
        vec!["2", "1", "3"]
    );

    // DUAL-13-12: the rate keys rank on the derived instantaneous rates, not
    // on the cumulative totals above.
    let rates = ConnectionRates::from_pairs([
        (
            "1".to_string(),
            ConnectionRate {
                observation: ConnectionRateObservation::Measured,
                upload_bps: 0.0,
                download_bps: 9_000.0,
                ..Default::default()
            },
        ),
        (
            "2".to_string(),
            ConnectionRate {
                observation: ConnectionRateObservation::Measured,
                upload_bps: 5_000.0,
                download_bps: 0.0,
                ..Default::default()
            },
        ),
        (
            "3".to_string(),
            ConnectionRate {
                observation: ConnectionRateObservation::Measured,
                upload_bps: 1_000.0,
                download_bps: 1_000.0,
                ..Default::default()
            },
        ),
    ]);
    assert_eq!(
        ordered_ids(&mut model, ConnectionSortKey::DownloadRateDesc, &rates),
        vec!["1", "3", "2"]
    );
    assert_eq!(
        ordered_ids(&mut model, ConnectionSortKey::UploadRateDesc, &rates),
        vec!["2", "3", "1"]
    );

    // The windowed view slices the rated rows, so the bounds still line up.
    let mut windowed = ConnectionsPageModel::<Connection>::default();
    windowed.observe(&conns[..2]);
    assert_eq!(windowed.ordered_rated_rows(&rates).len(), 2);
}

#[test]
fn test_high_throughput_pulse_uses_the_shared_threshold() {
    let slow = make_test_conn("slow", "slow.example.com", "/usr/bin/curl", 0, 0);
    let fast = make_test_conn("fast", "fast.example.com", "/usr/bin/curl", 0, 0);
    let threshold = HIGH_THROUGHPUT_THRESHOLD_BPS;
    let rates = ConnectionRates::from_pairs([
        (
            "slow".to_string(),
            ConnectionRate {
                observation: ConnectionRateObservation::Measured,
                upload_bps: threshold - 1.0,
                download_bps: 1_000.0,
                ..Default::default()
            },
        ),
        (
            "fast".to_string(),
            ConnectionRate {
                observation: ConnectionRateObservation::Measured,
                upload_bps: threshold,
                download_bps: 0.0,
                ..Default::default()
            },
        ),
    ]);

    // Below the threshold: no glow at any phase.
    assert_eq!(connection_pulse_intensity(&slow, &rates, 0.5), 0.0);
    // At/above the threshold: the shared breathing intensity, deterministic
    // for a given phase and strongest at the mid-breath.
    let low = connection_pulse_intensity(&fast, &rates, 0.0);
    let peak = connection_pulse_intensity(&fast, &rates, 0.5);
    assert_eq!(low, PULSE_MIN_INTENSITY);
    assert!(peak > low);
    assert!((peak - PULSE_MAX_INTENSITY).abs() < 1e-5);
    // A connection with no observation window shows no glow.
    let unknown = make_test_conn("unknown", "x.example.com", "/bin/x", 0, 0);
    assert_eq!(connection_pulse_intensity(&unknown, &rates, 0.5), 0.0);
}
#[test]
fn test_shared_connection_view_reductions_are_delegated() {
    use infiltrator_domain::connection_view::{
        ConnectionGroupingMode, ConnectionSortKey, quick_rule_spec,
    };

    let conns = vec![
        make_test_conn("1", "b.com", "/usr/bin/git", 100, 500),
        make_test_conn("2", "a.com", "/usr/bin/curl", 900, 200),
    ];

    // Search (DUAL-13-13) and sort resolve through the shared domain.
    assert!(matches_search(&conns[0], "git"));
    assert!(!matches_search(&conns[0], "curl"));
    let mut model = ConnectionsPageModel::<Connection>::default();
    model.observe(&conns);
    // The sort is the shared reduction: the upload-descending key puts the
    // connection with the larger upload first.
    model.select_sort(ConnectionSortKey::UploadDesc);
    let rows = model.ordered_rated_rows(&ConnectionRates::default());
    assert_eq!(rows[0].row.id, "2");

    // Aggregation (DUAL-13-02) is the shared bucket reduction.
    let buckets = aggregate_connections(&conns, ConnectionGroupingMode::ByProcess);
    assert_eq!(buckets.len(), 2);
    assert_eq!(buckets[0].key, "curl");
    assert_eq!(buckets[0].upload_total, 900);

    // Reverse rule draft (DUAL-13-09) uses the bare host, not host:port.
    let spec = quick_rule_spec(rows[0].row, "DIRECT");
    assert_eq!(spec.pattern, "DOMAIN-SUFFIX,a.com");
    assert_eq!(spec.rule_line(), "DOMAIN-SUFFIX,a.com,DIRECT");
}

#[test]
fn test_stream_state_maps_to_shared_phase() {
    use infiltrator_contract::connection::ConnectionStreamPhase;

    assert_eq!(
        RuntimeStreamState::Idle.shared_phase(),
        ConnectionStreamPhase::Idle
    );
    assert_eq!(
        RuntimeStreamState::Connecting.shared_phase(),
        ConnectionStreamPhase::Connecting
    );
    assert_eq!(
        RuntimeStreamState::Connected.shared_phase(),
        ConnectionStreamPhase::Live
    );
    assert_eq!(
        RuntimeStreamState::Reconnecting.shared_phase(),
        ConnectionStreamPhase::Reconnecting
    );
    assert_eq!(
        RuntimeStreamState::Failed("closed".to_string()).shared_phase(),
        ConnectionStreamPhase::Unavailable
    );
}

#[test]
fn test_route_chain_hops_parse_through_shared_model() {
    let conn = make_test_conn("1", "google.com", "/usr/bin/chrome", 0, 0);
    let chain = route_chain(&conn);
    assert_eq!(chain.hops(), ["DMIT", "PROXY"]);
    assert_eq!(chain.first(), Some("DMIT"));
    assert_eq!(chain.display(" → "), "DMIT → PROXY");
}

#[test]
fn view_controls_read_all_copy_from_the_shared_catalog() {
    let column_choices = project_connection_column_choices();
    assert_eq!(column_choices.len(), ConnectionColumn::ALL.len());
    for key in [
        CONNECTION_VIEW_MODE_LIST_KEY,
        CONNECTION_VIEW_MODE_TABLE_KEY,
        CONNECTION_VIEW_RESET_COLUMNS_KEY,
        CONNECTION_VIEW_TITLE_KEY,
    ]
    .into_iter()
    .chain(column_choices.iter().map(|choice| choice.label_key))
    {
        for language in ["zh-CN", "en-US"] {
            assert_ne!(Lang(language).tr(key).as_ref(), key);
        }
    }
}

#[test]
fn view_mode_controls_publish_only_typed_preference_intents() {
    let modes = [
        ConnectionViewIntent::SetViewMode {
            mode: ConnectionViewMode::List,
        },
        ConnectionViewIntent::SetViewMode {
            mode: ConnectionViewMode::Table,
        },
        ConnectionViewIntent::ToggleColumn {
            column: ConnectionColumn::Host,
        },
        ConnectionViewIntent::ResizeColumn {
            column: ConnectionColumn::Host,
            delta: ConnectionColumnWidthDelta::Wider,
        },
        ConnectionViewIntent::ResetColumns,
    ];
    for intent in modes {
        assert!(matches!(
            Message::ApplyConnectionViewPreference { intent },
            Message::ApplyConnectionViewPreference { .. }
        ));
    }
}

#[test]
fn visible_columns_come_from_the_projection_readback() {
    let (state, _) = AppState::new();
    let visible: Vec<_> = state
        .diag
        .connection_view
        .columns
        .iter()
        .map(|column| column.column)
        .collect();
    assert_eq!(visible, ConnectionColumn::DEFAULT_VISIBLE.to_vec());
    let choices = connection_view_controls::column_choices(&state.diag.connection_view);
    assert_eq!(choices.len(), ConnectionColumn::ALL.len());
    for choice in choices {
        let expected = project_connection_column_choices()
            .into_iter()
            .find(|candidate| candidate.semantic_id == choice.semantic_id)
            .expect("shared column choice");
        assert_eq!(choice.visible, visible.contains(&expected.column));
        assert_eq!(
            choice.intent,
            ConnectionViewIntent::ToggleColumn {
                column: expected.column,
            }
        );
    }
}

#[test]
fn the_table_morphology_is_the_only_one_without_the_grouping_control() {
    // The table shows one row per connection, so the grouping buckets have no
    // place there: mounting the control in the table would fold rows the
    // table cannot show.
    assert!(grouping_control_mounted(ConnectionViewMode::List));
    assert!(!grouping_control_mounted(ConnectionViewMode::Table));
}
