//! test-intent: behavior
//! Run the real, filtered CLI diagnostic against a disposable home. Only
//! filesystem metadata is observed: no proxy process, socket, or native -t.
#![cfg(unix)]

use infiltrator_composition::concord::binary::ConcordBinary;
use infiltrator_contract::doctor::{DoctorReport, DoctorStatus};
use lurker_core_contract::active_profile_reference::{
    ActiveProfileReference, ActiveProfileReferenceRevision, ActiveProfileReferenceState,
};
use lurker_core_contract::identity::EngineId;
use lurker_core_contract::profile_document_identity::ProfileId;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const PROFILE: &str = "office";
const CHECK: &str = "version.binary_available";

fn select_fixture(home: &Path, engine: &EngineId, revision: u64) -> anyhow::Result<()> {
    let configs = home.join("configs");
    let dir = configs.join("engines").join(engine.as_str());
    fs::create_dir_all(&dir)?;
    fs::write(dir.join(format!("{PROFILE}.yaml")), "mode: rule\n")?;
    // Model an already-persisted choice. CLI import would require the pinned
    // Concord asset that this fixture is explicitly testing as missing.
    let selection = ActiveProfileReferenceState::Selected(ActiveProfileReference::new(
        engine.clone(),
        ProfileId::new(PROFILE)?,
        ActiveProfileReferenceRevision::new(revision),
    ));
    fs::write(
        configs.join("active-profile-reference.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema_version": 1,
            "selection": selection,
            "legacy_migration": {"state": "explicit_selection"},
        }))?,
    )?;
    Ok(())
}

fn cli(home: &Path, args: &[&str]) -> io::Result<Output> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_infiltrator"));
    command
        .args(args)
        .current_dir(home)
        .stdin(Stdio::null())
        .env_clear();
    for key in [
        "MIHOMO_HOME",
        "HOME",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "XDG_CACHE_HOME",
        "XDG_RUNTIME_DIR",
    ] {
        command.env(key, home);
    }
    command.output()
}

#[test]
fn version_diagnostic_follows_the_selected_engine() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let home = temp.path().canonicalize()?;
    let mihomo_dir = home.join("engines/mihomo");
    let stub = mihomo_dir.join("versions/v1.0/mihomo");
    fs::create_dir_all(stub.parent().unwrap())?;
    fs::write(&stub, b"inert fixture; not an actual executable format\n")?;
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o755))?;
    fs::write(
        mihomo_dir.join("config.toml"),
        "[default]\nversion = \"v1.0\"\n",
    )?;
    if let Ok(missing) = ConcordBinary::new(home.clone()).path() {
        assert!(!missing.exists());
    }

    let reference = home.join("configs/active-profile-reference.json");
    for (engine, revision, expected, exit) in [
        (EngineId::mihomo(), 1, DoctorStatus::Pass, 0),
        (EngineId::concord(), 2, DoctorStatus::Fail, 1),
    ] {
        select_fixture(&home, &engine, revision)?;
        let current = cli(&home, &["profile", "current"])?;
        assert!(current.status.success(), "profile current: {current:?}");
        let stdout = String::from_utf8(current.stdout)?;
        assert!(stdout.contains(&format!("current engine: {}", engine.as_str())));
        assert!(stdout.contains(&format!("current profile: {PROFILE}")));

        let before = fs::read(&reference)?;
        let result = cli(&home, &["doctor", "run", "--only", CHECK, "--json"])?;
        let report: DoctorReport = serde_json::from_slice(&result.stdout)
            .unwrap_or_else(|error| panic!("expected filtered doctor JSON: {error}; {result:?}"));
        assert_eq!(report.checks.len(), 1);
        let check = &report.checks[0];
        assert_eq!(check.id, CHECK);
        assert_eq!(fs::read(&reference)?, before);
        assert_eq!(
            (check.status, result.status.code()),
            (expected, Some(exit)),
            "selected engine {}: {check:?}",
            engine.as_str()
        );
        if engine == EngineId::concord() {
            let diagnostic = format!("{} {:?} {:?}", check.summary, check.detail, check.hint);
            assert!(diagnostic.contains("Concord"), "{diagnostic}");
        }
    }
    Ok(())
}

#[path = "doctor_active_engine/selection_boundary.rs"]
mod selection_boundary;
