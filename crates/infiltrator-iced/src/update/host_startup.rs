//! The desktop host's startup path on the Iced surface.
//!
//! The host owns the startup plan: this module only executes the typed
//! operations the plan hands out (the window operation, the Core
//! connection) and reports the Core-stop exit decision the host asks for.
//! It never derives a startup fact of its own.

use crate::state::AppState;
use crate::types::message::bus::Message;
use crate::types::message::host_startup::HostStartupAction;
use iced::Task;
use infiltrator_desktop::startup_host::{
    HostCoreStopDecision, HostExitPhase, HostStartupCoreAction, connect_active_profile,
    read_startup_policy,
};
use lurker_core_contract::error::{ErrorCode, Failure};
use tokio::task::spawn_blocking;

impl AppState {
    /// The results the desktop host reports about its startup path.
    pub(crate) fn update_host_startup(&mut self, action: HostStartupAction) -> Task<Message> {
        match action {
            HostStartupAction::CoreConnected(result) => match result {
                Ok(()) => {
                    self.refresh_tray();
                    Task::none()
                }
                Err(failure) => {
                    self.set_error(&failure);
                    Task::done(Message::ShowWindow)
                }
            },
            HostStartupAction::ExitSemanticsRead(result) => match result {
                Ok(exit) => match HostCoreStopDecision::from_exit_semantics(exit) {
                    HostCoreStopDecision::StayResident => Task::none(),
                    HostCoreStopDecision::ExitWithCore => self.update_ui(Message::Exit),
                },
                Err(failure) => {
                    // The host cannot know whether it may leave; it stays
                    // resident and reports the failed read.
                    self.set_error(&failure);
                    Task::none()
                }
            },
        }
    }

    /// Issue the Core action the host's startup plan owes.
    pub(crate) fn issue_host_core_action(&mut self) -> Task<Message> {
        if self.product_session.is_none() {
            // The Core owner is not composed yet; the action stays owed so the
            // host never loses it.
            return Task::none();
        }
        let Some(action) = self.host_startup.issue_core_action() else {
            return Task::none();
        };
        match action {
            HostStartupCoreAction::WaitForUser => Task::none(),
            HostStartupCoreAction::ConnectActiveProfile => self.connect_active_profile(),
        }
    }

    /// The host's decision when the Core stops.
    ///
    /// The persisted exit semantics decide, so a policy change takes effect
    /// without a restart. The host's own exit sequence already claimed the
    /// exit and is never restarted by the Core stop that follows it.
    pub(crate) fn evaluate_core_stop_exit(&mut self) -> Task<Message> {
        if !matches!(self.host_exit, HostExitPhase::Resident) {
            return Task::none();
        }
        Task::perform(read_startup_policy(), |result| {
            Message::HostStartup(HostStartupAction::ExitSemanticsRead(
                result.map(|policy| policy.exit),
            ))
        })
    }

    /// Connect the active profile through the host's Core owner.
    ///
    /// The owner resolves its own scope, so the startup path does not depend
    /// on a surface observation. The connection runs on a blocking worker
    /// because the owner call is synchronous.
    fn connect_active_profile(&self) -> Task<Message> {
        let Some(session) = self.product_session.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                spawn_blocking(move || connect_active_profile(&session))
                    .await
                    .map_err(|error| {
                        Failure::new(
                            ErrorCode::Internal,
                            format!("the host Core connection worker failed: {error}"),
                            false,
                        )
                    })
                    .and_then(|result| result)
            },
            |result| Message::HostStartup(HostStartupAction::CoreConnected(result)),
        )
    }
}

#[cfg(test)]
#[path = "../../tests/gui/host_startup_tests.rs"]
mod tests;
