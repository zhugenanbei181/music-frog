//! Iced's typed edit state over the shared controller policy owner.
//!
//! The endpoint, secret presence and revision stay in
//! `ControllerEndpointApplication`. This state only carries the transient port
//! draft and the one in-flight write phase; it never stores secret material.

use infiltrator_contract::controller_policy::ControllerSecretIntent;

/// The port shown by the settings editor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ControllerPortDraft {
    /// Follow the owner's latest readback.
    #[default]
    FollowReadback,
    /// The user is editing this text.
    Editing(String),
}

/// The one write phase of the controller editor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ControllerEndpointWritePhase {
    #[default]
    Idle,
    Applying,
    Failed(String),
}

/// Transient Iced state for editing controller policy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ControllerEndpointEditor {
    port: ControllerPortDraft,
    secret: ControllerSecretIntent,
    phase: ControllerEndpointWritePhase,
}

impl ControllerEndpointEditor {
    /// The text the port input renders, using the owner readback until the
    /// user starts editing.
    pub fn port_text(&self, observed: Option<u16>) -> String {
        match &self.port {
            ControllerPortDraft::FollowReadback => {
                observed.map(|port| port.to_string()).unwrap_or_default()
            }
            ControllerPortDraft::Editing(text) => text.clone(),
        }
    }

    /// Start editing the port from the current visible value.
    pub fn edit_port(&mut self, value: String) {
        self.port = ControllerPortDraft::Editing(value);
    }

    /// The secret policy handle selected by the user.
    pub const fn secret(&self) -> ControllerSecretIntent {
        self.secret
    }

    /// Select one secret policy handle.
    pub fn select_secret(&mut self, secret: ControllerSecretIntent) {
        self.secret = secret;
    }

    /// The current write phase.
    pub const fn phase(&self) -> &ControllerEndpointWritePhase {
        &self.phase
    }

    /// Whether a write is already in flight.
    pub const fn is_applying(&self) -> bool {
        matches!(self.phase, ControllerEndpointWritePhase::Applying)
    }

    /// Parse the visible port into a validated non-zero binding port.
    pub fn binding_port(&self, observed: Option<u16>) -> Result<u16, String> {
        let raw = self.port_text(observed);
        let port = raw
            .trim()
            .parse::<u16>()
            .map_err(|_| "controller port must be a number from 1 to 65535".to_owned())?;
        if port == 0 {
            return Err("controller port must be non-zero".to_owned());
        }
        Ok(port)
    }

    /// Enter the single in-flight write phase.
    pub fn begin_apply(&mut self) -> Result<(), String> {
        if self.is_applying() {
            return Err("a controller write is already in flight".to_owned());
        }
        self.phase = ControllerEndpointWritePhase::Applying;
        Ok(())
    }

    /// Follow the owner readback after a confirmed write.
    pub fn settle_applied(&mut self) {
        self.port = ControllerPortDraft::FollowReadback;
        self.secret = ControllerSecretIntent::Preserve;
        self.phase = ControllerEndpointWritePhase::Idle;
    }

    /// Keep the draft visible after a refusal so it can be corrected.
    pub fn settle_failed(&mut self, message: impl Into<String>) {
        self.phase = ControllerEndpointWritePhase::Failed(message.into());
    }
}

#[cfg(test)]
#[path = "../../tests/gui/controller_policy_tests.rs"]
mod tests;
