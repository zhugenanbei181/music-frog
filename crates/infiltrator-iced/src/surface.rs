//! Iced adapter for the shared 11-page surface read model.
//!
//! The existing Iced page state remains optimized for its Elm update loop,
//! but its canonical cross-surface input is now this contract projection.
//! Toolkit-specific fields may be derived from it; they must not replace it.

use crate::types::message::bus::Message;
use iced::futures::channel::mpsc;
use iced::futures::stream::BoxStream;
use iced::{Subscription, stream};
use infiltrator_application::surface_application::{SurfacePump, SurfacePumpBridge};
use infiltrator_contract::surface_snapshot::{PageId, SurfaceEvent, SurfaceSnapshot};
use infiltrator_contract::theme::ThemePreference;
use infiltrator_contract::theme_palette::ResolvedThemePalette;
use lurker_core_contract::page::PageStatus;
use std::hash::{Hash, Hasher};
use std::time::Duration;
use tokio::time::sleep;

#[derive(Clone, Debug, Default)]
pub struct SurfaceModel {
    latest: Option<SurfaceSnapshot>,
    /// The last published theme readback this surface has seen. The first
    /// observation only anchors the baseline (capture seeds and demo skins
    /// must not replay as switches); later published changes drive the shell.
    published_theme_baseline: Option<ResolvedThemePalette>,
}

/// Iced's thin adapter over the application pump. It only translates owned
/// snapshots into the existing Elm message bus; it does not own a runtime or
/// perform any page/business work.
#[derive(Clone)]
pub struct SurfaceBridge {
    bridge: SurfacePumpBridge,
    /// Keeps the application worker alive for a composed Iced host. A
    /// pull-only embedder can use [`Self::new`] and own the pump separately.
    _pump: Option<SurfacePump>,
}

impl SurfaceBridge {
    pub fn new(bridge: SurfacePumpBridge) -> Self {
        Self {
            bridge,
            _pump: None,
        }
    }

    /// Create the Iced adapter and retain the application pump handle for the
    /// lifetime of the Iced state. The worker itself remains application-owned.
    pub fn from_pump(pump: SurfacePump) -> Self {
        Self {
            bridge: pump.bridge(),
            _pump: Some(pump),
        }
    }

    pub fn drain_messages(&self) -> Vec<Message> {
        self.bridge
            .drain_events()
            .into_iter()
            .map(|event| match event {
                SurfaceEvent::SnapshotUpdated(snapshot) => {
                    Message::SurfaceSnapshotUpdated(Box::new(snapshot))
                }
            })
            .collect()
    }

    /// Initial read model installed by the product composition before Iced
    /// accepts user input. Later rebinding follows only accepted surface
    /// events in `AppState::apply_shared_surface_snapshot`.
    pub fn current_snapshot(&self) -> Option<SurfaceSnapshot> {
        self._pump.as_ref().map(SurfacePump::current)
    }

    /// Poll the bounded application bridge from Iced's declarative
    /// subscription system. The bridge is the only cross-thread input; no
    /// executor, task handle, or toolkit state crosses the application port.
    pub fn subscription(&self) -> Subscription<Message> {
        let input = SurfaceSubscriptionInput {
            identity: self.bridge.identity(),
            bridge: self.bridge.clone(),
        };
        Subscription::run_with(input, build_surface_stream)
    }
}

#[derive(Clone)]
struct SurfaceSubscriptionInput {
    identity: usize,
    bridge: SurfacePumpBridge,
}

impl Hash for SurfaceSubscriptionInput {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.identity.hash(state);
    }
}

fn build_surface_stream(input: &SurfaceSubscriptionInput) -> BoxStream<'static, Message> {
    let bridge = input.bridge.clone();
    let channel = stream::channel(64, move |mut output: mpsc::Sender<Message>| async move {
        loop {
            for message in bridge.drain_events().into_iter().map(|event| match event {
                SurfaceEvent::SnapshotUpdated(snapshot) => {
                    Message::SurfaceSnapshotUpdated(Box::new(snapshot))
                }
            }) {
                if output.try_send(message).is_err() {
                    return;
                }
            }
            sleep(Duration::from_millis(50)).await;
        }
    });
    Box::pin(channel)
}

impl SurfaceModel {
    /// Apply only newer revisions. A delayed task or stale host event can
    /// never overwrite a newer projection or a newer core session.
    pub fn apply(&mut self, snapshot: SurfaceSnapshot) -> bool {
        if self
            .latest
            .as_ref()
            .is_some_and(|current| !snapshot.is_newer_than(current))
        {
            return false;
        }
        self.latest = Some(snapshot);
        true
    }

    pub fn latest(&self) -> Option<&SurfaceSnapshot> {
        self.latest.as_ref()
    }

    /// Observe the published theme readback. The first published snapshot
    /// only anchors the baseline; a changed readback returns the settings
    /// owner's authoritative preference for the shell to mirror.
    pub fn observe_published_theme(
        &mut self,
        readback: &ResolvedThemePalette,
    ) -> Option<ThemePreference> {
        let Some(previous) = self.published_theme_baseline.as_ref() else {
            self.published_theme_baseline = Some(readback.clone());
            return None;
        };
        if *previous == *readback {
            return None;
        }
        self.published_theme_baseline = Some(readback.clone());
        Some(readback.preference)
    }

    pub fn revision(&self) -> u64 {
        self.latest.as_ref().map_or(0, |snapshot| snapshot.revision)
    }

    pub fn page_status(&self, page: PageId) -> Option<PageStatus> {
        self.latest
            .as_ref()
            .map(|snapshot| snapshot.page_status(page))
    }
}
