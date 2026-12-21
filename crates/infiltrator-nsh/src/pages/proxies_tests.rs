use super::*;
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::runtime_settings::RuntimeProbeSettings;
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{
    CoreGeneration, CoreIdentity, CoreInstanceId, CoreScope, EngineId,
};
use lurker_core_contract::outbound::details::{
    OutboundDetail, OutboundDetailsSnapshot, OutboundDetailsState, OutboundProbeAvailability,
    OutboundSnapshot, OutboundUdpSupport,
};
use lurker_core_contract::outbound::identity::SnapshotRevision;
use lurker_core_contract::outbound::inventory::{
    OutboundGroupVisibility, OutboundInventorySnapshot, OutboundSelectionSet,
};
use lurker_core_contract::outbound::preferences::{
    OutboundUiPreferenceIntent, OutboundUiPreferencesSnapshot, OutboundUiPreferencesValues,
};
use lurker_core_contract::outbound::probe::{OutboundProbeBatchScope, OutboundSelectionIntent};
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;

#[path = "proxies_fence_tests.rs"]
mod fence_tests;

#[path = "proxies_order_tests.rs"]
mod order_tests;

#[path = "proxies_disclosure_tests.rs"]
mod disclosure_tests;

fn engine() -> EngineId {
    EngineId::new("mihomo").unwrap()
}

fn outbound(value: &str) -> OutboundId {
    OutboundId::new(engine(), value).unwrap()
}

fn scope() -> CoreScope {
    CoreScope {
        identity: CoreIdentity::new(
            engine(),
            CoreInstanceId::new("test-instance").unwrap(),
            None,
        ),
        generation: CoreGeneration::new(1),
        session_token: Some(SessionToken::new(42)),
    }
}

fn fixture_snapshot() -> SurfaceSnapshot {
    let group = outbound("group-auto");
    let node_a = outbound("node-a");
    let node_b = outbound("node-b");
    let inventory = OutboundInventorySnapshot::new(
        scope(),
        SnapshotRevision::new(7),
        OutboundInventoryState::Ready {
            entries: vec![
                OutboundSnapshot {
                    id: group.clone(),
                    display_name: Some("Auto".to_owned()),
                },
                OutboundSnapshot {
                    id: node_a.clone(),
                    display_name: Some("Node A".to_owned()),
                },
                OutboundSnapshot {
                    id: node_b,
                    display_name: None,
                },
            ],
            collections: vec![OutboundSelectionSet {
                id: group,
                member_ids: vec![node_a.clone(), outbound("node-b")],
                hidden: Default::default(),
                availability: SelectionAvailability::Selectable,
                preferred: Default::default(),
                selection: OutboundSelectionState::Ready { selected: node_a },
            }],
        },
    )
    .unwrap();
    let mut snapshot = SurfaceSnapshot::unavailable(
        SurfaceKind::NshDesktop,
        HostKind::Desktop,
        Failure::unsupported("test host"),
    );
    let active = scope();
    snapshot.core.identity = Some(active.identity);
    snapshot.core.generation = active.generation.value();
    snapshot.core.session_token = active.session_token;
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.outbound_inventory = PageData {
        status: PageStatus::Ready,
        data: Some(inventory),
    };
    snapshot.probe_settings = RuntimeProbeSettingsState::Available {
        settings: RuntimeProbeSettings::new("https://probe.example.test/check", 5000).unwrap(),
    };
    snapshot
}

fn snapshot_with_published_sort() -> SurfaceSnapshot {
    let mut snapshot = fixture_snapshot();
    let preferences = OutboundUiPreferencesSnapshot::new(
        scope(),
        SnapshotRevision::new(3),
        OutboundUiPreferencesValues {
            favorite_outbound_ids: vec![outbound("node-b")],
            sort_order: OutboundSortOrder::NameDescending,
            ..Default::default()
        },
    )
    .unwrap();
    snapshot.outbound_ui_preferences = PageData {
        status: PageStatus::Ready,
        data: Some(preferences),
    };
    snapshot
}

fn snapshot_with_healthy_only() -> SurfaceSnapshot {
    let mut snapshot = fixture_snapshot();
    let preferences = OutboundUiPreferencesSnapshot::new(
        scope(),
        SnapshotRevision::new(3),
        OutboundUiPreferencesValues {
            health_filter: OutboundHealthFilter::HealthyOnly,
            ..Default::default()
        },
    )
    .unwrap();
    snapshot.outbound_ui_preferences = PageData {
        status: PageStatus::Ready,
        data: Some(preferences),
    };
    snapshot
}

fn detail(id: OutboundId, health: OutboundHealthObservation) -> OutboundDetail {
    OutboundDetail {
        id,
        protocol: OutboundProtocolObservation::Unknown,
        protocol_display_name: None,
        cipher: OutboundObservation::Unknown,
        cipher_display_name: None,
        collection_kind: OutboundObservation::Unknown,
        features: OutboundObservation::Unknown,
        endpoint: OutboundObservation::Unknown,
        udp: OutboundUdpSupport::Unknown,
        health,
        current_latency_ms: OutboundObservation::Unknown,
        latency_history: OutboundObservation::Unknown,
        rtt: OutboundObservation::Unknown,
        historical_egress: OutboundObservation::Unknown,
        probe_availability: OutboundProbeAvailability::Unknown,
    }
}

fn healthy_only_snapshot_with_details(details: Vec<OutboundDetail>) -> SurfaceSnapshot {
    let mut snapshot = snapshot_with_healthy_only();
    let details = OutboundDetailsSnapshot::new(
        scope(),
        SnapshotRevision::new(5),
        OutboundDetailsState::Ready { details },
    )
    .unwrap();
    snapshot.outbound_details = PageData {
        status: PageStatus::Ready,
        data: Some(details),
    };
    snapshot
}

fn snapshot_with_collapsed_group() -> SurfaceSnapshot {
    let mut snapshot = fixture_snapshot();
    let preferences = OutboundUiPreferencesSnapshot::new(
        scope(),
        SnapshotRevision::new(3),
        OutboundUiPreferencesValues {
            collapsed_group_ids: vec![outbound("group-auto")],
            ..Default::default()
        },
    )
    .unwrap();
    snapshot.outbound_ui_preferences = PageData {
        status: PageStatus::Ready,
        data: Some(preferences),
    };
    snapshot
}

fn snapshot_with_details(details: Vec<OutboundDetail>) -> SurfaceSnapshot {
    let mut snapshot = fixture_snapshot();
    let details = OutboundDetailsSnapshot::new(
        scope(),
        SnapshotRevision::new(5),
        OutboundDetailsState::Ready { details },
    )
    .unwrap();
    snapshot.outbound_details = PageData {
        status: PageStatus::Ready,
        data: Some(details),
    };
    snapshot
}

fn probeable_detail(id: OutboundId, health: OutboundHealthObservation) -> OutboundDetail {
    let mut detail = detail(id, health);
    detail.probe_availability = OutboundProbeAvailability::Supported;
    detail
}

fn snapshot_with_hidden_group() -> SurfaceSnapshot {
    let group = outbound("group-auto");
    let secret = outbound("group-secret");
    let node_a = outbound("node-a");
    let node_b = outbound("node-b");
    let inventory = OutboundInventorySnapshot::new(
        scope(),
        SnapshotRevision::new(7),
        OutboundInventoryState::Ready {
            entries: vec![
                OutboundSnapshot {
                    id: group.clone(),
                    display_name: Some("Auto".to_owned()),
                },
                OutboundSnapshot {
                    id: secret.clone(),
                    display_name: Some("Secret".to_owned()),
                },
                OutboundSnapshot {
                    id: node_a.clone(),
                    display_name: Some("Node A".to_owned()),
                },
                OutboundSnapshot {
                    id: node_b,
                    display_name: None,
                },
            ],
            collections: vec![
                OutboundSelectionSet {
                    id: group,
                    member_ids: vec![node_a.clone(), outbound("node-b")],
                    hidden: Default::default(),
                    availability: SelectionAvailability::Selectable,
                    preferred: Default::default(),
                    selection: OutboundSelectionState::Ready { selected: node_a },
                },
                OutboundSelectionSet {
                    id: secret,
                    member_ids: vec![outbound("node-b")],
                    hidden: OutboundGroupVisibility::Hidden,
                    availability: SelectionAvailability::Selectable,
                    preferred: Default::default(),
                    selection: OutboundSelectionState::Ready {
                        selected: outbound("node-b"),
                    },
                },
            ],
        },
    )
    .unwrap();
    let mut snapshot = fixture_snapshot();
    snapshot.outbound_inventory = PageData {
        status: PageStatus::Ready,
        data: Some(inventory),
    };
    snapshot
}

fn showing_hidden_groups(mut snapshot: SurfaceSnapshot) -> SurfaceSnapshot {
    let published = snapshot_with_published_sort();
    let mut preferences = published.outbound_ui_preferences.data.unwrap();
    preferences.show_hidden_groups = true;
    snapshot.outbound_ui_preferences = PageData {
        status: PageStatus::Ready,
        data: Some(preferences),
    };
    snapshot
}

#[test]
fn rows_carry_group_current_and_member_selection_facts() {
    let snapshot = fixture_snapshot();
    let rows = rows_for("zh-CN", Some(&snapshot), &FilterQuery::MatchAll, None);
    assert_eq!(rows.len(), 3);
    match &rows[0] {
        Row::Group {
            title,
            current_line,
            ..
        } => {
            assert_eq!(title, "Auto");
            assert!(current_line.contains("Node A"), "{current_line}");
        }
        other => panic!("first row must be the group header: {other:?}"),
    }
    match &rows[1] {
        Row::Member {
            label,
            selected,
            selectable,
            ..
        } => {
            assert!(label.starts_with("Node A"), "{label}");
            assert!(*selected);
            assert!(*selectable);
        }
        other => panic!("second row must be the selected member: {other:?}"),
    }
    match &rows[2] {
        Row::Member {
            label, selected, ..
        } => {
            // No display name observed: the opaque ID is the honest name.
            assert!(label.starts_with("node-b"), "{label}");
            assert!(!*selected);
        }
        other => panic!("third row must be the unselected member: {other:?}"),
    }
    assert!(
        summary_line("zh-CN", Some(&snapshot)).contains('3'),
        "summary counts all three observed entries"
    );
}

#[test]
fn selection_intent_is_fenced_to_the_rendered_revision() {
    let snapshot = fixture_snapshot();
    let fence = InventoryFence::rendered(observed_inventory(&snapshot).unwrap());
    let intent = selection_intent(
        &snapshot,
        &fence,
        &outbound("group-auto"),
        &outbound("node-b"),
    )
    .unwrap();
    match intent {
        CommandIntent::SelectOutbound { request } => {
            assert_eq!(request.collection_id(), &outbound("group-auto"));
            assert_eq!(
                request.intent(),
                &OutboundSelectionIntent::Select(outbound("node-b"))
            );
        }
        other => panic!("expected a selection intent: {other:?}"),
    }
}

#[test]
fn probe_intent_is_fenced_to_inventory_and_published_settings() {
    let mut snapshot = snapshot_with_details(vec![probeable_detail(
        outbound("node-a"),
        OutboundHealthObservation::Healthy,
    )]);
    let fence = InventoryFence::rendered(observed_inventory(&snapshot).unwrap());
    let intent = probe_all_intent(&snapshot, &fence).unwrap();
    match intent {
        CommandIntent::ProbeOutboundBatch { request } => {
            assert_eq!(request.target_scope(), &OutboundProbeBatchScope::All);
            assert_eq!(
                request.expected_inventory_revision(),
                SnapshotRevision::new(7)
            );
            assert_eq!(request.test_url(), "https://probe.example.test/check");
            assert_eq!(request.timeout_ms(), 5000);
        }
        other => panic!("expected a batch probe intent: {other:?}"),
    }
    assert_eq!(probe_all_intent(&fixture_snapshot(), &fence), None);
    snapshot.probe_settings = RuntimeProbeSettingsState::Unavailable {
        failure: Failure::unsupported("no settings"),
    };
    assert_eq!(probe_all_intent(&snapshot, &fence), None);
}

#[test]
fn search_filters_members_and_reports_the_empty_result() {
    let snapshot = fixture_snapshot();
    let filtered = rows_for(
        "zh-CN",
        Some(&snapshot),
        &FilterQuery::parse("Node A"),
        None,
    );
    assert_eq!(filtered.len(), 2, "{filtered:?}");
    assert!(matches!(filtered[1], Row::Member { .. }));
    let none = rows_for(
        "zh-CN",
        Some(&snapshot),
        &FilterQuery::parse("zzz-nothing"),
        None,
    );
    assert_eq!(none.len(), 1);
    assert!(matches!(none[0], Row::Notice { .. }), "{none:?}");
    // A latency bound never matches an unmeasured member.
    let bound = rows_for("zh-CN", Some(&snapshot), &FilterQuery::parse("<9999"), None);
    assert!(matches!(bound[0], Row::Notice { .. }), "{bound:?}");
}

#[test]
fn without_a_snapshot_the_page_is_honestly_empty() {
    assert!(rows_for("zh-CN", None, &FilterQuery::MatchAll, None).is_empty());
    assert_eq!(
        summary_line("zh-CN", None),
        Lang("zh-CN").text("shell_readout_unknown")
    );
}

#[test]
fn published_sort_orders_favourites_first() {
    let snapshot = snapshot_with_published_sort();
    let rows = rows_for("zh-CN", Some(&snapshot), &FilterQuery::MatchAll, None);
    assert_eq!(rows.len(), 3);
    match &rows[1] {
        Row::Member {
            label,
            selected,
            favorite,
            ..
        } => {
            // The favourite leads even under name-descending order,
            // where its name alone would trail the selected node.
            assert!(label.starts_with("node-b"), "{label}");
            assert!(!*selected);
            assert!(*favorite, "the favourite fact rides along on its row");
        }
        other => panic!("second row must be the favourite member: {other:?}"),
    }
    match &rows[2] {
        Row::Member {
            label,
            selected,
            favorite,
            ..
        } => {
            assert!(label.starts_with("Node A"), "{label}");
            assert!(*selected, "selection facts survive reordering");
            assert!(!*favorite);
        }
        other => panic!("third row must be the selected member: {other:?}"),
    }
}

#[test]
fn sort_intent_is_fenced_to_the_preferences_revision() {
    let snapshot = snapshot_with_published_sort();
    let intent = sort_intent(&snapshot, OutboundSortOrder::LatencyAscending).unwrap();
    match intent {
        CommandIntent::ApplyOutboundUiPreference { request } => {
            assert_eq!(request.expected_revision(), SnapshotRevision::new(3));
            assert_eq!(
                request.intent(),
                &OutboundUiPreferenceIntent::SetSortOrder(OutboundSortOrder::LatencyAscending)
            );
        }
        other => panic!("expected a preference intent: {other:?}"),
    }
    assert_eq!(
        sort_intent(&fixture_snapshot(), OutboundSortOrder::Default),
        None,
        "no published preferences, no guessed intent"
    );
}

#[test]
fn healthy_only_keeps_only_reported_healthy_members() {
    let snapshot = healthy_only_snapshot_with_details(vec![
        detail(outbound("node-a"), OutboundHealthObservation::Healthy),
        detail(outbound("node-b"), OutboundHealthObservation::Unhealthy),
    ]);
    let rows = rows_for("zh-CN", Some(&snapshot), &FilterQuery::MatchAll, None);
    assert_eq!(rows.len(), 2, "{rows:?}");
    match &rows[1] {
        Row::Member { label, .. } => assert!(label.starts_with("Node A"), "{label}"),
        other => panic!("second row must be the healthy member: {other:?}"),
    }
}

#[test]
fn healthy_only_without_any_report_shows_the_empty_notice() {
    let snapshot = snapshot_with_healthy_only();
    let rows = rows_for("zh-CN", Some(&snapshot), &FilterQuery::MatchAll, None);
    assert_eq!(rows.len(), 1);
    assert!(matches!(rows[0], Row::Notice { .. }), "{rows:?}");
}

#[test]
fn health_intent_negates_the_published_filter_behind_the_same_fence() {
    let healthy = snapshot_with_healthy_only();
    match health_intent(&healthy).unwrap() {
        CommandIntent::ApplyOutboundUiPreference { request } => {
            assert_eq!(request.expected_revision(), SnapshotRevision::new(3));
            assert_eq!(
                request.intent(),
                &OutboundUiPreferenceIntent::SetHealthFilter(OutboundHealthFilter::All)
            );
        }
        other => panic!("expected a preference intent: {other:?}"),
    }
    let all = snapshot_with_published_sort();
    match health_intent(&all).unwrap() {
        CommandIntent::ApplyOutboundUiPreference { request } => assert_eq!(
            request.intent(),
            &OutboundUiPreferenceIntent::SetHealthFilter(OutboundHealthFilter::HealthyOnly)
        ),
        other => panic!("expected a preference intent: {other:?}"),
    }
    assert_eq!(
        health_intent(&fixture_snapshot()),
        None,
        "no published preferences, no guessed intent"
    );
}

#[test]
fn favorite_intent_negates_the_published_membership() {
    let snapshot = snapshot_with_published_sort();
    match favorite_intent(&snapshot, &outbound("node-b")).unwrap() {
        CommandIntent::ApplyOutboundUiPreference { request } => assert_eq!(
            request.intent(),
            &OutboundUiPreferenceIntent::SetFavorite {
                outbound_id: outbound("node-b"),
                state: OutboundFavoriteState::Unpinned,
            }
        ),
        other => panic!("expected a preference intent: {other:?}"),
    }
    match favorite_intent(&snapshot, &outbound("node-a")).unwrap() {
        CommandIntent::ApplyOutboundUiPreference { request } => assert_eq!(
            request.intent(),
            &OutboundUiPreferenceIntent::SetFavorite {
                outbound_id: outbound("node-a"),
                state: OutboundFavoriteState::Pinned,
            }
        ),
        other => panic!("expected a preference intent: {other:?}"),
    }
    assert_eq!(
        favorite_intent(&fixture_snapshot(), &outbound("node-a")),
        None,
        "no published preferences, no guessed intent"
    );
}

#[test]
fn collapsed_group_renders_its_header_without_members() {
    let snapshot = snapshot_with_collapsed_group();
    let rows = rows_for("zh-CN", Some(&snapshot), &FilterQuery::MatchAll, None);
    assert_eq!(rows.len(), 1, "{rows:?}");
    match &rows[0] {
        Row::Group {
            title, expanded, ..
        } => {
            assert_eq!(title, "Auto");
            assert!(!*expanded, "the published collapse rides on the header row");
        }
        other => panic!("the only row must be the collapsed group header: {other:?}"),
    }
}

#[test]
fn group_expansion_intent_negates_the_published_state() {
    let collapsed = snapshot_with_collapsed_group();
    match group_expansion_intent(&collapsed, &outbound("group-auto")).unwrap() {
        CommandIntent::ApplyOutboundUiPreference { request } => {
            assert_eq!(request.expected_revision(), SnapshotRevision::new(3));
            assert_eq!(
                request.intent(),
                &OutboundUiPreferenceIntent::SetGroupExpansion {
                    group_id: outbound("group-auto"),
                    expansion: OutboundGroupExpansion::Expanded,
                }
            );
        }
        other => panic!("expected a preference intent: {other:?}"),
    }
    let expanded = snapshot_with_published_sort();
    match group_expansion_intent(&expanded, &outbound("group-auto")).unwrap() {
        CommandIntent::ApplyOutboundUiPreference { request } => assert_eq!(
            request.intent(),
            &OutboundUiPreferenceIntent::SetGroupExpansion {
                group_id: outbound("group-auto"),
                expansion: OutboundGroupExpansion::Collapsed,
            }
        ),
        other => panic!("expected a preference intent: {other:?}"),
    }
    assert_eq!(
        group_expansion_intent(&fixture_snapshot(), &outbound("group-auto")),
        None,
        "no published preferences, no guessed intent"
    );
}

#[test]
fn node_probe_intent_is_fenced_to_inventory_and_published_settings() {
    let mut snapshot = snapshot_with_details(vec![probeable_detail(
        outbound("node-b"),
        OutboundHealthObservation::Healthy,
    )]);
    let fence = InventoryFence::rendered(observed_inventory(&snapshot).unwrap());
    let intent = node_probe_intent(&snapshot, &fence, &outbound("node-b")).unwrap();
    match intent {
        CommandIntent::ProbeOutbound { request } => {
            assert_eq!(request.outbound_id(), &outbound("node-b"));
            assert_eq!(
                request.expected_inventory_revision(),
                SnapshotRevision::new(7)
            );
            assert_eq!(request.test_url(), "https://probe.example.test/check");
            assert_eq!(request.timeout_ms(), 5000);
        }
        other => panic!("expected a per-node probe intent: {other:?}"),
    }
    assert!(node_probe_intent(&snapshot, &fence, &outbound("node-a")).is_none());
    snapshot.probe_settings = RuntimeProbeSettingsState::Unavailable {
        failure: Failure::unsupported("no settings"),
    };
    assert_eq!(
        node_probe_intent(&snapshot, &fence, &outbound("node-b")),
        None,
        "unobserved settings, no invented probe parameters"
    );
}

#[test]
fn rows_carry_probeable_only_where_the_detail_supports_probing() {
    let snapshot = snapshot_with_details(vec![
        probeable_detail(outbound("node-a"), OutboundHealthObservation::Healthy),
        detail(outbound("node-b"), OutboundHealthObservation::Healthy),
    ]);
    let rows = rows_for("zh-CN", Some(&snapshot), &FilterQuery::MatchAll, None);
    assert_eq!(rows.len(), 3, "{rows:?}");
    match &rows[1] {
        Row::Member {
            label, probeable, ..
        } => {
            assert!(label.starts_with("Node A"), "{label}");
            assert!(*probeable, "a Supported detail carries the probe button");
        }
        other => panic!("second row must be the probeable member: {other:?}"),
    }
    match &rows[2] {
        Row::Member {
            label, probeable, ..
        } => {
            assert!(label.starts_with("node-b"), "{label}");
            assert!(
                !*probeable,
                "an unreported probe capability hides the button"
            );
        }
        other => panic!("third row must be the unprobeable member: {other:?}"),
    }
}

#[test]
fn hidden_collections_stay_out_until_the_owner_shows_them() {
    fn titles_of(rows: &[Row]) -> Vec<&str> {
        rows.iter()
            .filter_map(|row| match row {
                Row::Group { title, .. } => Some(title.as_str()),
                _ => None,
            })
            .collect()
    }
    let hidden = snapshot_with_hidden_group();
    let rows = rows_for("zh-CN", Some(&hidden), &FilterQuery::MatchAll, None);
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert_eq!(titles_of(&rows), ["Auto"], "the hidden group is not listed");
    let shown = showing_hidden_groups(snapshot_with_hidden_group());
    let rows = rows_for("zh-CN", Some(&shown), &FilterQuery::MatchAll, None);
    assert_eq!(rows.len(), 5, "{rows:?}");
    assert_eq!(titles_of(&rows), ["Auto", "Secret"]);
}

#[test]
fn hidden_groups_intent_negates_the_published_flag() {
    let hidden = snapshot_with_published_sort();
    match hidden_groups_intent(&hidden).unwrap() {
        CommandIntent::ApplyOutboundUiPreference { request } => {
            assert_eq!(request.expected_revision(), SnapshotRevision::new(3));
            assert_eq!(
                request.intent(),
                &OutboundUiPreferenceIntent::SetShowHiddenGroups(true)
            );
        }
        other => panic!("expected a preference intent: {other:?}"),
    }
    let shown = showing_hidden_groups(fixture_snapshot());
    match hidden_groups_intent(&shown).unwrap() {
        CommandIntent::ApplyOutboundUiPreference { request } => assert_eq!(
            request.intent(),
            &OutboundUiPreferenceIntent::SetShowHiddenGroups(false)
        ),
        other => panic!("expected a preference intent: {other:?}"),
    }
    assert_eq!(
        hidden_groups_intent(&fixture_snapshot()),
        None,
        "no published preferences, no guessed intent"
    );
}

#[test]
fn snapshot_with_published_search_query_filters_only_from_the_owner() {
    let snapshot = snapshot_with_search(3, "Node A");
    let filter = search::observed_filter(Some(&snapshot));
    assert_eq!(filter, FilterQuery::parse("Node A"));
    let rows = rows_for("zh-CN", Some(&snapshot), &filter, None);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(matches!(rows[1], Row::Member { .. }));
    assert_eq!(
        search::observed_filter(Some(&fixture_snapshot())),
        FilterQuery::MatchAll,
        "unobserved owner preferences cannot filter from a local draft"
    );
}

#[test]
fn search_intent_is_fenced_to_the_published_preferences_revision() {
    let snapshot = snapshot_with_search(3, "old");
    match search::search_intent(&snapshot, "Tokyo").unwrap() {
        CommandIntent::ApplyOutboundUiPreference { request } => {
            assert_eq!(request.expected_revision(), SnapshotRevision::new(3));
            assert_eq!(
                request.intent(),
                &OutboundUiPreferenceIntent::SetSearchQuery("Tokyo".to_owned())
            );
        }
        other => panic!("expected a search preference intent: {other:?}"),
    }
    assert_eq!(search::search_intent(&fixture_snapshot(), "Tokyo"), None);
}

#[test]
fn search_receipt_must_confirm_scope_revision_and_query() {
    let request = match search::search_intent(&snapshot_with_search(3, "old"), "Tokyo").unwrap() {
        CommandIntent::ApplyOutboundUiPreference { request } => request,
        other => panic!("expected a preference request: {other:?}"),
    };
    let receipt = |owner: CoreScope, revision: u64, query: &str| {
        OutboundUiPreferencesSnapshot::new(
            owner,
            SnapshotRevision::new(revision),
            OutboundUiPreferencesValues {
                search_query: query.to_owned(),
                ..Default::default()
            },
        )
        .unwrap()
    };
    let applied = receipt(scope(), 4, "Tokyo");
    assert_eq!(
        search::confirmed_revision(
            &scope(),
            &request,
            CommandOutput::OutboundUiPreferencesApplied(applied),
        ),
        Ok(SnapshotRevision::new(4))
    );
    for (owner, revision, query) in [
        (scope(), 4, "Osaka"),
        (scope(), 3, "Tokyo"),
        (other_scope(), 4, "Tokyo"),
    ] {
        let rejected = search::confirmed_revision(
            &scope(),
            &request,
            CommandOutput::OutboundUiPreferencesApplied(receipt(owner, revision, query)),
        );
        assert!(
            rejected.is_err(),
            "an invalid receipt must not confirm the request"
        );
    }
    assert!(
        search::confirmed_revision(&scope(), &request, CommandOutput::Unit).is_err(),
        "an ack without the typed receipt must not drive search state"
    );
}

fn snapshot_with_search(revision: u64, query: &str) -> SurfaceSnapshot {
    let mut snapshot = fixture_snapshot();
    snapshot.outbound_ui_preferences = PageData::ready(
        OutboundUiPreferencesSnapshot::new(
            scope(),
            SnapshotRevision::new(revision),
            OutboundUiPreferencesValues {
                search_query: query.to_owned(),
                ..Default::default()
            },
        )
        .unwrap(),
    );
    snapshot
}

fn other_scope() -> CoreScope {
    let mut next = scope();
    next.session_token = Some(SessionToken::new(43));
    next
}

#[test]
fn layout_intent_negates_the_published_layout() {
    let compact = snapshot_with_published_sort();
    match layout_intent(&compact).unwrap() {
        CommandIntent::ApplyOutboundUiPreference { request } => {
            assert_eq!(request.expected_revision(), SnapshotRevision::new(3));
            assert_eq!(
                request.intent(),
                &OutboundUiPreferenceIntent::SetLayout(OutboundLayout::Grid)
            );
        }
        other => panic!("expected a preference intent: {other:?}"),
    }
    let mut grid = snapshot_with_published_sort();
    grid.outbound_ui_preferences.data.as_mut().unwrap().layout = OutboundLayout::Grid;
    match layout_intent(&grid).unwrap() {
        CommandIntent::ApplyOutboundUiPreference { request } => assert_eq!(
            request.intent(),
            &OutboundUiPreferenceIntent::SetLayout(OutboundLayout::CompactList)
        ),
        other => panic!("expected a preference intent: {other:?}"),
    }
    assert_eq!(
        layout_intent(&fixture_snapshot()),
        None,
        "no published preferences, no guessed intent"
    );
}
