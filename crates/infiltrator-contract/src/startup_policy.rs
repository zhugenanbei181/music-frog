//! Typed startup-path policy and exit semantics.
//!
//! The window presentation and core connection behaviour form one legal
//! combination; exit semantics form another. Neither axis is encoded as a
//! pair of booleans, and a hidden window that waits for a manual core
//! connection is rejected rather than leaving an invisible process with no
//! useful action.

use serde::{Deserialize, Serialize};

/// Whether the first window is visible.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupPresentation {
    /// Show the main window as usual.
    #[default]
    ShowWindow,
    /// Start without showing the main window.
    HideWindow,
}

/// What the startup path does with the active core.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupCoreBehavior {
    /// Wait for the user to start the core explicitly.
    #[default]
    WaitForUser,
    /// Connect the active profile through the core owner.
    ConnectActiveProfile,
}

/// A validated startup path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupPathPolicy {
    /// First-window presentation.
    pub presentation: StartupPresentation,
    /// Core behaviour on startup.
    pub core: StartupCoreBehavior,
}

impl Default for StartupPathPolicy {
    fn default() -> Self {
        Self {
            presentation: StartupPresentation::ShowWindow,
            core: StartupCoreBehavior::WaitForUser,
        }
    }
}

/// Why a startup path was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupPathError {
    /// A hidden window cannot wait for a manual core connection; no surface
    /// would remain to issue it.
    HiddenWindowRequiresCore,
}

impl StartupPathPolicy {
    /// Validates one legal startup path.
    pub fn new(
        presentation: StartupPresentation,
        core: StartupCoreBehavior,
    ) -> Result<Self, StartupPathError> {
        if presentation == StartupPresentation::HideWindow
            && core == StartupCoreBehavior::WaitForUser
        {
            return Err(StartupPathError::HiddenWindowRequiresCore);
        }
        Ok(Self { presentation, core })
    }

    /// Whether this is the silent-start path.
    pub const fn is_silent(self) -> bool {
        matches!(self.presentation, StartupPresentation::HideWindow)
    }
}

/// What happens when the core stops or the last window closes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExitSemantics {
    /// Keep the host resident in the tray; the core may stop independently.
    #[default]
    StayResident,
    /// Exit the host together with the core.
    ExitWithCore,
}

/// The complete startup and exit policy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupPolicy {
    /// First-window and core connection behaviour.
    pub path: StartupPathPolicy,
    /// Exit behaviour.
    pub exit: ExitSemantics,
}

impl StartupPolicy {
    /// Validates a policy that may have come from a wire/TOML document.
    pub fn validate(self) -> Result<Self, StartupPathError> {
        StartupPathPolicy::new(self.path.presentation, self.path.core).map(|path| Self {
            path,
            exit: self.exit,
        })
    }
}

/// A typed request to persist one startup policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupPolicyIntent {
    /// The complete policy to publish.
    pub policy: StartupPolicy,
}

/// The authoritative persisted readback returned after a startup mutation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupPolicyReadback {
    /// The persisted policy.
    pub policy: StartupPolicy,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_window_requires_a_core_connection() {
        assert_eq!(
            StartupPathPolicy::new(
                StartupPresentation::HideWindow,
                StartupCoreBehavior::WaitForUser
            ),
            Err(StartupPathError::HiddenWindowRequiresCore)
        );
        assert_eq!(
            StartupPathPolicy::new(
                StartupPresentation::HideWindow,
                StartupCoreBehavior::ConnectActiveProfile
            )
            .expect("silent start"),
            StartupPathPolicy {
                presentation: StartupPresentation::HideWindow,
                core: StartupCoreBehavior::ConnectActiveProfile,
            }
        );
    }

    #[test]
    fn default_is_interactive_and_resident() {
        let policy = StartupPolicy::default();
        assert_eq!(policy.path, StartupPathPolicy::default());
        assert_eq!(policy.exit, ExitSemantics::StayResident);
        assert!(!policy.path.is_silent());
    }
}
