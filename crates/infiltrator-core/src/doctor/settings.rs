//! Read-only view of the same two settings formats understood by the loader.
//! Decoding legacy values in memory must never save a file or consult a keyring.
use super::DoctorEnv;
use crate::error::CoreError;
use crate::settings_io::{decode_settings_json, parse_settings_toml};
use infiltrator_domain::settings::AppSettings;
use std::io::ErrorKind;
use std::path::PathBuf;
use tokio::fs;

#[derive(Clone, Copy)]
enum Format {
    Toml,
    LegacyJson,
}

impl Format {
    fn label(self) -> &'static str {
        match self {
            Self::Toml => "TOML",
            Self::LegacyJson => "JSON",
        }
    }

    fn decode(self, content: &str) -> Result<AppSettings, CoreError> {
        let (settings, _) = match self {
            Self::Toml => parse_settings_toml(content),
            Self::LegacyJson => decode_settings_json(serde_json::from_str(content)?),
        }?;
        Ok(settings)
    }
}

impl DoctorEnv {
    pub(super) async fn observe_settings(
        &self,
    ) -> Result<Option<(PathBuf, AppSettings)>, CoreError> {
        let current = self.settings_file();
        for (format, path) in [
            (Format::Toml, current.to_path_buf()),
            (Format::LegacyJson, current.with_extension("json")),
        ] {
            let content = match fs::read_to_string(&path).await {
                Ok(content) => content,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(CoreError::io_with_kind(
                        error.kind(),
                        format!("Failed to read settings file '{}': {error}", path.display()),
                    ));
                }
            };
            let settings = format.decode(&content).map_err(|error| {
                CoreError::invalid(format!(
                    "Invalid settings {} in '{}': {error}",
                    format.label(),
                    path.display()
                ))
            })?;
            return Ok(Some((path, settings)));
        }
        Ok(None)
    }

    pub(super) async fn read_only_settings(&self) -> AppSettings {
        self.observe_settings()
            .await
            .ok()
            .flatten()
            .map(|(_, settings)| settings)
            .unwrap_or_default()
    }
}
