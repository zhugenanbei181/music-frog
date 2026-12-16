//! Android NSH is an IPC client, never a second Core or VPN owner.
//! NshView calls Native.runRust each time an Activity mounts its root.

use crate::owner_command::{decode_owner_result, encode_application_command};
use crate::owner_snapshot;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_ports::error::PortError;
use std::sync::Arc;

struct AndroidNshHost;

#[async_trait::async_trait]
impl NshHost for AndroidNshHost {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        owner_snapshot::decode(
            crate::android_surface_snapshot_json().await,
            infiltrator_nsh::SURFACE,
        )
        .map_err(PortError::Rejected)
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        self.submit_rendered(None, intent).await
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        // Never replace a retired identity with one from a newer snapshot:
        // the owner must fence the actual generation the user acted upon.
        let scope = scope.ok_or_else(|| {
            PortError::Rejected(Failure::new(
                ErrorCode::NotReady,
                "The Android owner snapshot has no active Core identity",
                true,
            ))
        })?;
        let payload = encode_application_command(&scope, intent).map_err(PortError::Rejected)?;
        let reply = crate::android_execute_product_command_json(payload).await;
        match decode_owner_result(&reply)
            .map_err(PortError::Rejected)?
            .result
        {
            CommandResult::Rejected { failure, .. } => Err(PortError::Rejected(failure)),
            result => Ok(result),
        }
    }
}

nsh_android::main!({
    queue_host(Arc::new(AndroidNshHost));
    nsh_android::Root::of::<infiltrator_nsh::App>()
});
