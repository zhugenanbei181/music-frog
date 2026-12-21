//! Regressions for the owner-published proxy group order.

use super::super::group_order_review::{Observation, Review};
use super::*;

#[test]
fn observation_keeps_the_complete_baseline_and_the_engine_order() {
    let snapshot = showing_hidden_groups(snapshot_with_hidden_group());
    let observation = Observation::from_snapshot(&snapshot).unwrap();
    assert_eq!(
        observation.baseline,
        vec![outbound("group-auto"), outbound("group-secret")]
    );
    assert_eq!(
        observation.engine,
        vec![outbound("group-auto"), outbound("group-secret")]
    );
    assert_eq!(observation.inventory_revision, SnapshotRevision::new(7));
    assert_eq!(observation.preferences_revision, SnapshotRevision::new(3));
}

#[test]
fn observation_keeps_only_the_visible_groups_for_moves() {
    let mut snapshot = showing_hidden_groups(snapshot_with_hidden_group());
    let mut preferences = snapshot
        .outbound_ui_preferences
        .data
        .take()
        .expect("published preferences");
    preferences.show_hidden_groups = false;
    snapshot.outbound_ui_preferences = PageData::ready(preferences);
    let observation = Observation::from_snapshot(&snapshot).unwrap();
    assert_eq!(
        observation.baseline,
        vec![outbound("group-auto"), outbound("group-secret")]
    );
    assert_eq!(observation.visible, vec![outbound("group-auto")]);
}

#[test]
fn review_applies_the_full_order_behind_both_fences() {
    let snapshot = showing_hidden_groups(snapshot_with_hidden_group());
    let observation = Observation::from_snapshot(&snapshot).unwrap();
    let mut review = Review::default();
    review.ensure_open(&observation);
    review.move_group(&outbound("group-secret"), true, &observation.visible);
    let outgoing = review.begin_apply(&observation).unwrap();
    assert_eq!(
        outgoing.request.expected_revision(),
        SnapshotRevision::new(3)
    );
    assert_eq!(
        outgoing.request.intent(),
        &OutboundUiPreferenceIntent::ReorderGroups {
            group_ids: vec![outbound("group-secret"), outbound("group-auto")],
            inventory_revision: SnapshotRevision::new(7),
        },
        "the complete order (hidden group included) behind both fences"
    );
}

#[test]
fn review_refuses_to_apply_after_the_inventory_moves() {
    let snapshot = showing_hidden_groups(snapshot_with_hidden_group());
    let observation = Observation::from_snapshot(&snapshot).unwrap();
    let mut review = Review::default();
    review.ensure_open(&observation);
    review.move_group(&outbound("group-secret"), true, &observation.visible);
    let mut moved = observation.clone();
    moved.inventory_revision = SnapshotRevision::new(8);
    review.observe(Some(&moved));
    assert!(review.begin_apply(&moved).is_none());
    assert!(review.failure_message().is_some());
}

#[test]
fn review_cancel_discards_the_draft_without_an_owner_write() {
    let snapshot = showing_hidden_groups(snapshot_with_hidden_group());
    let observation = Observation::from_snapshot(&snapshot).unwrap();
    let mut review = Review::default();
    review.ensure_open(&observation);
    review.move_group(&outbound("group-secret"), true, &observation.visible);
    review.cancel();
    assert!(review.begin_apply(&observation).is_none());
}

#[test]
fn filtering_does_not_expose_moves_with_invisible_neighbors() {
    let snapshot = showing_hidden_groups(snapshot_with_hidden_group());
    let rows = rows_for(
        "en-US",
        Some(&snapshot),
        &FilterQuery::parse("node-b"),
        None,
    );
    let group_actions: Vec<_> = rows
        .iter()
        .filter_map(|row| match row {
            Row::Group {
                move_up, move_down, ..
            } => Some((*move_up, *move_down)),
            _ => None,
        })
        .collect();
    assert_eq!(group_actions, [(None, None), (None, None)]);
}
