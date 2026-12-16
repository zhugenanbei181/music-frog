#![warn(missing_docs)]
//! Desktop driver for the standalone Concord binary. Construction is pure;
//! only an explicit validation or start runs the pinned executable. The
//! selected profile is never rewritten in the product's profile store.

mod controller;
mod operations;
mod profile;
mod runtime;

use crate::controller::Controller;
use crate::operations::Actions;
use crate::profile::ManagedProfile;
use crate::runtime::{Phase, Prepared};
use async_trait::async_trait;
use lurker_core_contract::capability::Capability;
use lurker_core_contract::core_process::CoreProcessStartContext;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreVersion, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::profile_document::DocumentValidation;
use lurker_core_contract::profile_document_identity::{ProfileFormatId, ProfileSchemaVersion};
use lurker_core_ports::core_process::{CoreProcess, CoreProcessStartAdmission, CoreReadiness};
use lurker_core_ports::engine_backend::{EngineBackendOwnerScopeBinding, EngineOperationPorts};
use lurker_core_ports::error::PortError;
use lurker_core_ports::profile_document_codec::{
    ProfileDocumentCodecPort, ProfileDocumentCodecScope,
};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::fs::File;
use tokio::io::AsyncReadExt;
use tokio::sync::Mutex;

/// Version reported by /version. The release rebuild suffix is not on the wire.
pub const VERSION: &str = "v0.1.0";
/// Native profile format, never aliased to another engine's YAML namespace.
pub const PROFILE_FORMAT: &str = "concord-yaml";
/// Schema revision of the opaque Concord profile document.
pub const PROFILE_SCHEMA_VERSION: u32 = 1;

/// Standalone binary filename and lowercase SHA-256, not the archive digest.
/// Source: https://github.com/concord-net/concord/releases/tag/v0.1.0%2B3
pub fn official_asset(target: &str) -> Option<(&'static str, &'static str)> {
    match target {
        "x86_64-unknown-linux-gnu" => Some((
            "concord-v0.1.0.3-x86_64-unknown-linux-gnu",
            "37e26a3c11c7ab8f7a0696561b5fca315f954bd4b8595209df9173caf75c740b",
        )),
        "aarch64-unknown-linux-gnu" => Some((
            "concord-v0.1.0.3-aarch64-unknown-linux-gnu",
            "b0262ae8cb566a271b1ba92932c41fe6aed8799af6a22471bd5d47bb41a922a6",
        )),
        "x86_64-apple-darwin" => Some((
            "concord-v0.1.0.3-x86_64-apple-darwin",
            "5adf269199faeab00b57c66a20c6298527698713043d36d578834fae277b5221",
        )),
        "aarch64-apple-darwin" => Some((
            "concord-v0.1.0.3-aarch64-apple-darwin",
            "80e886673a92ea166bdbc051e588ea3227217ca4557d0fa80c7cd10379750613",
        )),
        "x86_64-pc-windows-msvc" => Some((
            "concord-v0.1.0.3-x86_64-pc-windows-msvc.exe",
            "6ddccdbb94b4fb5de537ea2f649142a4fca306826711729fd099ef42cbb94d42",
        )),
        "aarch64-pc-windows-msvc" => Some((
            "concord-v0.1.0.3-aarch64-pc-windows-msvc.exe",
            "f3657035e4c0342a0e29c26c74149dca94a3f0b8df9bd9f17848c91003ec1043",
        )),
        _ => None,
    }
}

/// Authenticate one complete standalone executable for the specified Rust
/// target. Never infer support from a filename, archive or version string.
pub async fn verify_binary(path: &Path, target: &str) -> Result<(), PortError> {
    let (_, expected) = official_asset(target).ok_or_else(|| {
        PortError::unsupported(
            Capability::CoreLifecycle,
            "no Concord binary for this target",
        )
    })?;
    if !path.metadata()?.is_file() {
        return Err(PortError::Failed("Concord requires a regular file".into()));
    }
    let mut file = File::open(path).await?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 128 * 1024];
    loop {
        let count = file.read(&mut buffer).await?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    if hex(&hasher.finalize()) != expected {
        return Err(PortError::PermissionDenied(
            "Concord binary SHA-256 mismatch".into(),
        ));
    }
    Ok(())
}

/// Pure YAML syntax and document shape checks. Native compatibility is checked
/// separately by [`ConcordProcess::validate_profile`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ConcordProfileDocumentCodec;

impl ProfileDocumentCodecPort for ConcordProfileDocumentCodec {
    fn scope(&self) -> ProfileDocumentCodecScope {
        ProfileDocumentCodecScope {
            engine_id: EngineId::concord(),
            format_id: ProfileFormatId::new(PROFILE_FORMAT).expect("static Concord format"),
            schema_version: ProfileSchemaVersion::new(PROFILE_SCHEMA_VERSION)
                .expect("positive Concord schema version"),
        }
    }

    fn inspect(&self, bytes: &[u8]) -> Result<DocumentValidation, PortError> {
        Ok(match profile::parse(bytes) {
            Ok(_) => DocumentValidation::Valid,
            Err(diagnostic) => DocumentValidation::Invalid {
                diagnostics: vec![diagnostic],
            },
        })
    }
}

/// Single owner of a Concord process, including its in-memory controller
/// credentials and its private, per-launch directory. Share this same object
/// between the process and readiness ports of one backend.
pub struct ConcordProcess {
    binary: PathBuf,
    work_dir: PathBuf,
    profile: ManagedProfile,
    identity: CoreIdentity,
    phase: Mutex<Phase>,
}

impl ConcordProcess {
    /// Resolve a selected, immutable profile without file, network or process I/O.
    pub fn new(
        binary_path: PathBuf,
        work_dir: PathBuf,
        profile: Vec<u8>,
        instance_id: CoreInstanceId,
    ) -> Result<Self, PortError> {
        if !binary_path.is_absolute() || !work_dir.is_absolute() {
            return Err(PortError::Rejected(Failure::new(
                ErrorCode::InvalidInput,
                "Concord paths must be absolute",
                false,
            )));
        }
        Ok(Self {
            binary: binary_path,
            work_dir,
            profile: ManagedProfile::new(&profile)?,
            identity: CoreIdentity::new(EngineId::concord(), instance_id, None),
            phase: Mutex::new(Phase::Stopped),
        })
    }

    /// Check the exact proposed runtime document offline with `concord -t`
    /// before committing an engine switch. Never starts a proxy listener.
    pub async fn validate_profile(&self) -> Result<(), PortError> {
        Prepared::validate(&self.binary, &self.work_dir, &self.profile).await
    }

    /// Compose scoped controls. They remain unavailable until the owning Core
    /// has attached its scope source through the neutral backend bundle.
    pub fn operations(self: &Arc<Self>) -> EngineOperationPorts {
        let binding = Arc::new(EngineBackendOwnerScopeBinding::new(EngineId::concord()));
        let actions = Arc::new(Actions::new(self.clone(), binding.clone()));
        EngineOperationPorts::available(actions.clone(), actions, binding)
    }

    fn ensure_instance(&self, context: &CoreProcessStartContext) -> Result<(), PortError> {
        if let CoreProcessStartContext::Managed { session_token, .. } = context
            && !session_token.is_valid()
        {
            return Err(invalid_state("Concord requires a live managed session"));
        }
        if !context.identity().same_instance(&self.identity) {
            return Err(invalid_state(
                "Concord start targets another engine or instance",
            ));
        }
        Ok(())
    }

    async fn observe(&self) -> Result<(String, CoreVersion), PortError> {
        let mut phase = self.phase.lock().await;
        let controller: &Controller = phase.running()?.controller();
        let endpoint = controller.endpoint();
        let version = controller.version().await?;
        phase.running()?;
        Ok((endpoint, version))
    }
}

#[async_trait]
impl CoreProcess for ConcordProcess {
    fn core_identity(&self) -> Option<CoreIdentity> {
        Some(self.identity.clone())
    }

    async fn prepare_start(
        &self,
        context: &CoreProcessStartContext,
    ) -> Result<CoreProcessStartAdmission, PortError> {
        self.ensure_instance(context)?;
        self.phase.lock().await.admission(context)
    }

    async fn start(&self, context: CoreProcessStartContext) -> Result<(), PortError> {
        self.ensure_instance(&context)?;
        let mut phase = self.phase.lock().await;
        match phase.admission(&context)? {
            CoreProcessStartAdmission::ReuseExactOwnedProcess => return Ok(()),
            CoreProcessStartAdmission::LaunchNewProcess => {}
        }
        let prepared = Prepared::for_launch(&self.binary, &self.work_dir, &self.profile).await?;
        *phase = prepared.launch(context)?;
        Ok(())
    }

    async fn stop(&self) -> Result<(), PortError> {
        self.phase.lock().await.stop().await
    }

    async fn status(&self) -> Result<CoreLifecycle, PortError> {
        self.phase.lock().await.status()
    }

    fn controller_endpoint(&self) -> Option<String> {
        let mut phase = self.phase.try_lock().ok()?;
        Some(phase.running().ok()?.controller().endpoint())
    }

    async fn pid(&self) -> Option<u32> {
        self.phase.lock().await.running().ok()?.pid()
    }
}

#[async_trait]
impl CoreReadiness for ConcordProcess {
    async fn probe(&self) -> Result<String, PortError> {
        self.observe().await.map(|(endpoint, _)| endpoint)
    }

    async fn active_core_version(&self) -> Result<Option<CoreVersion>, PortError> {
        self.observe().await.map(|(_, version)| Some(version))
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(encoded, "{byte:02x}").expect("writing to a string cannot fail");
    }
    encoded
}

fn invalid_state(message: &'static str) -> PortError {
    PortError::Rejected(Failure::new(ErrorCode::InvalidState, message, false))
}

#[cfg(test)]
mod tests;
