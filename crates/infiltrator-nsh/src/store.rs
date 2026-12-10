//! The surface's only state: the host's latest snapshot and the typed
//! intents the user asks for go through the functions here. Pages read and
//! change it only through these functions. A global is per surface, so each
//! headless test has its own.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::surface::SurfaceKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use lurker_core_ports::error::PortError;
use nsh_core::prelude::*;
use std::sync::{Arc, Mutex};

/// The host half of the surface: what the desktop composition injects.
///
/// The NSH binary installs one before mounting; headless tests install a
/// fake. A surface with no host installed renders the unobserved state and
/// refuses commands with `Unsupported` rather than inventing a fact.
#[async_trait]
pub trait NshHost: Send + Sync {
    /// Read the canonical snapshot. The host owns every business fact in it.
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError>;
    /// Submit one typed intent. The host owns its execution and readback.
    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError>;
}

/// The host slot plus the latest published snapshot, held behind one signal
/// so a page binding re-renders exactly when the host publishes.
#[derive(Clone, Default)]
pub struct NshHostState {
    host: Option<Arc<dyn NshHost>>,
    snapshot: Option<SurfaceSnapshot>,
}

impl NshHostState {
    /// The surface identity this host publishes. A snapshot authored for a
    /// different surface is refused at publish time; rendering it would put
    /// another surface's name on this window.
    pub const SURFACE: SurfaceKind = SurfaceKind::NshDesktop;

    pub fn new(host: Arc<dyn NshHost>) -> Self {
        Self {
            host: Some(host),
            snapshot: None,
        }
    }

    fn host(&self) -> Option<Arc<dyn NshHost>> {
        self.host.clone()
    }

    fn set_snapshot(&mut self, snapshot: SurfaceSnapshot) {
        debug_assert_eq!(snapshot.surface, Self::SURFACE);
        self.snapshot = Some(snapshot);
    }
}

fn state() -> Signal<NshHostState> {
    global::<NshHostState>()
}

/// Installs the host the desktop composition injects. Called once, before
/// the root mounts; a second install replaces the first, which is how a
/// headless test swaps fakes.
pub fn install_host(host: Arc<dyn NshHost>) {
    state().update(|state| {
        state.host = Some(host);
    });
}

/// The host queued from a non-engine thread (the binary's `main`).
/// Signals live on the engine thread, so `main` cannot install directly;
/// it queues here and the root component installs on the engine thread.
static QUEUED_HOST: Mutex<Option<Arc<dyn NshHost>>> = Mutex::new(None);

/// Queues the host for installation on the engine thread. Safe to call
/// from any thread before the app runs; a second queue replaces the first.
pub fn queue_host(host: Arc<dyn NshHost>) {
    *QUEUED_HOST.lock().unwrap() = Some(host);
}

/// Takes the queued host, installs it and kicks off the first snapshot
/// read. Runs inside the root component's effect: a no-op once no host
/// is queued, so headless starts without one stay unobserved.
pub(crate) fn install_queued_host() {
    let Some(host) = QUEUED_HOST.lock().unwrap().take() else {
        return;
    };
    install_host(host);
    spawn(async move {
        if let Err(error) = refresh().await {
            log::warn!("nsh surface: initial snapshot read failed: {error}");
        }
    });
}

/// Publishes the host's latest snapshot. Anything authored for another
/// surface is dropped with a warning: the surface never renders a foreign
/// read model under its own name.
pub fn publish_snapshot(snapshot: SurfaceSnapshot) {
    if snapshot.surface != NshHostState::SURFACE {
        log::warn!(
            "nsh surface: dropping a snapshot authored for {:?}; this surface is {:?}",
            snapshot.surface,
            NshHostState::SURFACE
        );
        return;
    }
    state().update(|state| state.set_snapshot(snapshot));
}

/// The latest published snapshot, tracked where it is read.
pub fn snapshot() -> Option<SurfaceSnapshot> {
    state().with(|state| state.snapshot.clone())
}

/// The snapshot's language preference, or the product default
/// (Simplified Chinese) when no snapshot has been published. Tracked
/// where it is read; pure formatting helpers take the returned locale
/// explicitly instead of reading the signal themselves.
pub(crate) fn locale() -> String {
    snapshot()
        .and_then(|snapshot| snapshot.language_settings.preference)
        .map(|preference| preference.as_setting().to_owned())
        .unwrap_or_else(|| "zh-CN".to_owned())
}

/// Resolves one shared-copy key in the snapshot's language, falling
/// back to the product default when no snapshot has been published.
/// Pages render through this so the surface holds no second copy table.
pub fn tr(key: &str) -> String {
    use infiltrator_shared::locales::{Lang, Localizer};
    let locale = locale();
    Lang(&locale).tr(key).into_owned()
}

/// Reads a fresh snapshot from the installed host and publishes it.
/// Without a host this is a typed `Unsupported`, so a caller can show it
/// instead of spinning forever.
pub async fn refresh() -> Result<(), PortError> {
    let Some(host) = state().with(|state| state.host()) else {
        return Err(no_host());
    };
    let snapshot = host.read_snapshot().await?;
    publish_snapshot(snapshot);
    Ok(())
}

/// Submits one typed intent to the installed host. The surface never
/// executes an intent itself; without a host the answer is `Unsupported`.
pub async fn dispatch(intent: CommandIntent) -> Result<CommandResult, PortError> {
    let Some(host) = state().with(|state| state.host()) else {
        return Err(no_host());
    };
    host.submit(intent).await
}

fn no_host() -> PortError {
    PortError::Failed("no host installed on the NSH surface".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::command::{CommandIntent, RequestId};
    use infiltrator_contract::surface::HostKind;
    use lurker_core_contract::error::Failure;
    use nsh_core::element::Runtime;
    use std::sync::Mutex;
    use tokio::runtime::Builder;

    struct FakeHost {
        submitted: Mutex<Vec<CommandIntent>>,
        snapshot_surface: Mutex<SurfaceKind>,
    }

    impl Default for FakeHost {
        fn default() -> Self {
            Self {
                submitted: Mutex::new(Vec::new()),
                snapshot_surface: Mutex::new(SurfaceKind::NshDesktop),
            }
        }
    }

    #[async_trait]
    impl NshHost for FakeHost {
        async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
            let surface = *self.snapshot_surface.lock().unwrap();
            Ok(SurfaceSnapshot::unavailable(
                surface,
                HostKind::Desktop,
                Failure::unsupported("fake host snapshot"),
            ))
        }

        async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
            self.submitted.lock().unwrap().push(intent);
            Ok(CommandResult::Completed {
                request_id: RequestId(1),
            })
        }
    }

    #[test]
    fn a_snapshot_for_another_surface_is_refused() {
        // Signals exist only inside a reactive runtime; enter one the way
        // the engine thread does, then drive the async surface from a
        // current-thread runtime so signal reads stay on this thread.
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let fake = Arc::new(FakeHost::default());
        *fake.snapshot_surface.lock().unwrap() = SurfaceKind::BevyDesktop;
        install_host(fake.clone() as Arc<dyn NshHost>);
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            refresh().await.unwrap();
            assert!(
                snapshot().is_none(),
                "a Bevy-authored snapshot must not render here"
            );
        });

        *fake.snapshot_surface.lock().unwrap() = SurfaceKind::NshDesktop;
        runtime.block_on(async {
            refresh().await.unwrap();
            assert_eq!(snapshot().unwrap().surface, SurfaceKind::NshDesktop);
            dispatch(CommandIntent::StartCore).await.unwrap();
        });
        assert_eq!(
            fake.submitted.lock().unwrap().len(),
            1,
            "the typed intent reaches the host exactly once"
        );
    }
}
