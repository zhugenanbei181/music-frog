//! One retained closed connection is deleted through the shared owner, never
//! through the surface's own list.
//! test-intent: behavior

use crate::command_harness::{
    attach_product_application_with_accepted_snapshot, recording_application, rejecting_application,
};
use crate::test_support::demo_env;
use iced_runtime::Action;
use iced_runtime::task::into_stream;
use infiltrator_application::core_application::CoreApplication;
use infiltrator_contract::command::{ClosedConnectionId, CommandIntent};
use infiltrator_contract::traffic_history::{ClosedConnectionSnapshot, ClosedConnectionsSnapshot};
use infiltrator_iced::state::AppState;
use infiltrator_iced::types::app::{ConfirmAction, Route, ToastStatus};
use infiltrator_iced::types::message::bus::Message;
use lurker_core_contract::error::{ErrorCode, Failure};
use tokio::runtime::Builder;

/// The retained row the shared owner published.
const RETAINED_ID: &str = "closed-1";

/// A product surface whose shared owner published one retained row.
fn state_with_one_retained_row(application: CoreApplication) -> AppState {
    let (mut state, _) = AppState::demo(&demo_env(Route::Connections));
    let mut snapshot = state
        .surface
        .latest()
        .cloned()
        .expect("demo state publishes a surface snapshot");
    snapshot.closed_connections = ClosedConnectionsSnapshot {
        total_closed: 1,
        records: vec![ClosedConnectionSnapshot {
            id: RETAINED_ID.to_owned(),
            destination: "closed.example".to_owned(),
            duration_ms: 1_000,
            upload_bytes: 32,
            download_bytes: 64,
            rule: "DOMAIN-SUFFIX".to_owned(),
            outbound: "PROXY".to_owned(),
            closed_at: "2026-11-12T05:00:00+00:00".to_owned(),
        }],
    };
    attach_product_application_with_accepted_snapshot(&mut state, application, snapshot);
    state
}

/// The delete waits behind the one typed confirmation surface, and a
/// cancelled confirmation reaches the owner with nothing.
#[test]
fn the_delete_waits_for_a_typed_confirmation_and_a_cancel_reaches_nothing() {
    let (application, handler) = recording_application();
    let mut state = state_with_one_retained_row(application);
    let id = ClosedConnectionId::new(RETAINED_ID).expect("typed closed-connection ID");

    let open = state.update(Message::RequestConfirmation(
        ConfirmAction::DeleteClosedConnection(id.clone()),
    ));
    assert_eq!(open.units(), 0);
    assert_eq!(
        state.shell.confirmation,
        Some(ConfirmAction::DeleteClosedConnection(id.clone()))
    );

    let cancel = state.update(Message::CancelConfirmation);
    assert_eq!(cancel.units(), 0);
    assert_eq!(state.shell.confirmation, None);
    assert_eq!(*handler.0.lock().unwrap(), Vec::<CommandIntent>::new());
    // The surface never drops the row itself: the owner's readback does.
    assert_eq!(state.diag.closed_connections_model.source_count(), 1);
    drop(state.view());
}

/// Confirming sends the owner's own typed command, and the surface keeps
/// the row until the owner publishes the readback without it.
#[test]
fn confirming_sends_the_typed_command_to_the_shared_owner() {
    let (application, handler) = recording_application();
    let mut state = state_with_one_retained_row(application);
    let id = ClosedConnectionId::new(RETAINED_ID).expect("typed closed-connection ID");

    let _ = state.update(Message::RequestConfirmation(
        ConfirmAction::DeleteClosedConnection(id.clone()),
    ));
    let confirm = state.update(Message::ConfirmAction);
    assert_eq!(confirm.units(), 1);

    let executor = Builder::new_current_thread().enable_all().build().unwrap();
    executor.block_on(async {
        use futures_util::StreamExt;
        let mut stream = into_stream(confirm).expect("confirmed deletion task");
        while let Some(action) = stream.next().await {
            if let Action::Output(message) = action {
                let _ = state.update(message);
            }
        }
    });

    assert_eq!(
        *handler.0.lock().unwrap(),
        vec![CommandIntent::DeleteClosedConnection { id }]
    );
    assert_eq!(state.shell.confirmation, None);
    // The row is still here: only the owner's next readback removes it.
    assert_eq!(state.diag.closed_connections_model.source_count(), 1);
    drop(state.view());
}

/// A refused deletion keeps the row and reports the owner's failure instead
/// of pretending the row is gone.
#[test]
fn a_refused_deletion_keeps_the_row_and_reports_the_failure() {
    let (application, handler) = rejecting_application();
    *handler.1.lock().unwrap() = Some(Failure::new(
        ErrorCode::InvalidState,
        "the closed connection row is no longer retained by the owner",
        false,
    ));
    let mut state = state_with_one_retained_row(application);
    let id = ClosedConnectionId::new(RETAINED_ID).expect("typed closed-connection ID");

    let _ = state.update(Message::RequestConfirmation(
        ConfirmAction::DeleteClosedConnection(id.clone()),
    ));
    let confirm = state.update(Message::ConfirmAction);
    assert_eq!(confirm.units(), 1);

    let executor = Builder::new_current_thread().enable_all().build().unwrap();
    let mut reported_error = false;
    executor.block_on(async {
        use futures_util::StreamExt;
        let mut stream = into_stream(confirm).expect("refused deletion task");
        while let Some(action) = stream.next().await {
            if let Action::Output(message) = action {
                // The owner's refusal reaches the shell through the typed
                // outcome message; the toast is what that message produces.
                let task = state.update(message);
                let mut nested = into_stream(task).expect("refusal notice task");
                while let Some(action) = nested.next().await {
                    if let Action::Output(Message::ShowToast(_, ToastStatus::Error)) = action {
                        reported_error = true;
                    }
                }
            }
        }
    });

    assert_eq!(
        *handler.0.lock().unwrap(),
        vec![CommandIntent::DeleteClosedConnection { id }]
    );
    assert_eq!(state.diag.closed_connections_model.source_count(), 1);
    // The failure reaches the reader as an error toast, never as a silent
    // removal of the row.
    assert!(reported_error);
    assert!(state.shell.error_msg.is_some());
    drop(state.view());
}

/// The surface's own copy of the row is never edited in place: the model's
/// row count only follows the owner's published readback.
#[test]
fn the_surface_never_edits_its_own_copy_of_the_retained_rows() {
    let (application, _handler) = recording_application();
    let mut state = state_with_one_retained_row(application);
    let id = ClosedConnectionId::new(RETAINED_ID).expect("typed closed-connection ID");

    let _ = state.update(Message::RequestConfirmation(
        ConfirmAction::DeleteClosedConnection(id.clone()),
    ));
    let confirm = state.update(Message::ConfirmAction);
    assert_eq!(confirm.units(), 1);
    assert_eq!(state.diag.closed_connections_model.source_count(), 1);

    // The owner's next readback is the only thing that removes the row.
    let mut snapshot = state
        .surface
        .latest()
        .cloned()
        .expect("product surface publishes a snapshot");
    snapshot.revision = snapshot.revision.saturating_add(1);
    snapshot.closed_connections = ClosedConnectionsSnapshot::default();
    assert!(state.apply_shared_surface_snapshot(snapshot));
    assert_eq!(state.diag.closed_connections_model.source_count(), 0);
    drop(state.view());
}
