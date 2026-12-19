//! test-intent: behavior
//! Exercise the deployed CLI, not just DoctorEnv. Diagnostics must observe an
//! uninitialized or damaged installation without performing setup or repair.
#[path = "doctor_read_only/legacy_json.rs"]
mod legacy_json;

use infiltrator_contract::doctor::{DoctorCheckMeta, DoctorFixReport, DoctorReport, DoctorStatus};
use std::env;
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const SETTINGS: &str = "config.settings_parse";
const CONFIGS: &str = "config.configs_dir";
const INVALID_TOML: &[u8] = b"language = [unclosed\n";

fn doctor(home: &Path, args: &[&str]) -> io::Result<Output> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_infiltrator"));
    command
        .arg("doctor")
        .args(args)
        .current_dir(home)
        .stdin(Stdio::null())
        .env_clear();
    for name in [
        "MIHOMO_HOME",
        "HOME",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "XDG_CACHE_HOME",
        "XDG_RUNTIME_DIR",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
    ] {
        command.env(name, home);
    }
    #[cfg(windows)]
    if let Some(root) = env::var_os("SystemRoot") {
        command.env("SystemRoot", root);
    }
    command.output()
}

#[test]
fn observing_a_fresh_home_does_not_initialize_it() -> anyhow::Result<()> {
    let home = tempfile::tempdir()?;
    let result = doctor(home.path(), &["run", "--only", CONFIGS, "--json"])?;
    assert_eq!(result.status.code(), Some(0), "{result:?}");
    let report: DoctorReport = serde_json::from_slice(&result.stdout)?;
    assert_eq!(report.checks.len(), 1);
    assert_eq!(report.checks[0].id, CONFIGS);
    assert_eq!(report.checks[0].status, DoctorStatus::Warn);
    assert!(fs::read_dir(home.path())?.next().is_none());
    Ok(())
}

#[test]
fn broken_settings_are_a_reported_check_not_a_boot_failure() -> anyhow::Result<()> {
    let home = tempfile::tempdir()?;
    let settings = home.path().join("settings.toml");
    fs::write(&settings, INVALID_TOML)?;
    let result = doctor(home.path(), &["run", "--only", SETTINGS, "--json"])?;
    assert_eq!(result.status.code(), Some(1), "{result:?}");
    let report: DoctorReport = serde_json::from_slice(&result.stdout)?;
    assert_eq!(report.checks.len(), 1);
    assert_eq!(report.checks[0].id, SETTINGS);
    assert_eq!(report.checks[0].status, DoctorStatus::Fail);
    assert_eq!(fs::read(&settings)?, INVALID_TOML);
    assert_eq!(fs::read_dir(home.path())?.count(), 1);
    Ok(())
}

#[test]
fn parsing_a_legacy_settings_document_does_not_rewrite_it() -> anyhow::Result<()> {
    let home = tempfile::tempdir()?;
    let settings = home.path().join("settings.toml");
    let legacy = b"# fixture: pre-version settings without credentials\n";
    fs::write(&settings, legacy)?;
    let result = doctor(home.path(), &["run", "--only", SETTINGS, "--json"])?;
    assert_eq!(result.status.code(), Some(0), "{result:?}");
    let report: DoctorReport = serde_json::from_slice(&result.stdout)?;
    assert_eq!(report.checks.len(), 1);
    assert_eq!(report.checks[0].id, SETTINGS);
    assert_eq!(report.checks[0].status, DoctorStatus::Pass);
    assert_eq!(fs::read(&settings)?.as_slice(), legacy);
    assert_eq!(fs::read_dir(home.path())?.count(), 1);
    Ok(())
}

#[test]
fn catalog_remains_accessible_with_broken_settings() -> anyhow::Result<()> {
    let home = tempfile::tempdir()?;
    let settings = home.path().join("settings.toml");
    fs::write(&settings, INVALID_TOML)?;
    let list = doctor(home.path(), &["list", "--json"])?;
    assert_eq!(list.status.code(), Some(0), "{list:?}");
    let catalog: Vec<DoctorCheckMeta> = serde_json::from_slice(&list.stdout)?;
    assert!(catalog.iter().any(|item| item.id == SETTINGS));
    let explain = doctor(home.path(), &["explain", SETTINGS])?;
    assert_eq!(explain.status.code(), Some(0), "{explain:?}");
    assert!(String::from_utf8(explain.stdout)?.contains(&format!("id: {SETTINGS}")));
    assert_eq!(fs::read(&settings)?, INVALID_TOML);
    assert_eq!(fs::read_dir(home.path())?.count(), 1);
    Ok(())
}

#[test]
fn explicit_directory_repair_still_changes_the_fixture() -> anyhow::Result<()> {
    let home = tempfile::tempdir()?;
    let repair = doctor(home.path(), &["fix", "--only", CONFIGS, "--json"])?;
    assert_eq!(repair.status.code(), Some(0), "{repair:?}");
    let report: DoctorFixReport = serde_json::from_slice(&repair.stdout)?;
    assert!(report.actions.iter().any(|action| action.id == CONFIGS));
    assert!(home.path().join("configs/engines/mihomo").is_dir());
    Ok(())
}
