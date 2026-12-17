//! Distinguish the owner's result from a failure to receive it.
use infiltrator_contract::command::CommandResult;
use infiltrator_contract::core_identity::CoreCommandOutcome;
use lurker_core_ports::error::PortError;

/// A command was submitted but its result was lost. Never advertise a retry
/// based on a transport failure: the owner may already have applied it.
pub fn unconfirmed_owner_result() -> PortError {
    PortError::Failed("No confirmed result was received from the Core owner".to_owned())
}

/// Keep every actual terminal intact. In particular, a typed refusal carries
/// the request ID and the owner's retry policy. Android's nonterminal
/// Unavailable envelope and a closed desktop receiver do not carry this proof.
pub fn received_owner_result<E>(
    reply: Result<CoreCommandOutcome, E>,
) -> Result<CommandResult, PortError> {
    reply
        .map(|outcome| outcome.result)
        .map_err(|_| unconfirmed_owner_result())
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::command::RequestId;
    use lurker_core_contract::error::{ErrorCode, Failure};
    use std::sync::mpsc::channel;

    #[test]
    fn closed_receiver_does_not_authorize_another_write() {
        let (sender, receiver) = channel::<CoreCommandOutcome>();
        drop(sender);
        assert!(matches!(
            received_owner_result(receiver.recv()),
            Err(PortError::Failed(_))
        ));
    }

    #[test]
    fn unrelated_adapter_failure_is_not_an_owner_refusal() {
        let failure = Failure::new(ErrorCode::NotReady, "synthetic transport timeout", true);
        assert!(matches!(
            received_owner_result(Err(failure)),
            Err(PortError::Failed(_))
        ));
    }

    #[test]
    fn received_refusal_keeps_original_request_id_and_retry_policy() {
        let result = CommandResult::Rejected {
            request_id: RequestId(86),
            failure: Failure::new(ErrorCode::Permission, "synthetic refusal", true),
        };
        let (sender, receiver) = channel();
        sender
            .send(CoreCommandOutcome {
                scope: None,
                result: result.clone(),
            })
            .unwrap();
        assert_eq!(received_owner_result(receiver.recv()), Ok(result));
    }
}
