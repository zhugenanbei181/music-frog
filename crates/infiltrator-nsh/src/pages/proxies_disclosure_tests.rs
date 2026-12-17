//! Scope, group identity and the one-shot first-fact transition.
use super::*;

#[test]
fn expanded_member_renders_its_detail_lines_and_toggle_collapses() {
    let snapshot = snapshot_with_details(vec![detail(
        outbound("node-a"),
        OutboundHealthObservation::Healthy,
    )]);
    let node_a = outbound("node-a");
    let target = DetailTarget {
        scope: scope(),
        collection: outbound("group-auto"),
        member: node_a.clone(),
    };
    let rows = rows_for(
        "zh-CN",
        Some(&snapshot),
        &FilterQuery::MatchAll,
        Some(&target),
    );
    let member_pos = rows
        .iter()
        .position(|row| matches!(row, Row::Member { outbound_id, .. } if *outbound_id == node_a))
        .expect("node-a member row");
    match &rows[member_pos] {
        Row::Member {
            detail_expanded, ..
        } => {
            assert!(detail_expanded, "the expanded member is marked")
        }
        other => panic!("expected the member row: {other:?}"),
    }
    let lines: Vec<&Row> = rows[member_pos + 1..]
        .iter()
        .take_while(|row| matches!(row, Row::Detail { .. }))
        .collect();
    assert_eq!(lines.len(), 12, "twelve inspection facts");
    let find_line = |key: &str| {
        lines.iter().find_map(|row| match row {
            Row::Detail { label, detail, .. } if label == key => Some(detail.clone()),
            _ => None,
        })
    };
    let health_key = Lang("zh-CN").text("proxy_inspection_health").into_owned();
    let delay_key = Lang("zh-CN").text("proxy_inspection_delay").into_owned();
    assert_eq!(
        find_line(&health_key).expect("health line"),
        Lang("zh-CN").text("proxy_inspection_alive"),
    );
    assert_eq!(
        find_line(&delay_key).expect("delay line"),
        Lang("zh-CN").text("proxy_inspection_unmeasured"),
        "an unprobed delay never reads as a measurement",
    );
    let other = DetailTarget {
        member: outbound("node-b"),
        ..target.clone()
    };
    let mut disclosure = Disclosure::Closed;
    disclosure.toggle(target.clone());
    assert!(
        !disclosure.take_reveal(&other),
        "a different layout must not consume this opening"
    );
    assert!(disclosure.take_reveal(&target));
    assert!(
        !disclosure.take_reveal(&target),
        "resize or owner refresh must not scroll again"
    );
    disclosure.toggle(other.clone());
    assert_eq!(disclosure.target(), Some(&other));
    disclosure.toggle(other.clone());
    assert_eq!(disclosure, Disclosure::Closed);
    assert!(
        !disclosure.take_reveal(&other),
        "an already closed row cannot scroll"
    );
}

#[test]
fn disclosure_of_a_shared_member_only_expands_the_group_that_was_pressed() {
    let snapshot = showing_hidden_groups(snapshot_with_hidden_group());
    let mut target = DetailTarget {
        scope: scope(),
        collection: outbound("group-secret"),
        member: outbound("node-b"),
    };
    for group in ["group-secret", "group-auto"] {
        target.collection = outbound(group);
        let rows = rows_for(
            "en-US",
            Some(&snapshot),
            &FilterQuery::MatchAll,
            Some(&target),
        );
        let expanded: Vec<_> = rows
            .iter()
            .filter_map(|row| match row {
                Row::Member {
                    collection_id,
                    detail_expanded: true,
                    ..
                } => Some(collection_id),
                _ => None,
            })
            .collect();
        assert_eq!(expanded, [&target.collection]);
        let facts: Vec<_> = rows
            .iter()
            .filter_map(|row| match row {
                Row::Detail {
                    target: owner,
                    index,
                    ..
                } => Some((owner, *index)),
                _ => None,
            })
            .collect();
        assert_eq!(facts.len(), 12);
        assert!(
            facts
                .iter()
                .enumerate()
                .all(|(i, fact)| *fact == (&target, i))
        );
    }
}
