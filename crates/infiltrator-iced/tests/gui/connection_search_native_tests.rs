//! test-intent: behavior
use crate::state::AppState;
use crate::test_mounts::native_widgets::native;
use crate::types::message::bus::Message;
use crate::view::runtime::connections_controls;
use crate::view_root::interaction_regions::InteractionRegion;
use infiltrator_test_support::connection_grouping_fixtures::{
    grouping_observation, grouping_snapshot, observed,
};

fn edit(state: &mut AppState, query: &str) {
    let messages = native(
        connections_controls::search(state),
        InteractionRegion::ConnectionSearch.id(),
        Some(query),
    );
    assert!(!messages.is_empty());
    for message in messages {
        let _ = state.update(message);
    }
}
#[test]
fn native_connection_search_preserves_original_runs_metadata_empty_and_clear_through_tea() {
    let (mut state, _) = AppState::new();
    state.shell.demo = true;
    let _ = state.update(Message::ConnectionsReceived(grouping_observation()));
    edit(&mut state, "API-0");
    assert_eq!(
        (
            state.diag.connections_model.matched_count(),
            state.diag.connections_model.source_count()
        ),
        (2, 9)
    );
    let row = state.diag.connections_model.search_row("group-0").unwrap();
    assert_eq!(
        row.endpoint
            .iter()
            .filter(|run| run.highlighted)
            .map(|run| run.text.as_str())
            .collect::<Vec<_>>(),
        ["api-0"]
    );
    edit(&mut state, "203.0.113.1");
    let row = state.diag.connections_model.search_row("group-0").unwrap();
    assert_eq!(row.matched_term[0].text, "203.0.113.1");
    assert!(row.matched_term[0].highlighted);
    edit(&mut state, "no-match");
    assert!(state.diag.connections_model.summary_empty());
    assert_eq!(state.diag.connections_model.matched_count(), 0);
    let messages = native(
        connections_controls::search(&state),
        InteractionRegion::ConnectionSearchClear.id(),
        None,
    );
    assert!(!messages.is_empty());
    for message in messages {
        let _ = state.update(message);
    }
    assert_eq!(state.runtime.connection_query, "");
    assert_eq!(state.diag.connections_model.matched_count(), 9);
}

#[test]
fn native_connection_search_refresh_and_core_stop_retire_observations_without_losing_the_query() {
    let (mut state, _) = AppState::new();
    state.shell.demo = true;
    let mut snapshot = grouping_snapshot();
    let _ = state.update(Message::ConnectionsReceived(observed(snapshot.clone())));
    edit(&mut state, "API-0");
    snapshot
        .connections
        .retain(|row| row.id == "group-duplicate");
    let _ = state.update(Message::ConnectionsReceived(observed(snapshot)));
    assert_eq!(
        (
            state.diag.connections_model.matched_count(),
            state.diag.connections_model.source_count()
        ),
        (1, 1)
    );
    let _ = state.update(Message::CoreStopped);
    assert_eq!(state.runtime.connection_query, "API-0");
    assert!(!state.diag.connections_model.source_current());
    assert!(!state.diag.connections_model.summary_empty());
    assert_eq!(state.diag.connections_model.source_count(), 0);
}
