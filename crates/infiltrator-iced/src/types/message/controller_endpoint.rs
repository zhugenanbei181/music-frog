//! Typed controller policy editor intentions.

use infiltrator_contract::controller_policy::{
    ControllerEndpointWriteReceipt, ControllerSecretIntent,
};
use lurker_core_contract::error::Failure;

/// One step of the controller policy editor.
#[derive(Clone, Debug)]
pub enum ControllerEndpointAction {
    PortEdited(String),
    SecretSelected(ControllerSecretIntent),
    Apply,
    Applied(Result<ControllerEndpointWriteReceipt, Failure>),
}
