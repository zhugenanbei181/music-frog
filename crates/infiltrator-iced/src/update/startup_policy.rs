//! Typed startup-policy reads and writes through the persisted settings owner.

use crate::state::AppState;
use crate::state::startup_policy::StartupPolicyEdit;
use crate::types::message::bus::Message;
use crate::types::message::startup_policy::StartupPolicyAction;
use iced::Task;
use infiltrator_application::settings_application::SettingsApplication;
use lurker_core_contract::error::{ErrorCode, Failure};

impl AppState {
    pub(crate) fn load_startup_policy_if_needed(&mut self) -> Task<Message> {
        if !self.startup_policy.needs_initial_load() {
            return Task::none();
        }
        self.load_startup_policy()
    }

    pub(crate) fn update_startup_policy(&mut self, action: StartupPolicyAction) -> Task<Message> {
        match action {
            StartupPolicyAction::Reload => self.load_startup_policy(),
            StartupPolicyAction::Loaded { token, result } => {
                self.startup_policy.finish_load(token, result);
                Task::none()
            }
            StartupPolicyAction::SelectPresentation(presentation) => {
                self.apply_startup_policy_edit(StartupPolicyEdit::Presentation(presentation))
            }
            StartupPolicyAction::SelectCoreBehavior(core) => {
                self.apply_startup_policy_edit(StartupPolicyEdit::CoreBehavior(core))
            }
            StartupPolicyAction::SelectExitSemantics(exit) => {
                self.apply_startup_policy_edit(StartupPolicyEdit::ExitSemantics(exit))
            }
            StartupPolicyAction::Applied { token, result } => {
                self.startup_policy.finish_write(token, result);
                Task::none()
            }
        }
    }

    fn load_startup_policy(&mut self) -> Task<Message> {
        let Some(token) = self.startup_policy.begin_load() else {
            return Task::none();
        };
        let application = match self.settings_application() {
            Ok(application) => application,
            Err(failure) => {
                self.startup_policy.finish_load(token, Err(failure));
                return Task::none();
            }
        };
        Task::perform(
            async move { application.startup_policy().await },
            move |result| Message::StartupPolicy(StartupPolicyAction::Loaded { token, result }),
        )
    }

    fn apply_startup_policy_edit(&mut self, edit: StartupPolicyEdit) -> Task<Message> {
        let policy = match self.startup_policy.next_policy(edit) {
            Ok(policy) => policy,
            Err(failure) => {
                self.startup_policy.record_failure(failure);
                return Task::none();
            }
        };
        let (token, intent) = match self.startup_policy.begin_write(policy) {
            Ok(pending) => pending,
            Err(failure) => {
                self.startup_policy.record_failure(failure);
                return Task::none();
            }
        };
        let application = match self.settings_application() {
            Ok(application) => application,
            Err(failure) => {
                self.startup_policy.finish_write(token, Err(failure));
                return Task::none();
            }
        };
        Task::perform(
            async move { application.apply_startup_policy(intent).await },
            move |result| Message::StartupPolicy(StartupPolicyAction::Applied { token, result }),
        )
    }

    fn settings_application(&self) -> Result<SettingsApplication, Failure> {
        self.command_ingress()
            .ok_or_else(|| {
                Failure::new(
                    ErrorCode::NotReady,
                    "Startup policy owner is unavailable in this host",
                    true,
                )
            })?
            .settings_application()
    }
}
