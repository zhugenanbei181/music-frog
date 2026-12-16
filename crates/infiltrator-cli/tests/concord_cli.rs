//! test-intent: behavior
//! Exercise the deployed CLI and the pinned Concord executable, including
//! selection readback across invocations. All profiles are local fixtures.
//! No desktop, service, system proxy, external controller, or user home.
use infiltrator_composition::concord::binary::ConcordBinary;
use lurker_core_contract::active_profile_reference::{
    ActiveProfileReference, ActiveProfileReferenceState,
};
use serde::Deserialize;
use serde_json::Value;
use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use tempfile::{NamedTempFile, TempDir};

const CONCORD_PROFILE: &str =
    "# keep\nallow-lan: false\nbind-address: 127.0.0.1\nmode: rule\nrules: [\"MATCH,DIRECT\"]\n";
const MIHOMO_PROFILE: &str = "# Mihomo only\nallow-lan: false\nbind-address: 127.0.0.1\nmode: direct\nrules: [\"MATCH,DIRECT\"]\n";
// Valid YAML with string keys; the native schema, not the YAML shape check,
// rejects a sequence where Concord expects a scalar mode.
const NATIVE_INVALID: &str = "mode: [rule]\nrules: [\"MATCH,DIRECT\"]\n";
const IMPORT_OFFICE: &[&str] = &["profile", "concord", "office", "--import", "office.yaml"];

struct CliHome {
    _temp: TempDir,
    root: PathBuf,
    configs: PathBuf,
    asset: PathBuf,
}

impl CliHome {
    fn new() -> anyhow::Result<Self> {
        let source = env::var_os("CONCORD_TEST_BINARY").expect("missing CONCORD_TEST_BINARY");
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let asset = ConcordBinary::new(root.clone()).path()?;
        fs::create_dir_all(asset.parent().unwrap())?;
        fs::copy(source, &asset)?;
        Ok(Self {
            _temp: temp,
            configs: root.join("configs"),
            root,
            asset,
        })
    }

    fn call(&self, args: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_infiltrator"));
        command
            .args(args)
            .current_dir(&self.root)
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
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
        ] {
            command.env(key, &self.root);
        }
        #[cfg(windows)]
        if let Some(system_root) = env::var_os("SystemRoot") {
            command.env("SystemRoot", system_root);
        }
        command.output().expect("run the real CLI")
    }

    fn succeeds(&self, args: &[&str]) -> String {
        let output = self.call(args);
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    fn refuses(&self, args: &[&str], reason: &str) {
        let output = self.call(args);
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success() && message.contains(reason),
            "{args:?} should report {reason:?}; status={}, stderr={message}",
            output.status
        );
        assert!(
            output.stdout.is_empty(),
            "{args:?} must not report success alongside a refusal"
        );
    }

    fn import_office(&self) -> anyhow::Result<()> {
        fs::write(self.root.join("office.yaml"), CONCORD_PROFILE)?;
        self.succeeds(IMPORT_OFFICE);
        Ok(())
    }

    fn profile_path(&self, engine: &str, name: &str) -> PathBuf {
        self.configs
            .join("engines")
            .join(engine)
            .join(format!("{name}.yaml"))
    }

    fn active_record_bytes(&self) -> anyhow::Result<Vec<u8>> {
        Ok(fs::read(
            self.configs.join("active-profile-reference.json"),
        )?)
    }

    fn selected_profile(&self) -> anyhow::Result<ActiveProfileReference> {
        #[derive(Deserialize)]
        struct Record {
            selection: ActiveProfileReferenceState,
        }
        let record: Record = serde_json::from_slice(&self.active_record_bytes()?)?;
        let ActiveProfileReferenceState::Selected(reference) = record.selection else {
            anyhow::bail!("CLI did not durably select a profile");
        };
        Ok(reference)
    }

    fn assert_active(&self, engine: &str, name: &str, expected: &str) -> anyhow::Result<()> {
        let output = self.succeeds(&["profile", "current"]);
        let engine_line = format!("current engine: {engine}");
        let profile_line = format!("current profile: {name}");
        assert!(output.lines().any(|line| line == engine_line), "{output}");
        assert!(output.lines().any(|line| line == profile_line), "{output}");
        assert_eq!(
            self.succeeds(&["profile", "show"]).trim_end(),
            expected.trim_end()
        );
        assert_eq!(
            fs::read(self.profile_path(engine, name))?,
            expected.as_bytes(),
            "persisted profile bytes must not be rewritten during validation"
        );
        let selected = self.selected_profile()?;
        assert_eq!(selected.engine_id.as_str(), engine);
        assert_eq!(selected.profile_id.as_str(), name);
        Ok(())
    }

    fn assert_no_native_temp_profiles(&self) -> anyhow::Result<()> {
        let runtime = self
            .configs
            .join("engines")
            .join("concord")
            .join(".runtime");
        assert!(
            fs::read_dir(runtime)?.next().is_none(),
            "native validation must remove its private configuration copy"
        );
        Ok(())
    }
}

#[test]
#[ignore = "set CONCORD_TEST_BINARY to the pinned standalone executable"]
fn native_import_persists_a_checked_profile_without_reusing_mihomo() -> anyhow::Result<()> {
    let cli = CliHome::new()?;
    cli.import_office()?;
    cli.assert_active("concord", "office", CONCORD_PROFILE)?;
    let record = cli.active_record_bytes()?;
    let list = cli.succeeds(&["profile", "list", "--json"]);
    let profiles: Value = serde_json::from_str(&list)?;
    assert_eq!(profiles[0]["name"], "office");
    assert_eq!(profiles[0]["active"], true);

    fs::write(cli.root.join("office.yaml"), "mode: direct\n")?;
    cli.refuses(IMPORT_OFFICE, "already exists; omit --import");
    cli.refuses(&["service", "start"], "not the standalone Mihomo service");
    cli.refuses(&["outbound", "list"], "not the standalone Mihomo service");
    fs::write(cli.root.join("bad.yaml"), "mode: [\n")?;
    cli.refuses(
        &["profile", "concord", "bad", "--import", "bad.yaml"],
        "invalid Concord YAML syntax",
    );
    assert_eq!(cli.active_record_bytes()?, record);
    assert_eq!(cli.succeeds(&["profile", "list", "--json"]), list);
    cli.assert_active("concord", "office", CONCORD_PROFILE)?;
    Ok(())
}

#[test]
#[ignore = "set CONCORD_TEST_BINARY to the pinned standalone executable"]
fn native_rejection_keeps_the_selected_profile_and_revision() -> anyhow::Result<()> {
    let cli = CliHome::new()?;
    cli.import_office()?;
    let before = cli.active_record_bytes()?;
    let original_list = cli.succeeds(&["profile", "list", "--json"]);
    let source = cli.root.join("native-invalid.yaml");
    let import = [
        "profile",
        "concord",
        "candidate",
        "--import",
        "native-invalid.yaml",
    ];
    fs::write(&source, NATIVE_INVALID)?;
    cli.refuses(&import, "Concord -t rejected the profile");
    assert_eq!(cli.active_record_bytes()?, before);
    assert_eq!(cli.succeeds(&["profile", "list", "--json"]), original_list);
    assert!(!cli.profile_path("concord", "candidate").exists());
    cli.assert_no_native_temp_profiles()?;

    // An out-of-band edit to an existing inactive file is checked again
    // when selecting it without --import.
    let damaged = cli.profile_path("concord", "damaged");
    fs::write(&damaged, NATIVE_INVALID)?;
    cli.refuses(
        &["profile", "concord", "damaged"],
        "Concord -t rejected the profile",
    );
    assert_eq!(cli.active_record_bytes()?, before);
    assert_eq!(fs::read(&damaged)?, NATIVE_INVALID.as_bytes());
    cli.assert_no_native_temp_profiles()?;
    cli.assert_active("concord", "office", CONCORD_PROFILE)?;

    let office = cli.selected_profile()?;
    fs::write(source, CONCORD_PROFILE)?;
    cli.succeeds(&import);
    cli.assert_active("concord", "candidate", CONCORD_PROFILE)?;
    assert_eq!(
        Some(cli.selected_profile()?.revision),
        office.revision.next()
    );
    assert_eq!(
        fs::read(cli.profile_path("concord", "office"))?,
        CONCORD_PROFILE.as_bytes()
    );
    Ok(())
}

#[test]
#[ignore = "set CONCORD_TEST_BINARY to the pinned standalone executable"]
fn tampered_binary_refuses_import_and_reselection_without_committing() -> anyhow::Result<()> {
    let cli = CliHome::new()?;
    cli.import_office()?;
    let before = cli.active_record_bytes()?;
    // Replace only the fixture's copy. Don't truncate the executable inode
    // that the previous native preflight used: some systems briefly keep it busy.
    let mut tampered = NamedTempFile::new_in(cli.asset.parent().unwrap())?;
    tampered.write_all(b"invalid standalone asset")?;
    tampered
        .as_file()
        .set_permissions(fs::metadata(&cli.asset)?.permissions())?;
    drop(tampered.persist(&cli.asset)?);
    cli.refuses(
        &["profile", "concord", "new", "--import", "office.yaml"],
        "Concord binary SHA-256 mismatch",
    );
    cli.refuses(
        &["profile", "concord", "office"],
        "Concord binary SHA-256 mismatch",
    );
    assert_eq!(cli.active_record_bytes()?, before);
    assert!(!cli.profile_path("concord", "new").exists());
    cli.assert_no_native_temp_profiles()?;
    cli.assert_active("concord", "office", CONCORD_PROFILE)?;
    Ok(())
}

#[test]
#[ignore = "set CONCORD_TEST_BINARY to the pinned standalone executable"]
fn equal_profile_names_are_isolated_across_engine_switches() -> anyhow::Result<()> {
    let mut cli = CliHome::new()?;
    cli.succeeds(&["profile", "configs-dir", "set", "custom-catalog"]);
    cli.configs = cli.root.join("custom-catalog");
    assert_eq!(
        cli.succeeds(&["profile", "path"]).trim_end(),
        cli.configs.display().to_string(),
    );
    let legacy = cli.profile_path("mihomo", "office");
    fs::create_dir_all(legacy.parent().unwrap())?;
    fs::write(&legacy, MIHOMO_PROFILE)?;
    cli.succeeds(&["profile", "use", "office"]);
    cli.assert_active("mihomo", "office", MIHOMO_PROFILE)?;
    let mihomo = cli.selected_profile()?;

    cli.import_office()?;
    cli.assert_active("concord", "office", CONCORD_PROFILE)?;
    let concord = cli.selected_profile()?;
    assert_eq!(Some(concord.revision), mihomo.revision.next());
    assert_eq!(fs::read(&legacy)?, MIHOMO_PROFILE.as_bytes());
    let record = cli.active_record_bytes()?;
    cli.succeeds(&["profile", "concord", "office"]);
    assert_eq!(
        cli.active_record_bytes()?,
        record,
        "reselecting the same checked profile is idempotent"
    );

    cli.succeeds(&["profile", "use", "office"]);
    cli.assert_active("mihomo", "office", MIHOMO_PROFILE)?;
    let restored = cli.selected_profile()?;
    assert_eq!(Some(restored.revision), concord.revision.next());
    assert_eq!(
        fs::read(cli.profile_path("concord", "office"))?,
        CONCORD_PROFILE.as_bytes(),
    );
    cli.succeeds(&["profile", "concord", "office"]);
    cli.assert_active("concord", "office", CONCORD_PROFILE)?;
    assert_eq!(
        Some(cli.selected_profile()?.revision),
        restored.revision.next()
    );
    Ok(())
}
