//! A deterministic schedule, not a journal implementation: every observed
//! lease, proof, revision and CAS comes from an actual file-backed store.
use super::*;
use lurker_core_ports::engine_switch::{EngineOwnerLease, EngineOwnerSwitchLease};

pub(super) struct ReleaseThenWrite {
    pub(super) refs: Arc<dyn ActiveProfileReferenceStore>,
    pub(super) writer: Arc<dyn ActiveProfileReferenceStore>,
    pub(super) reserved: ActiveProfileReferenceState,
    pub(super) winner: ActiveProfileReferenceState,
}

#[async_trait]
impl EngineSwitchJournal for ReleaseThenWrite {
    type Selection = ActiveProfileReferenceState;
    async fn snapshot(&self) -> Result<EngineSwitchSnapshot<Self::Selection>, PortError> {
        self.refs.snapshot().await
    }
    async fn bind_owner(
        &self,
        revision: EngineSwitchRevision,
        selection: Self::Selection,
        identity: CoreIdentity,
        generation: CoreGeneration,
    ) -> Result<
        (
            EngineSwitchSnapshot<Self::Selection>,
            Box<dyn EngineOwnerLease>,
        ),
        PortError,
    > {
        self.refs
            .bind_owner(revision, selection, identity, generation)
            .await
    }
    async fn begin_owner_switch(
        &self,
        revision: EngineSwitchRevision,
        previous: Self::Selection,
        identity: CoreIdentity,
        generation: CoreGeneration,
    ) -> Result<Box<dyn EngineOwnerSwitchLease<Self::Selection>>, PortError> {
        self.refs
            .begin_owner_switch(revision, previous, identity, generation)
            .await
    }
    async fn recover_owner_switch(
        &self,
        revision: EngineSwitchRevision,
    ) -> Result<EngineSwitchRecovery<Self::Selection>, PortError> {
        self.refs.recover_owner_switch(revision).await
    }
    async fn recover_old_owner_after_terminal(
        &self,
        revision: EngineSwitchRevision,
        generation: CoreGeneration,
    ) -> Result<Box<dyn EngineOwnerStoppedSwitchLease<Self::Selection>>, PortError> {
        self.refs
            .recover_old_owner_after_terminal(revision, generation)
            .await
    }
    async fn recover_candidate_after_terminal(
        &self,
        revision: EngineSwitchRevision,
        generation: CoreGeneration,
    ) -> Result<EngineSwitchSnapshot<Self::Selection>, PortError> {
        let released = self
            .refs
            .recover_candidate_after_terminal(revision, generation)
            .await?;
        assert_eq!(released.owner, EngineOwnerState::Unowned);
        assert_eq!(released.selection, self.reserved);
        // The root/owner locks are both released. The ordinary selection comes
        // from another open of the real directory, before the caller resumes.
        let c = self
            .writer
            .compare_and_set(
                released.selection.revision(),
                target("other"),
                ActiveProfileReferenceWriteAuthorization::Unowned,
            )
            .await?;
        assert_eq!(c, self.winner);
        assert_eq!(self.refs.read().await?, c);
        Ok(released)
    }
}

#[async_trait]
impl ActiveProfileReferenceStore for ReleaseThenWrite {
    async fn read(&self) -> Result<ActiveProfileReferenceState, PortError> {
        self.refs.read().await
    }
    async fn acquire_selection_lease(
        &self,
    ) -> Result<Box<dyn ActiveProfileReferenceLease>, PortError> {
        self.refs.acquire_selection_lease().await
    }
    async fn acquire_provider_selection_lease(
        &self,
    ) -> Result<Box<dyn ActiveProfileReferenceLease>, PortError> {
        self.refs.acquire_provider_selection_lease().await
    }
    async fn compare_and_set(
        &self,
        revision: ActiveProfileReferenceRevision,
        target: ActiveProfileReferenceTarget,
        authorization: ActiveProfileReferenceWriteAuthorization,
    ) -> Result<ActiveProfileReferenceState, PortError> {
        self.refs
            .compare_and_set(revision, target, authorization)
            .await
    }
}
