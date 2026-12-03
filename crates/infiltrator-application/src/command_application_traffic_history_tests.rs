//! Headless tests for the typed `ClearTrafficHistory` owner command.
//!
//! The command used to acknowledge success without touching the waveform
//! owner at all, and its capability route claimed `connection.close`. It now
//! clears the shared waveform curve and the command owner's traffic audit in
//! one receipt-bearing transition.

use super::*;
use crate::traffic_audit_application::TrafficAuditApplication;
use crate::traffic_history_application::TrafficHistoryApplication;
use crate::traffic_waveform_application::TrafficWaveformApplication;
use infiltrator_contract::snapshot::{CoreSessionObservation, CoreSnapshot};
use infiltrator_domain::connection_rate::{ConnectionRate, ConnectionRates};
use infiltrator_domain::runtime::{Connection, ConnectionMetadata};
use infiltrator_domain::traffic_audit::{TrafficDimension, TrafficWindow};
use lurker_core_contract::lifecycle::CoreLifecycle;
use std::slice::from_ref;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn core_snapshot() -> CoreSnapshot {
    CoreSnapshot {
        session: CoreSessionObservation::Unknown,
        identity: None,
        lifecycle: CoreLifecycle::Running,
        generation: 1,
        session_token: None,
        revision: 0,
        routing_intent: Default::default(),
        core_version: None,
        sampled_at_epoch_ms: Some(1),
        failure: None,
        upload_bps: 10.0,
        download_bps: 20.0,
        active_connections: 0,
        watchdog: Default::default(),
    }
}

#[tokio::test]
async fn clearing_traffic_history_resets_the_shared_waveform_and_audit_owners() {
    let waveform = TrafficWaveformApplication::new();
    assert_eq!(waveform.record(&core_snapshot()).samples.len(), 1);
    let history = TrafficHistoryApplication::new();
    let now_ms = i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after epoch")
            .as_millis(),
    )
    .expect("epoch millis fit in i64");
    history.record_rates_at_epoch_ms(10.0, 20.0, Duration::from_secs(1), now_ms);
    assert!(history.snapshot().today_has_data);
    let audit = TrafficAuditApplication::new();
    let now = 86_400 * 20_000;
    let connection = Connection {
        id: "session-1".to_string(),
        metadata: ConnectionMetadata {
            host: "a.example".to_string(),
            source_ip: "192.168.1.2".to_string(),
            process_path: "/usr/bin/chrome".to_string(),
            ..ConnectionMetadata::default()
        },
        chains: vec!["HK-01".to_string()],
        ..Connection::default()
    };
    let rates = ConnectionRates::from_pairs([(
        "session-1".to_string(),
        ConnectionRate {
            upload_delta_bytes: 100,
            download_delta_bytes: 200,
            ..ConnectionRate::default()
        },
    )]);
    audit.observe(now - 60, from_ref(&connection), &rates);
    assert_eq!(
        audit
            .readback(TrafficDimension::Domain, TrafficWindow::LastHour, now, 8)
            .totals
            .session_count,
        1
    );

    let commands = CommandApplication::new()
        .with_traffic_waveform(waveform.clone())
        .with_traffic_history(history.clone())
        .with_traffic_audit(audit.clone());

    commands
        .execute(CommandIntent::ClearTrafficHistory)
        .await
        .expect("the shared waveform owner answers the clear command");

    // The reader and the command handler share one Arc<Mutex<_>>: a clear
    // must be visible through the reader's own snapshot, not just acknowledged.
    assert!(waveform.snapshot().samples.is_empty());
    assert_eq!(waveform.snapshot().generation, 1);
    assert!(!history.snapshot().today_has_data);
    let cleared = audit.readback(TrafficDimension::Domain, TrafficWindow::LastHour, now, 8);
    assert!(cleared.rows.is_empty());
    assert_eq!(cleared.totals, Default::default());
    assert_eq!(cleared.revision, audit.revision());
}

#[tokio::test]
async fn the_clear_receipt_carries_the_owner_revision() {
    let waveform = TrafficWaveformApplication::new();
    let audit = TrafficAuditApplication::new();
    let commands = CommandApplication::new()
        .with_traffic_waveform(waveform)
        .with_traffic_audit(audit.clone());

    let receipt = commands
        .clear_traffic_history()
        .expect("the composed audit owner answers with a receipt");

    assert_eq!(receipt.revision, audit.revision());
    assert_eq!(receipt.totals, Default::default());
    assert_eq!(receipt.revision.get(), 1);
}

#[tokio::test]
async fn clearing_traffic_history_without_an_owner_refuses_instead_of_faking_success() {
    let commands = CommandApplication::new();
    let failure = commands
        .execute(CommandIntent::ClearTrafficHistory)
        .await
        .expect_err("no composed waveform owner");
    assert!(failure.message.contains("waveform owner"), "{failure:?}");
}
