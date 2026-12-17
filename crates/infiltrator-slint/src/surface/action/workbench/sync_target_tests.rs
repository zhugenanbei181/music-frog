//! This test resolves a target only. It does not open, dispatch, or confirm a restore.

use super::sync_restore_target;
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::sync::SyncStatus;
use infiltrator_contract::sync_snapshot::{SnapshotItemSnapshot, SyncPageSnapshot};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
use lurker_core_contract::page::{PageData, PageStatus};

#[test]
fn sync_target_needs_ready_history_on_the_current_core() {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SurfaceKind::SlintDesktop,
        HostKind::Desktop,
        Failure::unsupported("fixture owner"),
    );
    snapshot.pages.sync = PageData::ready(SyncPageSnapshot {
        status: SyncStatus::Configured,
        server_url: String::new(),
        username: String::new(),
        last_sync: None,
        auto_sync: false,
        conflict: None,
        snapshots: vec![SnapshotItemSnapshot {
            profile: "fixture-profile".into(),
            id: "fixture-snapshot".into(),
            timestamp: String::new(),
            device: String::new(),
            size_bytes: None,
        }],
        history_status: PageStatus::Ready,
    });
    let lookup =
        |snapshot: &SurfaceSnapshot| sync_restore_target(Some(snapshot), "fixture-snapshot");
    assert_eq!(lookup(&snapshot).unwrap_err().code, ErrorCode::NotReady);

    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("slint-sync-lookup-fixture").unwrap(),
        None,
    ));
    snapshot.core.generation = 1;
    let target = lookup(&snapshot).unwrap();
    assert_eq!(target.profile, "fixture-profile");
    assert_eq!(target.snapshot_id, "fixture-snapshot");
    assert_eq!(
        sync_restore_target(Some(&snapshot), "not-published")
            .unwrap_err()
            .code,
        ErrorCode::NotReady,
    );

    let failed = PageStatus::Failed {
        failure: Failure::new(ErrorCode::Storage, "synthetic read failure", true),
    };
    let mut failed_history = snapshot.clone();
    failed_history
        .pages
        .sync
        .data
        .as_mut()
        .unwrap()
        .history_status = failed.clone();
    assert_eq!(
        lookup(&failed_history).unwrap_err().code,
        ErrorCode::NotReady
    );

    snapshot.pages.sync.status = failed;
    assert_eq!(lookup(&snapshot).unwrap_err().code, ErrorCode::NotReady);
}
