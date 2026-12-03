//! The owner's typed answer to one shared core-control run.
//!
//! The bus carries one variant that names this payload: the shape of the
//! answer lives here, so the bus keeps only the reference to it.

use infiltrator_contract::core_control::CoreControlAction;
use infiltrator_contract::snapshot::CoreSnapshot;
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::CoreScope;

/// The shared owner's answer to one core-control run.
#[derive(Clone, Debug)]
pub struct CoreControlOutcome {
    /// The control the reader asked for.
    pub action: CoreControlAction,
    /// The run's fence token.
    pub token: u64,
    /// Whether the owner accepted the control.
    pub result: Result<(), Failure>,
    /// The scope the control was requested for.
    pub requested_scope: Option<CoreScope>,
    /// The scope the control actually ran in.
    pub terminal_scope: Option<CoreScope>,
    /// The owner's canonical snapshot after the run.
    pub snapshot: Box<CoreSnapshot>,
}
