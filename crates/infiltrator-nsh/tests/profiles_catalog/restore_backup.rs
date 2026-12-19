//! Inline restoration is a one-shot write, not the Editor or Sync restore flow.
//! No backup bytes or filesystem are involved: a fake publishes eligibility,
//! records every attempt before checking scope, and settles receipts on request.

use super::*;
use infiltrator_contract::command_output::{CommandOutput, SubscriptionBackupRestoreOutcome};

const OPEN: &str = "text:还原安全备份";
const CONFIRM: &str = "text:确认恢复";
const CANCEL: &str = "text:取消";
const RESTORED: &str = "text:已还原上次写入前的配置备份";
const MISSING: &str = "text:执行时没有可恢复的备份，配置未改动。";
const NEEDS_READ: &str = "text:已收到恢复结果，但无法确认配置列表。可重新读取，不会再次执行恢复。";
const UNKNOWN: &str = "text:恢复结果尚未确认。可重新读取配置列表，不会再次执行恢复。";
const CLOSE: &str = "id:profiles-restore-close-opaque-south";
const REFUSED: &str = "text:未能恢复备份：The owner rejected this workspace";

fn source() -> PageData<ProfilesPageSnapshot> {
    let mut source = namesake_profiles();
    source.data.as_mut().unwrap().profiles[1].has_backup = true;
    source
}

fn open(app: &mut Headless) {
    app.wait_for(OPEN).unwrap();
    app.press(OPEN).unwrap();
    app.wait_for(CONFIRM).unwrap();
}

fn press_if_present(app: &mut Headless, selector: &str) {
    if app.screen().press_target(selector).unwrap().is_some() {
        // A disabled native button may reject the test gesture or ignore it.
        let _ = app.press(selector);
    }
}

fn assert_quiet(app: &mut Headless, owner: &Owner, requests: &Receiver<Request>, expected: usize) {
    app.wait(Duration::from_millis(120)).unwrap();
    assert_eq!(
        owner.destructive_attempts(),
        expected,
        "unexpected host attempt"
    );
    assert!(requests.try_recv().is_err(), "unexpected owner request");
}

fn next_restore(requests: &Receiver<Request>) -> Request {
    let request = requests.recv_timeout(WAIT).unwrap();
    assert_eq!(
        request.intent,
        CommandIntent::RestoreSubscriptionBackupWithReceipt {
            profile_id: SECOND.to_owned(),
        }
    );
    request
}

#[test]
fn inline_backup_restore_old_confirmation_cannot_write_replacement_owner() {
    let (_boot, mut app, owner, requests) = start(source());
    open(&mut app);
    assert_quiet(&mut app, &owner, &requests, 0);

    // The replacement's eligible row has the same id AND display name.
    owner_names(&owner, DUPLICATE_NAME, Some("replacement-restore-owner"));
    panel(&mut app, SUMMARY, "当前选用：Replacement Current Profile");
    press_if_present(&mut app, CONFIRM);
    assert_quiet(&mut app, &owner, &requests, 0);
    app.wait_for_gone(CONFIRM, WAIT).unwrap();

    open(&mut app);
    app.press(CONFIRM).unwrap();
    let current = next_restore(&requests);
    assert_eq!(
        current.scope,
        owner.snapshot.lock().unwrap().core.scope().unwrap()
    );
    restored(current);
}

#[test]
fn inline_backup_restore_repeated_presses_emit_only_one_scoped_write() {
    let (_boot, mut app, owner, requests) = start(source());
    open(&mut app);
    app.press(CONFIRM).unwrap();
    let submitted = next_restore(&requests);
    press_if_present(&mut app, CONFIRM);
    press_if_present(&mut app, CANCEL);
    press_if_present(&mut app, OPEN);
    press_if_present(&mut app, CONFIRM);
    assert_quiet(&mut app, &owner, &requests, 1);

    restored(submitted);
    app.wait_for(RESTORED).unwrap();
    app.wait_for_gone(CONFIRM, WAIT).unwrap();
    assert!(app.screen().matches(OPEN).unwrap());
    assert!(app.screen().selected(NORTH).unwrap());
    assert_quiet(&mut app, &owner, &requests, 1);
}

#[test]
fn inline_backup_restore_an_empty_read_with_attached_rows_is_not_authority() {
    let mut published = source();
    let stale = published.data.take().unwrap();
    let (_boot, mut app, owner, requests) = start(PageData::empty(stale));
    app.wait_for(SOUTH).unwrap();
    press_if_present(&mut app, OPEN);
    press_if_present(&mut app, CONFIRM);
    assert_quiet(&mut app, &owner, &requests, 0);
    app.wait_for_gone(CONFIRM, WAIT).unwrap();
}

#[test]
fn inline_backup_restore_active_row_is_not_a_restorable_target() {
    let mut published = source();
    let rows = &mut published.data.as_mut().unwrap().profiles;
    rows[0].has_backup = true;
    rows[1].has_backup = false;
    let (_boot, mut app, owner, requests) = start(published);
    app.wait_for(SOUTH).unwrap();
    press_if_present(&mut app, OPEN);
    press_if_present(&mut app, CONFIRM);
    assert_quiet(&mut app, &owner, &requests, 0);
    app.wait_for_gone(CONFIRM, WAIT).unwrap();
}

#[test]
fn inline_backup_restore_late_receipt_and_retry_remain_with_their_opening() {
    let (_boot, mut app, owner, requests) = start(source());
    open(&mut app);
    app.press(CONFIRM).unwrap();
    let old = next_restore(&requests);
    owner_names(&owner, DUPLICATE_NAME, Some("replacement-restore-owner"));
    panel(&mut app, SUMMARY, "当前选用：Replacement Current Profile");
    app.wait_for_gone(CONFIRM, WAIT).unwrap();
    open(&mut app);
    restored(old);
    app.wait(Duration::from_millis(550)).unwrap();
    assert!(app.screen().matches(CONFIRM).unwrap());
    assert_quiet(&mut app, &owner, &requests, 1);

    app.press(CONFIRM).unwrap();
    let refused = next_restore(&requests);
    let current_scope = refused.scope.clone();
    refused.refuse();
    app.wait_for(REFUSED).unwrap();
    app.press(CONFIRM).unwrap();
    let retry = next_restore(&requests);
    assert_eq!(retry.scope, current_scope);
    restored(retry);
    app.wait_for(RESTORED).unwrap();
    assert_quiet(&mut app, &owner, &requests, 3);
}

#[test]
fn inline_backup_restore_cancel_and_source_changes_do_not_authorise_an_old_review() {
    let (_boot, mut app, owner, requests) = start(source());
    open(&mut app);
    app.press(CANCEL).unwrap();
    app.wait_for_gone(CONFIRM, WAIT).unwrap();
    assert_quiet(&mut app, &owner, &requests, 0);
    open(&mut app);
    {
        let mut snap = owner.snapshot.lock().unwrap();
        snap.pages.profiles.data.as_mut().unwrap().profiles[1].url =
            "https://changed.example.test/synthetic".into();
        snap.revision += 1;
    }
    app.wait_for_gone(CONFIRM, WAIT).unwrap();
    assert_quiet(&mut app, &owner, &requests, 0);
    open(&mut app);
    app.press(CONFIRM).unwrap();
    restored(next_restore(&requests));
    app.wait_for(RESTORED).unwrap();
}

#[test]
fn inline_backup_restore_uncertain_transport_only_rechecks_and_survives_filtering() {
    let (_boot, mut app, owner, requests) = start(source());
    open(&mut app);
    app.press(CONFIRM).unwrap();
    next_restore(&requests)
        .reply
        .send(Err(PortError::Io("synthetic reply lost".into())))
        .unwrap();
    app.wait_for("text:恢复结果尚未确认。可重新读取配置列表，不会再次执行恢复。")
        .unwrap();
    app.type_text(SEARCH, "absent-synthetic-query").unwrap();
    app.wait_for_gone(SOUTH, WAIT).unwrap();
    app.press(CLEAR).unwrap();
    app.wait_for(SOUTH).unwrap();
    open(&mut app);
    app.press("text:重新读取状态").unwrap();
    press_if_present(&mut app, CONFIRM);
    assert_quiet(&mut app, &owner, &requests, 1);
}

fn send_typed(
    req: Request,
    id: &str,
    scope: Option<CoreScope>,
    outcome: SubscriptionBackupRestoreOutcome,
) {
    req.reply
        .send(Ok(CommandResult::Produced {
            request_id: RequestId(1),
            output: Box::new(CommandOutput::SubscriptionBackupRestore {
                profile_id: id.into(),
                scope,
                outcome,
            }),
        }))
        .unwrap();
}

fn restored(req: Request) {
    let scope = req.scope.clone();
    send_typed(
        req,
        SECOND,
        Some(scope),
        SubscriptionBackupRestoreOutcome::Restored,
    );
}

#[test]
fn retained_backup_typed_success_needs_a_fresh_ready_read_but_does_not_delete_the_backup() {
    use lurker_core_contract::profile_document_identity::*;
    let workspace = |rev: &str| {
        ProfileWorkspaceIdentity::new(
            ProfileDocumentIdentity::new(
                ProfileId::new(SECOND).unwrap(),
                EngineId::mihomo(),
                ProfileDocumentSourceIdentity::new(
                    ProfileDocumentSourceKind::Subscription,
                    ProfileSourceId::new("synthetic-retained").unwrap(),
                ),
                ProfileDocumentRevision::new(rev).unwrap(),
                ProfileFormatId::new("mihomo-yaml").unwrap(),
                ProfileSchemaVersion::new(1).unwrap(),
            ),
            ProfileSidecarRevision::Absent,
        )
    };
    let mut rows = source();
    rows.data.as_mut().unwrap().profiles[1].filter_source = Ok(workspace("before"));
    let (_boot, mut app, owner, requests) = start(rows);
    open(&mut app);
    app.press(CONFIRM).unwrap();
    let call = next_restore(&requests);
    owner.refuse_reads.store(true, Ordering::SeqCst);
    restored(call);
    app.wait_for(NEEDS_READ).unwrap();
    press_if_present(&mut app, CONFIRM);
    assert_quiet(&mut app, &owner, &requests, 1);
    {
        let mut snap = owner.snapshot.lock().unwrap();
        let target = &mut snap.pages.profiles.data.as_mut().unwrap().profiles[1];
        assert!(target.has_backup, "the owner retains its existing backup");
        target.filter_source = Ok(workspace("after-restoring-the-previous-document"));
        snap.revision += 1;
    }
    owner.refuse_reads.store(false, Ordering::SeqCst);
    app.press("text:重新读取状态").unwrap();
    app.wait_for(RESTORED).unwrap();
    app.wait_for_gone(CONFIRM, WAIT).unwrap();
    assert!(
        app.screen().matches(OPEN).unwrap(),
        "do not clear an intact backup to unblock the UI"
    );
    app.press(CLOSE).unwrap();
    app.wait_for_gone(RESTORED, WAIT).unwrap();
    assert_quiet(&mut app, &owner, &requests, 1);
    open(&mut app);
    // A new explicit opening is possible; it does not itself submit.
    assert_quiet(&mut app, &owner, &requests, 1);
}

#[test]
fn retained_backup_no_backup_is_not_restored_even_if_an_old_flag_was_true() {
    let (_boot, mut app, owner, requests) = start(source());
    open(&mut app);
    app.press(CONFIRM).unwrap();
    let call = next_restore(&requests);
    let scope = call.scope.clone();
    {
        let mut src = owner.snapshot.lock().unwrap();
        src.pages.profiles.data.as_mut().unwrap().profiles[1].has_backup = false;
        src.revision += 1;
    }
    send_typed(
        call,
        SECOND,
        Some(scope),
        SubscriptionBackupRestoreOutcome::NoBackup,
    );
    app.wait_for(MISSING).unwrap();
    assert!(!app.screen().matches(RESTORED).unwrap());
    app.wait_for_gone(OPEN, WAIT).unwrap();
    app.press(CLOSE).unwrap();
    assert_quiet(&mut app, &owner, &requests, 1);
}

#[test]
fn retained_backup_untyped_completed_or_mismatched_receipts_cannot_claim_success() {
    for which in 0..4 {
        let (_boot, mut app, owner, requests) = start(source());
        open(&mut app);
        app.press(CONFIRM).unwrap();
        let req = next_restore(&requests);
        let scope = req.scope.clone();
        match which {
            0 => req.completed(),
            1 => send_typed(
                req,
                FIRST,
                Some(scope),
                SubscriptionBackupRestoreOutcome::Restored,
            ),
            2 => send_typed(
                req,
                SECOND,
                None,
                SubscriptionBackupRestoreOutcome::Restored,
            ),
            _ => {
                let mut wrong = scope;
                wrong.generation = (u64::from(wrong.generation) + 1).into();
                send_typed(
                    req,
                    SECOND,
                    Some(wrong),
                    SubscriptionBackupRestoreOutcome::Restored,
                );
            }
        }
        app.wait_for(UNKNOWN).unwrap();
        app.press("text:重新读取状态").unwrap();
        press_if_present(&mut app, CONFIRM);
        assert!(!app.screen().matches(RESTORED).unwrap());
        app.press(CLOSE).unwrap();
        app.wait_for_gone(UNKNOWN, WAIT).unwrap();
        open(&mut app);
        app.wait_for(UNKNOWN).unwrap();
        assert_quiet(&mut app, &owner, &requests, 1);
    }
}
