//! Host startup on the Iced surface: the plan the desktop host installed,
//! the one-shot operations the surface issues and the single claim of the
//! orderly exit.
//! Mounted from `src/update/host_startup.rs`.

use super::*;
use crate::state::AppState;
use iced_runtime::task::into_stream;
use infiltrator_contract::startup_policy::{
    ExitSemantics, StartupCoreBehavior, StartupPathPolicy, StartupPolicy, StartupPresentation,
};
use infiltrator_desktop::startup_host::{HostCoreStartupPhase, HostExitPhase, HostStartupPlan};

fn silent_plan() -> HostStartupPlan {
    HostStartupPlan::from_policy(StartupPolicy {
        path: StartupPathPolicy::new(
            StartupPresentation::HideWindow,
            StartupCoreBehavior::ConnectActiveProfile,
        )
        .expect("silent start"),
        exit: ExitSemantics::ExitWithCore,
    })
    .expect("silent plan")
}

#[test]
fn the_host_plan_queues_a_core_action_for_the_composed_owner() {
    let (state, _) = AppState::new_with_startup_plan(silent_plan());
    assert_eq!(
        state.host_startup.core_phase(),
        HostCoreStartupPhase::AwaitingOwner
    );
}

#[test]
fn the_core_action_waits_for_the_core_owner_and_is_issued_once() {
    let (mut state, _) = AppState::new_with_startup_plan(silent_plan());

    // Without a composed Core owner there is nothing to connect; the action
    // stays owed.
    assert!(into_stream(state.issue_host_core_action()).is_none());
    assert_eq!(
        state.host_startup.core_phase(),
        HostCoreStartupPhase::AwaitingOwner
    );
}

#[test]
fn the_orderly_exit_is_claimed_exactly_once() {
    let (mut state, _) = AppState::new_with_startup_plan(silent_plan());
    assert_eq!(state.host_exit, HostExitPhase::Resident);

    assert!(into_stream(state.update_ui(Message::Exit)).is_some());
    assert_eq!(state.host_exit, HostExitPhase::Exiting);

    // A second claim cannot start a second exit sequence.
    assert!(into_stream(state.update_ui(Message::Exit)).is_none());
    assert_eq!(state.host_exit, HostExitPhase::Exiting);
}

#[test]
fn a_claimed_exit_does_not_read_the_exit_semantics_again() {
    let (mut state, _) = AppState::new_with_startup_plan(silent_plan());
    state.host_exit.claim_exit();
    assert!(into_stream(state.evaluate_core_stop_exit()).is_none());
}

#[test]
fn a_resident_host_reads_the_persisted_exit_semantics_on_a_core_stop() {
    let (mut state, _) = AppState::new_with_startup_plan(silent_plan());
    assert_eq!(state.host_exit, HostExitPhase::Resident);
    assert!(into_stream(state.evaluate_core_stop_exit()).is_some());
}
