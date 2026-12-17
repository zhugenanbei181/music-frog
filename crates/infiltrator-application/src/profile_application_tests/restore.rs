//! Behavior cases for restore.
//! test-intent: behavior

use super::*;

#[tokio::test]
async fn restore_reports_a_retained_backup_until_it_is_explicitly_cleared() {
    let store = Arc::new(FakeStore::with_profile("main", "proxies: []\n", false));
    store
        .restorable_backups
        .lock()
        .expect("backup lock")
        .push("main".to_string());
    let application = ProfileApplication::new(Arc::clone(&store) as Arc<dyn ProfileStore>);

    let listed = application.list_profiles().await.expect("list");
    assert!(listed[0].has_backup, "backup presence is projected");

    assert!(
        application
            .restore_inactive_profile_backup("main")
            .await
            .expect("restore"),
        "an existing backup restores"
    );
    let listed = application.list_profiles().await.expect("list");
    assert!(listed[0].has_backup, "restoring preserves the backup bytes");
    assert_eq!(
        &*store.restored_backups.lock().unwrap(),
        &["main".to_owned()]
    );
    store.clear_backup("main").await.expect("explicitly clear");
    assert!(
        !application
            .restore_inactive_profile_backup("main")
            .await
            .expect("restore"),
        "an explicitly cleared backup is absent"
    );
    let listed = application.list_profiles().await.expect("list");
    assert!(
        !listed[0].has_backup,
        "explicit clear removes the projected flag"
    );
}
