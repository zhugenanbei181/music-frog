//! A controlled command response for the mounted catalog fixtures.
use super::*;

pub(super) struct Request {
    pub(super) scope: CoreScope,
    pub(super) intent: CommandIntent,
    pub(super) reply: oneshot::Sender<Result<CommandResult, PortError>>,
}

impl Request {
    pub(super) fn completed(self) {
        self.reply
            .send(Ok(CommandResult::Completed {
                request_id: RequestId(1),
            }))
            .unwrap();
    }

    pub(super) fn refuse(self) {
        self.reply
            .send(Ok(CommandResult::Rejected {
                request_id: RequestId(1),
                failure: Failure::new(
                    ErrorCode::Configuration,
                    "The owner rejected this workspace",
                    true,
                ),
            }))
            .unwrap();
    }
}
