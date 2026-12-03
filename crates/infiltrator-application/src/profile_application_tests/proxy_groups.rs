//! Behavior of the proxy-group editor over the active profile workspace.
//! test-intent: behavior

use super::{
    ActiveProfileReferenceCasOutcome, ActiveProfileReferenceTarget,
    ActiveProfileReferenceWriteAuthorization, Arc, EngineId, FakeStore, Ordering,
    ProfileApplication, ProfileStore, profile_id,
};
use crate::profile_application::ProfileRuntimeAccess;
use crate::proxy_group_application::ProxyGroupApplication;
use infiltrator_ports::active_profile_reference_applier::ActiveProfileReferenceApplier;
use lurker_core_contract::error::ErrorCode;
use lurker_core_contract::proxy_group::ProxyGroupEdit;
use mihomo_config::profile_document_codec::MihomoProfileConfigurationCodec;

const DOCUMENT: &str = "proxy-groups:\n  - name: Manual\n    type: select\n    proxies: [DIRECT]\n";

fn application(store: Arc<FakeStore>) -> ProxyGroupApplication {
    ProxyGroupApplication::from_profile_application(
        ProfileApplication::new(store)
            .with_document_codec(Arc::new(MihomoProfileConfigurationCodec::new())),
    )
}

fn rename_group() -> ProxyGroupEdit {
    ProxyGroupEdit::Rename {
        group: "Manual".into(),
        name: "Work".into(),
    }
}

#[tokio::test]
async fn a_proxy_group_edit_returns_the_committed_revision_and_refuses_the_old_revision() {
    let store = Arc::new(FakeStore::with_profile("main", DOCUMENT, true));
    let owner = application(Arc::clone(&store));
    let observed = owner.read().await.unwrap();
    let committed = owner
        .apply::<dyn ActiveProfileReferenceApplier>(
            ProfileRuntimeAccess::Offline,
            observed.identity(),
            rename_group(),
        )
        .await
        .unwrap();

    assert_ne!(committed.identity().revision, observed.identity().revision);
    assert!(committed.configuration().unwrap().group("Work").is_some());
    assert_eq!(owner.read().await.unwrap(), committed);

    let refusal = owner
        .apply::<dyn ActiveProfileReferenceApplier>(
            ProfileRuntimeAccess::Offline,
            observed.identity(),
            rename_group(),
        )
        .await
        .unwrap_err();
    assert_eq!(refusal.code, ErrorCode::NotReady);
    assert_eq!(store.workspace_writes.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_proxy_group_edit_cannot_write_after_the_active_profile_changes() {
    let store = Arc::new(FakeStore::with_profile("main", DOCUMENT, true));
    store
        .profiles
        .lock()
        .unwrap()
        .insert("other".into(), (DOCUMENT.into(), Default::default()));
    let owner = application(Arc::clone(&store));
    let observed = owner.read().await.unwrap();
    let selection = store.read_active_profile_reference().await.unwrap();
    let switched = store
        .compare_and_set_active_profile_reference(
            selection,
            ActiveProfileReferenceTarget::Selected {
                engine_id: EngineId::mihomo(),
                profile_id: profile_id("other"),
            },
            ActiveProfileReferenceWriteAuthorization::Unowned,
        )
        .await
        .unwrap();
    assert!(matches!(
        switched,
        ActiveProfileReferenceCasOutcome::Committed { .. }
    ));
    let refusal = owner
        .apply::<dyn ActiveProfileReferenceApplier>(
            ProfileRuntimeAccess::Offline,
            observed.identity(),
            rename_group(),
        )
        .await
        .unwrap_err();
    assert_eq!(refusal.code, ErrorCode::NotReady);
    assert_eq!(store.workspace_writes.load(Ordering::SeqCst), 0);
    assert_eq!(store.load("main").await.unwrap(), DOCUMENT);
}
