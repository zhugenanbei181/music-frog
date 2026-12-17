//! Editor and active-profile snapshot history have independent selection.
use super::ProductSurfaceReader;
use infiltrator_contract::profile_editor_read::ProfileEditorReadSnapshot;
use infiltrator_contract::snapshot_history::SnapshotHistorySnapshot;
use infiltrator_contract::yaml_ast_diff::YamlAstDiffSnapshot;
use lurker_core_contract::error::Failure;
impl ProductSurfaceReader {
    pub(super) fn read_editor_snapshot_history(
        &self,
        editor: &ProfileEditorReadSnapshot,
    ) -> Option<SnapshotHistorySnapshot> {
        let workspace = editor.verified_workspace()?;
        let profile = workspace.document.profile_id.as_str();
        self.snapshots.as_ref()?.history_observation(profile)
    }

    pub(super) async fn read_snapshot_views(
        &self,
    ) -> Result<(Option<SnapshotHistorySnapshot>, Option<YamlAstDiffSnapshot>), Failure> {
        let Some(snapshots) = &self.snapshots else {
            return Ok((None, None));
        };
        let Some(profiles) = &self.profiles else {
            return Ok((None, None));
        };
        let profile = profiles.current_profile().await?;
        let history = snapshots.history_observation(&profile);
        let detail = profiles.load_profile_detail(&profile).await?;
        let diff = snapshots.diff_observation(&profile, &detail.content);
        Ok((history, diff))
    }
}
