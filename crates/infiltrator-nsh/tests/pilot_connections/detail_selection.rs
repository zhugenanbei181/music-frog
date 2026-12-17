//! test-intent: behavior
//! Follow an expanded live row through actual rendered owner readback.

use super::{
    ConnectionSnapshot, ConnectionsPageSnapshot, ErrorCode, Failure, Fixture, LATER, PageData, ROW,
    START, Screen, SessionToken, WAIT, active, observed_empty,
};

const PRIMARY: &str = "selected.fixture.test";
const RECOVERED: &str = "recovered.fixture.test";
const REPLACEMENT: &str = "replacement.fixture.test";
const PEER: &str = "id:connections-row-peer";
const PRIMARY_FACT: &str = "text:本地地址: 192.0.2.43:51000";
const NEW_FACT: &str = "text:本地地址: 192.0.2.44:51000";
const PEER_FACT: &str = "text:本地地址: 192.0.2.45:51000";

fn row(host: &str, start: &str, local_ip: &str, downloaded: u64) -> ConnectionSnapshot {
    let mut row = active(host, start).data.unwrap().connections.pop().unwrap();
    row.source_ip = local_ip.into();
    row.source_port = "51000".into();
    row.download_total = downloaded;
    row
}

fn peer(downloaded: u64) -> ConnectionSnapshot {
    let mut peer = row("other.fixture.test", START, "192.0.2.45", downloaded);
    peer.id = "peer".into();
    peer
}

fn ready(connections: Vec<ConnectionSnapshot>) -> PageData<ConnectionsPageSnapshot> {
    PageData::ready(ConnectionsPageSnapshot {
        total_connections: connections.len(),
        total_upload_bytes: 0,
        total_download_bytes: connections.iter().map(|row| row.download_total).sum(),
        connections,
    })
}

fn open_original() -> Fixture {
    let mut f = Fixture::mount();
    f.publish(|s| {
        s.pages.connections = ready(vec![row(PRIMARY, START, "192.0.2.43", 200), peer(1)]);
    });
    f.see(ROW, PRIMARY);
    f.gone(PRIMARY_FACT);
    f.app.press(ROW).unwrap();
    f.app.wait_for(PRIMARY_FACT).unwrap();
    f.quiet("opening the original displayed connection's details");
    f
}

fn assert_order(f: &mut Fixture, first: &str, second: &str) {
    fn y(screen: &Screen, selector: &str) -> Option<f32> {
        let id = selector.strip_prefix("id:").unwrap();
        screen.layout_nodes().into_iter().find_map(|node| {
            (node.test_id.as_deref() == Some(id) && !node.hidden && node.bounds.size.height.0 > 0.0)
                .then_some(node.bounds.origin.y.0)
        })
    }
    f.app
        .wait_until(
            &format!("both live headlines show, with {first} above {second}"),
            WAIT,
            |screen| {
                screen.matches(first) == Ok(true)
                    && screen.matches(second) == Ok(true)
                    && y(screen, first)
                        .zip(y(screen, second))
                        .is_some_and(|(first, second)| first < second)
            },
        )
        .unwrap();
}

fn assert_collapsed_replacement(f: &mut Fixture) {
    f.see(ROW, REPLACEMENT);
    f.quiet("showing a different or newly observed connection with the same ID");
    f.gone(PRIMARY_FACT);
    f.gone(NEW_FACT);
    // Its facts are valid and visible when explicitly opened; they were not
    // merely clipped or omitted by the renderer for this fixture.
    f.app.press(ROW).unwrap();
    f.app.wait_for(NEW_FACT).unwrap();
    f.quiet("opening the replacement explicitly");
}

#[test]
fn connections_details_survive_owner_reordering_and_a_failed_read() {
    let mut f = open_original();
    assert_order(&mut f, ROW, PEER);
    let scope = f.scope();
    f.publish(|s| {
        s.pages.connections = ready(vec![peer(500), row(PRIMARY, START, "192.0.2.43", 200)]);
    });
    assert_order(&mut f, PEER, ROW);
    f.app.wait_for(PRIMARY_FACT).unwrap();
    f.gone(PEER_FACT);

    f.publish(|s| {
        s.pages.connections = PageData::failed(Failure::new(
            ErrorCode::Network,
            "fixture connection observation interrupted",
            true,
        ));
    });
    f.gone(ROW);
    f.gone(PRIMARY_FACT);
    f.publish(|s| {
        s.pages.connections = ready(vec![peer(500), row(RECOVERED, START, "192.0.2.43", 200)]);
    });
    f.see(ROW, RECOVERED);
    assert_eq!(f.scope(), scope);
    f.app.wait_for(PRIMARY_FACT).unwrap();
    f.gone(PEER_FACT);
    f.app.press(ROW).unwrap();
    f.gone(PRIMARY_FACT);
    f.quiet("reordering, recovering, and collapsing the same connection");
}

#[test]
fn connections_details_do_not_return_after_ready_removes_the_row() {
    let mut f = open_original();
    f.publish(|s| s.pages.connections = ready(vec![peer(500)]));
    f.see(PEER, "other.fixture.test");
    f.gone(ROW);
    f.gone(PRIMARY_FACT);
    f.publish(|s| {
        s.pages.connections = ready(vec![row(REPLACEMENT, START, "192.0.2.44", 200), peer(1)]);
    });
    assert_collapsed_replacement(&mut f);
}

#[test]
fn connections_details_do_not_return_after_an_authoritative_empty() {
    let mut f = open_original();
    f.publish(|s| s.pages.connections = observed_empty());
    f.gone(ROW);
    f.gone(PEER);
    f.gone(PRIMARY_FACT);
    f.publish(|s| {
        s.pages.connections = ready(vec![row(REPLACEMENT, START, "192.0.2.44", 200)]);
    });
    assert_collapsed_replacement(&mut f);
}

#[test]
fn connections_details_do_not_follow_an_id_reused_with_a_new_start() {
    let mut f = open_original();
    let scope = f.scope();
    f.publish(|s| {
        s.pages.connections = ready(vec![row(REPLACEMENT, LATER, "192.0.2.44", 200)]);
    });
    assert_eq!(f.scope(), scope);
    assert_collapsed_replacement(&mut f);
}

#[test]
fn connections_details_do_not_follow_same_id_and_start_into_a_new_activation() {
    let mut f = open_original();
    let scope = f.scope();
    f.publish(|s| {
        s.core.generation += 1;
        s.core.session_token = Some(SessionToken::new(12));
        s.pages.connections = ready(vec![row(REPLACEMENT, START, "192.0.2.44", 200)]);
    });
    assert_ne!(f.scope(), scope);
    assert_collapsed_replacement(&mut f);
}
