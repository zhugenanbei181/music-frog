use infiltrator_contract::subscription_import::SubscriptionFilterDraft;
use infiltrator_contract::surface_snapshot::ProfileSnapshot;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::profile_protection::ProfileWriteProtection;

use super::project_profile_share_qr;

fn profile(url: &str) -> ProfileSnapshot {
    ProfileSnapshot {
        id: "office".to_owned(),
        name: "Office".to_owned(),
        url: url.to_owned(),
        updated_at: String::new(),
        upload_bytes: None,
        download_bytes: None,
        total_bytes: None,
        is_active: true,
        user_agent: String::new(),
        insecure_skip_verify: false,
        etag: None,
        last_modified: None,
        has_backup: false,
        cron_expression: None,
        auto_update_enabled: false,
        update_interval_hours: None,
        next_update: None,
        auto_reload_core: true,
        filter: SubscriptionFilterDraft::default(),
        filter_source: Err(Failure::unsupported("test has no workspace")),
        write_protection: ProfileWriteProtection::default(),
    }
}

#[test]
fn share_qr_wraps_the_contract_import_uri_and_redacts_source_secrets() {
    let projection = project_profile_share_qr(&profile(
        "https://example.test/sub?token=supersecret&flag=hk",
    ))
    .expect("a subscription URL is shareable");

    assert!(
        projection
            .import_uri
            .starts_with("clash://install-config?url=")
    );
    assert!(projection.import_uri.contains("token%3DREDACTED"));
    assert!(!projection.import_uri.contains("supersecret"));
    assert_eq!(projection.profile_name, "Office");
}

#[test]
fn share_qr_publishes_a_real_symbol_with_a_quiet_zone() {
    let projection = project_profile_share_qr(&profile("https://example.test/sub?flag=hk"))
        .expect("a short subscription URL is encodable");
    let matrix = &projection.matrix;

    assert!(matrix.width >= 29, "normal QR plus four-module quiet zone");
    assert!(matrix.dark_count() > 100);
    for offset in 0..4 {
        for index in 0..matrix.width {
            assert!(!matrix.is_dark(index, offset));
            assert!(!matrix.is_dark(index, matrix.width - 1 - offset));
            assert!(!matrix.is_dark(offset, index));
            assert!(!matrix.is_dark(matrix.width - 1 - offset, index));
        }
    }
}

#[test]
fn a_local_profile_has_no_share_source() {
    let failure =
        project_profile_share_qr(&profile("")).expect_err("local profiles are not shareable");

    assert_eq!(failure.code, ErrorCode::Unsupported);
    assert!(failure.message.contains("no subscription source"));
}
