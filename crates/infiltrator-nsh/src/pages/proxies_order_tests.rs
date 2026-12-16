//! Regressions for the owner-published proxy group order.

use super::*;

#[test]
fn group_move_reorders_the_full_order_behind_both_fences() {
    let auto = outbound("group-auto");
    let secret = outbound("group-secret");
    let hidden = snapshot_with_hidden_group();
    let snapshot = showing_hidden_groups(hidden);
    let revision = SnapshotRevision::new(3);
    match group_move_intent(&snapshot, &secret, true, revision).unwrap() {
        CommandIntent::ApplyOutboundUiPreference { request } => {
            assert_eq!(request.expected_revision(), revision);
            assert_eq!(
                request.intent(),
                &OutboundUiPreferenceIntent::ReorderGroups {
                    group_ids: vec![secret.clone(), auto.clone()],
                    inventory_revision: SnapshotRevision::new(7),
                },
                "the complete order (hidden group included) behind both fences"
            );
        }
        other => panic!("expected a preference intent: {other:?}"),
    }
    assert_eq!(group_move_intent(&snapshot, &auto, true, revision), None);
    assert_eq!(group_move_intent(&snapshot, &secret, false, revision), None);
    assert_eq!(
        group_move_intent(&snapshot, &outbound("nope"), true, revision),
        None,
    );
    assert_eq!(
        group_move_intent(&snapshot, &secret, true, SnapshotRevision::new(2)),
        None,
        "a preference revision change must not rebase a rendered arrow"
    );
    let mut latest = snapshot;
    latest
        .outbound_ui_preferences
        .data
        .as_mut()
        .unwrap()
        .group_order = vec![secret.clone(), auto.clone()];
    let rows = rows_for("en-US", Some(&latest), &FilterQuery::MatchAll, None);
    let groups: Vec<_> = rows
        .iter()
        .filter_map(|row| match row {
            Row::Group {
                collection_id,
                move_up,
                move_down,
                ..
            } => Some((collection_id.clone(), *move_up, *move_down)),
            _ => None,
        })
        .collect();
    assert_eq!(
        groups,
        [
            (secret.clone(), None, Some(revision)),
            (auto.clone(), Some(revision), None),
        ]
    );
    assert!(group_move_intent(&latest, &secret, true, revision).is_none());
    assert!(group_move_intent(&latest, &auto, true, revision).is_some());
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
