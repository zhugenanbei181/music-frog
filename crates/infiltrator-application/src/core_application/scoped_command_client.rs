//! Scope-bound command client handed to one UI surface.

use super::CoreApplication;
use crate::command_capability::validate_terminal_scope;
use infiltrator_contract::command::{CommandIntent, RequestId};
use infiltrator_contract::core_identity::{CoreCommandOutcome, CoreCommandRequest};
use infiltrator_contract::snapshot::CoreSnapshot;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use std::sync::mpsc::Receiver;

/// Inbound command client bound to one immutable scope observed by a UI
/// surface. A new client is created when that surface accepts a newer scope.
#[derive(Clone)]
pub struct ScopedCoreCommandClient {
    application: CoreApplication,
    observed_scope: CoreScope,
}

impl ScopedCoreCommandClient {
    pub fn new(application: CoreApplication, observed_scope: CoreScope) -> Self {
        Self {
            application,
            observed_scope,
        }
    }

    pub fn observed_scope(&self) -> &CoreScope {
        &self.observed_scope
    }

    pub async fn execute(&self, intent: CommandIntent) -> CoreCommandOutcome {
        let outcome = self
            .application
            .execute_scoped(CoreCommandRequest {
                scope: self.observed_scope.clone(),
                intent: intent.clone(),
            })
            .await;
        validate_terminal_scope(&self.observed_scope, &intent, outcome)
    }

    pub fn dispatch_tracked(
        &self,
        intent: CommandIntent,
    ) -> (RequestId, Receiver<CoreCommandOutcome>) {
        self.application
            .dispatch_scoped_tracked(CoreCommandRequest {
                scope: self.observed_scope.clone(),
                intent,
            })
    }

    /// Read only while the owner's current scope still equals the scope this
    /// surface observed. Lifecycle transitions that advance generation must
    /// bind a new client from their terminal outcome or accepted snapshot.
    pub fn snapshot(&self) -> Result<CoreSnapshot, Failure> {
        let snapshot = self.application.snapshot();
        if snapshot.scope().as_ref() != Some(&self.observed_scope) {
            return Err(Failure::new(
                ErrorCode::InvalidState,
                "observed core scope is stale; refresh the surface snapshot",
                false,
            ));
        }
        Ok(snapshot)
    }
}
