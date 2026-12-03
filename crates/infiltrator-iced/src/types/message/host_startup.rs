//! Typed results the desktop host reports back into the Iced update chain.

use infiltrator_contract::startup_policy::ExitSemantics;
use lurker_core_contract::error::Failure;

/// One host startup result.
#[derive(Clone, Debug)]
pub enum HostStartupAction {
    /// The host's startup Core connection finished: the active profile was
    /// connected through the Core owner, or the owner refused it.
    CoreConnected(Result<(), Failure>),
    /// The host read the persisted exit semantics for the Core-stop decision.
    ExitSemanticsRead(Result<ExitSemantics, Failure>),
}
