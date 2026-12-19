use super::*;
use std::future::ready;

enum OfflineWriter {
    KeepOther,
    ReturnToRequested,
}

fn target(id: &str) -> ActiveProfileReferenceTarget {
    ActiveProfileReferenceTarget::selected(engine_id_value("sing-box"), ProfileId::new(id).unwrap())
}

#[tokio::test]
async fn retry_does_not_dispatch_another_same_engine_profile() {
    race_offline_selection(OfflineWriter::KeepOther).await;
}

#[tokio::test]
async fn retry_does_not_dispatch_a_reselected_profile_at_another_revision() {
    race_offline_selection(OfflineWriter::ReturnToRequested).await;
}

async fn race_offline_selection(writer: OfflineWriter) {
    let refs = Arc::new(MemoryReferenceStore::new(reference("mihomo", "old", 1)));
    let store = Arc::new(
        FakeProfileStore::new("sing-box", "sing-box", "requested")
            .with_alternative_profile("other"),
    );
    let (provider, counts) = FakeProvider::new("sing-box", "memory-owner", Default::default());
    let selector = selector(
        Arc::clone(&refs),
        vec![store],
        vec![Arc::new(provider)],
        supported_capabilities(),
    );
    let terminal = terminal_owner_snapshot(&running_owner_snapshot("mihomo", "old-owner", 1));
    let prepared = profile_document("sing-box", "requested");

    // Poll the real recovery once up to the provider gate. The memory ports are
    // ready synchronously: no task sleeps, scheduler races or production hooks.
    let gate = selector.selection_gate.lock().await;
    let attempt =
        selector.resume_owner_switch_for_profile(target("requested"), &prepared, &terminal);
    tokio::pin!(attempt);
    tokio::select! {
        biased;
        _ = &mut attempt => panic!("recovery completed before taking the provider gate"),
        () = ready(()) => {}
    }
    let b = refs.read().await.unwrap();
    assert_eq!(b, reference("sing-box", "requested", 2));
    let c = refs
        .compare_and_set(
            b.revision(),
            target("other"),
            ActiveProfileReferenceWriteAuthorization::Unowned,
        )
        .await
        .unwrap();
    assert_eq!(c, reference("sing-box", "other", 3));
    let (winner, final_target) = match writer {
        OfflineWriter::KeepOther => (c, "other"),
        OfflineWriter::ReturnToRequested => (
            refs.compare_and_set(
                c.revision(),
                target("requested"),
                ActiveProfileReferenceWriteAuthorization::Unowned,
            )
            .await
            .unwrap(),
            "requested",
        ),
    };
    drop(gate);

    let failure = match attempt.await {
        Ok(candidate) => panic!(
            "stale retry dispatched {} at revision {} ({} provider created)",
            candidate.reference.profile_id.as_str(),
            candidate.reference.revision.value(),
            counts.created.load(Ordering::SeqCst)
        ),
        Err(error) => error,
    };
    assert!(
        matches!(failure, PortError::Rejected(ref failure) if failure.code == ErrorCode::NotReady && failure.retryable),
        "{failure:?}"
    );
    assert_eq!(refs.read().await.unwrap(), winner);
    assert_eq!(*refs.owner.lock().unwrap(), FakeOwnerAdmission::Unowned);
    assert!(refs.transition.lock().unwrap().is_none());
    assert_eq!(counts.created.load(Ordering::SeqCst), 0);
    assert_eq!(counts.starts.load(Ordering::SeqCst), 0);

    // A fresh request for the winning selection can still compose exactly once,
    // with no extra selection write and no process start or owner construction.
    let fresh = selector
        .resume_owner_switch_for_profile(
            target(final_target),
            &profile_document("sing-box", final_target),
            &terminal,
        )
        .await
        .expect("fresh retry accepts the current selection");
    assert_eq!(
        ActiveProfileReferenceState::Selected(fresh.reference.clone()),
        winner
    );
    assert_eq!(fresh.abort_before_core_application().await.unwrap(), winner);
    assert_eq!(refs.read().await.unwrap(), winner);
    assert_eq!(counts.created.load(Ordering::SeqCst), 1);
    assert_eq!(counts.starts.load(Ordering::SeqCst), 0);
}
