//! `startup_policy` unit tests (mounted from `src/state/startup_policy.rs`):
//! the typed consumer state over the persisted startup policy owner — stale
//! load/write tokens, the one-transition silent start and the hidden-window
//! core-connection rule.

use super::*;

fn observed(policy: StartupPolicy) -> StartupPolicySurface {
    let mut surface = StartupPolicySurface::default();
    let token = surface.begin_load().expect("load token");
    assert!(surface.finish_load(token, Ok(StartupPolicyReadback { policy })));
    surface
}

#[test]
fn load_and_write_tokens_reject_stale_answers() {
    let mut surface = StartupPolicySurface::default();
    let token = surface.begin_load().expect("load token");
    assert!(!surface.finish_load(token.saturating_add(1), Ok(Default::default())));
    assert!(surface.finish_load(token, Ok(StartupPolicyReadback::default())));
    assert!(surface.readback().is_some());

    let (write_token, _) = surface
        .begin_write(StartupPolicy::default())
        .expect("write token");
    assert!(!surface.finish_write(
        write_token.saturating_add(1),
        Ok(StartupPolicyReadback::default())
    ));
    assert!(surface.finish_write(write_token, Ok(StartupPolicyReadback::default())));
    assert!(surface.can_edit());
}

#[test]
fn silent_start_carries_core_connection_in_one_transition() {
    let surface = observed(StartupPolicy::default());
    let policy = surface
        .next_policy(StartupPolicyEdit::Presentation(
            StartupPresentation::HideWindow,
        ))
        .expect("silent startup");
    assert_eq!(policy.path.presentation, StartupPresentation::HideWindow);
    assert_eq!(policy.path.core, StartupCoreBehavior::ConnectActiveProfile);
}

#[test]
fn a_hidden_window_cannot_choose_manual_core_connection() {
    let surface = observed(StartupPolicy {
        path: StartupPathPolicy::new(
            StartupPresentation::HideWindow,
            StartupCoreBehavior::ConnectActiveProfile,
        )
        .expect("silent startup"),
        exit: ExitSemantics::ExitWithCore,
    });
    let failure = surface
        .next_policy(StartupPolicyEdit::CoreBehavior(
            StartupCoreBehavior::WaitForUser,
        ))
        .expect_err("hidden wait must be rejected");
    assert_eq!(failure.code, ErrorCode::InvalidInput);
}
