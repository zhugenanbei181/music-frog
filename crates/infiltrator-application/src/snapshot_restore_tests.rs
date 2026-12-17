//! test-intent: behavior
//! Real port effects prove frozen review, cancellation, permissions and source comparison.
use super::*;
use crate::profile_application::ProfileRuntimeAccess;
use infiltrator_contract::snapshot_restore::SnapshotRestoreCancelDisposition;
use lurker_core_contract::active_profile_reference::ActiveProfileReferenceRevision;
use lurker_core_contract::active_profile_reference::ActiveProfileReferenceState;
fn fixture() -> (
    SnapshotApplication,
    Arc<FakeProfileStore>,
    Arc<FakeSnapshotStore>,
) {
    let profiles = Arc::new(FakeProfileStore::with_profile(
        "main",
        "mode: global\nproxies: []\n",
    ));
    let snapshots = Arc::new(FakeSnapshotStore::with_snapshot(
        "main",
        1_750_000_000_000,
        "mode: rule\nproxies: []\n",
    ));
    (
        SnapshotApplication::new(profiles.clone(), snapshots.clone()),
        profiles,
        snapshots,
    )
}
async fn target(app: &SnapshotApplication) -> SnapshotRestoreTarget {
    SnapshotRestoreTarget {
        profile: "main".into(),
        snapshot_id: app.list("main").await.unwrap()[0]
            .path
            .to_string_lossy()
            .into_owned(),
    }
}
#[tokio::test]
async fn preparation_and_cancel_write_nothing_and_cancelled_identity_cannot_be_confirmed() {
    let (app, profiles, _) = fixture();
    let review = app.prepare_restore(&target(&app).await).await.unwrap();
    assert_eq!(review.before_yaml, "mode: global\nproxies: []\n");
    assert_eq!(review.restored_yaml, "mode: rule\nproxies: []\n");
    assert_eq!(profiles.writes.load(Ordering::SeqCst), 0);
    let other = fixture().0;
    assert!(
        other
            .confirm_restore(
                ProfileRuntimeAccess::<dyn ActiveProfileReferenceApplier>::Offline,
                &review.identity
            )
            .await
            .is_err()
    );
    app.cancel_restore(&review.identity).unwrap();
    assert!(
        app.confirm_restore(
            ProfileRuntimeAccess::<dyn ActiveProfileReferenceApplier>::Offline,
            &review.identity
        )
        .await
        .is_err()
    );
    assert_eq!(profiles.writes.load(Ordering::SeqCst), 0);
    assert_eq!(profiles.load("main").await.unwrap(), review.before_yaml);
}
#[tokio::test]
async fn permission_retry_keeps_review_and_commits_exactly_once() {
    let (app, profiles, _) = fixture();
    let review = app.prepare_restore(&target(&app).await).await.unwrap();
    profiles.denied.store(true, Ordering::SeqCst);
    assert_eq!(
        app.confirm_restore(
            ProfileRuntimeAccess::<dyn ActiveProfileReferenceApplier>::Offline,
            &review.identity
        )
        .await
        .unwrap_err()
        .code,
        ErrorCode::Permission
    );
    assert_eq!(profiles.writes.load(Ordering::SeqCst), 0);
    profiles.denied.store(false, Ordering::SeqCst);
    let receipt = app
        .confirm_restore(
            ProfileRuntimeAccess::<dyn ActiveProfileReferenceApplier>::Offline,
            &review.identity,
        )
        .await
        .unwrap();
    receipt.validate(&review.identity).unwrap();
    assert_eq!(profiles.load("main").await.unwrap(), review.restored_yaml);
    assert_eq!(profiles.writes.load(Ordering::SeqCst), 1);
    assert!(
        app.confirm_restore(
            ProfileRuntimeAccess::<dyn ActiveProfileReferenceApplier>::Offline,
            &review.identity
        )
        .await
        .is_err()
    );
    assert_eq!(profiles.writes.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn changed_profile_or_snapshot_rejects_restore_without_overwriting_later_edits() {
    let (app, profiles, _) = fixture();
    let review = app.prepare_restore(&target(&app).await).await.unwrap();
    profiles.replace_for_test("main", "# later user edit\nmode: direct\n");
    let before = profiles.writes.load(Ordering::SeqCst);
    assert_eq!(
        app.confirm_restore(
            ProfileRuntimeAccess::<dyn ActiveProfileReferenceApplier>::Offline,
            &review.identity
        )
        .await
        .unwrap_err()
        .code,
        ErrorCode::NotReady
    );
    assert_eq!(profiles.writes.load(Ordering::SeqCst), before);
    assert_eq!(
        profiles.load("main").await.unwrap(),
        "# later user edit\nmode: direct\n"
    );
    app.cancel_restore(&review.identity).unwrap();
    let (app, profiles, snapshots) = fixture();
    let review = app.prepare_restore(&target(&app).await).await.unwrap();
    snapshots.snapshots.lock().unwrap().get_mut("main").unwrap()[0].1 = "mode: direct\n".into();
    assert_eq!(
        app.confirm_restore(
            ProfileRuntimeAccess::<dyn ActiveProfileReferenceApplier>::Offline,
            &review.identity
        )
        .await
        .unwrap_err()
        .code,
        ErrorCode::NotReady
    );
    assert_eq!(profiles.writes.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn changed_active_reference_expires_snapshot_review_before_workspace_write() {
    let (app, profiles, _) = fixture();
    let review = app.prepare_restore(&target(&app).await).await.unwrap();
    *profiles.active_reference.lock().unwrap() = ActiveProfileReferenceState::Unselected {
        revision: ActiveProfileReferenceRevision::new(2),
    };

    let failure = app
        .confirm_restore(
            ProfileRuntimeAccess::<dyn ActiveProfileReferenceApplier>::Offline,
            &review.identity,
        )
        .await
        .expect_err("review must retain its opening-time reference fence");

    assert_eq!(failure.code, ErrorCode::NotReady);
    assert_eq!(profiles.writes.load(Ordering::SeqCst), 0);
    assert_eq!(profiles.load("main").await.unwrap(), review.before_yaml);
}

#[tokio::test]
async fn canceling_a_recomposed_owners_missing_review_does_not_change_any_prepared_review() {
    let (old, old_profiles, old_history) = fixture();
    let obsolete = old.prepare_restore(&target(&old).await).await.unwrap();
    let (replacement, replacement_profiles, replacement_history) = fixture();

    let before_idle_cancel = replacement_history.calls.load(Ordering::SeqCst);
    let absent = replacement
        .cancel_restore(&obsolete.identity)
        .expect("the requested identity is absent from the replacement owner");
    assert_eq!(absent.identity, obsolete.identity);
    assert_eq!(
        absent.disposition,
        SnapshotRestoreCancelDisposition::AlreadyAbsent
    );
    assert_eq!(
        replacement_history.calls.load(Ordering::SeqCst),
        before_idle_cancel
    );

    let own = replacement
        .prepare_restore(&target(&replacement).await)
        .await
        .unwrap();
    assert_ne!(own.identity.owner, obsolete.identity.owner);
    let before_foreign_cancel = replacement_history.calls.load(Ordering::SeqCst);
    let absent = replacement
        .cancel_restore(&obsolete.identity)
        .expect("the replacement owner's different prepared review is not the requested one");
    assert_eq!(absent.identity, obsolete.identity);
    assert_eq!(
        absent.disposition,
        SnapshotRestoreCancelDisposition::AlreadyAbsent
    );
    let released = replacement.cancel_restore(&own.identity).unwrap();
    assert_eq!(released.identity, own.identity);
    assert_eq!(
        released.disposition,
        SnapshotRestoreCancelDisposition::Released
    );
    assert_eq!(
        replacement_history.calls.load(Ordering::SeqCst),
        before_foreign_cancel
    );

    let before_old_cancel = old_history.calls.load(Ordering::SeqCst);
    let old_release = old.cancel_restore(&obsolete.identity).unwrap();
    assert_eq!(old_release.identity, obsolete.identity);
    assert_eq!(
        old_release.disposition,
        SnapshotRestoreCancelDisposition::Released
    );
    assert_eq!(old_history.calls.load(Ordering::SeqCst), before_old_cancel);
    assert_eq!(old_profiles.writes.load(Ordering::SeqCst), 0);
    assert_eq!(replacement_profiles.writes.load(Ordering::SeqCst), 0);
}
