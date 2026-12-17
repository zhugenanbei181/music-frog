//! Scoped product commands with the surface host captured before the first yield.
use super::{NshHostState, current_host, no_host, retired_host, state};
use infiltrator_contract::command::{CommandIntent, CommandResult};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_ports::error::PortError;
use std::future::Future;

/// Preserve transport errors: an ambiguous network/IO result is not an
/// explicit owner refusal and must not unlock a one-shot write for retry.
pub(crate) fn dispatch_local_receipt(
    scope: CoreScope,
    intent: CommandIntent,
) -> impl Future<Output = Result<CommandResult, PortError>> {
    let host = state().with_untracked(NshHostState::host);
    async move {
        let host = host.ok_or_else(no_host)?;
        if !current_host(&host) {
            return Err(retired_host());
        }
        let live = state().with_untracked(|s| s.snapshot.as_ref()?.core.scope());
        if live.as_ref() != Some(&scope) {
            return Err(PortError::Rejected(Failure::new(
                ErrorCode::InvalidState,
                "The command belongs to a previous Core activation",
                false,
            )));
        }
        let result = host.submit_rendered(Some(scope), intent).await;
        if !current_host(&host) {
            return Err(retired_host());
        }
        result
    }
}

/// Existing local pages consume typed failures and request readback separately.
pub(crate) fn dispatch_local(
    scope: CoreScope,
    intent: CommandIntent,
) -> impl Future<Output = Result<CommandResult, Failure>> {
    let command = dispatch_local_receipt(scope, intent);
    async move {
        match command.await {
            Ok(CommandResult::Rejected { failure, .. }) => Err(failure),
            result => result.map_err(Failure::from),
        }
    }
}
