//! Host-provided diagnostics and bootstrap port.

use async_trait::async_trait;
use infiltrator_contract::doctor::{
    BootstrapReport, DoctorCheckMeta, DoctorFixReport, DoctorReport, DoctorStatus,
};
use lurker_core_contract::identity::EngineId;
use lurker_core_ports::error::PortError;
use std::future::Future;
use std::pin::Pin;

#[async_trait]
pub trait DoctorPort: Send + Sync {
    async fn run(&self, filter: Option<String>) -> Result<DoctorReport, PortError>;
    async fn fix(&self, filter: Option<String>) -> Result<DoctorFixReport, PortError>;
    fn list_checks(&self) -> Vec<DoctorCheckMeta>;
    fn explain(&self, check_id: &str) -> Result<DoctorCheckMeta, PortError>;
    async fn bootstrap(&self) -> Result<BootstrapReport, PortError>;
}

/// Read-only binary availability facts. The Doctor owns the check ID and
/// category; a host-supplied probe only supplies this one check's outcome.
pub struct BinaryAvailability {
    pub status: DoctorStatus,
    pub summary: String,
    pub detail: Option<String>,
    pub hint: Option<String>,
}

/// Read-only asset check for an optional engine. Invoked only when the
/// persisted active profile belongs to this engine and the filter includes
/// the existing binary availability check.
pub trait SelectedBinaryProbe: Send + Sync {
    fn engine_id(&self) -> EngineId;
    fn observe(&self) -> Pin<Box<dyn Future<Output = BinaryAvailability> + Send + '_>>;
}
