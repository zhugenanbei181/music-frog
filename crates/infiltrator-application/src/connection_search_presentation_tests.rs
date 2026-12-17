//! test-intent: behavior
use crate::connection_rate_application::project_connection;
use infiltrator_domain::connection_view::{
    ConnectionGroupingMode, ConnectionSortKey, ConnectionView,
};
use infiltrator_domain::runtime::{Connection, ConnectionMetadata};
use infiltrator_presentation::connection_grouping::ConnectionGroupingState;
use infiltrator_presentation::connection_page_model::ConnectionsPageModel;
use infiltrator_presentation::connection_search::project_search_row;
use infiltrator_test_support::connection_grouping_fixtures::grouping_snapshot;

#[test]
fn live_and_projected_facts_have_identical_case_insensitive_runs_and_metadata_matches() {
    let snapshot = grouping_snapshot();
    let live = &snapshot.connections[0];
    let projected = project_connection(live, Default::default());
    for query in [
        "API-0",
        "CLIENT-0",
        "203.0.113.1",
        "/usr/bin/client-0",
        "absent",
        "",
    ] {
        assert_eq!(
            project_search_row(live, query),
            project_search_row(&projected, query)
        );
    }
    let host = project_search_row(live, "API-0");
    assert!(host.visible);
    assert_eq!(
        host.endpoint
            .iter()
            .map(|run| run.text.as_str())
            .collect::<String>(),
        "api-0.example.org:443"
    );
    assert_eq!(
        host.endpoint
            .iter()
            .filter(|run| run.highlighted)
            .map(|run| run.text.as_str())
            .collect::<Vec<_>>(),
        ["api-0"]
    );
    let metadata = project_search_row(live, "203.0.113.1");
    assert!(metadata.visible);
    assert_eq!(metadata.matched_term[0].text, "203.0.113.1");
    assert!(metadata.matched_term[0].highlighted);
    let path = project_search_row(live, "/usr/bin/client-0");
    assert_eq!(path.matched_term[0].text, "/usr/bin/client-0");
    assert!(!project_search_row(live, "absent").visible);
}

#[test]
fn cached_search_counts_follow_refresh_and_distinguish_unavailable_from_observed_empty() {
    let mut snapshot = grouping_snapshot();
    let mut owner = ConnectionGroupingState::default();
    owner.edit_query("absent");
    assert!(!owner.summary_empty());
    owner.observe(&snapshot.connections);
    assert_eq!((owner.matched_count(), owner.source_count()), (0, 9));
    assert!(owner.summary_empty());
    owner.edit_query("api-0");
    assert_eq!(owner.matched_count(), 2);
    owner.mark_unavailable();
    assert_eq!(owner.source_count(), 9);
    assert_eq!(owner.matched_count(), 2);
    assert!(!owner.summary_empty());
    assert_eq!(owner.search_summary_key(), "conn_search_unavailable");
    snapshot
        .connections
        .retain(|row| row.id == "group-duplicate");
    owner.observe(&snapshot.connections);
    assert_eq!((owner.matched_count(), owner.source_count()), (1, 1));
    owner.observe(&[]);
    assert!(owner.summary_empty());
    assert_eq!((owner.matched_count(), owner.source_count()), (0, 0));
    owner.clear_observation();
    assert!(!owner.summary_empty());
    assert!(!owner.source_current());
    assert_eq!(owner.query(), "api-0");
}

#[test]
fn displayed_endpoint_search_preserves_live_and_projected_counts_groups_and_order() {
    fn connection(id: &str, host: &str, ip: &str, port: &str, download: u64) -> Connection {
        Connection {
            id: id.into(),
            metadata: ConnectionMetadata {
                host: host.into(),
                destination_ip: ip.into(),
                destination_port: port.into(),
                ..Default::default()
            },
            download,
            ..Default::default()
        }
    }

    fn assert_fold<C: ConnectionView + Clone>(rows: &[C], query: &str, expected: &[&str]) {
        let mut model = ConnectionsPageModel::default();
        model.observe(rows);
        model.edit_query(query);
        model.select(ConnectionGroupingMode::ByHost);
        model.select_sort(ConnectionSortKey::DownloadDesc);
        assert_eq!(model.source_count(), rows.len());
        assert_eq!(model.matched_count(), expected.len(), "matches for {query}");
        assert_eq!(
            model.rows().iter().map(|group| group.count).sum::<usize>(),
            expected.len(),
            "grouped matches for {query}"
        );
        let mut visible: Vec<C> = model.visible_rows().into_iter().cloned().collect();
        model.sort_rows(&mut visible);
        let ids: Vec<_> = visible.iter().map(|row| row.view_id()).collect();
        assert_eq!(ids, expected, "visible page rows for {query}");
    }

    let mut primary = connection(
        "west-primary",
        "west.fixture.test",
        "198.51.100.12",
        "8443",
        30,
    );
    primary.metadata.process_path = "/fixtures/west-client".into();
    let mut duplicate_match = connection(
        "west-both",
        "west.fixture.test",
        "198.51.100.13",
        "8443",
        60,
    );
    // A row matching the visible endpoint and the original metadata still
    // contributes a single count to the page and its group.
    duplicate_match.rule_payload = "west.fixture.test:8443".into();
    let live = [
        primary,
        duplicate_match,
        connection(
            "same-host",
            "west.fixture.test",
            "198.51.100.14",
            "9443",
            20,
        ),
        connection(
            "same-port",
            "east.fixture.test",
            "198.51.100.15",
            "8443",
            10,
        ),
        connection("ipv6", "", "2001:db8::9", "853", 15),
    ];
    let projected: Vec<_> = live
        .iter()
        .map(|row| project_connection(row, Default::default()))
        .collect();

    for (query, expected) in [
        (
            " WeSt.FIXTURE.TEST:8443 ",
            &["west-both", "west-primary"][..],
        ),
        ("east.fixture.test:9443", &[][..]),
        ("[2001:Db8::9]:853", &["ipv6"][..]),
        (
            "west.fixture.test",
            &["west-both", "west-primary", "same-host"][..],
        ),
        ("8443", &["west-both", "west-primary", "same-port"][..]),
        ("198.51.100.12", &["west-primary"][..]),
        ("/fixtures/west-client", &["west-primary"][..]),
    ] {
        assert_fold(&live, query, expected);
        assert_fold(&projected, query, expected);
    }

    let endpoint = project_search_row(&live[0], "WEST.FIXTURE.TEST:8443");
    assert_eq!(
        endpoint,
        project_search_row(&projected[0], "WEST.FIXTURE.TEST:8443")
    );
    assert!(endpoint.visible);
    assert_eq!(endpoint.endpoint.len(), 1);
    assert_eq!(endpoint.endpoint[0].text, "west.fixture.test:8443");
    assert!(endpoint.endpoint[0].highlighted);
    assert!(endpoint.matched_term.is_empty());

    let metadata_query = "198.51.100.12";
    let metadata = project_search_row(&projected[0], metadata_query);
    assert!(metadata.visible);
    assert_eq!(metadata.matched_term.len(), 1);
    assert_eq!(metadata.matched_term[0].text, metadata_query);
    assert!(metadata.matched_term[0].highlighted);
}
