//! Readiness boundary for the Sync page projection and its historical targets.

use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::sync_snapshot::{SnapshotItemSnapshot, SyncPageSnapshot};
use lurker_core_contract::page::PageStatus;

pub(crate) fn ready_sync_page(snapshot: &SurfaceSnapshot) -> Option<&SyncPageSnapshot> {
    let sync = &snapshot.pages.sync;
    if sync.status != PageStatus::Ready {
        return None;
    }
    sync.data.as_ref()
}

pub(crate) fn ready_sync_history(snapshot: &SurfaceSnapshot) -> Option<&[SnapshotItemSnapshot]> {
    snapshot.core.scope()?;
    let page = ready_sync_page(snapshot)?;
    (page.history_status == PageStatus::Ready).then_some(page.snapshots.as_slice())
}
