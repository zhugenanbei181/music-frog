//! Staged native validation and ownership of one child process. The temporary
//! home is kept until the exact child is reaped (not just signalled).

use crate::controller::Controller;
use crate::operations::Inventory;
use crate::profile::{ManagedProfile, configuration};
use crate::{invalid_state, verify_binary};
use lurker_core_contract::capability::Capability;
use lurker_core_contract::core_process::CoreProcessStartContext;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_ports::core_process::CoreProcessStartAdmission;
use lurker_core_ports::error::PortError;
use serde_json::Value;
use std::env::consts::{ARCH, OS};
#[cfg(unix)]
use std::fs::Permissions;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tempfile::{Builder, TempDir};
use tokio::fs;
use tokio::process::{Child, Command};
use tokio::time::timeout;

pub(super) fn host_target() -> Result<&'static str, PortError> {
    match (OS, ARCH) {
        ("linux", "x86_64") if cfg!(target_env = "gnu") => Ok("x86_64-unknown-linux-gnu"),
        ("linux", "aarch64") if cfg!(target_env = "gnu") => Ok("aarch64-unknown-linux-gnu"),
        ("macos", "x86_64") => Ok("x86_64-apple-darwin"),
        ("macos", "aarch64") => Ok("aarch64-apple-darwin"),
        ("windows", "x86_64") if cfg!(target_env = "msvc") => Ok("x86_64-pc-windows-msvc"),
        ("windows", "aarch64") if cfg!(target_env = "msvc") => Ok("aarch64-pc-windows-msvc"),
        _ => Err(PortError::unsupported(
            Capability::CoreLifecycle,
            "no standalone Concord build registered for this host",
        )),
    }
}

pub(super) struct Prepared {
    binary: PathBuf,
    home: TempDir,
    controller: Controller,
}

impl Prepared {
    pub(super) async fn validate(
        binary: &Path,
        work: &Path,
        profile: &ManagedProfile,
    ) -> Result<(), PortError> {
        // -t does not bind a socket. A syntactically valid address is enough;
        // the eventual launch always validates its own private copy again.
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, 9090));
        let prepared = Self::check(binary, work, profile, address).await?;
        prepared.home.close()?;
        Ok(())
    }

    pub(super) async fn for_launch(
        binary: &Path,
        work: &Path,
        profile: &ManagedProfile,
    ) -> Result<Self, PortError> {
        // Keep the OS-assigned port reserved through the native preflight.
        // The standalone API has no inherited-listener option.
        let reservation = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let prepared = Self::check(binary, work, profile, reservation.local_addr()?).await?;
        // A selection or a previous -t is not authority to start a replacement.
        verify_binary(binary, host_target()?).await?;
        drop(reservation);
        Ok(prepared)
    }

    async fn check(
        binary: &Path,
        work: &Path,
        profile: &ManagedProfile,
        address: SocketAddr,
    ) -> Result<Self, PortError> {
        verify_binary(binary, host_target()?).await?;
        fs::create_dir_all(work).await?;
        let mut directory = Builder::new();
        directory.prefix("concord-");
        #[cfg(unix)]
        directory.permissions(Permissions::from_mode(0o700));
        let home = directory.tempdir_in(work)?;
        let controller = Controller::new(address)?;
        let config = home.path().join("config.yaml");
        let guarded = controller.render(profile)?;
        let mut file = fs::OpenOptions::new();
        file.write(true).create_new(true);
        #[cfg(unix)]
        file.mode(0o600);
        let mut file = file.open(&config).await?;
        use tokio::io::AsyncWriteExt;
        file.write_all(guarded.as_bytes()).await?;
        file.flush().await?;
        drop(file);

        let prepared = Self {
            binary: binary.to_owned(),
            home,
            controller,
        };
        let output = timeout(
            Duration::from_secs(20),
            prepared
                .command()
                .arg("-t")
                .arg("-c")
                .arg(&config)
                .stdout(Stdio::piped())
                .output(),
        )
        .await
        .map_err(|_| PortError::Failed("Concord native check timed out".into()))??;
        // Concord can succeed after skipping nodes or rules. Reject behavioural
        // warnings rather than silently changing the requested traffic policy.
        if !output.status.success() {
            return Err(configuration("Concord -t rejected the profile"));
        }
        check_warnings(&output.stdout)?;
        Ok(prepared)
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.binary);
        command
            .current_dir(self.home.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        command
    }

    pub(super) fn launch(self, context: CoreProcessStartContext) -> Result<Phase, PortError> {
        let child = self
            .command()
            .arg("run")
            .arg("-c")
            .arg(self.home.path().join("config.yaml"))
            .arg("-d")
            .arg(self.home.path())
            .spawn()?;
        if child.id().is_none() {
            return Err(invalid_state("Concord did not report its process ID"));
        }
        Ok(Phase::Running(Box::new(Running {
            child,
            prepared: self,
            context,
            inventory: Inventory::Unobserved,
        })))
    }
}

pub(super) fn check_warnings(bytes: &[u8]) -> Result<(), PortError> {
    let result: Value = serde_json::from_slice(bytes)
        .map_err(|_| configuration("invalid Concord native check response"))?;
    let warnings = result["warnings"]
        .as_array()
        .ok_or_else(|| configuration("missing Concord native check verdict"))?;
    if result.get("error").is_some() || warnings.iter().any(|entry| entry["level"] != "info") {
        return Err(configuration(
            "Concord -t reported incompatible profile options; review the native warnings",
        ));
    }
    Ok(())
}

pub(super) enum Phase {
    Stopped,
    Running(Box<Running>),
    Exited,
}

pub(super) struct Running {
    child: Child,
    prepared: Prepared,
    context: CoreProcessStartContext,
    pub(super) inventory: Inventory,
}

impl Running {
    pub(super) fn pid(&self) -> Option<u32> {
        self.child.id()
    }

    pub(super) fn controller(&self) -> &Controller {
        &self.prepared.controller
    }

    pub(super) fn check_context(&self, scope: &CoreScope) -> Result<(), PortError> {
        match &self.context {
            CoreProcessStartContext::Managed {
                identity,
                generation,
                session_token,
            } if identity.same_instance(&scope.identity)
                && *generation == scope.generation
                && Some(*session_token) == scope.session_token =>
            {
                Ok(())
            }
            CoreProcessStartContext::Standalone { identity }
                if identity.same_instance(&scope.identity) && scope.session_token.is_none() =>
            {
                Ok(())
            }
            _ => Err(invalid_state(
                "Concord operation targets a stale activation",
            )),
        }
    }
}

impl Phase {
    fn refresh(&mut self) -> Result<(), PortError> {
        if let Self::Running(running) = self
            && running.child.try_wait()?.is_some()
        {
            *self = Self::Exited;
        }
        Ok(())
    }

    pub(super) fn running(&mut self) -> Result<&mut Running, PortError> {
        self.refresh()?;
        match self {
            Self::Running(running) => Ok(running),
            Self::Stopped | Self::Exited => Err(invalid_state("Concord is not running")),
        }
    }

    pub(super) fn admission(
        &mut self,
        context: &CoreProcessStartContext,
    ) -> Result<CoreProcessStartAdmission, PortError> {
        self.refresh()?;
        match self {
            Self::Running(running) if &running.context == context => {
                Ok(CoreProcessStartAdmission::ReuseExactOwnedProcess)
            }
            Self::Running(_) => Err(invalid_state(
                "Concord is already owned by another activation",
            )),
            Self::Stopped | Self::Exited => Ok(CoreProcessStartAdmission::LaunchNewProcess),
        }
    }

    pub(super) fn status(&mut self) -> Result<CoreLifecycle, PortError> {
        self.refresh()?;
        Ok(match self {
            Self::Stopped => CoreLifecycle::Stopped,
            Self::Running(_) => CoreLifecycle::Running,
            Self::Exited => CoreLifecycle::Failed,
        })
    }

    pub(super) async fn stop(&mut self) -> Result<(), PortError> {
        self.refresh()?;
        if let Self::Running(running) = self {
            // Never discard ownership on timeout, cancellation or wait error.
            // The child handle, not a PID file, provides terminal evidence.
            running.child.start_kill()?;
            timeout(Duration::from_secs(5), running.child.wait())
                .await
                .map_err(|_| PortError::Failed("Concord exit unconfirmed".into()))??;
        }
        *self = Self::Stopped;
        Ok(())
    }
}
