//! test-intent: behavior
//! Manual SyncNow goes through the real desktop-shared scoped dispatcher.
//! Synthetic process and in-memory settings/sync adapters; no DAV or file I/O.

use super::runtime;
use crate::command_application::CommandApplication;
use crate::core_application::CoreApplication;
use crate::core_application::test_support::test_execute_result_at_current_scope;
use crate::settings_application::SettingsApplication;
use crate::sync_application::SyncApplication;
use crate::sync_conflict_test_support::FakeSyncPort;
use infiltrator_contract::command::{CommandIntent, CommandKind, CommandResult};
use infiltrator_contract::snapshot::CoreEvent;
use infiltrator_contract::sync::SyncReport;
use infiltrator_domain::settings::{AppSettings, WebDavConfig};
use infiltrator_ports::settings_store::SettingsStore;
use infiltrator_test_support::core_process_fixtures::CoreCaptureProcess;
use infiltrator_test_support::language_choice_fixtures::LanguageCaptureStore;
use std::sync::Arc;

const TEST_SERVER: &str = "https://sync-fixture.invalid";
const TEST_USER: &str = "only-synthetic-sync-account";
const TEST_PASSWORD: &str = "only-synthetic-sync-credential";

async fn incomplete_sync_and_a_deliberate_retry(report: SyncReport) {
    let counts = (
        report.success_count,
        report.failed_count,
        report.total_actions,
    );
    let port = Arc::new(FakeSyncPort::with_sync_reports([
        report,
        SyncReport {
            total_actions: 1,
            success_count: 1,
            uploaded: 1,
            ..Default::default()
        },
    ]));
    let settings = Arc::new(LanguageCaptureStore::default());
    settings
        .save(&AppSettings {
            webdav: WebDavConfig {
                enabled: true,
                url: TEST_SERVER.into(),
                username: TEST_USER.into(),
                password: TEST_PASSWORD.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .await
        .unwrap();
    let process = Arc::new(CoreCaptureProcess::default());
    let core = CoreApplication::new(process.clone(), process.clone(), runtime());
    core.install_command_handler(Arc::new(
        CommandApplication::new()
            .with_settings(SettingsApplication::new(settings))
            .with_sync(SyncApplication::new(port.clone())),
    ));

    let first = test_execute_result_at_current_scope(&core, CommandIntent::SyncNow).await;
    assert_eq!(
        port.sync_attempts(),
        1,
        "the real owner ran the requested cycle"
    );
    let CommandResult::Rejected {
        request_id,
        failure,
    } = first
    else {
        panic!(
            "SyncPort really reported {counts:?} (successes, failures, actions); manual SyncNow returned {first:?} instead of a typed incomplete result"
        );
    };
    assert!(failure.retryable, "an explicit repeat may run a new plan");
    let first_events = core.drain_events();
    assert!(first_events.iter().any(|event| {
        matches!(
            event,
            CoreEvent::CommandFailed { request_id: id, kind: CommandKind::Sync, failure: observed, .. }
                if *id == request_id && observed == &failure
        )
    }));
    assert!(!first_events.iter().any(|event| {
        matches!(event, CoreEvent::CommandCompleted { request_id: id, .. } if *id == request_id)
    }));
    let terminal_data = serde_json::to_string(&(failure, first_events)).unwrap();
    for private in [TEST_SERVER, TEST_USER, TEST_PASSWORD] {
        assert!(
            !terminal_data.contains(private),
            "terminal events must not echo sync credentials or account data"
        );
    }
    assert_eq!(
        port.sync_attempts(),
        1,
        "nothing automatically re-submits a transfer"
    );

    // Only a second deliberate action can ask the owner for a fresh cycle.
    let retry = test_execute_result_at_current_scope(&core, CommandIntent::SyncNow).await;
    assert_eq!(port.sync_attempts(), 2);
    let CommandResult::Completed {
        request_id: retry_id,
    } = retry
    else {
        panic!("the clean owner report should complete the explicit retry; got {retry:?}");
    };
    assert_ne!(retry_id, request_id);
    assert!(core.drain_events().iter().any(|event| {
        matches!(
            event,
            CoreEvent::CommandCompleted { request_id: id, kind: CommandKind::Sync, .. }
                if *id == retry_id
        )
    }));
    assert_eq!(process.start_count(), 0);
    core.close().await.unwrap();
}

#[tokio::test]
async fn manual_sync_partial_failure_is_not_completed_and_can_be_retried_deliberately() {
    incomplete_sync_and_a_deliberate_retry(SyncReport {
        total_actions: 2,
        success_count: 1,
        failed_count: 1,
        downloaded: 1,
        ..Default::default()
    })
    .await;
}

#[tokio::test]
async fn manual_sync_total_failure_is_not_completed_and_can_be_retried_deliberately() {
    incomplete_sync_and_a_deliberate_retry(SyncReport {
        total_actions: 2,
        failed_count: 2,
        ..Default::default()
    })
    .await;
}
