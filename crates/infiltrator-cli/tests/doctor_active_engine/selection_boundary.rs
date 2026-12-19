//! test-intent: behavior
//! Only a 0644 inert Mihomo file is staged. No probe may execute any fixture.
use super::{CHECK, cli};
use infiltrator_contract::doctor::{DoctorCheckResult, DoctorReport, DoctorStatus};
use lurker_core_contract::active_profile_reference::{
    ActiveProfileReference, ActiveProfileReferenceRevision, ActiveProfileReferenceState,
};
use lurker_core_contract::identity::EngineId;
use lurker_core_contract::profile_document_identity::ProfileId;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const INERT: &[u8] = b"non-executable synthetic data only\n";

fn home() -> anyhow::Result<tempfile::TempDir> {
    let home = tempfile::tempdir()?;
    let root = home.path().join("engines/mihomo");
    let asset = root.join("versions/v1.0/mihomo");
    fs::create_dir_all(asset.parent().unwrap())?;
    fs::create_dir_all(home.path().join("configs"))?;
    fs::write(&asset, INERT)?;
    fs::set_permissions(&asset, fs::Permissions::from_mode(0o644))?;
    fs::write(root.join("config.toml"), "[default]\nversion = \"v1.0\"\n")?;
    Ok(home)
}

fn reference(home: &Path) -> PathBuf {
    home.join("configs/active-profile-reference.json")
}

fn select(home: &Path, engine: Option<&str>) -> anyhow::Result<()> {
    let revision = ActiveProfileReferenceRevision::new(7);
    let selection = match engine {
        Some(id) => ActiveProfileReferenceState::Selected(ActiveProfileReference::new(
            EngineId::new(id)?,
            ProfileId::new("office")?,
            revision,
        )),
        None => ActiveProfileReferenceState::Unselected { revision },
    };
    fs::write(
        reference(home),
        serde_json::to_vec(&serde_json::json!({
            "schema_version":1,"selection":selection,"legacy_migration":{"state":"explicit_selection"}
        }))?,
    )?;
    Ok(())
}

fn check(home: &Path, exit: i32) -> anyhow::Result<DoctorCheckResult> {
    let before = match fs::read(reference(home)) {
        Ok(data) => Some(data),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let result = cli(home, &["doctor", "run", "--only", CHECK, "--json"])?;
    let report: DoctorReport = serde_json::from_slice(&result.stdout)?;
    assert_eq!(result.status.code(), Some(exit), "{report:?}");
    assert_eq!(report.checks.len(), 1);
    let check = report.checks.into_iter().next().unwrap();
    assert_eq!(check.id, CHECK);
    assert_eq!(check.category, "version");
    match before {
        Some(data) => assert_eq!(fs::read(reference(home))?, data),
        None => assert!(!reference(home).try_exists()?),
    }
    let asset = home.join("engines/mihomo/versions/v1.0/mihomo");
    assert_eq!(fs::read(&asset)?, INERT);
    assert_eq!(fs::metadata(&asset)?.permissions().mode() & 0o777, 0o644);
    Ok(check)
}

fn unverified(engine: &str) -> anyhow::Result<()> {
    let dir = home()?;
    select(dir.path(), Some(engine))?;
    let check = check(dir.path(), 0)?;
    assert_eq!(check.status, DoctorStatus::Skip, "{check:?}");
    assert!(check.summary.contains(engine), "{check:?}");
    assert!(check.summary.contains("read-only"), "{check:?}");
    assert!(check.detail.is_none() && check.hint.is_none(), "{check:?}");
    assert!(!check.summary.contains("mihomo"), "{check:?}");
    Ok(())
}

#[test]
fn unknown_selected_engine_has_no_mihomo_repair_advice() -> anyhow::Result<()> {
    unverified("paper-engine")
}

#[test]
fn selected_sing_box_without_a_read_only_probe_is_explicitly_unverified() -> anyhow::Result<()> {
    unverified("sing-box")
}

#[test]
fn unreadable_selection_fails_without_examining_or_recommending_another_engine()
-> anyhow::Result<()> {
    let dir = home()?;
    // Malformed syntax and structurally well-formed but unknown schema must
    // both fail closed; no raw record text belongs in the user diagnostic.
    for record in [
        "not-json-paper-private-marker",
        r#"{"schema_version":55,"selection":{"state":"unselected","reference":{"revision":7}},"legacy_migration":{"state":"explicit_selection"}}"#,
    ] {
        fs::write(reference(dir.path()), record)?;
        let check = check(dir.path(), 1)?;
        assert_eq!(check.status, DoctorStatus::Fail, "{check:?}");
        assert!(
            check.summary.contains("active profile selection"),
            "{check:?}"
        );
        assert!(check.hint.is_none() && check.detail.is_none(), "{check:?}");
        assert!(!check.summary.contains("paper-private-marker"), "{check:?}");
        assert!(!check.summary.contains("mihomo"), "{check:?}");
    }
    Ok(())
}

#[test]
fn absent_or_explicitly_unselected_keeps_the_mihomo_default_check() -> anyhow::Result<()> {
    let dir = home()?;
    for state in [false, true] {
        if state {
            select(dir.path(), None)?;
        }
        let check = check(dir.path(), 1)?;
        assert_eq!(check.status, DoctorStatus::Fail);
        assert!(
            check.summary.contains("engines/mihomo/") && check.summary.contains("not executable"),
            "{check:?}"
        );
    }
    Ok(())
}

#[test]
fn explain_describes_selected_vs_default_without_reading_an_invalid_record() -> anyhow::Result<()> {
    let dir = home()?;
    let bad = "not-json-paper-private-marker";
    fs::write(reference(dir.path()), bad)?;
    let output = cli(dir.path(), &["doctor", "explain", CHECK])?;
    assert_eq!(output.status.code(), Some(0));
    let explanation = String::from_utf8(output.stdout)?;
    assert!(explanation.contains("selected engine"), "{explanation}");
    assert!(
        explanation.contains("Mihomo") && explanation.contains("read-only"),
        "{explanation}"
    );
    assert!(!explanation.contains(bad));
    assert_eq!(fs::read(reference(dir.path()))?, bad.as_bytes());
    Ok(())
}
