//! Inline restoration is a one-shot write, not the Editor or Sync restore flow.
//! No backup bytes or filesystem are involved: a fake publishes eligibility,
//! records every attempt before checking scope, and settles receipts on request.

use super::*;

const OPEN: &str = "text:还原安全备份";
const CONFIRM: &str = "text:确认恢复";
const CANCEL: &str = "text:取消";
const WAITING: &str = "text:已提交恢复，等待配置列表确认备份已用完。";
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
        CommandIntent::RestoreSubscriptionBackup {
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
    current.completed();
}

#[test]
fn inline_backup_restore_repeated_presses_wait_for_same_owner_consumption() {
    let (_boot, mut app, owner, requests) = start(source());
    open(&mut app);
    app.press(CONFIRM).unwrap();
    let submitted = next_restore(&requests);
    press_if_present(&mut app, CONFIRM);
    press_if_present(&mut app, CANCEL);
    press_if_present(&mut app, OPEN);
    press_if_present(&mut app, CONFIRM);
    assert_quiet(&mut app, &owner, &requests, 1);

    // A terminal alone never proves the backup disappeared. Another press
    // cannot silently restore again while old bytes are still advertised.
    submitted.completed();
    app.wait_for(WAITING).unwrap();
    press_if_present(&mut app, CONFIRM);
    assert_quiet(&mut app, &owner, &requests, 1);
    {
        let mut snapshot = owner.snapshot.lock().unwrap();
        snapshot.pages.profiles.data.as_mut().unwrap().profiles[1].has_backup = false;
        snapshot.revision += 1;
    }
    app.wait_for_gone(OPEN, WAIT).unwrap();
    app.wait_for_gone(CONFIRM, WAIT).unwrap();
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
    old.completed();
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
    retry.completed();
    app.wait_for(WAITING).unwrap();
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
    next_restore(&requests).completed();
    app.wait_for(WAITING).unwrap();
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
