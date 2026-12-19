//! Headless tests for the CORE-099 typed command routes.
//!
//! Each decision is a typed owner readback: the channel and WebDAV writes
//! answer the value the settings owner accepted, and the field merge answers
//! the decisions it applied.

use crate::command_application::CommandApplication;
use crate::core_settings_application::{CoreSettingsApplication, FieldMergeApplication};
use async_trait::async_trait;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::core_settings::{
    ApplyFieldMerge, FieldMergeApplied, FieldMergeChoice, FieldMergeDecision, SetCoreChannel,
    SetWebDavCredentials,
};
use infiltrator_contract::version::ReleaseChannelId;
use infiltrator_domain::settings::AppSettings;
use infiltrator_ports::secure_store::SecureStore;
use infiltrator_ports::settings_store::SettingsStore;
use lurker_core_contract::error::ErrorCode;
use lurker_core_ports::error::PortError;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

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
async fn the_channel_command_answers_the_value_the_settings_owner_accepted() {
    let settings = Arc::new(MemorySettings::default());
    let secrets = Arc::new(MemorySecrets::default());
    let commands = CommandApplication::new()
        .with_core_settings(CoreSettingsApplication::new(settings.clone(), secrets));
    let intent = CommandIntent::SetCoreChannel {
        request: Box::new(SetCoreChannel {
            channel_id: ReleaseChannelId::alpha(),
        }),
    };
    let output = commands
        .execute_output(intent.clone())
        .await
        .expect("the settings owner answers the channel write");
    assert_eq!(
        output,
        CommandOutput::CoreChannelApplied {
            channel_id: ReleaseChannelId::alpha()
        }
    );
    output.validate_for(&intent).expect("the receipt matches");
    assert_eq!(
        settings.settings.lock().expect("settings").core_channel,
        "alpha"
    );
}

#[tokio::test]
async fn the_webdav_command_never_echoes_the_password() {
    let commands = CommandApplication::new().with_core_settings(CoreSettingsApplication::new(
        Arc::new(MemorySettings::default()),
        Arc::new(MemorySecrets::default()),
    ));
    let intent = CommandIntent::SetWebDavCredentials {
        request: Box::new(SetWebDavCredentials {
            enabled: true,
            url: "https://dav.example.com".to_owned(),
            username: "user".to_owned(),
            password: Some("s3cret".to_owned()),
            sync_interval_mins: 30,
            sync_on_startup: false,
        }),
    };
    let output = commands
        .execute_output(intent.clone())
        .await
        .expect("the WebDAV owner answers the credential write");
    let receipt = output
        .clone()
        .into_webdav_credentials()
        .expect("typed WebDAV receipt");
    assert!(receipt.password_present);
    assert!(!format!("{receipt:?}").contains("s3cret"));
    output.validate_for(&intent).expect("the receipt matches");
}

#[tokio::test]
async fn the_field_merge_command_answers_the_decisions_it_applied() {
    let commands = CommandApplication::new().with_field_merge(FieldMergeApplication::new());
    let decisions = vec![FieldMergeDecision {
        field: "proxy_groups".to_owned(),
        choice: FieldMergeChoice::Remote,
    }];
    let intent = CommandIntent::ApplyFieldMerge {
        request: ApplyFieldMerge {
            decisions: decisions.clone(),
        },
    };
    let output = commands
        .execute_output(intent.clone())
        .await
        .expect("the merge owner answers the field choices");
    assert_eq!(
        output,
        CommandOutput::FieldMergeApplied(FieldMergeApplied {
            decisions: decisions.clone()
        })
    );
    output.validate_for(&intent).expect("the receipt matches");
}

#[tokio::test]
async fn a_duplicate_field_decision_is_refused() {
    let commands = CommandApplication::new().with_field_merge(FieldMergeApplication::new());
    let decision = FieldMergeDecision {
        field: "proxy_groups".to_owned(),
        choice: FieldMergeChoice::Local,
    };
    let failure = commands
        .execute_output(CommandIntent::ApplyFieldMerge {
            request: ApplyFieldMerge {
                decisions: vec![decision.clone(), decision],
            },
        })
        .await
        .expect_err("a duplicate field decision is refused");
    assert_eq!(failure.code, ErrorCode::InvalidInput);
}

#[tokio::test]
async fn a_version_write_without_the_version_owner_is_refused() {
    let failure = CommandApplication::new()
        .execute_output(CommandIntent::ActivateCoreVersion {
            version: "1.2.3".to_owned(),
        })
        .await
        .expect_err("a host without the version owner refuses the write");
    assert_eq!(failure.code, ErrorCode::NotReady);
}
