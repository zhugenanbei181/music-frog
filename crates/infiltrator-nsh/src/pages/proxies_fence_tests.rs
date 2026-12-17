//! Regressions for retained member events across observations and owners.

use super::fence::SelectionHold;
use super::*;

#[test]
fn reused_proxy_ids_and_revision_cannot_rebind_an_old_gesture() {
    let prior = snapshot_with_details(vec![probeable_detail(
        outbound("node-b"),
        OutboundHealthObservation::Healthy,
    )]);
    let inventory = observed_inventory(&prior).unwrap();
    let old = InventoryFence::rendered(inventory);
    let group = outbound("group-auto");
    let node = outbound("node-b");
    let mut next = prior.clone();
    // Even when engine, instance, revision, and generation repeat, the
    // owner-issued session token still identifies a different activation.
    next.core.session_token = Some(SessionToken::new(43));
    assert!(rows_for("en-US", Some(&next), &FilterQuery::MatchAll, None).is_empty());
    assert!(observed_details(&next).is_none());

    next.outbound_inventory = PageData::ready(
        OutboundInventorySnapshot::new(
            next.core.scope().unwrap(),
            inventory.revision(),
            inventory.inventory().clone(),
        )
        .unwrap(),
    );
    next.outbound_details = PageData::ready(
        OutboundDetailsSnapshot::new(
            next.core.scope().unwrap(),
            inventory.revision(),
            OutboundDetailsState::Ready {
                details: vec![probeable_detail(
                    node.clone(),
                    OutboundHealthObservation::Healthy,
                )],
            },
        )
        .unwrap(),
    );
    let fresh = InventoryFence::rendered(observed_inventory(&next).unwrap());
    assert!(selection_intent(&prior, &old, &group, &node).is_some());
    assert!(selection_intent(&next, &old, &group, &node).is_none());
    assert!(node_probe_intent(&next, &old, &node).is_none());
    assert!(probe_all_intent(&next, &old).is_none());
    assert!(selection_intent(&next, &fresh, &group, &node).is_some());
    assert!(node_probe_intent(&next, &fresh, &node).is_some());
    assert!(probe_all_intent(&next, &fresh).is_some());
}

#[test]
fn stopped_and_revised_proxy_observations_are_read_only_for_old_presses() {
    let mut snapshot = snapshot_with_details(vec![probeable_detail(
        outbound("node-b"),
        OutboundHealthObservation::Healthy,
    )]);
    let inventory = observed_inventory(&snapshot).unwrap();
    let fence = InventoryFence::rendered(inventory);
    let group = outbound("group-auto");
    let node = outbound("node-b");
    let replacement = OutboundInventorySnapshot::new(
        inventory.scope().clone(),
        SnapshotRevision::new(8),
        inventory.inventory().clone(),
    )
    .unwrap();
    assert!(selection_intent(&snapshot, &fence, &group, &outbound("no-member")).is_none());
    snapshot.core.lifecycle = CoreLifecycle::Stopped;
    assert!(selection_intent(&snapshot, &fence, &group, &node).is_none());
    assert!(node_probe_intent(&snapshot, &fence, &node).is_none());
    assert!(probe_all_intent(&snapshot, &fence).is_none());
    assert!(
        rows_for("en-US", Some(&snapshot), &FilterQuery::MatchAll, None)
            .iter()
            .all(|row| !matches!(
                row,
                Row::Member {
                    selectable: true,
                    ..
                } | Row::Member {
                    probeable: true,
                    ..
                }
            ))
    );
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.outbound_inventory = PageData::ready(replacement);
    assert!(selection_intent(&snapshot, &fence, &group, &node).is_none());
    assert!(node_probe_intent(&snapshot, &fence, &node).is_none());
    assert!(probe_all_intent(&snapshot, &fence).is_none());
}

#[test]
fn holding_select_does_not_rearm_on_a_fresh_or_returning_member_observation() {
    let snapshot = fixture_snapshot();
    let inventory = observed_inventory(&snapshot).unwrap();
    let first = InventoryFence::rendered(inventory);
    let replacement = OutboundInventorySnapshot::new(
        inventory.scope().clone(),
        SnapshotRevision::new(inventory.revision().value() + 1),
        inventory.inventory().clone(),
    )
    .unwrap();
    let next = InventoryFence::rendered(&replacement);
    // The retained GTK button uses this same latch between its real
    // PressDown and Press. New presentation does not replace the stamp.
    assert_eq!(
        SelectionHold::begin(Some(first.clone())).release(Some(&next)),
        None
    );
    let mut interrupted = SelectionHold::begin(Some(first.clone()));
    assert!(interrupted.invalidate(None));
    assert_eq!(interrupted.release(Some(&first)), None);
    let mut next_snapshot = snapshot;
    next_snapshot.outbound_inventory = PageData::ready(replacement);
    let fresh = SelectionHold::begin(Some(next.clone()))
        .release(Some(&next))
        .expect("a fresh explicit press can use the new rendered revision");
    assert!(
        selection_intent(
            &next_snapshot,
            &fresh,
            &outbound("group-auto"),
            &outbound("node-b")
        )
        .is_some()
    );
}
