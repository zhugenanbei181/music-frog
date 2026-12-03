//! Typed proxy-group configuration use cases.
//!
//! The application owns the profile document: it loads the active workspace,
//! asks the format adapter for the declared groups, and commits an edit
//! through the workspace's compare-and-swap boundary. The adapter never
//! touches storage, and a surface never talks to the adapter directly.
//!
//! Every readback carries the document identity it was observed at, so a
//! draft can be bound to the exact revision the owner still holds and a
//! stale draft fails closed instead of being applied to another document.

use crate::profile_application::{ProfileApplication, ProfileRuntimeAccess};
use infiltrator_ports::active_profile_reference_applier::ActiveProfileReferenceApplier;
use infiltrator_ports::profile_workspace::{ProfileWorkspacePurpose, ProfileWorkspaceUpdate};
use lurker_core_contract::active_profile_reference::ActiveProfileReferenceState;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::profile_document_identity::ProfileDocumentIdentity;
use lurker_core_contract::proxy_group::{
    ProxyGroupConfigurationSnapshot, ProxyGroupConfigurationState, ProxyGroupEdit,
};

/// The proxy-group editor use case over the active profile.
#[derive(Clone)]
pub struct ProxyGroupApplication {
    profiles: ProfileApplication,
}

impl ProxyGroupApplication {
    /// Bind the use case to the profile owner that owns the document.
    pub fn from_profile_application(profiles: ProfileApplication) -> Self {
        Self { profiles }
    }

    /// The proxy groups the active profile declares.
    ///
    /// The snapshot is fenced to the identity of the document it was read
    /// from, including that document's compare-and-swap revision.
    pub async fn read(&self) -> Result<ProxyGroupConfigurationSnapshot, Failure> {
        let workspace = self.profiles.load_active_workspace().await?;
        self.profiles
            .read_profile_proxy_groups(&workspace.document.identity, &workspace.document.raw_bytes)
    }

    /// Apply one typed edit to the active profile.
    ///
    /// `expected` is the document identity the caller observed. When the
    /// active document moved on, the edit is refused instead of being
    /// applied to a document the caller never saw.
    pub async fn apply<R: ActiveProfileReferenceApplier + ?Sized>(
        &self,
        runtime: ProfileRuntimeAccess<R>,
        expected: &ProfileDocumentIdentity,
        edit: ProxyGroupEdit,
    ) -> Result<ProxyGroupConfigurationSnapshot, Failure> {
        let reference = self.profiles.active_profile_reference().await?;
        if !matches!(
            &reference,
            ActiveProfileReferenceState::Selected(selected)
                if selected.engine_id == expected.engine_id && selected.profile_id == expected.profile_id
        ) {
            return Err(stale_document());
        }
        let workspace = self.profiles.load_workspace(&expected.profile_id).await?;
        if &workspace.document.identity != expected {
            return Err(stale_document());
        }
        let mutation = self.profiles.apply_profile_proxy_group_edit(
            &workspace.document.identity,
            &workspace.document.raw_bytes,
            &edit,
        )?;
        if mutation.readback.identity() != expected {
            return Err(Failure::new(
                ErrorCode::InvalidState,
                "the proxy group codec returned a different document identity",
                false,
            ));
        }
        let configuration = mutation.readback.into_configuration().ok_or_else(|| {
            Failure::new(
                ErrorCode::InvalidState,
                "the proxy group codec did not return the edited configuration",
                false,
            )
        })?;
        let workspace_identity = workspace.identity();
        let workspace_update = ProfileWorkspaceUpdate {
            purpose: ProfileWorkspacePurpose::Derived,
            document_bytes: mutation.document_bytes,
            sidecar_bytes: workspace.sidecar_bytes,
        };
        let committed = self
            .profiles
            .commit_workspace_at_reference(
                runtime,
                reference,
                &workspace_identity,
                &workspace_update,
            )
            .await?;
        Ok(ProxyGroupConfigurationSnapshot::new(
            committed.document.identity,
            ProxyGroupConfigurationState::Ready { configuration },
        ))
    }
}

fn stale_document() -> Failure {
    Failure::new(
        ErrorCode::NotReady,
        "the active profile document changed; reopen the proxy group editor before applying",
        true,
    )
}
