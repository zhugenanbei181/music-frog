//! The closed-connection-history command, on the shared owner.

use super::CommandApplication;
use crate::closed_connections_application::ClosedConnectionDeletion;
use infiltrator_contract::command::ClosedConnectionId;
use lurker_core_contract::error::{ErrorCode, Failure};

impl CommandApplication {
    /// Clear the retained rows and confirm the owner's readback settled.
    pub(super) fn clear_closed_connections(&self) -> Result<(), Failure> {
        let Some(owner) = self.closed_connections.as_ref() else {
            return Err(Failure::new(
                ErrorCode::NotReady,
                "clear closed connections has no composed closed-history owner",
                true,
            ));
        };
        let readback = owner.clear();
        if readback.total_closed == 0 && readback.records.is_empty() {
            Ok(())
        } else {
            Err(Failure::new(
                ErrorCode::InvalidState,
                "closed connection history readback did not settle after clear",
                false,
            ))
        }
    }

    /// Delete one retained row and confirm the owner's own readback settled.
    ///
    /// The row is dropped by the shared owner, never by a surface: the
    /// receipt carries the owner's revision and the readback it published
    /// after the removal, so the next surface snapshot is the only fact a
    /// view may render.
    pub(super) fn delete_closed_connection(&self, id: &ClosedConnectionId) -> Result<(), Failure> {
        let Some(owner) = self.closed_connections.as_ref() else {
            return Err(Failure::new(
                ErrorCode::NotReady,
                "delete closed connection has no composed closed-history owner",
                true,
            ));
        };
        match owner.delete(id) {
            ClosedConnectionDeletion::Deleted(receipt) => {
                if receipt
                    .readback
                    .records
                    .iter()
                    .any(|record| record.id == id.as_str())
                {
                    return Err(Failure::new(
                        ErrorCode::InvalidState,
                        "closed connection history readback still carries the deleted row",
                        false,
                    ));
                }
                Ok(())
            }
            ClosedConnectionDeletion::NotFound { .. } => Err(Failure::new(
                ErrorCode::InvalidState,
                "the closed connection row is no longer retained by the owner",
                false,
            )),
        }
    }
}
