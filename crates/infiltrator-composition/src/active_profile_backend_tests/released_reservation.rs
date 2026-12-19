//! test-intent: behavior
use super::*;
use tokio::time::timeout;

enum WriteAt {
    BeforeRelease,
    AfterRelease,
}

fn target(name: &str) -> ActiveProfileReferenceTarget {
    ActiveProfileReferenceTarget::selected(
        engine_id_value("sing-box"),
        ProfileId::new(name).unwrap(),
    )
}

#[tokio::test]
async fn an_offline_write_before_release_cannot_replace_the_reserved_selection() {
    exercise(WriteAt::BeforeRelease).await;
}

#[tokio::test]
async fn retry_does_not_overwrite_an_offline_selection_after_releasing_the_candidate() {
    exercise(WriteAt::AfterRelease).await;
}

async fn exercise(write_at: WriteAt) {
    let b = reference("sing-box", "reserved", 5);
    let refs = Arc::new(MemoryReferenceStore::new(b.clone()));
    *refs.transition.lock().unwrap() = Some(FakeSwitch {
        stage: EngineSwitchStage::BindingNew {
            selection: b.clone(),
            engine_id: engine_id_value("sing-box"),
        },
        owner_generation: CoreGeneration::new(0),
    });
    *refs.owner.lock().unwrap() = FakeOwnerAdmission::Reserved {
        engine_id: engine_id_value("sing-box"),
    };
    let profiles: Arc<dyn ProfileStore> = Arc::new(
        FakeProfileStore::new("sing-box", "sing-box", "reserved").with_alternative_profile("other"),
    );
    let (provider, counts) = FakeProvider::new("sing-box", "candidate", Default::default());
    let selector = selector(
        Arc::clone(&refs),
        vec![profiles],
        vec![Arc::new(provider)],
        supported_capabilities(),
    );
    let prepared = profile_document("sing-box", "reserved");
    let terminal = terminal_owner_snapshot(&running_owner_snapshot("mihomo", "retired", 1));
    let retry = selector.resume_owner_switch_for_profile(target("reserved"), &prepared, &terminal);

    match write_at {
        WriteAt::BeforeRelease => {
            let refusal = refs
                .compare_and_set(
                    b.revision(),
                    target("other"),
                    ActiveProfileReferenceWriteAuthorization::Unowned,
                )
                .await
                .expect_err("ordinary CAS cannot write through BindingNew");
            assert!(matches!(refusal, PortError::Rejected(f) if f.code == ErrorCode::NotReady));
            assert_eq!(refs.read().await.unwrap(), b);
            let candidate = retry
                .await
                .expect("uncontested release may recover the exact reservation");
            assert_eq!(candidate.abort_before_core_application().await.unwrap(), b);
            assert_eq!(refs.read().await.unwrap(), b);
        }
        WriteAt::AfterRelease => {
            let (reached, resume) = refs.pause_after_candidate_release();
            let writer = async {
                let released = reached.await.expect("the candidate was released");
                assert_eq!(released, b);
                assert_eq!(*refs.owner.lock().unwrap(), FakeOwnerAdmission::Unowned);
                let c = refs
                    .compare_and_set(
                        released.revision(),
                        target("other"),
                        ActiveProfileReferenceWriteAuthorization::Unowned,
                    )
                    .await
                    .expect("independent offline writer accepted after release");
                assert_eq!(c, reference("sing-box", "other", 6));
                resume.send(()).unwrap();
                c
            };
            let (result, c) = timeout(Duration::from_secs(10), async {
                tokio::join!(retry, writer)
            })
            .await
            .expect("release handoff");
            match result {
                Err(error) => assert!(
                    matches!(&error, PortError::Rejected(f) if f.code == ErrorCode::NotReady && f.retryable),
                    "{error:?}"
                ),
                Ok(wrong) => {
                    let final_state = wrong.abort_before_core_application().await.unwrap();
                    assert_eq!(refs.read().await.unwrap(), final_state);
                    panic!(
                        "recovery overwrote the independent selection: winner={c:?}, final={final_state:?}, providers={}, starts={}",
                        counts.created.load(Ordering::SeqCst),
                        counts.starts.load(Ordering::SeqCst)
                    );
                }
            }
            assert_eq!(refs.read().await.unwrap(), c);
            assert!(refs.transition.lock().unwrap().is_none());
            assert_eq!(*refs.owner.lock().unwrap(), FakeOwnerAdmission::Unowned);
            assert_eq!(counts.created.load(Ordering::SeqCst), 0);
            assert_eq!(counts.starts.load(Ordering::SeqCst), 0);
            let candidate = selector
                .resume_owner_switch_for_profile(
                    target("other"),
                    &profile_document("sing-box", "other"),
                    &terminal,
                )
                .await
                .expect("fresh request for the concurrent winner");
            assert_eq!(candidate.abort_before_core_application().await.unwrap(), c);
            assert_eq!(refs.read().await.unwrap(), c);
        }
    }
    assert_eq!(counts.created.load(Ordering::SeqCst), 1);
    assert_eq!(counts.starts.load(Ordering::SeqCst), 0);
}
