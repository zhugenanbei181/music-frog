//! Typed requests and readbacks for the persisted startup policy.

use infiltrator_contract::startup_policy::{
    ExitSemantics, StartupCoreBehavior, StartupPolicyReadback, StartupPresentation,
};
use lurker_core_contract::error::Failure;

/// One startup-policy read or edit intent from the settings page.
#[derive(Clone, Debug)]
pub enum StartupPolicyAction {
    /// Re-read the owner after an unobserved or failed observation.
    Reload,
    /// The owner answered one load with the token issued by the surface.
    Loaded {
        token: u64,
        result: Result<StartupPolicyReadback, Failure>,
    },
    /// Choose whether the first window is visible.
    SelectPresentation(StartupPresentation),
    /// Choose what the startup path does with the active Core.
    SelectCoreBehavior(StartupCoreBehavior),
    /// Choose what happens when the Core stops or the window closes.
    SelectExitSemantics(ExitSemantics),
    /// The owner answered one write with the exact persisted readback.
    Applied {
        token: u64,
        result: Result<StartupPolicyReadback, Failure>,
    },
}
