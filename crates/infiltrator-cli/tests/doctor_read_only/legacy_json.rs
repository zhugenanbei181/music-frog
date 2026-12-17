//! test-intent: behavior
use super::{INVALID_TOML, SETTINGS, doctor};
use infiltrator_composition::concord::binary::ConcordBinary;
use infiltrator_contract::doctor::{DoctorReport, DoctorStatus};
use lurker_core_contract::active_profile_reference::{
    ActiveProfileReference, ActiveProfileReferenceRevision, ActiveProfileReferenceState,
};
use lurker_core_contract::identity::EngineId;
use lurker_core_contract::profile_document_identity::ProfileId;
use std::fs;
use std::path::Path;

fn check(home: &Path, id: &str, code: i32) -> anyhow::Result<DoctorReport> {
    let output = doctor(home, &["run", "--only", id, "--json"])?;
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    let report: DoctorReport = serde_json::from_slice(&output.stdout)?;
    assert_eq!(report.checks.len(), 1);
    assert_eq!(report.checks[0].id, id);
    Ok(report)
}

#[test]
fn legacy_json_keeps_the_custom_root_and_selected_concord_without_migration() -> anyhow::Result<()>
{
    let home = tempfile::tempdir()?;
    let root = home.path().canonicalize()?;
    let catalog = root.join("custom-root");
    let documents = catalog.join("engines/concord");
    fs::create_dir_all(&documents)?;
    fs::write(documents.join("office.yaml"), "mode: rule\n")?;
    let selection = ActiveProfileReferenceState::Selected(ActiveProfileReference::new(
        EngineId::concord(),
        ProfileId::new("office")?,
        ActiveProfileReferenceRevision::new(7),
    ));
    let record = serde_json::to_vec(&serde_json::json!({
        "schema_version": 1, "selection": selection,
        "legacy_migration": {"state": "explicit_selection"}
    }))?;
    let active = catalog.join("active-profile-reference.json");
    fs::write(&active, &record)?;
    let original = b"{\"configs_dir\":\"custom-root\"}\n";
    let legacy = root.join("settings.json");
    fs::write(&legacy, original)?;
    let inert_asset = ConcordBinary::new(root.clone()).path().ok();
    if let Some(path) = &inert_asset {
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, b"synthetic checksum mismatch; never execute")?;
    }
    let parsed = check(&root, SETTINGS, 0)?;
    assert_eq!(parsed.checks[0].status, DoctorStatus::Pass);
    assert_eq!(parsed.checks[0].detail.as_deref(), legacy.to_str());
    let binary = check(&root, "version.binary_available", 1)?;
    let item = &binary.checks[0];
    assert_eq!(item.status, DoctorStatus::Fail);
    assert!(item.summary.contains("Concord"), "{item:?}");
    if inert_asset.is_some() {
        assert!(
            item.hint
                .as_deref()
                .is_some_and(|hint| hint.contains("SHA-256 mismatch")),
            "{item:?}"
        );
    }
    assert_eq!(fs::read(&legacy)?.as_slice(), original);
    assert_eq!(fs::read(&active)?, record);
    assert!(!root.join("settings.toml").exists());
    assert!(!root.join("configs").exists());
    Ok(())
}

#[test]
fn malformed_legacy_json_has_a_failing_report_without_migration() -> anyhow::Result<()> {
    let home = tempfile::tempdir()?;
    let legacy = home.path().join("settings.json");
    let invalid = b"{\"configs_dir\":\n";
    fs::write(&legacy, invalid)?;
    let result = check(home.path(), SETTINGS, 1)?;
    assert_eq!(result.checks[0].status, DoctorStatus::Fail);
    assert!(result.checks[0].summary.contains("settings.json"));
    assert_eq!(fs::read(&legacy)?.as_slice(), invalid);
    assert_eq!(fs::read_dir(home.path())?.count(), 1);
    Ok(())
}

#[test]
fn present_toml_has_priority_even_if_it_is_broken() -> anyhow::Result<()> {
    for (toml, json, status, code) in [
        (INVALID_TOML, b"{}".as_slice(), DoctorStatus::Fail, 1),
        (
            b"# valid\n".as_slice(),
            b"{".as_slice(),
            DoctorStatus::Pass,
            0,
        ),
    ] {
        let home = tempfile::tempdir()?;
        let current = home.path().join("settings.toml");
        let legacy = home.path().join("settings.json");
        fs::write(&current, toml)?;
        fs::write(&legacy, json)?;
        let result = check(home.path(), SETTINGS, code)?;
        assert_eq!(result.checks[0].status, status);
        assert_eq!(fs::read(current)?, toml);
        assert_eq!(fs::read(legacy)?, json);
        assert_eq!(fs::read_dir(home.path())?.count(), 2);
    }
    Ok(())
}
