//! test-intent: behavior
//! Exercise the actual CLI, including the selection persisted across invocations.
//! No desktop, system proxy, subscription, external controller or user home.
use infiltrator_composition::concord::binary::ConcordBinary;
use serde_json::Value;
use std::env;
use std::fs;
use std::process::Command;

#[test]
#[ignore = "set CONCORD_TEST_BINARY to the pinned standalone executable"]
fn native_import_persists_a_checked_profile_without_reusing_mihomo() -> anyhow::Result<()> {
    let fixture = env::var_os("CONCORD_TEST_BINARY").expect("missing CONCORD_TEST_BINARY");
    let home = tempfile::tempdir()?;
    let path = home.path();
    let asset = ConcordBinary::new(path.to_owned()).path()?;
    fs::create_dir_all(asset.parent().unwrap())?;
    fs::copy(fixture, &asset)?;
    let call = |args: &[&str], success: bool| {
        let output = Command::new(env!("CARGO_BIN_EXE_infiltrator"))
            .args(args)
            .current_dir(path)
            .env("MIHOMO_HOME", path)
            .env_remove("INFILTRATOR_CONFIGS_DIR")
            .output()
            .unwrap();
        assert_eq!(
            output.status.success(),
            success,
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    let profile = "# keep\nmode: rule\nrules: [\"MATCH,DIRECT\"]\n";
    fs::write(path.join("office.yaml"), profile)?;
    let import = ["profile", "concord", "office", "--import", "office.yaml"];
    call(&import, true);
    let current = call(&["profile", "current"], true);
    assert!(current.contains("current engine: concord"));
    assert!(current.contains("current profile: office"));
    assert_eq!(
        call(&["profile", "show"], true).trim_end(),
        profile.trim_end()
    );
    let list = call(&["profile", "list", "--json"], true);
    let profiles: Value = serde_json::from_str(&list)?;
    assert_eq!(profiles[0]["name"], "office");
    assert_eq!(profiles[0]["active"], true);
    fs::write(path.join("office.yaml"), "mode: direct\n")?;
    call(&import, false);
    assert_eq!(
        call(&["profile", "show"], true).trim_end(),
        profile.trim_end()
    );
    call(&["service", "start"], false);
    call(&["outbound", "list"], false);
    fs::write(path.join("bad.yaml"), "mode: [\n")?;
    call(
        &["profile", "concord", "bad", "--import", "bad.yaml"],
        false,
    );
    assert_eq!(call(&["profile", "current"], true), current);
    assert_eq!(call(&["profile", "list", "--json"], true), list);
    Ok(())
}
