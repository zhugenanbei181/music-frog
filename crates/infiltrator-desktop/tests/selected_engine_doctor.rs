//! test-intent: behavior
//! The actual shared desktop storage port (no UI). When MUSICFROG_TEST_CLI is
//! explicitly set, the production CLI must give the same check on the same
//! files. No kernel is started; all assets in this fixture have mode 0644.
#![cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]

use infiltrator_composition::concord::binary::ConcordBinary;
use infiltrator_contract::doctor::{DoctorCheckResult, DoctorReport, DoctorStatus};
use infiltrator_desktop::storage;
use infiltrator_platform::credentials::{
    clear_credential_store_override, set_credential_store_override,
};
use infiltrator_platform::paths::{clear_home_dir_override, set_home_dir_override};
use infiltrator_ports::doctor::DoctorPort;
use infiltrator_test_support::memory_credential_store::MemoryCredentialStore;
use lurker_core_contract::active_profile_reference::{
    ActiveProfileReference, ActiveProfileReferenceRevision, ActiveProfileReferenceState,
};
use lurker_core_contract::identity::EngineId;
use lurker_core_contract::profile_document_identity::ProfileId;
use std::os::unix::fs::PermissionsExt;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
};

const CHECK: &str = "version.binary_available";
const INERT: &[u8] = b"non-executable fixture; not a proxy executable\n";

#[derive(Clone, Copy, Debug)]
enum Case {
    Absent,
    Unselected,
    Mihomo,
    ConcordMissing,
    ConcordWrongDigest,
    SingBox,
    Unknown,
    Broken,
}

impl Case {
    fn reference(self) -> anyhow::Result<Option<Vec<u8>>> {
        let revision = ActiveProfileReferenceRevision::new(7);
        let engine = match self {
            Self::Absent => return Ok(None),
            Self::Broken => return Ok(Some(b"not-json-private-marker".to_vec())),
            Self::Unselected => None,
            Self::Mihomo => Some(EngineId::mihomo()),
            Self::ConcordMissing | Self::ConcordWrongDigest => Some(EngineId::concord()),
            Self::SingBox => Some(EngineId::sing_box()),
            Self::Unknown => Some(EngineId::new("paper-engine")?),
        };
        let selection = match engine {
            Some(engine) => ActiveProfileReferenceState::Selected(ActiveProfileReference::new(
                engine,
                ProfileId::new("office")?,
                revision,
            )),
            None => ActiveProfileReferenceState::Unselected { revision },
        };
        Ok(Some(serde_json::to_vec(
            &serde_json::json!({"schema_version":1, "selection":selection,"legacy_migration":{"state":"explicit_selection"}}),
        )?))
    }
    fn matches(self, result: &DoctorCheckResult) -> bool {
        if result.id != CHECK || result.category != "version" {
            return false;
        }
        match self {
            Self::Absent | Self::Unselected | Self::Mihomo => {
                result.status == DoctorStatus::Fail
                    && result.summary.contains("engines/mihomo/")
                    && result.summary.contains("not executable")
            }
            Self::ConcordMissing | Self::ConcordWrongDigest => {
                result.status == DoctorStatus::Fail
                    && result.summary.contains("Concord")
                    && result.hint.as_ref().is_some_and(|hint| match self {
                        Self::ConcordMissing => hint.contains("engines/concord/"),
                        _ => hint.contains("Concord binary SHA-256 mismatch"),
                    })
            }
            Self::SingBox | Self::Unknown => {
                result.status == DoctorStatus::Skip
                    && result.summary.contains(match self {
                        Self::SingBox => "sing-box",
                        _ => "paper-engine",
                    })
                    && result.hint.is_none()
            }
            Self::Broken => {
                result.status == DoctorStatus::Fail
                    && result.summary.contains("active profile selection")
                    && !result.summary.contains("private-marker")
                    && result.hint.is_none()
            }
        }
    }
}

struct Overrides;
impl Drop for Overrides {
    fn drop(&mut self) {
        clear_credential_store_override();
        clear_home_dir_override();
    }
}

fn cli_check(exe: &Path, home: &Path) -> anyhow::Result<DoctorCheckResult> {
    let mut cmd = Command::new(exe);
    cmd.args(["doctor", "run", "--only", CHECK, "--json"])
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
        cmd.env(key, home);
    }
    let output = cmd.output()?;
    let report: DoctorReport = serde_json::from_slice(&output.stdout)?;
    assert_eq!(output.status.code(), Some(i32::from(report.has_failures())));
    assert_eq!(report.checks.len(), 1);
    Ok(report.checks.into_iter().next().unwrap())
}

fn inert(path: &Path) -> anyhow::Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(path, INERT)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o644))?;
    Ok(())
}

#[tokio::test(flavor = "current_thread")]
async fn shared_desktop_doctor_reads_the_same_selected_asset() -> anyhow::Result<()> {
    // This integration target has one test and owns its process-wide overrides.
    assert!(
        env::var_os("INFILTRATOR_CONFIGS_DIR").is_none(),
        "unset external configs override for this fixture"
    );
    let home = tempfile::tempdir()?;
    let home = home.path();
    assert!(set_home_dir_override(home.to_owned()));
    let _overrides = Overrides;
    assert!(set_credential_store_override(Arc::new(
        MemoryCredentialStore::new()
    )));
    let reference = home.join("configs/active-profile-reference.json");
    fs::create_dir_all(reference.parent().unwrap())?;
    let mihomo = home.join("engines/mihomo/versions/v1.0/mihomo");
    inert(&mihomo)?;
    fs::write(
        home.join("engines/mihomo/config.toml"),
        "[default]\nversion = \"v1.0\"\n",
    )?;
    let concord = ConcordBinary::new(home.to_owned()).path()?;
    assert!(!concord.try_exists()?);
    let cli = env::var_os("MUSICFROG_TEST_CLI").map(PathBuf::from);
    if let Some(exe) = &cli {
        assert!(
            exe.is_absolute() && exe.file_name().is_some_and(|n| n == "infiltrator"),
            "expected an explicit absolute path to the paired CLI"
        );
    }
    let doctor = storage::doctor()?;
    let mut disagreements = Vec::new();
    for case in [
        Case::Absent,
        Case::Unselected,
        Case::Mihomo,
        Case::ConcordMissing,
        Case::ConcordWrongDigest,
        Case::SingBox,
        Case::Unknown,
        Case::Broken,
    ] {
        let data = case.reference()?;
        if let Some(bytes) = &data {
            fs::write(&reference, bytes)?;
        }
        if matches!(case, Case::ConcordWrongDigest) {
            inert(&concord)?;
        }
        let report = doctor.run(Some(CHECK.into())).await?;
        assert_eq!(report.checks.len(), 1);
        let observed = &report.checks[0];
        let paired = cli.as_deref().map(|exe| cli_check(exe, home)).transpose()?;
        if !case.matches(observed)
            || paired
                .as_ref()
                .is_some_and(|other| other != observed || !case.matches(other))
        {
            disagreements.push(format!(
                "{case:?}: desktop={observed:?}, paired_cli={paired:?}"
            ));
        }
        match data {
            Some(bytes) => assert_eq!(fs::read(&reference)?, bytes),
            None => assert!(!reference.try_exists()?),
        }
        assert_eq!(fs::read(&mihomo)?, INERT);
        assert_eq!(fs::metadata(&mihomo)?.permissions().mode() & 0o777, 0o644);
        if concord.try_exists()? {
            assert_eq!(fs::read(&concord)?, INERT);
            assert_eq!(fs::metadata(&concord)?.permissions().mode() & 0o777, 0o644);
        }
    }
    assert!(
        disagreements.is_empty(),
        "unmatched selected-engine diagnostic cases:\n{}",
        disagreements.join("\n")
    );
    Ok(())
}
