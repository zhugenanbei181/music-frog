//! Outbound port definition for the host-owned autostart registration.
//!
//! The registration lives in the operating system, not in the product's
//! settings file: only the host can read it back and only the host can
//! create or remove it. Surfaces ask this port; they never touch the
//! platform themselves.

use async_trait::async_trait;
use lurker_core_ports::error::PortError;

#[async_trait]
pub trait AutostartPort: Send + Sync {
    /// Whether the application is currently registered to start automatically.
    async fn enabled(&self) -> Result<bool, PortError>;

    /// Registers or removes the autostart entry.
    async fn set_enabled(&self, enabled: bool) -> Result<(), PortError>;
}
