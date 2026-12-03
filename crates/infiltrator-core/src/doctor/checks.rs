//! The nine doctor checks. Each function turns filesystem / process / API
//! state into one [`DoctorCheckResult`] and never mutates anything.

use super::pidfile::{PidFileState, ProcessState, read_pid_state, service_running};
use super::{ActiveProfileObservation, DoctorCheckResult, DoctorEnv, DoctorStatus};
use crate::settings_io::parse_settings_toml;
use mihomo_driver::api::client::MihomoClient;
use mihomo_driver::error::MihomoError;
use mihomo_version::manager::DefaultBinaryObservation;
use std::fs::metadata;
use std::io::ErrorKind;
use std::path::Path;
use tokio::fs;
use yaml_rust2::{Yaml, YamlLoader};

const FIX_CONFIGS_DIR: &str = "Run doctor fix --only config.configs_dir to create it.";
const FIX_CURRENT_YAML: &str =
    "Run doctor fix --only config.current_yaml to create the default config.";
const FIX_STALE_PID: &str = "Run doctor fix --only service.stale_pid to remove the stale pid file.";

pub(super) async fn check_settings_parse(env: &DoctorEnv) -> DoctorCheckResult {
    let path = env.settings_file();
    if !path.exists() {
        return pass(
            "config.settings_parse",
            "config",
            "Settings file not found; defaults apply",
            Some(path.display().to_string()),
            None,
        );
    }
    let content = match fs::read_to_string(path).await {
        Ok(content) => content,
        Err(err) => {
            return fail(
                "config.settings_parse",
                "config",
                format!("Failed to read settings file '{}': {err}", path.display()),
                None,
                None,
            );
        }
    };
    match parse_settings_toml(&content) {
        Ok(_) => pass(
            "config.settings_parse",
            "config",
            "Settings file parses and validates through the current typed schema",
            Some(path.display().to_string()),
            None,
        ),
        Err(err) => fail(
            "config.settings_parse",
            "config",
            format!("Invalid settings TOML in '{}': {err}", path.display()),
            None,
            Some("Fix the TOML syntax in the settings file or remove the broken fields.".into()),
        ),
    }
}

pub(super) async fn check_configs_dir(env: &DoctorEnv) -> DoctorCheckResult {
    let dir = match env.configs_dir().await {
        Ok(dir) => dir,
        Err(reason) => {
            return fail(
                "config.configs_dir",
                "config",
                format!("Cannot resolve configs directory: {reason}"),
                None,
                Some("Check the settings file and the configs directory override.".into()),
            );
        }
    };
    match fs::metadata(&dir).await {
        Ok(meta) if meta.is_dir() => pass(
            "config.configs_dir",
            "config",
            "Configs directory exists",
            Some(dir.display().to_string()),
            None,
        ),
        Ok(_) => warn(
            "config.configs_dir",
            "config",
            format!(
                "Resolved configs directory '{}' exists but is not a directory",
                dir.display()
            ),
            None,
        ),
        Err(err) if err.kind() == ErrorKind::NotFound => warn(
            "config.configs_dir",
            "config",
            format!("Configs directory '{}' does not exist yet", dir.display()),
            Some(FIX_CONFIGS_DIR.into()),
        ),
        Err(err) => warn(
            "config.configs_dir",
            "config",
            format!(
                "Configs directory '{}' is not accessible: {err}",
                dir.display()
            ),
            None,
        ),
    }
}

pub(super) async fn check_current_profile(env: &DoctorEnv) -> DoctorCheckResult {
    let (profile_id, path) = match env.active_profile_observation().await {
        Ok(ActiveProfileObservation::SelectedForMihomo { profile_id, path }) => (profile_id, path),
        Ok(ActiveProfileObservation::Unselected) => {
            return skip(
                "config.current_profile",
                "config",
                "Skipped because no product-wide active profile is selected",
            );
        }
        Ok(ActiveProfileObservation::SelectedForAnotherEngine { engine_id }) => {
            return skip(
                "config.current_profile",
                "config",
                format!(
                    "Skipped because the active profile belongs to engine {}",
                    engine_id.as_str()
                ),
            );
        }
        Err(err) => {
            return fail(
                "config.current_profile",
                "config",
                format!("Cannot observe active profile: {err}"),
                None,
                None,
            );
        }
    };
    if path.is_file() {
        pass(
            "config.current_profile",
            "config",
            format!("Current profile '{}' exists", profile_id.as_str()),
            Some(path.display().to_string()),
            None,
        )
    } else {
        fail(
            "config.current_profile",
            "config",
            format!(
                "Current profile '{}' has no config file at '{}'",
                profile_id.as_str(),
                path.display()
            ),
            None,
            Some(FIX_CURRENT_YAML.into()),
        )
    }
}

pub(super) async fn check_current_yaml(env: &DoctorEnv) -> DoctorCheckResult {
    let path = match env.active_profile_observation().await {
        Ok(ActiveProfileObservation::SelectedForMihomo { path, .. }) => path,
        Ok(ActiveProfileObservation::Unselected) => {
            return skip(
                "config.current_yaml",
                "config",
                "Skipped because no product-wide active profile is selected",
            );
        }
        Ok(ActiveProfileObservation::SelectedForAnotherEngine { engine_id }) => {
            return skip(
                "config.current_yaml",
                "config",
                format!(
                    "Skipped because the active profile belongs to engine {}",
                    engine_id.as_str()
                ),
            );
        }
        Err(err) => {
            return skip(
                "config.current_yaml",
                "config",
                format!("Skipped because the active profile path is unavailable: {err}"),
            );
        }
    };
    if !path.exists() {
        return fail(
            "config.current_yaml",
            "config",
            format!("Current config '{}' does not exist", path.display()),
            None,
            Some(FIX_CURRENT_YAML.into()),
        );
    }
    let content = match fs::read_to_string(&path).await {
        Ok(content) => content,
        Err(err) => {
            return fail(
                "config.current_yaml",
                "config",
                format!("Failed to read '{}': {err}", path.display()),
                None,
                None,
            );
        }
    };
    let docs = match YamlLoader::load_from_str(&content) {
        Ok(docs) => docs,
        Err(err) => {
            return fail(
                "config.current_yaml",
                "config",
                format!("Invalid YAML in '{}': {err}", path.display()),
                None,
                Some("Fix the YAML syntax in the current profile file.".into()),
            );
        }
    };
    // 基本合法的最低要求：顶层是映射，mihomo 才能把它当配置加载。
    if !docs.first().is_some_and(|doc| doc.as_hash().is_some()) {
        return fail(
            "config.current_yaml",
            "config",
            format!(
                "'{}' parses as YAML but its top level is not a mapping",
                path.display()
            ),
            None,
            Some("The current profile must be a YAML mapping of mihomo settings.".into()),
        );
    }
    pass(
        "config.current_yaml",
        "config",
        "Current config YAML parses and is a mapping",
        Some(path.display().to_string()),
        None,
    )
}

pub(super) async fn check_binary_available(env: &DoctorEnv) -> DoctorCheckResult {
    let manager = match env.version_manager() {
        Ok(manager) => manager,
        Err(err) => return manager_fail("version.binary_available", "version", err),
    };
    let (version, path) = match manager.observe_default_binary().await {
        Ok(DefaultBinaryObservation::NoConfiguration) => {
            return fail(
                "version.binary_available",
                "version",
                "No core version configuration found".to_string(),
                None,
                Some("Install a core version and set it as default.".into()),
            );
        }
        Ok(DefaultBinaryObservation::NoDefaultVersion) => {
            return fail(
                "version.binary_available",
                "version",
                "No default core version is configured".to_string(),
                None,
                Some("Install a core version and set it as default.".into()),
            );
        }
        Ok(DefaultBinaryObservation::BinaryUnavailable {
            version,
            expected_path,
        }) => {
            return fail(
                "version.binary_available",
                "version",
                format!(
                    "Binary for default version '{version}' unavailable: {}",
                    expected_path.display()
                ),
                None,
                Some("Reinstall the default version to restore its binary.".into()),
            );
        }
        Ok(DefaultBinaryObservation::BinaryFound { version, path }) => (version, path),
        Err(err) => {
            return fail(
                "version.binary_available",
                "version",
                format!("Cannot inspect default core version: {err}"),
                None,
                None,
            );
        }
    };
    if !is_executable(&path) {
        return fail(
            "version.binary_available",
            "version",
            format!("Binary '{}' is not executable", path.display()),
            None,
            Some("Restore the executable bit or reinstall the version.".into()),
        );
    }
    pass(
        "version.binary_available",
        "version",
        format!("Default core binary for version '{version}' is available"),
        Some(path.display().to_string()),
        None,
    )
}

pub(super) async fn check_pid_state(env: &DoctorEnv) -> DoctorCheckResult {
    let pid_file = env.pid_file();
    match read_pid_state(&pid_file).await {
        PidFileState::Absent => pass(
            "service.pid_state",
            "service",
            "Service is stopped and the pid state is clean",
            None,
            None,
        ),
        PidFileState::Unreadable(err) => fail(
            "service.pid_state",
            "service",
            format!("Pid file '{}' cannot be read: {err}", pid_file.display()),
            None,
            None,
        ),
        PidFileState::Malformed(raw) => warn(
            "service.pid_state",
            "service",
            format!(
                "Pid file '{}' is malformed (content {:?}); see service.stale_pid",
                pid_file.display(),
                raw
            ),
            None,
        ),
        PidFileState::Recorded {
            pid,
            process: ProcessState::AliveCore,
        } => pass(
            "service.pid_state",
            "service",
            format!("Service is running (pid {pid})"),
            None,
            None,
        ),
        PidFileState::Recorded {
            pid,
            process: ProcessState::AliveForeign,
        } => warn(
            "service.pid_state",
            "service",
            format!("Pid file records pid {pid}, which is alive but not a mihomo process"),
            None,
        ),
        PidFileState::Recorded {
            pid,
            process: ProcessState::Gone,
        } => warn(
            "service.pid_state",
            "service",
            format!("Pid file records pid {pid}, which is not running"),
            None,
        ),
        PidFileState::Recorded {
            pid,
            process: ProcessState::Unobservable(error),
        } => warn(
            "service.pid_state",
            "service",
            format!("Pid file records pid {pid}, but the OS process table is unreadable: {error}"),
            None,
        ),
    }
}

pub(super) async fn check_stale_pid(env: &DoctorEnv) -> DoctorCheckResult {
    let pid_file = env.pid_file();
    let fix_hint = Some(FIX_STALE_PID.to_string());
    match read_pid_state(&pid_file).await {
        PidFileState::Absent => pass(
            "service.stale_pid",
            "service",
            "No pid file is present",
            None,
            None,
        ),
        PidFileState::Unreadable(err) => fail(
            "service.stale_pid",
            "service",
            format!("Pid file '{}' cannot be read: {err}", pid_file.display()),
            None,
            None,
        ),
        PidFileState::Malformed(raw) => fail(
            "service.stale_pid",
            "service",
            format!(
                "Pid file '{}' is malformed (content {:?})",
                pid_file.display(),
                raw
            ),
            None,
            fix_hint,
        ),
        PidFileState::Recorded {
            pid,
            process: ProcessState::AliveCore,
        } => pass(
            "service.stale_pid",
            "service",
            format!("Pid file tracks the running core process (pid {pid})"),
            None,
            None,
        ),
        PidFileState::Recorded {
            pid,
            process: ProcessState::AliveForeign,
        } => fail(
            "service.stale_pid",
            "service",
            format!(
                "Pid file records pid {pid}, which was reused by another process (stale record)"
            ),
            None,
            fix_hint,
        ),
        PidFileState::Recorded {
            pid,
            process: ProcessState::Gone,
        } => fail(
            "service.stale_pid",
            "service",
            format!("Pid file records dead pid {pid}"),
            None,
            fix_hint,
        ),
        // Never advise deleting a record we could not check.
        PidFileState::Recorded {
            pid,
            process: ProcessState::Unobservable(error),
        } => warn(
            "service.stale_pid",
            "service",
            format!("Pid file records pid {pid}, but the OS process table is unreadable: {error}"),
            None,
        ),
    }
}

pub(super) async fn check_external_controller(env: &DoctorEnv) -> DoctorCheckResult {
    let path = match env.active_profile_observation().await {
        Ok(ActiveProfileObservation::Unselected) => {
            return skip(
                "controller.external_controller",
                "controller",
                "Skipped because no product-wide active profile is selected",
            );
        }
        Ok(ActiveProfileObservation::SelectedForAnotherEngine { engine_id }) => {
            return skip(
                "controller.external_controller",
                "controller",
                format!(
                    "Skipped because the active profile belongs to engine {}",
                    engine_id.as_str()
                ),
            );
        }
        Ok(ActiveProfileObservation::SelectedForMihomo { path, .. }) => path,
        Err(err) => {
            return fail(
                "controller.external_controller",
                "controller",
                format!("Cannot observe active profile: {err}"),
                None,
                None,
            );
        }
    };
    match read_external_controller_endpoint(&path).await {
        Ok(endpoint) => pass(
            "controller.external_controller",
            "controller",
            "External-controller resolves to a usable URL",
            Some(endpoint.url),
            None,
        ),
        Err(ControllerEndpointReadError::Missing(reason)) => skip(
            "controller.external_controller",
            "controller",
            format!("Skipped because the current profile config is missing: {reason}"),
        ),
        Err(ControllerEndpointReadError::Unreadable(reason))
        | Err(ControllerEndpointReadError::Invalid(reason)) => fail(
            "controller.external_controller",
            "controller",
            format!("Invalid external-controller: {reason}"),
            None,
            Some(
                "Set external-controller to host:port, http(s)://host:port, or a unix socket path."
                    .into(),
            ),
        ),
    }
}

pub(super) async fn check_api_reachable(env: &DoctorEnv) -> DoctorCheckResult {
    if !service_running(&env.pid_file()).await {
        return skip(
            "controller.api_reachable",
            "controller",
            "Skipped because the core service is not running",
        );
    }
    let path = match env.active_profile_observation().await {
        Ok(ActiveProfileObservation::Unselected) => {
            return skip(
                "controller.api_reachable",
                "controller",
                "Skipped because no product-wide active profile is selected",
            );
        }
        Ok(ActiveProfileObservation::SelectedForAnotherEngine { engine_id }) => {
            return skip(
                "controller.api_reachable",
                "controller",
                format!(
                    "Skipped because the active profile belongs to engine {}",
                    engine_id.as_str()
                ),
            );
        }
        Ok(ActiveProfileObservation::SelectedForMihomo { path, .. }) => path,
        Err(err) => {
            return fail(
                "controller.api_reachable",
                "controller",
                format!("Cannot observe active profile: {err}"),
                None,
                None,
            );
        }
    };
    let endpoint = match read_external_controller_endpoint(&path).await {
        Ok(endpoint) => endpoint,
        Err(ControllerEndpointReadError::Missing(reason)) => {
            return fail(
                "controller.api_reachable",
                "controller",
                format!("Cannot resolve external-controller: {reason}"),
                None,
                None,
            );
        }
        Err(ControllerEndpointReadError::Unreadable(reason))
        | Err(ControllerEndpointReadError::Invalid(reason)) => {
            return fail(
                "controller.api_reachable",
                "controller",
                format!("Cannot resolve external-controller: {reason}"),
                None,
                None,
            );
        }
    };
    let client = match MihomoClient::new(&endpoint.url, endpoint.secret) {
        Ok(client) => client,
        Err(err) => {
            return fail(
                "controller.api_reachable",
                "controller",
                format!(
                    "Cannot create controller client for '{}': {err}",
                    endpoint.url
                ),
                None,
                None,
            );
        }
    };
    match client.get_version().await {
        Ok(version) => pass(
            "controller.api_reachable",
            "controller",
            format!(
                "Controller '{}' responded (mihomo {})",
                endpoint.url, version.version
            ),
            None,
            None,
        ),
        Err(err) => fail(
            "controller.api_reachable",
            "controller",
            format!("Controller '{}' is unreachable: {err}", endpoint.url),
            None,
            Some(
                "Check whether the external-controller value matches the running instance.".into(),
            ),
        ),
    }
}

enum ControllerEndpointReadError {
    Missing(String),
    Unreadable(String),
    Invalid(String),
}

struct DoctorControllerEndpoint {
    url: String,
    secret: Option<String>,
}

async fn read_external_controller_endpoint(
    path: &Path,
) -> Result<DoctorControllerEndpoint, ControllerEndpointReadError> {
    let content = match fs::read_to_string(path).await {
        Ok(content) => content,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(ControllerEndpointReadError::Missing(error.to_string()));
        }
        Err(error) => return Err(ControllerEndpointReadError::Unreadable(error.to_string())),
    };
    let documents = YamlLoader::load_from_str(&content)
        .map_err(|error| ControllerEndpointReadError::Invalid(error.to_string()))?;
    let document = documents.first().and_then(Yaml::as_hash);
    let controller = document
        .and_then(|mapping| mapping.get(&Yaml::String("external-controller".to_string())))
        .and_then(Yaml::as_str)
        .unwrap_or("127.0.0.1:9090");
    let url = if controller.starts_with(':') {
        format!("http://127.0.0.1{controller}")
    } else if controller.starts_with("http://") || controller.starts_with("https://") {
        controller.to_string()
    } else {
        format!("http://{controller}")
    };
    let secret = document
        .and_then(|mapping| mapping.get(&Yaml::String("secret".to_string())))
        .and_then(Yaml::as_str)
        .filter(|secret| !secret.trim().is_empty())
        .map(str::to_owned);
    Ok(DoctorControllerEndpoint { url, secret })
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata(path).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    metadata(path).is_ok_and(|meta| meta.is_file())
}

fn manager_fail(id: &str, category: &str, err: MihomoError) -> DoctorCheckResult {
    fail(
        id,
        category,
        format!("Cannot create config manager: {err}"),
        None,
        None,
    )
}

fn pass(
    id: &str,
    category: &str,
    summary: impl Into<String>,
    detail: Option<String>,
    hint: Option<String>,
) -> DoctorCheckResult {
    result(id, category, DoctorStatus::Pass, summary, detail, hint)
}

fn warn(
    id: &str,
    category: &str,
    summary: impl Into<String>,
    hint: Option<String>,
) -> DoctorCheckResult {
    result(id, category, DoctorStatus::Warn, summary, None, hint)
}

fn skip(id: &str, category: &str, summary: impl Into<String>) -> DoctorCheckResult {
    result(id, category, DoctorStatus::Skip, summary, None, None)
}

fn fail(
    id: &str,
    category: &str,
    summary: impl Into<String>,
    detail: Option<String>,
    hint: Option<String>,
) -> DoctorCheckResult {
    result(id, category, DoctorStatus::Fail, summary, detail, hint)
}

fn result(
    id: &str,
    category: &str,
    status: DoctorStatus,
    summary: impl Into<String>,
    detail: Option<String>,
    hint: Option<String>,
) -> DoctorCheckResult {
    DoctorCheckResult {
        id: id.to_string(),
        category: category.to_string(),
        status,
        summary: summary.into(),
        detail,
        hint,
    }
}
