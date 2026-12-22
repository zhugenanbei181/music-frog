//! Runs the app directly on the machine's native backend (`cargo run`).
//!
//! With the `desktop-backend` feature the binary opens the shared desktop
//! product session for this surface and queues it as the surface host;
//! the root component installs it on the engine thread. A session that
//! fails to open is logged and the window still opens on the honest
//! unobserved state, without substituting a demo host.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(feature = "desktop-backend")]
use nsh_core::element::blocking;
use std::process::Termination;

#[cfg(feature = "desktop-backend")]
use infiltrator_contract::command::{CommandIntent, CommandResult};
#[cfg(feature = "desktop-backend")]
use infiltrator_contract::core_identity::CoreCommandRequest;
#[cfg(feature = "desktop-backend")]
use infiltrator_contract::surface::SurfaceKind;
#[cfg(feature = "desktop-backend")]
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
#[cfg(feature = "desktop-backend")]
use infiltrator_desktop::product::{DesktopProductSession, DesktopProductSessionHandle};
#[cfg(all(
    target_os = "linux",
    feature = "desktop-backend",
    feature = "capture-tools"
))]
use infiltrator_nsh::capture;
#[cfg(feature = "desktop-backend")]
use infiltrator_nsh::store::host_reply::{received_owner_result, unconfirmed_owner_result};
#[cfg(feature = "desktop-backend")]
use infiltrator_nsh::store::{NshHost, ProfileSnippetRequest, queue_host};
#[cfg(feature = "desktop-backend")]
use lurker_core_contract::error::{ErrorCode, Failure};
#[cfg(feature = "desktop-backend")]
use lurker_core_contract::identity::CoreScope;
#[cfg(feature = "desktop-backend")]
use lurker_core_ports::error::PortError;
#[cfg(feature = "desktop-backend")]
use lurker_core_ports::profile_document_codec::ProfileDocumentSnippetOutcome;
#[cfg(feature = "desktop-backend")]
use std::sync::Arc;

#[cfg(target_os = "linux")]
use nsh_platform_linux::{AppOptions, AppSource, Root, run_app};
#[cfg(target_os = "macos")]
use nsh_platform_macos::{AppOptions, AppSource, Root, run_app};
#[cfg(target_os = "windows")]
use nsh_platform_windows::{AppOptions, AppSource, Root, run_app};

/// Hold the session handle, not an application and pump captured at boot.
/// A profile switch can replace both. The UI only sends the *rendered*
/// fence; the application validates it again at command execution.
#[cfg(feature = "desktop-backend")]
struct DesktopNshHost {
    session: DesktopProductSessionHandle,
}

#[cfg(feature = "desktop-backend")]
fn unavailable(message: impl Into<String>) -> PortError {
    PortError::Rejected(Failure::new(ErrorCode::NotReady, message, true))
}

#[cfg(feature = "desktop-backend")]
#[async_trait::async_trait]
impl NshHost for DesktopNshHost {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        let session = self.session.clone();
        blocking(move || {
            session
                .binding()
                .map(|binding| binding.surface_pump.current())
                .map_err(|error| unavailable(error.to_string()))
        })
        .await
        .map_err(|error| unavailable(error.to_string()))?
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        let scope = self.read_snapshot().await?.core.scope();
        self.submit_rendered(scope, intent).await
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let scope =
            scope.ok_or_else(|| unavailable("No active Core identity has been observed"))?;
        let session = self.session.clone();
        // The tracked receiver is synchronous. DNS, update, and lifecycle
        // work must not block NSH's reactive/render thread.
        blocking(move || {
            let binding = session
                .binding()
                .map_err(|error| unavailable(error.to_string()))?;
            let (_, receiver) = binding
                .application
                .dispatch_scoped_tracked(CoreCommandRequest { scope, intent });
            received_owner_result(receiver.recv())
        })
        .await
        .map_err(|_| unconfirmed_owner_result())?
    }

    async fn insert_profile_snippet(
        &self,
        request: ProfileSnippetRequest,
    ) -> Result<ProfileDocumentSnippetOutcome, PortError> {
        let session = self.session.clone();
        blocking(
            move || -> Result<ProfileDocumentSnippetOutcome, PortError> {
                let binding = session
                    .binding()
                    .map_err(|error| unavailable(error.to_string()))?;
                binding
                    .application
                    .insert_profile_snippet(
                        &request.identity,
                        &request.content,
                        &request.snippet_id,
                        request.line,
                        request.column,
                    )
                    .map_err(PortError::Rejected)
            },
        )
        .await
        .map_err(|error| unavailable(error.to_string()))?
    }
}

#[cfg(feature = "desktop-backend")]
fn queue_desktop_host() -> Option<DesktopProductSessionHandle> {
    match DesktopProductSession::open(SurfaceKind::NshDesktop) {
        Ok(session) => {
            let session = session.into_shared();
            queue_host(Arc::new(DesktopNshHost {
                session: session.clone(),
            }));
            Some(session)
        }
        Err(error) => {
            log::error!("nsh desktop: product session failed to open: {error:#}");
            None
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn main() -> impl Termination {
    env_logger::init();
    #[cfg(all(
        target_os = "linux",
        feature = "desktop-backend",
        feature = "capture-tools"
    ))]
    if capture::requested() {
        return capture::run();
    }
    let session = queue_desktop_host();
    let exit = run_app(
        AppSource::Rust(Root::of::<infiltrator_nsh::App>()),
        AppOptions {
            title: SurfaceKind::NshDesktop.product_name().to_owned(),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            app_id: "com.musicfrog.infiltrator.shell".to_owned(),
            size: (1180, 780),
            ..Default::default()
        },
    );
    if let Some(session) = session
        && let Err(error) = session.close()
    {
        log::error!("nsh desktop: Core shutdown could not be confirmed: {error}");
    }
    exit
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
compile_error!(
    "Run this binary on macOS, Windows or Linux; use nsh run for iOS, Android and the web."
);
