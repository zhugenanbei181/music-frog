//! test-intent: behavior
//! Full caller + file-backed journal. Only the provider is a counting fake.
use super::*;
use infiltrator_test_support::memory_credential_store::MemoryCredentialStore;
use lurker_profile_store::store::ProfileDocumentExtension;
use mihomo_config::manager::ConfigManager;
use singbox_config::profile_document_codec::SingBoxProfileConfigurationCodec;
use std::fs;
use std::path::Path;

#[path = "released_reservation_writer.rs"]
mod journal;
use journal::ReleaseThenWrite;

fn open(root: &Path) -> ConfigManager<MemoryCredentialStore> {
    ConfigManager::with_profile_codec_and_store_at_root(
        root.to_owned(),
        MemoryCredentialStore::new(),
        Arc::new(SingBoxProfileConfigurationCodec::new()),
        ProfileDocumentExtension::Json,
    )
    .unwrap()
}

fn target(id: &str) -> ActiveProfileReferenceTarget {
    ActiveProfileReferenceTarget::selected(EngineId::sing_box(), ProfileId::new(id).unwrap())
}

fn selected(id: &str, revision: ActiveProfileReferenceRevision) -> ActiveProfileReferenceState {
    ActiveProfileReferenceState::Selected(ActiveProfileReference::new(
        EngineId::sing_box(),
        ProfileId::new(id).unwrap(),
        revision,
    ))
}

fn on_disk(root: &Path) -> ActiveProfileReferenceState {
    let wire: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("active-profile-reference.json")).unwrap())
            .unwrap();
    serde_json::from_value(wire["selection"].clone()).unwrap()
}

#[tokio::test]
async fn released_file_reservation_cannot_undo_an_independent_persisted_edit() {
    let home = tempfile::tempdir().unwrap();
    let manager = open(home.path());
    manager.initialize_profile_namespace().await.unwrap();
    let profiles: Arc<dyn ProfileStore> = manager.shared_engine_profile_store();
    let refs: Arc<dyn ActiveProfileReferenceStore> = manager.shared_engine_profile_store();
    for id in ["initial", "reserved", "other"] {
        profiles
            .save_inactive_profile(id, r#"{"outbounds":[]}"#)
            .await
            .unwrap();
    }
    let a = refs
        .compare_and_set(
            refs.read().await.unwrap().revision(),
            target("initial"),
            ActiveProfileReferenceWriteAuthorization::Unowned,
        )
        .await
        .unwrap();
    let initial = refs.snapshot().await.unwrap();
    assert_eq!(initial.selection, a);
    let zero = CoreGeneration::new(0);
    let old = CoreIdentity::new(
        EngineId::sing_box(),
        CoreInstanceId::new("file-old").unwrap(),
        None,
    );
    let terminal = CoreLifecycleSnapshot {
        identity: Some(old.clone()),
        lifecycle: CoreLifecycle::Stopped,
        generation: 1,
        session_token: None,
        revision: 1,
        failure: None,
    };
    let old_lease = refs
        .acquire_provider_selection_lease()
        .await
        .unwrap()
        .into_owner_binding(old.clone(), zero)
        .await
        .unwrap();
    let _switch = refs
        .begin_owner_switch(initial.revision, a.clone(), old, zero)
        .await
        .unwrap();
    old_lease.release_after_terminal(&terminal).await.unwrap();
    let stopped = refs
        .recover_old_owner_after_terminal(initial.revision, CoreGeneration::new(1))
        .await
        .unwrap();
    // Selection still points to A, but the real OldStopped journal blocks
    // ordinary inactive edits too; a v2 cannot sneak through this stage.
    let reserved_id = ProfileId::new("reserved").unwrap();
    let original = profiles
        .load_workspace(&reserved_id)
        .await
        .unwrap()
        .document;
    let blocked = profiles
        .save_inactive_profile("reserved", r#"{"inbounds":[],"outbounds":[]}"#)
        .await
        .expect_err("an ordinary inactive edit cannot cross OldStopped");
    assert!(matches!(blocked, PortError::Rejected(f) if f.code == ErrorCode::NotReady));
    assert_eq!(
        profiles
            .load_workspace(&reserved_id)
            .await
            .unwrap()
            .document,
        original
    );
    assert_eq!(on_disk(home.path()), a);
    let b = selected("reserved", a.revision().next().unwrap());
    let c = selected("other", b.revision().next().unwrap());
    let changed = stopped
        .compare_and_set_target(b.clone(), EngineId::sing_box())
        .await
        .unwrap();
    let _candidate = changed
        .reserve_new_owner(
            EngineId::sing_box(),
            CoreIdentity::new(
                EngineId::sing_box(),
                CoreInstanceId::new("file-reserved").unwrap(),
                None,
            ),
            zero,
        )
        .await
        .unwrap();
    let pending = refs.snapshot().await.unwrap();
    assert!(matches!(
        refs.recover_owner_switch(pending.revision).await.unwrap(),
        EngineSwitchRecovery::ResumeBindingNew { selection, .. } if selection == b
    ));
    let writer: Arc<dyn ActiveProfileReferenceStore> =
        open(home.path()).shared_engine_profile_store();
    let refusal = writer
        .compare_and_set(
            b.revision(),
            target("other"),
            ActiveProfileReferenceWriteAuthorization::Unowned,
        )
        .await
        .expect_err("offline writes cannot cross a still-reserved candidate");
    assert!(matches!(refusal, PortError::Rejected(f) if f.code == ErrorCode::NotReady));
    assert_eq!(on_disk(home.path()), b);

    let (provider, counts) = FakeProvider::new("sing-box", "file-resumed", Default::default());
    let providers: Vec<Arc<dyn EngineBackendProvider<ProductEngineBackendPorts>>> =
        vec![Arc::new(provider)];
    let gated = ReleaseThenWrite {
        refs: refs.clone(),
        writer,
        reserved: b,
        winner: c.clone(),
    };
    let selector = ActiveProfileBackendSelector::new(
        Arc::new(gated),
        [profiles.clone()],
        Arc::new(EngineBackendProviderRegistry::new(providers).unwrap()),
        supported_capabilities(),
    );
    let prepared = profiles
        .load_workspace(&ProfileId::new("reserved").unwrap())
        .await
        .unwrap()
        .document;
    match selector
        .resume_owner_switch_for_profile(target("reserved"), &prepared, &terminal)
        .await
    {
        Err(error) => assert!(
            matches!(&error, PortError::Rejected(f) if f.code == ErrorCode::NotReady && f.retryable),
            "{error:?}"
        ),
        Ok(wrong) => {
            let wrong = wrong.abort_before_core_application().await.unwrap();
            assert_eq!(on_disk(home.path()), wrong);
            panic!(
                "file-backed retry replaced the winner {c:?} with {wrong:?}; providers={}, starts={}",
                counts.created.load(Ordering::SeqCst),
                counts.starts.load(Ordering::SeqCst)
            );
        }
    }
    assert_eq!(on_disk(home.path()), c);
    let reopened: Arc<dyn ActiveProfileReferenceStore> =
        open(home.path()).shared_engine_profile_store();
    let persisted = reopened.snapshot().await.unwrap();
    assert_eq!(persisted.selection, c);
    assert_eq!(persisted.owner, EngineOwnerState::Unowned);
    assert_eq!(counts.created.load(Ordering::SeqCst), 0);
    assert_eq!(counts.starts.load(Ordering::SeqCst), 0);
    let fresh = profiles
        .load_workspace(&ProfileId::new("other").unwrap())
        .await
        .unwrap()
        .document;
    let retry = selector
        .resume_owner_switch_for_profile(target("other"), &fresh, &terminal)
        .await
        .unwrap();
    assert_eq!(retry.document, fresh);
    assert_eq!(retry.abort_before_core_application().await.unwrap(), c);
    assert_eq!(on_disk(home.path()), c);
    assert_eq!(counts.created.load(Ordering::SeqCst), 1);
    assert_eq!(counts.starts.load(Ordering::SeqCst), 0);
}
