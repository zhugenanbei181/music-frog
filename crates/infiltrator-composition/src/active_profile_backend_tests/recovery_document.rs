//! test-intent: behavior
use super::*;
use infiltrator_test_support::memory_credential_store::MemoryCredentialStore;
use lurker_profile_store::store::ProfileDocumentExtension;
use mihomo_config::manager::ConfigManager;
use singbox_api::controller_endpoint::SingBoxControllerPolicy;
use singbox_config::profile_document_codec::SingBoxProfileConfigurationCodec;
use std::sync::mpsc;
use tokio::sync::oneshot;
use tokio::time::timeout;

// The desktop really prepares a controller policy from these bytes. Both
// configurations are valid loopback-only inputs; neither endpoint is contacted.
const PREPARED: &str =
    r#"{"outbounds":[],"experimental":{"clash_api":{"external_controller":"127.0.0.1:18631"}}}"#;
const EDITED: &str =
    r#"{"outbounds":[],"experimental":{"clash_api":{"external_controller":"127.0.0.1:18632"}}}"#;

enum EditAt {
    BeforeRecovery,
    AfterPreflightRead,
}

/// The recovery has read and accepted the prepared document when it asks
/// for its first capability matrix. Pause only there, before selection CAS.
struct PauseFirstMatrix {
    inner: Arc<dyn CoreCapabilityProvider>,
    rendezvous: Mutex<Option<(oneshot::Sender<()>, mpsc::Receiver<()>)>>,
}

impl CoreCapabilityProvider for PauseFirstMatrix {
    fn matrix_for(
        &self,
        engine_id: &EngineId,
        version: Option<&CoreVersion>,
    ) -> Result<CoreCapabilityMatrix, CoreCapabilityProviderError> {
        let pause = self.rendezvous.lock().unwrap().take();
        if let Some((entered, release)) = pause {
            entered.send(()).expect("report preflight read");
            release
                .recv_timeout(Duration::from_secs(15))
                .expect("release preflight");
        }
        self.inner.matrix_for(engine_id, version)
    }
}

fn target(profile: &str) -> ActiveProfileReferenceTarget {
    ActiveProfileReferenceTarget::selected(
        engine_id_value("sing-box"),
        ProfileId::new(profile).unwrap(),
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fresh_document_can_recover_but_a_request_prepared_before_the_edit_cannot() {
    exercise(EditAt::BeforeRecovery).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn retry_refuses_a_legally_edited_inactive_document_between_preflight_and_admission() {
    exercise(EditAt::AfterPreflightRead).await;
}

async fn exercise(edit: EditAt) {
    let home = tempfile::tempdir().unwrap();
    let manager = ConfigManager::with_profile_codec_and_store(
        home.path().to_path_buf(),
        None,
        MemoryCredentialStore::new(),
        Arc::new(SingBoxProfileConfigurationCodec::new()),
        ProfileDocumentExtension::Json,
    )
    .unwrap();
    manager.initialize_profile_namespace().await.unwrap();
    let profiles: Arc<dyn ProfileStore> = manager.shared_engine_profile_store();
    let refs: Arc<dyn ActiveProfileReferenceStore> = manager.shared_engine_profile_store();
    for profile in ["old", "requested"] {
        profiles
            .save_inactive_profile(profile, PREPARED)
            .await
            .unwrap();
    }
    let a = refs
        .compare_and_set(
            refs.read().await.unwrap().revision(),
            target("old"),
            ActiveProfileReferenceWriteAuthorization::Unowned,
        )
        .await
        .unwrap();
    let id = ProfileId::new("requested").unwrap();
    let prepared = profiles.load_workspace(&id).await.unwrap().document;
    let prepared_policy = SingBoxControllerPolicy::from_profile_json(&prepared.raw_bytes).unwrap();
    let terminal = terminal_owner_snapshot(&running_owner_snapshot("sing-box", "retired-owner", 1));
    let (provider, counts) = FakeProvider::new("sing-box", "candidate", Default::default());
    let providers: Vec<Arc<dyn EngineBackendProvider<ProductEngineBackendPorts>>> =
        vec![Arc::new(provider)];
    let registry = Arc::new(EngineBackendProviderRegistry::new(providers).unwrap());
    let (entered, reached) = oneshot::channel();
    let (resume, release) = mpsc::channel();
    let capability: Arc<dyn CoreCapabilityProvider> = match edit {
        EditAt::BeforeRecovery => supported_capabilities(),
        EditAt::AfterPreflightRead => Arc::new(PauseFirstMatrix {
            inner: supported_capabilities(),
            rendezvous: Mutex::new(Some((entered, release))),
        }),
    };
    let selector = Arc::new(ActiveProfileBackendSelector::new(
        refs.clone(),
        [profiles.clone()],
        registry,
        capability,
    ));

    let start = || {
        let selector = selector.clone();
        let prepared = prepared.clone();
        let terminal = terminal.clone();
        tokio::spawn(async move {
            selector
                .resume_owner_switch_for_profile(target("requested"), &prepared, &terminal)
                .await
        })
    };
    let edit_while_inactive = || async {
        assert_eq!(refs.read().await.unwrap(), a);
        profiles
            .save_inactive_profile("requested", EDITED)
            .await
            .expect("legal inactive edit");
        let updated = profiles.load_workspace(&id).await.unwrap().document;
        assert_eq!(updated.raw_bytes, EDITED.as_bytes());
        assert_ne!(updated.identity.revision, prepared.identity.revision);
        assert_ne!(
            SingBoxControllerPolicy::from_profile_json(&updated.raw_bytes).unwrap(),
            prepared_policy,
            "the edit changes an input used by the real desktop preparation"
        );
        assert_eq!(refs.read().await.unwrap(), a, "editing B must not select B");
        updated
    };
    let (result, updated) = match edit {
        EditAt::BeforeRecovery => {
            let updated = edit_while_inactive().await;
            (start().await.unwrap(), updated)
        }
        EditAt::AfterPreflightRead => {
            let attempt = start();
            timeout(Duration::from_secs(15), reached)
                .await
                .expect("preflight boundary")
                .unwrap();
            let updated = edit_while_inactive().await;
            resume.send(()).unwrap();
            (attempt.await.unwrap(), updated)
        }
    };

    match result {
        Ok(candidate) => panic!(
            "recovery accepted a superseded prepared document: returned edited bytes={}, created={}, starts={}",
            candidate.document == updated,
            counts.created.load(Ordering::SeqCst),
            counts.starts.load(Ordering::SeqCst),
        ),
        Err(error) => assert!(
            matches!(&error, PortError::Rejected(failure) if failure.code == ErrorCode::NotReady && failure.retryable),
            "{error:?}"
        ),
    }
    assert_eq!(
        profiles.load_workspace(&id).await.unwrap().document,
        updated
    );
    assert_eq!(counts.created.load(Ordering::SeqCst), 0);
    assert_eq!(counts.starts.load(Ordering::SeqCst), 0);

    let fresh = selector
        .resume_owner_switch_for_profile(target("requested"), &updated, &terminal)
        .await
        .expect("a caller prepared for the edited document can retry");
    assert_eq!(fresh.document, updated);
    assert_eq!(fresh.reference.profile_id, id);
    let committed = fresh.abort_before_core_application().await.unwrap();
    assert_eq!(refs.read().await.unwrap(), committed);
    assert_eq!(counts.created.load(Ordering::SeqCst), 1);
    assert_eq!(counts.starts.load(Ordering::SeqCst), 0);
}
