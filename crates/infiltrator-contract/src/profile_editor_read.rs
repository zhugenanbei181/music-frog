//! Independent document/options read status and source verification for native editors.
use crate::profile_document::ProfileDocumentSnapshot;
use crate::profile_options::ProfileOptionsSnapshot;
use crate::snapshot_history::SnapshotHistorySnapshot;
use lurker_core_contract::error::Failure;
use lurker_core_contract::profile_document_identity::ProfileWorkspaceIdentity;
use serde::{Deserialize, Serialize};

/// Raw editor-session feedback supplied to a presentation surface.
///
/// The application chooses one terminal/observed fact with an explicit
/// variant; presentation owns the localized copy for that fact.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProfileEditStatusFact {
    SavePending,
    SaveFailed(Failure),
    ReadFailed(Failure),
    ReadLoading,
    VerificationFailed(Failure),
    SourceChanged,
    SourceUnobserved,
    UnsavedChanges,
    Saved,
    Ready,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProfileReadStatus {
    #[default]
    Unobserved,
    Loading,
    Ready,
    Failed(Failure),
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileEditorReadSnapshot {
    pub profile: Option<String>,
    pub observed_workspace_identity: Option<ProfileWorkspaceIdentity>,
    pub verified_workspace_identity: Option<ProfileWorkspaceIdentity>,
    pub document: ProfileReadStatus,
    pub options: ProfileReadStatus,
    pub verification_failure: Option<Failure>,
}
impl ProfileEditorReadSnapshot {
    pub fn source_current(&self) -> bool {
        self.verification_failure.is_none()
            && self.observed_workspace_identity.is_some()
            && self.observed_workspace_identity == self.verified_workspace_identity
    }

    /// The verified workspace must still belong to the actual editor selection.
    pub fn verified_workspace(&self) -> Option<&ProfileWorkspaceIdentity> {
        let workspace = self.verified_workspace_identity.as_ref()?;
        (self.source_current()
            && self.profile.as_deref() == Some(workspace.document.profile_id.as_str()))
        .then_some(workspace)
    }
}

/// Editor observations remain available independently of the profile list page.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileEditorSnapshot {
    pub document: Option<ProfileDocumentSnapshot>,
    pub options: Option<ProfileOptionsSnapshot>,
    pub read: ProfileEditorReadSnapshot,
    /// The already-observed history of the verified editor selection. This
    /// is independent of the active profile's backup history; absence is
    /// unobserved, not a verified empty list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_history: Option<SnapshotHistorySnapshot>,
}

impl ProfileEditorSnapshot {
    /// Refuse a retained list if this observation no longer verifies its profile.
    pub fn verified_snapshot_history(&self) -> Option<&SnapshotHistorySnapshot> {
        let workspace = self.read.verified_workspace()?;
        self.snapshot_history
            .as_ref()
            .filter(|history| history.profile == workspace.document.profile_id.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_editor_snapshots_do_not_supply_a_history() {
        let old = serde_json::json!({
            "document": null,
            "options": null,
            "read": ProfileEditorReadSnapshot::default(),
        });
        let snapshot: ProfileEditorSnapshot = serde_json::from_value(old).unwrap();
        assert!(snapshot.snapshot_history.is_none());
        assert!(
            serde_json::to_value(snapshot)
                .unwrap()
                .get("snapshot_history")
                .is_none()
        );
    }
}
