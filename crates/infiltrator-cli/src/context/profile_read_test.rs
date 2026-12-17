//! test-intent: behavior
use super::*;
use lurker_core_contract::profile_document_identity::ProfileId;
use std::fs;

#[tokio::test]
async fn a_catalog_read_rejects_a_changed_owner_or_new_revision_of_the_same_choice()
-> anyhow::Result<()> {
    let fixture = tempfile::tempdir()?;
    let runtime = Runtime::with_home(fixture.path().to_path_buf()).await?;
    let active = runtime.configs_dir()?.join("active-profile-reference.json");
    let set = |engine, revision| -> anyhow::Result<()> {
        let state = ActiveProfileReferenceState::Selected(ActiveProfileReference::new(
            engine,
            ProfileId::new("office")?,
            ActiveProfileReferenceRevision::new(revision),
        ));
        fs::write(
            &active,
            serde_json::to_vec(
                &serde_json::json!({"schema_version": 1,"selection":state,"legacy_migration":{"state":"explicit_selection"}}),
            )?,
        )?;
        Ok(())
    };
    set(EngineId::concord(), 7)?;
    let reader = runtime.profile_read_catalog().await?;
    reader.confirm_selection().await?;
    set(EngineId::sing_box(), 8)?;
    assert!(
        reader
            .confirm_selection()
            .await
            .unwrap_err()
            .to_string()
            .contains("selection changed")
    );
    set(EngineId::concord(), 9)?;
    assert!(
        reader
            .confirm_selection()
            .await
            .unwrap_err()
            .to_string()
            .contains("selection changed")
    );
    runtime
        .profile_read_catalog()
        .await?
        .confirm_selection()
        .await?;
    Ok(())
}
