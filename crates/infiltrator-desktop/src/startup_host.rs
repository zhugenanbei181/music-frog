//! Typed desktop host startup path and exit semantics.
//!
//! The persisted startup policy is owned by `SettingsApplication`; this
//! module reads it and turns it into the three facts the host acts on: the
//! window operation, the Core action and the exit decision. A surface only
//! executes those typed operations — it never re-reads the policy and never
//! derives a second startup truth of its own.
//!
//! The host resolves the window operation before opening a window. The Core
//! action and orderly exit each have a one-shot transition.

use crate::product::{
    DesktopProductSessionAction, DesktopProductSessionActionFailure, DesktopProductSessionHandle,
};
use crate::storage;
use infiltrator_application::settings_application::SettingsApplication;
use infiltrator_contract::startup_policy::{
    ExitSemantics, StartupCoreBehavior, StartupPathError, StartupPathPolicy, StartupPolicy,
    StartupPresentation,
};
use lurker_core_contract::error::{ErrorCode, Failure};
use tokio::runtime::Builder;

/// The window operation the host asks its surface to perform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostWindowOperation {
    /// Present the main window as usual.
    Present,
    /// Keep the main window off screen while the host stays resident.
    Hide,
}

/// What the host does with the active profile on the startup path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostStartupCoreAction {
    /// Leave the Core stopped; a surface starts it when the user asks.
    WaitForUser,
    /// Connect the active profile through the Core owner.
    ConnectActiveProfile,
}

/// The host's startup plan: the operations the host performs before the
/// product is usable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostStartupPlan {
    window: HostWindowOperation,
    core: HostStartupCoreAction,
}

impl HostStartupPlan {
    /// The interactive, resident plan the host falls back to when the
    /// persisted policy cannot be read or does not describe a legal path.
    pub const fn interactive() -> Self {
        Self {
            window: HostWindowOperation::Present,
            core: HostStartupCoreAction::WaitForUser,
        }
    }

    /// The plan for one persisted policy.
    ///
    /// A hidden window cannot wait for a manual Core connection: no surface
    /// would remain to issue it. The contract already rejects that
    /// combination, and the host refuses it here as well instead of starting
    /// a path no surface could complete.
    pub fn from_policy(policy: StartupPolicy) -> Result<Self, StartupPathError> {
        let path = StartupPathPolicy::new(policy.path.presentation, policy.path.core)?;
        Ok(Self {
            window: match path.presentation {
                StartupPresentation::ShowWindow => HostWindowOperation::Present,
                StartupPresentation::HideWindow => HostWindowOperation::Hide,
            },
            core: match path.core {
                StartupCoreBehavior::WaitForUser => HostStartupCoreAction::WaitForUser,
                StartupCoreBehavior::ConnectActiveProfile => {
                    HostStartupCoreAction::ConnectActiveProfile
                }
            },
        })
    }

    /// The window operation the plan asks for.
    pub const fn window_operation(self) -> HostWindowOperation {
        self.window
    }

    /// The Core action the plan asks for.
    pub const fn core_action(self) -> HostStartupCoreAction {
        self.core
    }
}

/// The host's Core startup phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostCoreStartupPhase {
    /// The plan waits for the user to start the Core.
    WaitingForUser,
    /// The plan connects the active profile; the action waits for the Core
    /// owner the host composes.
    AwaitingOwner,
    /// The Core action was issued.
    Connecting,
}

/// The desktop host's startup coordinator.
///
/// It tracks the Core action until the owner is ready to receive it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DesktopHostStartup {
    core: HostCoreStartupPhase,
}

impl DesktopHostStartup {
    /// The coordinator for one plan.
    pub fn new(plan: HostStartupPlan) -> Self {
        Self {
            core: match plan.core_action() {
                HostStartupCoreAction::WaitForUser => HostCoreStartupPhase::WaitingForUser,
                HostStartupCoreAction::ConnectActiveProfile => HostCoreStartupPhase::AwaitingOwner,
            },
        }
    }

    /// The Core phase.
    pub const fn core_phase(&self) -> HostCoreStartupPhase {
        self.core
    }

    /// Claim the Core action the plan owes.
    ///
    /// The action is returned exactly once; a later call has nothing left to
    /// issue.
    pub fn issue_core_action(&mut self) -> Option<HostStartupCoreAction> {
        match self.core {
            HostCoreStartupPhase::AwaitingOwner => {
                self.core = HostCoreStartupPhase::Connecting;
                Some(HostStartupCoreAction::ConnectActiveProfile)
            }
            HostCoreStartupPhase::WaitingForUser | HostCoreStartupPhase::Connecting => None,
        }
    }
}

/// What the host does when the Core stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostCoreStopDecision {
    /// The host stays resident in the tray.
    StayResident,
    /// The host leaves in an orderly way together with the Core.
    ExitWithCore,
}

impl HostCoreStopDecision {
    /// The decision the persisted exit semantics ask for.
    pub const fn from_exit_semantics(exit: ExitSemantics) -> Self {
        match exit {
            ExitSemantics::StayResident => Self::StayResident,
            ExitSemantics::ExitWithCore => Self::ExitWithCore,
        }
    }
}

/// The host's exit phase.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HostExitPhase {
    /// The host is running and leaves when the persisted exit semantics ask.
    #[default]
    Resident,
    /// The host claimed the orderly exit and is leaving.
    Exiting,
}

/// The outcome of claiming the orderly exit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostExitClaim {
    /// This call claimed the exit; the host must leave now.
    Claimed,
    /// Another exit sequence already claimed the exit.
    AlreadyClaimed,
}

impl HostExitPhase {
    /// Claim the orderly exit.
    ///
    /// Only the first claim wins, so the Core stop that follows the host's
    /// own exit sequence cannot start a second one.
    pub fn claim_exit(&mut self) -> HostExitClaim {
        match self {
            Self::Resident => {
                *self = Self::Exiting;
                HostExitClaim::Claimed
            }
            Self::Exiting => HostExitClaim::AlreadyClaimed,
        }
    }
}

/// Reads the persisted startup policy through the settings owner.
///
/// The host reads the policy before it presents its first window, and again
/// whenever it needs the exit semantics at a decision point; the host never
/// keeps a second copy of the persisted policy.
pub async fn read_startup_policy() -> Result<StartupPolicy, Failure> {
    let store = storage::settings_store().await.map_err(|error| {
        Failure::new(
            ErrorCode::Storage,
            format!("open the settings store for the startup policy: {error}"),
            true,
        )
    })?;
    SettingsApplication::new(store)
        .startup_policy()
        .await
        .map(|readback| readback.policy)
}

/// The startup plan the host applies before it presents its first window.
///
/// The read is synchronous because the plan decides whether the first
/// window is created at all; a host that cannot read the policy starts the
/// interactive path and reports the failure instead of guessing.
pub fn read_startup_plan_blocking() -> Result<HostStartupPlan, Failure> {
    let executor = Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .map_err(|error| {
            Failure::new(
                ErrorCode::Internal,
                format!("start the host bootstrap runtime: {error}"),
                false,
            )
        })?;
    let policy = executor.block_on(read_startup_policy())?;
    HostStartupPlan::from_policy(policy).map_err(|error| {
        Failure::new(
            ErrorCode::InvalidInput,
            format!("the persisted startup policy is not a legal path: {error:?}"),
            false,
        )
    })
}

/// Connect the active profile through the desktop Core owner.
///
/// The host owns the Core start on the startup path: the owner resolves its
/// own scope, so the startup does not wait for a surface observation. The
/// call is synchronous because the owner command blocks until the Core
/// answers, so a host runs it on a blocking worker.
pub fn connect_active_profile(session: &DesktopProductSessionHandle) -> Result<(), Failure> {
    session
        .apply(DesktopProductSessionAction::StartCore)
        .map(|_| ())
        .map_err(|error| match error {
            DesktopProductSessionActionFailure::Core(failure)
            | DesktopProductSessionActionFailure::SessionUnavailable(failure) => failure,
            DesktopProductSessionActionFailure::OwnerSwitch(failure) => {
                Failure::new(ErrorCode::NotReady, failure.to_string(), true)
            }
        })
}
