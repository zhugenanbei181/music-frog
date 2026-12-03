//! Iced's typed consumer state for the persisted startup policy owner.
//!
//! The policy itself is owned by `SettingsApplication`. This state only keeps
//! the in-flight request token and the last authoritative readback; it never
//! derives a second startup fact from window or tray booleans.

use infiltrator_contract::startup_policy::{
    ExitSemantics, StartupCoreBehavior, StartupPathError, StartupPathPolicy, StartupPolicy,
    StartupPolicyIntent, StartupPolicyReadback, StartupPresentation,
};
use lurker_core_contract::error::{ErrorCode, Failure};

/// One user edit of the startup policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupPolicyEdit {
    Presentation(StartupPresentation),
    CoreBehavior(StartupCoreBehavior),
    ExitSemantics(ExitSemantics),
}

/// The startup policy's observation and write phases.
#[derive(Clone, Debug, Default)]
pub enum StartupPolicyPhase {
    #[default]
    Unobserved,
    Loading {
        token: u64,
    },
    Observed {
        readback: StartupPolicyReadback,
        write: StartupPolicyWritePhase,
    },
    Failed(Failure),
}

/// The explicit write phase inside a successful observation.
#[derive(Clone, Debug, Default)]
pub enum StartupPolicyWritePhase {
    #[default]
    Idle,
    Submitting {
        token: u64,
        policy: StartupPolicy,
    },
    Failed(Failure),
}

/// Surface-local request bookkeeping over the owner readback.
#[derive(Clone, Debug, Default)]
pub struct StartupPolicySurface {
    phase: StartupPolicyPhase,
    next_token: u64,
}

impl StartupPolicySurface {
    /// The complete typed phase, consumed by the settings view.
    pub fn phase(&self) -> &StartupPolicyPhase {
        &self.phase
    }

    /// The last authoritative readback, if one exists.
    pub fn readback(&self) -> Option<StartupPolicyReadback> {
        match &self.phase {
            StartupPolicyPhase::Observed { readback, .. } => Some(*readback),
            StartupPolicyPhase::Unobserved
            | StartupPolicyPhase::Loading { .. }
            | StartupPolicyPhase::Failed(_) => None,
        }
    }

    /// Whether an edit can be submitted now.
    pub fn can_edit(&self) -> bool {
        matches!(
            &self.phase,
            StartupPolicyPhase::Observed {
                write: StartupPolicyWritePhase::Idle | StartupPolicyWritePhase::Failed(_),
                ..
            }
        )
    }

    /// Whether the first readback has not been attempted yet.
    pub fn needs_initial_load(&self) -> bool {
        matches!(self.phase, StartupPolicyPhase::Unobserved)
    }

    /// Start a load unless one is already running or a readback is present.
    pub fn begin_load(&mut self) -> Option<u64> {
        match &self.phase {
            StartupPolicyPhase::Unobserved | StartupPolicyPhase::Failed(_) => {
                let token = self.issue_token();
                self.phase = StartupPolicyPhase::Loading { token };
                Some(token)
            }
            StartupPolicyPhase::Loading { .. } | StartupPolicyPhase::Observed { .. } => None,
        }
    }

    /// Accept exactly the load the owner answered.
    pub fn finish_load(
        &mut self,
        token: u64,
        result: Result<StartupPolicyReadback, Failure>,
    ) -> bool {
        let StartupPolicyPhase::Loading { token: current } = &self.phase else {
            return false;
        };
        if *current != token {
            return false;
        }
        self.phase = match result {
            Ok(readback) => StartupPolicyPhase::Observed {
                readback,
                write: StartupPolicyWritePhase::Idle,
            },
            Err(failure) => StartupPolicyPhase::Failed(failure),
        };
        true
    }

    /// Resolve one edit into the exact legal policy the owner may persist.
    pub fn next_policy(&self, edit: StartupPolicyEdit) -> Result<StartupPolicy, Failure> {
        let current = self
            .readback()
            .ok_or_else(|| {
                Failure::new(
                    ErrorCode::NotReady,
                    "Startup policy has not been observed",
                    true,
                )
            })?
            .policy;
        let path = match edit {
            StartupPolicyEdit::Presentation(presentation) => {
                // A hidden window cannot wait for a manual Core connection,
                // because no surface remains to issue it. Selecting the silent
                // path therefore carries the matching Core behaviour in the
                // same typed transition.
                let core = match (presentation, current.path.core) {
                    (StartupPresentation::HideWindow, StartupCoreBehavior::WaitForUser) => {
                        StartupCoreBehavior::ConnectActiveProfile
                    }
                    (_, core) => core,
                };
                StartupPathPolicy::new(presentation, core).map_err(startup_failure)?
            }
            StartupPolicyEdit::CoreBehavior(core) => {
                StartupPathPolicy::new(current.path.presentation, core).map_err(startup_failure)?
            }
            StartupPolicyEdit::ExitSemantics(exit) => {
                return Ok(StartupPolicy {
                    path: current.path,
                    exit,
                });
            }
        };
        Ok(StartupPolicy {
            path,
            exit: current.exit,
        })
    }

    /// Begin one write. Concurrent edits are rejected until the owner answers.
    pub fn begin_write(
        &mut self,
        policy: StartupPolicy,
    ) -> Result<(u64, StartupPolicyIntent), Failure> {
        if !self.can_edit() {
            return Err(Failure::new(
                ErrorCode::NotReady,
                "Startup policy is unobserved or a write is already in flight",
                true,
            ));
        }
        let token = self.issue_token();
        let StartupPolicyPhase::Observed { write, .. } = &mut self.phase else {
            return Err(Failure::new(
                ErrorCode::InvalidState,
                "Startup policy observation disappeared before the write began",
                false,
            ));
        };
        *write = StartupPolicyWritePhase::Submitting { token, policy };
        Ok((token, StartupPolicyIntent { policy }))
    }

    /// Accept exactly the write the owner answered.
    pub fn finish_write(
        &mut self,
        token: u64,
        result: Result<StartupPolicyReadback, Failure>,
    ) -> bool {
        let StartupPolicyPhase::Observed { readback, write } = &mut self.phase else {
            return false;
        };
        let StartupPolicyWritePhase::Submitting { token: current, .. } = write else {
            return false;
        };
        if *current != token {
            return false;
        }
        match result {
            Ok(persisted) => {
                *readback = persisted;
                *write = StartupPolicyWritePhase::Idle;
            }
            Err(failure) => {
                *write = StartupPolicyWritePhase::Failed(failure);
            }
        }
        true
    }

    /// Keep an edit that never reached the owner as an explicit failure.
    pub fn record_failure(&mut self, failure: Failure) {
        match &mut self.phase {
            StartupPolicyPhase::Observed { write, .. } => {
                *write = StartupPolicyWritePhase::Failed(failure);
            }
            StartupPolicyPhase::Unobserved
            | StartupPolicyPhase::Loading { .. }
            | StartupPolicyPhase::Failed(_) => {
                self.phase = StartupPolicyPhase::Failed(failure);
            }
        }
    }

    fn issue_token(&mut self) -> u64 {
        self.next_token = self.next_token.saturating_add(1);
        self.next_token
    }
}

fn startup_failure(error: StartupPathError) -> Failure {
    Failure::new(
        ErrorCode::InvalidInput,
        format!("invalid startup policy: {error:?}"),
        false,
    )
}

#[cfg(test)]
#[path = "../../tests/gui/startup_policy_tests.rs"]
mod tests;
