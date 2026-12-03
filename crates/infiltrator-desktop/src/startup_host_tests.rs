//! Desktop host startup path and exit semantics: the typed plan the host
//! derives from the persisted policy, the one-shot operations it issues and
//! the single claim of the orderly exit.

use crate::startup_host::{
    DesktopHostStartup, HostCoreStartupPhase, HostCoreStopDecision, HostExitClaim, HostExitPhase,
    HostStartupCoreAction, HostStartupPlan, HostWindowOperation,
};
use infiltrator_contract::startup_policy::{
    ExitSemantics, StartupCoreBehavior, StartupPathPolicy, StartupPolicy, StartupPresentation,
};

fn silent_policy() -> StartupPolicy {
    StartupPolicy {
        path: StartupPathPolicy::new(
            StartupPresentation::HideWindow,
            StartupCoreBehavior::ConnectActiveProfile,
        )
        .expect("silent start"),
        exit: ExitSemantics::ExitWithCore,
    }
}

#[test]
fn the_interactive_plan_presents_the_window_and_waits_for_the_user() {
    let plan = HostStartupPlan::interactive();
    assert_eq!(plan.window_operation(), HostWindowOperation::Present);
    assert_eq!(plan.core_action(), HostStartupCoreAction::WaitForUser);
    let startup = DesktopHostStartup::new(plan);
    assert_eq!(startup.core_phase(), HostCoreStartupPhase::WaitingForUser);
}

#[test]
fn the_silent_plan_hides_the_window_and_connects_the_active_profile() {
    let plan = HostStartupPlan::from_policy(silent_policy()).expect("silent plan");
    assert_eq!(plan.window_operation(), HostWindowOperation::Hide);
    assert_eq!(
        plan.core_action(),
        HostStartupCoreAction::ConnectActiveProfile
    );
}

#[test]
fn a_hidden_window_cannot_wait_for_a_manual_core_connection() {
    let illegal = StartupPolicy {
        path: StartupPathPolicy {
            presentation: StartupPresentation::HideWindow,
            core: StartupCoreBehavior::WaitForUser,
        },
        exit: ExitSemantics::StayResident,
    };
    assert!(HostStartupPlan::from_policy(illegal).is_err());
}

#[test]
fn the_startup_core_action_is_issued_exactly_once() {
    let mut startup = DesktopHostStartup::new(
        HostStartupPlan::from_policy(silent_policy()).expect("silent plan"),
    );

    assert_eq!(startup.core_phase(), HostCoreStartupPhase::AwaitingOwner);

    assert_eq!(
        startup.issue_core_action(),
        Some(HostStartupCoreAction::ConnectActiveProfile)
    );
    assert_eq!(startup.core_phase(), HostCoreStartupPhase::Connecting);
    assert_eq!(startup.issue_core_action(), None);
}

#[test]
fn the_interactive_plan_owes_no_startup_operation() {
    let mut startup = DesktopHostStartup::new(HostStartupPlan::interactive());
    assert_eq!(startup.issue_core_action(), None);
}

#[test]
fn the_core_stop_decision_follows_the_persisted_exit_semantics() {
    assert_eq!(
        HostCoreStopDecision::from_exit_semantics(ExitSemantics::StayResident),
        HostCoreStopDecision::StayResident
    );
    assert_eq!(
        HostCoreStopDecision::from_exit_semantics(ExitSemantics::ExitWithCore),
        HostCoreStopDecision::ExitWithCore
    );
}

#[test]
fn only_the_first_claim_of_the_orderly_exit_wins() {
    let mut phase = HostExitPhase::default();
    assert_eq!(phase, HostExitPhase::Resident);
    assert_eq!(phase.claim_exit(), HostExitClaim::Claimed);
    assert_eq!(phase, HostExitPhase::Exiting);
    assert_eq!(phase.claim_exit(), HostExitClaim::AlreadyClaimed);
}
