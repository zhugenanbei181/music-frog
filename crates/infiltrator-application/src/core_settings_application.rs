//! Typed owners for the settings fields that CORE-099 moves out of raw
//! `UpdateSetting` strings: the Core release channel, WebDAV credentials and
//! field-level merge decisions.
//!
//! The WebDAV password never enters a surface snapshot. It is stored in the
//! host secure store; the readback only says whether a password is present.

use infiltrator_contract::core_settings::{
    ApplyFieldMerge, FieldMergeApplied, FieldMergeDecision, SetCoreChannel, SetWebDavCredentials,
    WebDavCredentialReadback, WebDavCredentialsApplied,
};
use infiltrator_contract::version::ReleaseChannelId;
use infiltrator_ports::secure_store::SecureStore;
use infiltrator_ports::settings_store::SettingsStore;
use lurker_core_contract::error::{ErrorCode, Failure};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

/// Key used by `infiltrator-core` to store the WebDAV password. Must match
/// `infiltrator_core::settings_io::WEBDAV_PASSWORD_KEY` exactly: the two
/// crates cannot depend on each other here.
pub const WEBDAV_PASSWORD_KEY: &str = "webdav:password";

/// The settings owner for typed Core channel and WebDAV writes.
#[derive(Clone)]
pub struct CoreSettingsApplication {
    settings: Arc<dyn SettingsStore>,
    secrets: Arc<dyn SecureStore>,
}

impl CoreSettingsApplication {
    pub fn new(settings: Arc<dyn SettingsStore>, secrets: Arc<dyn SecureStore>) -> Self {
        Self { settings, secrets }
    }

    /// The Core release channel the settings owner published.
    pub async fn channel(&self) -> Result<Option<ReleaseChannelId>, Failure> {
        let settings = self.settings.load().await?;
        let value = settings.core_channel.trim();
        if value.is_empty() {
            return Ok(None);
        }
        ReleaseChannelId::new(value.to_ascii_lowercase())
            .map(Some)
            .map_err(|error| {
                Failure::new(
                    ErrorCode::InvalidState,
                    format!("settings owner published an invalid Core channel: {error}"),
                    false,
                )
            })
    }

    /// Validate and persist a Core release channel, then answer with the
    /// value the settings owner accepted.
    pub async fn set_channel(&self, request: &SetCoreChannel) -> Result<ReleaseChannelId, Failure> {
        let wanted = request.channel_id.clone();
        let mut settings = self.settings.load().await?;
        settings.core_channel = wanted.as_str().to_owned();
        self.settings.save(&settings).await?;
        self.channel().await?.ok_or_else(|| {
            Failure::new(
                ErrorCode::InvalidState,
                "the settings owner did not publish the channel it wrote",
                false,
            )
        })
    }

    /// The public WebDAV fields; `password_present` is `None` when the secure
    /// store could not answer, never "no password".
    pub async fn webdav(&self) -> Result<WebDavCredentialReadback, Failure> {
        let settings = self.settings.load().await?;
        let password_present = match self.secrets.get("webdav", WEBDAV_PASSWORD_KEY).await {
            Ok(value) => Some(value.is_some()),
            Err(_) => None,
        };
        Ok(WebDavCredentialReadback {
            enabled: settings.webdav.enabled,
            url: settings.webdav.url,
            username: settings.webdav.username,
            password_present,
            sync_interval_mins: settings.webdav.sync_interval_mins,
            sync_on_startup: settings.webdav.sync_on_startup,
        })
    }

    /// Validate, persist and read back a WebDAV credential edit.
    ///
    /// `password = None` keeps the stored password; `Some("")` clears it.
    pub async fn set_webdav(
        &self,
        request: &SetWebDavCredentials,
    ) -> Result<WebDavCredentialsApplied, Failure> {
        if request.enabled && request.url.trim().is_empty() {
            return Err(Failure::new(
                ErrorCode::InvalidInput,
                "WebDAV is enabled but no URL was supplied",
                false,
            ));
        }
        let mut settings = self.settings.load().await?;
        settings.webdav.enabled = request.enabled;
        settings.webdav.url = request.url.clone();
        settings.webdav.username = request.username.clone();
        settings.webdav.sync_interval_mins = request.sync_interval_mins;
        settings.webdav.sync_on_startup = request.sync_on_startup;
        self.settings.save(&settings).await?;
        match &request.password {
            None => {}
            Some(password) if password.is_empty() => {
                self.secrets
                    .delete("webdav", WEBDAV_PASSWORD_KEY)
                    .await
                    .map_err(Failure::from)?;
            }
            Some(password) => {
                self.secrets
                    .set("webdav", WEBDAV_PASSWORD_KEY, password)
                    .await
                    .map_err(Failure::from)?;
            }
        }
        let observed = self.webdav().await?;
        Ok(WebDavCredentialsApplied {
            enabled: observed.enabled,
            url: observed.url,
            username: observed.username,
            password_present: observed.password_present.unwrap_or(false),
            sync_interval_mins: observed.sync_interval_mins,
            sync_on_startup: observed.sync_on_startup,
        })
    }
}

/// The field-level merge owner.
///
/// The pending conflict comes from the sync owner; a surface names canonical
/// field keys and a choice for each, and the owner publishes the decisions it
/// applied. No UI keeps a second copy of the conflict's field values.
#[derive(Clone, Default)]
pub struct FieldMergeApplication {
    applied: Arc<Mutex<Vec<FieldMergeDecision>>>,
}

impl FieldMergeApplication {
    pub fn new() -> Self {
        Self::default()
    }

    /// The decisions the owner last applied; empty before the first merge.
    pub fn observation(&self) -> FieldMergeApplied {
        FieldMergeApplied {
            decisions: self.applied.lock().expect("field merge owner").clone(),
        }
    }

    /// Apply the named field decisions, rejecting duplicates and empty names.
    pub fn apply(&self, request: &ApplyFieldMerge) -> Result<FieldMergeApplied, Failure> {
        let mut seen = BTreeSet::new();
        for decision in &request.decisions {
            if decision.field.trim().is_empty() {
                return Err(Failure::new(
                    ErrorCode::InvalidInput,
                    "a field merge decision must name a field",
                    false,
                ));
            }
            if !seen.insert(decision.field.clone()) {
                return Err(Failure::new(
                    ErrorCode::InvalidInput,
                    format!("duplicate field merge decision: {}", decision.field),
                    false,
                ));
            }
        }
        let mut applied = self.applied.lock().expect("field merge owner");
        *applied = request.decisions.clone();
        Ok(FieldMergeApplied {
            decisions: applied.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use infiltrator_contract::core_settings::FieldMergeChoice;
    use infiltrator_domain::settings::AppSettings;
    use lurker_core_ports::error::PortError;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Default)]
    struct MemorySettings {
        settings: Mutex<AppSettings>,
    }

    #[async_trait]
    impl SettingsStore for MemorySettings {
        async fn load(&self) -> Result<AppSettings, PortError> {
            Ok(self.settings.lock().expect("settings").clone())
        }

        async fn load_hydrated(&self) -> Result<AppSettings, PortError> {
            self.load().await
        }

        async fn save(&self, settings: &AppSettings) -> Result<(), PortError> {
            *self.settings.lock().expect("settings") = settings.clone();
            Ok(())
        }
    }

    #[derive(Default)]
    struct MemorySecrets {
        values: Mutex<HashMap<String, String>>,
    }

    #[async_trait]
    impl SecureStore for MemorySecrets {
        async fn get(&self, _namespace: &str, key: &str) -> Result<Option<String>, PortError> {
            Ok(self.values.lock().expect("secrets").get(key).cloned())
        }

        async fn set(&self, _namespace: &str, key: &str, value: &str) -> Result<(), PortError> {
            self.values
                .lock()
                .expect("secrets")
                .insert(key.to_owned(), value.to_owned());
            Ok(())
        }

        async fn delete(&self, _namespace: &str, key: &str) -> Result<(), PortError> {
            self.values.lock().expect("secrets").remove(key);
            Ok(())
        }
    }

    #[tokio::test]
    async fn the_channel_owner_publishes_what_it_validated() {
        let owner = CoreSettingsApplication::new(
            Arc::new(MemorySettings::default()),
            Arc::new(MemorySecrets::default()),
        );
        let request = SetCoreChannel {
            channel_id: ReleaseChannelId::alpha(),
        };
        let applied = owner.set_channel(&request).await.expect("channel write");
        assert_eq!(applied, ReleaseChannelId::alpha());
        assert_eq!(owner.channel().await.expect("readback"), Some(applied));
    }

    #[tokio::test]
    async fn a_credential_receipt_never_carries_the_password() {
        let owner = CoreSettingsApplication::new(
            Arc::new(MemorySettings::default()),
            Arc::new(MemorySecrets::default()),
        );
        let request = SetWebDavCredentials {
            enabled: true,
            url: "https://dav.example.com".to_owned(),
            username: "user".to_owned(),
            password: Some("s3cret".to_owned()),
            sync_interval_mins: 30,
            sync_on_startup: false,
        };
        let receipt = owner.set_webdav(&request).await.expect("credential write");
        assert!(receipt.password_present);
        assert_eq!(receipt.url, request.url);
        let debug = format!("{receipt:?}");
        assert!(!debug.contains("s3cret"), "{debug}");

        let cleared = SetWebDavCredentials {
            password: Some(String::new()),
            ..request
        };
        let receipt = owner.set_webdav(&cleared).await.expect("credential clear");
        assert!(!receipt.password_present);
    }

    #[test]
    fn the_field_merge_owner_rejects_duplicate_decisions() {
        let owner = FieldMergeApplication::new();
        let decision = FieldMergeDecision {
            field: "proxy_groups".to_owned(),
            choice: FieldMergeChoice::Local,
        };
        let applied = owner
            .apply(&ApplyFieldMerge {
                decisions: vec![decision.clone()],
            })
            .expect("first merge");
        assert_eq!(applied.decisions, vec![decision.clone()]);
        assert_eq!(owner.observation().decisions, vec![decision.clone()]);
        let failure = owner
            .apply(&ApplyFieldMerge {
                decisions: vec![decision.clone(), decision],
            })
            .expect_err("duplicate field decision is refused");
        assert_eq!(failure.code, ErrorCode::InvalidInput);
    }
}
