use super::{apply_configs_dir_override, profile_json, profile_row};
use crate::context::Runtime;
use crate::test_support::EnvGuard;
use infiltrator_domain::profiles::ProfileInfo;
use infiltrator_platform::paths::{clear_home_dir_override, set_home_dir_override};
use tokio::fs;

fn sample_profile(name: &str, active: bool) -> ProfileInfo {
    ProfileInfo {
        name: name.to_string(),
        active,
        path: format!("/x/configs/{name}.yaml"),
        ..ProfileInfo::default()
    }
}

#[test]
fn profile_rows_mark_active_profile() {
    let rows = [
        profile_row(&sample_profile("default", true)),
        profile_row(&sample_profile("work", false)),
    ];
    assert_eq!(rows[0][0], "default");
    assert_eq!(rows[0][1], "*");
    assert_eq!(rows[1][1], "");
    assert!(rows[1][2].ends_with("work.yaml"));
}

#[test]
fn profile_json_carries_name_active_and_path() {
    let value = profile_json(&sample_profile("default", true));
    assert_eq!(value["name"], "default");
    assert_eq!(value["active"], true);
    assert!(value["path"].as_str().unwrap().ends_with("default.yaml"));
}

/// The settings-backed configs-dir override must survive a save/reload round
/// trip and redirect the resolved configs directory. Runs under TEST_LOCK
/// with the home override because `ConfigManager::with_configs_dir` resolves
/// the settings-file location through `get_home_dir`.
#[tokio::test]
async fn configs_dir_override_round_trips_through_settings() {
    // EnvGuard already holds TEST_LOCK, serializing both the env var and the
    // home-dir override below.
    let _env = EnvGuard::acquire().await;
    let temp = tempfile::tempdir().unwrap();
    set_home_dir_override(temp.path().to_path_buf());

    let result = async {
        apply_configs_dir_override(temp.path(), Some("cloud/profiles".to_string())).await?;
        let runtime = Runtime::with_home(temp.path().to_path_buf()).await?;
        assert_eq!(
            runtime.settings.configs_dir.as_deref(),
            Some("cloud/profiles")
        );
        assert_eq!(runtime.configs_dir()?, temp.path().join("cloud/profiles"));

        apply_configs_dir_override(temp.path(), None).await?;
        let runtime = Runtime::with_home(temp.path().to_path_buf()).await?;
        assert!(runtime.settings.configs_dir.is_none());
        assert_eq!(runtime.configs_dir()?, temp.path().join("configs"));
        anyhow::Ok(())
    }
    .await;
    clear_home_dir_override();
    result.unwrap();
}

/// After a default config is created under the redirected configs directory,
/// `list_profiles` sees exactly that profile through the same manager.
#[tokio::test]
async fn profile_listing_follows_the_configs_dir_override() {
    let _env = EnvGuard::acquire().await;
    let temp = tempfile::tempdir().unwrap();
    set_home_dir_override(temp.path().to_path_buf());

    let result = async {
        apply_configs_dir_override(temp.path(), Some("cloud".to_string())).await?;
        let runtime = Runtime::with_home(temp.path().to_path_buf()).await?;
        let manager = runtime.config_manager()?;
        manager.migrate_legacy_mihomo_selection().await?;
        assert!(manager.config_dir().join("default.yaml").exists());

        let profiles = manager.list_profiles().await?;
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].name, "default");
        assert!(profiles[0].active);
        anyhow::Ok(())
    }
    .await;
    clear_home_dir_override();
    result.unwrap();
}

#[tokio::test]
async fn concord_with_no_pinned_binary_leaves_active_reference_and_profiles_untouched() {
    let _env = EnvGuard::acquire().await;
    let temp = tempfile::tempdir().unwrap();
    let runtime = Runtime::with_home(temp.path().to_owned()).await.unwrap();
    let original = runtime
        .config_manager()
        .unwrap()
        .migrate_legacy_mihomo_selection()
        .await
        .unwrap();
    let import = temp.path().join("candidate.yaml");
    fs::write(&import, b"rules: [MATCH,DIRECT]\n")
        .await
        .unwrap();
    assert!(
        super::select_concord(&runtime, "candidate", Some(&import))
            .await
            .is_err()
    );
    assert_eq!(
        runtime
            .profile_application()
            .unwrap()
            .active_profile_reference()
            .await
            .unwrap(),
        original
    );
    assert!(
        runtime
            .concord_profiles()
            .unwrap()
            .list_profiles()
            .await
            .unwrap()
            .is_empty()
    );
}
