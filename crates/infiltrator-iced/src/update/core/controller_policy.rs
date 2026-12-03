//! Controller policy editing over the shared owner.

use crate::state::AppState;
use crate::types::app::ToastStatus;
use crate::types::message::bus::Message;
use crate::types::message::controller_endpoint::ControllerEndpointAction;
use iced::Task;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::controller_policy::{
    ControllerBinding, ControllerEndpointIntent, ControllerEndpointWriteReceipt,
};
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::error::{Failure, InfiltratorError};

impl AppState {
    pub(super) fn update_core_controller_policy(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::ControllerPolicy(ControllerEndpointAction::PortEdited(value)) => {
                self.runtime.controller_endpoint_editor.edit_port(value);
                Task::none()
            }
            Message::ControllerPolicy(ControllerEndpointAction::SecretSelected(secret)) => {
                self.runtime
                    .controller_endpoint_editor
                    .select_secret(secret);
                Task::none()
            }
            Message::ControllerPolicy(ControllerEndpointAction::Apply) => {
                self.apply_controller_endpoint()
            }
            Message::ControllerPolicy(ControllerEndpointAction::Applied(result)) => {
                self.settle_controller_endpoint(result)
            }
            other => self.update_core_doctor(other),
        }
    }

    fn apply_controller_endpoint(&mut self) -> Task<Message> {
        let Some(ingress) = self.command_ingress() else {
            self.runtime
                .controller_endpoint_editor
                .settle_failed("controller command ingress is unavailable");
            return Task::none();
        };
        let settings = self
            .surface
            .latest()
            .and_then(|snapshot| snapshot.pages.settings.data.as_ref());
        let observed_port = settings.and_then(|settings| settings.controller_port);
        let expected_revision = settings.map_or(0, |settings| settings.controller_revision);
        let port = match self
            .runtime
            .controller_endpoint_editor
            .binding_port(observed_port)
        {
            Ok(port) => port,
            Err(error) => {
                self.runtime.controller_endpoint_editor.settle_failed(error);
                return Task::none();
            }
        };
        let binding = match ControllerBinding::http_loopback(port) {
            Ok(binding) => binding,
            Err(error) => {
                self.runtime.controller_endpoint_editor.settle_failed(error);
                return Task::none();
            }
        };
        if let Err(error) = self.runtime.controller_endpoint_editor.begin_apply() {
            self.set_error(InfiltratorError::Internal(error));
            return Task::none();
        }
        let intent = ControllerEndpointIntent {
            expected_revision,
            binding,
            secret: self.runtime.controller_endpoint_editor.secret(),
        };
        Task::perform(
            async move {
                ingress
                    .execute(CommandIntent::ApplyControllerEndpoint { intent })
                    .await
                    .into_output()?
                    .into_controller_endpoint_applied()
            },
            |result| Message::ControllerPolicy(ControllerEndpointAction::Applied(result)),
        )
    }

    fn settle_controller_endpoint(
        &mut self,
        result: Result<ControllerEndpointWriteReceipt, Failure>,
    ) -> Task<Message> {
        match result {
            Ok(_receipt) => {
                self.runtime.controller_endpoint_editor.settle_applied();
                let message = Lang(self.shell.lang.as_str())
                    .tr("settings_controller_apply_success")
                    .into_owned();
                Task::done(Message::ShowToast(message, ToastStatus::Success))
            }
            Err(failure) => {
                self.runtime
                    .controller_endpoint_editor
                    .settle_failed(failure.message.clone());
                Task::done(Message::ShowToast(failure.message, ToastStatus::Error))
            }
        }
    }
}
