//! Runs the app directly on the machine's native backend (`cargo run`).
//!
//! With the `desktop-backend` feature the binary opens the shared desktop
//! product session for this surface and queues it as the surface host;
//! the root component installs it on the engine thread. A session that
//! fails to open is logged and the window still opens on the honest
//! unobserved state, exactly as the Iced composition keeps its window.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use std::process::Termination;

#[cfg(feature = "desktop-backend")]
use infiltrator_application::core_application::CoreApplication;
#[cfg(feature = "desktop-backend")]
use infiltrator_application::surface_application::SurfacePump;
#[cfg(feature = "desktop-backend")]
use infiltrator_contract::command::{CommandIntent, CommandResult};
#[cfg(feature = "desktop-backend")]
use infiltrator_contract::core_identity::CoreCommandRequest;
#[cfg(feature = "desktop-backend")]
use infiltrator_contract::surface::SurfaceKind;
#[cfg(feature = "desktop-backend")]
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
#[cfg(feature = "desktop-backend")]
use infiltrator_desktop::product::DesktopProductSession;
#[cfg(feature = "desktop-backend")]
use infiltrator_nsh::store::{NshHost, queue_host};
#[cfg(feature = "desktop-backend")]
use lurker_core_contract::error::{ErrorCode, Failure};
#[cfg(feature = "desktop-backend")]
use lurker_core_ports::error::PortError;
#[cfg(feature = "desktop-backend")]
use std::sync::Arc;

#[cfg(target_os = "linux")]
use nsh_platform_linux::{AppOptions, AppSource, Root, run_app};
#[cfg(target_os = "macos")]
use nsh_platform_macos::{AppOptions, AppSource, Root, run_app};
#[cfg(target_os = "windows")]
use nsh_platform_windows::{AppOptions, AppSource, Root, run_app};

/// The binary's host: snapshots come off the session's surface pump and
/// typed intents go through the shared application under the snapshot's
/// own core scope, the same dispatch the Slint host performs. The session
/// itself is held here so its owners outlive the window.
#[cfg(feature = "desktop-backend")]
struct DesktopNshHost {
    application: Arc<CoreApplication>,
    pump: SurfacePump,
    _session: Arc<DesktopProductSession>,
}

#[cfg(feature = "desktop-backend")]
#[async_trait::async_trait]
impl NshHost for DesktopNshHost {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.pump.current())
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        let rejected = |failure: Failure| PortError::Rejected(failure);
        let scope = self.pump.current().core.scope().ok_or_else(|| {
            rejected(Failure::new(
                ErrorCode::NotReady,
                "The shared owner has not published an active Core identity",
                true,
            ))
        })?;
        let (request_id, receiver) = self
            .application
            .dispatch_scoped_tracked(CoreCommandRequest { scope, intent });
        let outcome = receiver.recv().map_err(|_| {
            rejected(Failure::new(
                ErrorCode::Internal,
                format!("Core command {request_id:?} ended without a result"),
                true,
            ))
        })?;
        match outcome.result {
            CommandResult::Rejected { failure, .. } => Err(rejected(failure)),
            result => Ok(result),
        }
    }
}

#[cfg(feature = "desktop-backend")]
fn queue_desktop_host() {
    match DesktopProductSession::open(SurfaceKind::NshDesktop) {
        Ok(session) => {
            let session = Arc::new(session);
            let host = DesktopNshHost {
                application: session.application(),
                pump: session.surface_pump(),
                _session: session,
            };
            queue_host(Arc::new(host));
        }
        Err(error) => {
            log::error!("nsh desktop: product session failed to open: {error:#}");
        }
    }
}

#[cfg(not(feature = "desktop-backend"))]
fn queue_desktop_host() {}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn main() -> impl Termination {
    env_logger::init();
    queue_desktop_host();
    run_app(
        AppSource::Rust(Root::of::<infiltrator_nsh::App>()),
        AppOptions {
            title: "Shell".to_owned(),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            app_id: "com.musicfrog.infiltrator.shell".to_owned(),
            size: (1180, 780),
            ..Default::default()
        },
    )
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
compile_error!(
    "Run this binary on macOS, Windows or Linux; use nsh run for iOS, Android and the web."
);
