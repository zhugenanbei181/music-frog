//! Shared profile-document commit path for Iced configuration editors.
//!
//! Each editor supplies a pure `YAML -> YAML` transform. The helper then
//! commits the complete document through the host active-profile applier port
//! when the core is live, or through the validated atomic config manager when
//! it is stopped. This keeps individual page handlers from bypassing the
//! apply/reload/readiness/rollback contract.

use crate::command_ingress::CoreCommandIngress;
#[cfg(test)]
use crate::configs_dir::config_manager;
use crate::types::message::bus::Message;
use iced::Task;
use infiltrator_application::profile_application::{
    ProfileActivationOutcome, ProfileApplication, ProfileRuntimeAccess,
};
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::profile_configuration::{
    ProfileConfigurationRequest, ProfileConfigurationUpdate,
};
use infiltrator_desktop::product::ProfileBinding;
use infiltrator_domain::apply::ApplyStrategy;
use infiltrator_ports::host_runtime::HostRuntime;
use lurker_core_contract::error::InfiltratorError;
use lurker_core_contract::profile_document_identity::ProfileDocumentIdentity;
use std::fmt::Display;
use std::sync::Arc;

/// Convert the host's optional capability slot at the Iced-to-application
/// boundary. Application use cases themselves receive only the explicit
/// Offline/CoreOwner access enum.
pub(crate) fn runtime_access(
    runtime: Option<Arc<dyn HostRuntime>>,
) -> ProfileRuntimeAccess<dyn HostRuntime> {
    match runtime {
        Some(runtime) => ProfileRuntimeAccess::CoreOwner(runtime),
        None => ProfileRuntimeAccess::Offline,
    }
}

pub(crate) fn save_task<F, E>(
    profiles: ProfileBinding,
    runtime: ProfileRuntimeAccess<dyn HostRuntime>,
    transform: F,
    result_message: fn(Result<(), InfiltratorError>) -> Message,
) -> Task<Message>
where
    F: FnOnce(&str) -> Result<String, E> + Send + 'static,
    E: Display + Send + 'static,
{
    save_task_with_strategy(
        profiles,
        runtime,
        ApplyStrategy::PreferReload,
        transform,
        result_message,
    )
}

pub(crate) fn save_task_with_strategy<F, E>(
    profiles: ProfileBinding,
    runtime: ProfileRuntimeAccess<dyn HostRuntime>,
    strategy: ApplyStrategy,
    transform: F,
    result_message: fn(Result<(), InfiltratorError>) -> Message,
) -> Task<Message>
where
    F: FnOnce(&str) -> Result<String, E> + Send + 'static,
    E: Display + Send + 'static,
{
    Task::perform(
        save_current_profile_content(profiles, runtime, strategy, transform),
        result_message,
    )
}

/// Commit one typed profile section through the shared command owner. The
/// request carries the exact source revision captured when the editor loaded,
/// so a stale buffer fails closed instead of being applied to another profile.
pub(crate) fn save_profile_configuration_task(
    identity: Option<ProfileDocumentIdentity>,
    commands: Option<CoreCommandIngress>,
    update: ProfileConfigurationUpdate,
    result_message: fn(Result<(), InfiltratorError>) -> Message,
) -> Task<Message> {
    let Some(identity) = identity else {
        return Task::done(result_message(Err(InfiltratorError::Config(
            "The advanced editor has no observed profile revision".to_owned(),
        ))));
    };
    let Some(commands) = commands else {
        return Task::done(result_message(Err(InfiltratorError::Config(
            "The profile configuration command service is unavailable".to_owned(),
        ))));
    };
    Task::perform(
        async move {
            commands
                .execute(CommandIntent::ApplyProfileConfiguration {
                    request: Box::new(ProfileConfigurationRequest { identity, update }),
                })
                .await
                .into_unit()
                .map_err(|failure| InfiltratorError::Config(failure.message))
        },
        result_message,
    )
}

pub(super) async fn save_current_profile_content<F, E>(
    profiles: ProfileBinding,
    runtime: ProfileRuntimeAccess<dyn HostRuntime>,
    strategy: ApplyStrategy,
    transform: F,
) -> Result<(), InfiltratorError>
where
    F: FnOnce(&str) -> Result<String, E> + Send + 'static,
    E: Display + Send + 'static,
{
    let application = profiles
        .into_result()
        .map_err(|failure| InfiltratorError::Config(failure.message))?;
    application
        .save_current_profile_content(runtime, strategy, transform)
        .await
        .map(|_| ())
        .map_err(|failure| InfiltratorError::Config(failure.message))
}

/// Commit an arbitrary profile document. Active profiles use the running
/// core's atomic apply transaction; inactive profiles still use the validated
/// manager writer and clear their transient backup immediately.
pub(crate) async fn save_profile_content_with_binding(
    profiles: ProfileBinding,
    runtime: ProfileRuntimeAccess<dyn HostRuntime>,
    profile: String,
    content: String,
    strategy: ApplyStrategy,
) -> Result<(), InfiltratorError> {
    let application = profiles
        .into_result()
        .map_err(|failure| InfiltratorError::Config(failure.message))?;
    save_profile_content_with_application(application, runtime, profile, content, strategy).await
}

async fn save_profile_content_with_application(
    application: ProfileApplication,
    runtime: ProfileRuntimeAccess<dyn HostRuntime>,
    profile: String,
    content: String,
    strategy: ApplyStrategy,
) -> Result<(), InfiltratorError> {
    application
        .save_profile_content(runtime, profile, content, strategy)
        .await
        .map(|_| ())
        .map_err(|failure| InfiltratorError::Config(failure.message))
}

pub(crate) async fn activate_profile_with(
    application: ProfileApplication,
    runtime: ProfileRuntimeAccess<dyn HostRuntime>,
    profile: &str,
) -> Result<ProfileActivationOutcome, InfiltratorError> {
    application
        .activate_profile(runtime, profile)
        .await
        .map_err(|failure| InfiltratorError::Backend(failure.message))
}

/// Test-only fixture path for journeys that exercise the helper directly.
/// Production profile reads always arrive through [`ProfileBinding`].
#[cfg(test)]
pub(crate) async fn activate_profile(
    runtime: ProfileRuntimeAccess<dyn HostRuntime>,
    profile: &str,
) -> Result<ProfileActivationOutcome, InfiltratorError> {
    let store = config_manager().await?;
    activate_profile_with(ProfileApplication::new(store), runtime, profile).await
}

#[cfg(test)]
pub(crate) async fn save_profile_content(
    runtime: ProfileRuntimeAccess<dyn HostRuntime>,
    profile: String,
    content: String,
    strategy: ApplyStrategy,
) -> Result<(), InfiltratorError> {
    let store = config_manager().await?;
    save_profile_content_with_application(
        ProfileApplication::new(store),
        runtime,
        profile,
        content,
        strategy,
    )
    .await
}
