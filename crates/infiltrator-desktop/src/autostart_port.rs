//! Desktop adapter for the host-owned launch-at-login registration (CORE-098).
//!
//! The registration lives in the operating system — a per-user `Run` registry
//! entry on Windows, an XDG autostart desktop entry on Linux, a launchd agent
//! on macOS — so only this host adapter can read it back and only this host
//! adapter can create or remove it. Surfaces never touch the platform.

use async_trait::async_trait;
use infiltrator_ports::autostart::AutostartPort;
use lurker_core_ports::error::PortError;
use std::sync::Arc;

/// The autostart entry this product owns.
///
/// The name is part of the contract with the operating system: it is what the
/// entry is registered under, so it must not change between releases.
pub const AUTOSTART_ENTRY_NAME: &str = "MusicFrogInfiltrator";

/// Reads and writes the platform autostart registration.
pub struct DesktopAutostartPort {
    entry: Arc<str>,
}

impl Default for DesktopAutostartPort {
    fn default() -> Self {
        Self::new()
    }
}

impl DesktopAutostartPort {
    pub fn new() -> Self {
        Self {
            entry: Arc::from(AUTOSTART_ENTRY_NAME),
        }
    }
}

#[async_trait]
impl AutostartPort for DesktopAutostartPort {
    async fn enabled(&self) -> Result<bool, PortError> {
        Ok(infiltrator_shared::autostart::is_autostart_enabled(
            &self.entry,
        ))
    }

    async fn set_enabled(&self, enabled: bool) -> Result<(), PortError> {
        infiltrator_shared::autostart::set_autostart_enabled(&self.entry, enabled)
            .map_err(|error| PortError::Io(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_name_is_the_product_owned_registration() {
        assert_eq!(AUTOSTART_ENTRY_NAME, "MusicFrogInfiltrator");
        assert_eq!(
            DesktopAutostartPort::new().entry.as_ref(),
            AUTOSTART_ENTRY_NAME
        );
    }
}
