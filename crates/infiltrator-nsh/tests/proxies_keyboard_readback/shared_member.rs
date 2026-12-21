//! Two on-screen rows reference the same domain member. Accessible expanded
//! state, the local fact body and the retained keyboard stop belong to one row.
use super::*;

fn publish_duplicate(owner: &Owner, scope: &CoreScope) {
    let mut snapshot = owner.snapshot.lock().unwrap();
    let current = snapshot.outbound_inventory.data.as_ref().unwrap();
    let OutboundInventoryState::Ready {
        mut entries,
        mut collections,
    } = current.inventory().clone()
    else {
        panic!("the mounted synthetic inventory must be ready")
    };
    let mirror = outbound("mirror");
    entries.push(OutboundSnapshot {
        id: mirror.clone(),
        display_name: Some("Mirror relay".into()),
    });
    collections.push(OutboundSelectionSet {
        id: mirror,
        member_ids: vec![outbound("birch")],
        selection: OutboundSelectionState::Ready {
            selected: outbound("birch"),
        },
        ..collections[0].clone()
    });
    let next = OutboundInventorySnapshot::new(
        scope.clone(),
        SnapshotRevision::new(8),
        OutboundInventoryState::Ready {
            entries,
            collections,
        },
    )
    .unwrap();
    snapshot.revision += 1;
    snapshot.outbound_inventory = PageData::ready(next);
}

fn row(group: &str) -> String {
    format!("id:proxies-member-{group}-birch")
}

fn action(group: &str, opened: bool) -> String {
    format!(
        "{} >> role:button[{}]",
        row(group),
        if opened { "Collapse" } else { "Expand" }
    )
}

fn accessible_expansion(screen: &Screen, group: &str, opened: bool) -> bool {
    screen
        .accessibility(Some(&action(group, opened)))
        .ok()
        .flatten()
        .is_some_and(|node| node.expanded == Some(opened) && !node.disabled)
        && screen.matches(&action(group, !opened)) == Ok(false)
}

fn geometry_follows_pressed_row(screen: &Screen, group: &str, other: &str) -> bool {
    let layout = |selector: &str| screen.layout(selector).ok().flatten().map(|v| v.bounds);
    let (Some(here), Some(peer), Some(fact)) = (
        layout(&row(group)),
        layout(&row(other)),
        layout("text:Protocol"),
    ) else {
        return false;
    };
    let y = fact.origin.y.0;
    let end = here.origin.y.0 + here.size.height.0;
    y >= end && y - end < 35.0 && (peer.origin.y.0 < here.origin.y.0 || y < peer.origin.y.0)
}

#[test]
fn duplicate_displayed_member_opens_only_the_focused_group_and_second_enter_closes_it() {
    let (mut app, owner, scope) = mounted();
    publish_duplicate(&owner, &scope);
    app.wait_for(&row("mirror")).unwrap();
    focus_local_disclosure(&mut app);
    for (group, other) in [("relay", "mirror"), ("mirror", "relay")] {
        if group == "mirror" {
            // From the relay disclosure, traverse the controls in between to
            // the mirror disclosure without relying on a hard-coded Tab count.
            let from = app
                .screen()
                .press_target(&action("relay", false))
                .unwrap()
                .unwrap();
            let to = app
                .screen()
                .press_target(&action("mirror", false))
                .unwrap()
                .unwrap();
            tab_to(&mut app, from, to);
        }
        let before = app
            .screen()
            .press_target(&action(group, false))
            .unwrap()
            .unwrap();
        app.press_key("Enter").unwrap();
        app.wait_until(
            "only the focused group's Birch and its adjacent Protocol are open",
            WAIT,
            |screen| {
                accessible_expansion(screen, group, true)
                    && accessible_expansion(screen, other, false)
                    && screen
                        .texts()
                        .iter()
                        .filter(|text| **text == "Protocol")
                        .count()
                        == 1
                    && geometry_follows_pressed_row(screen, group, other)
            },
        )
        .unwrap();
        assert_eq!(
            app.screen().press_target(&action(group, true)).unwrap(),
            Some(before)
        );
        // No Tab, click, focus API or owner update between these Enter presses.
        app.press_key("Enter").unwrap();
        app.wait_until(
            "same target closes; neither group's facts remain",
            WAIT,
            |screen| {
                accessible_expansion(screen, group, false)
                    && accessible_expansion(screen, other, false)
                    && !screen.shows("Protocol")
            },
        )
        .unwrap();
        assert_eq!(
            app.screen().press_target(&action(group, false)).unwrap(),
            Some(before)
        );
    }
    assert!(
        owner.selected.lock().unwrap().is_empty(),
        "only local disclosures were requested"
    );
}
