//! test-intent: behavior
use super::*;
use infiltrator_contract::resources::ResourceAvailability;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::EngineId;
use lurker_core_contract::identity::{
    CoreGeneration, CoreIdentity, CoreInstanceId, CoreScope, CoreVersion,
};

#[test]
fn resource_copy_uses_the_observed_limit_and_distinguishes_zero_missing_and_unsampled() {
    let snapshot = CoreResourceSnapshot::Observed {
        scope: Box::new(CoreScope {
            identity: CoreIdentity::new(
                EngineId::mihomo(),
                CoreInstanceId::new("projection-test").expect("instance"),
                Some(CoreVersion::new("test").expect("version")),
            ),
            generation: CoreGeneration::new(1),
            session_token: None,
        }),
        memory: ResourceAvailability::Available(0),
        cpu_percent: ResourceAvailability::Available(0.0),
        memory_soft_limit_bytes: 128 * 1024 * 1024,
        gc: Box::new(CoreGcStatus::Collected {
            before_bytes: 1,
            after_bytes: 0,
        }),
    };
    let en = project_core_resources(&snapshot, &Lang("en-US"));
    let zh = project_core_resources(&snapshot, &Lang("zh-CN"));
    // Each fact stands on its own, so a surface can give it its own place.
    assert_eq!(en.memory, "0.0 MiB");
    assert_eq!(en.cpu, "0.0%");
    assert_eq!(en.memory_limit, "128.0");
    assert_eq!(en.gc, "Collected, after=0.0 MiB");
    assert_eq!(zh.memory, "0.0 MiB");
    assert_eq!(zh.cpu, "0.0%");
    assert_eq!(zh.memory_limit, "128.0");
    assert_eq!(zh.gc, "已回收，读回=0.0 MiB");
    let unobserved = project_core_resources(&CoreResourceSnapshot::default(), &Lang("en-US"));
    assert_eq!(unobserved.memory, "Not observed");
    assert_eq!(unobserved.cpu, "Not observed");
    assert_eq!(unobserved.memory_limit, "512.0");
    assert_eq!(unobserved.gc, "Not attempted");
}

#[test]
fn ready_mtu_with_missing_observations_never_reports_zero_or_claims_application() {
    let snapshot = MtuNegotiationSnapshot {
        state: MtuProbeState::Ready,
        ..Default::default()
    };
    let en = format_mtu(&snapshot, &Lang("en-US"));
    assert_eq!(
        en,
        "Active link: physical=? → TUN=? · MSS=? · overhead=80 · applied=Not applied"
    );
    assert!(!en.contains("=0"));
}

#[test]
fn status_failure_is_redacted_and_user_braces_are_not_reinterpreted_in_either_locale() {
    let rejected = CoreArtifactVerification::Rejected {
        engine_id: EngineId::new("mihomo").unwrap(),
        version: "v1 {message}".into(),
        failure: Failure::new(
            ErrorCode::Authentication,
            "https://example.test/?token=private&reason={version}",
            true,
        ),
    };
    for locale in ["zh-CN", "en-US"] {
        let text = format_integrity(&rejected, &Lang(locale));
        assert!(!text.contains("private"));
        assert!(text.contains("v1 {message}"));
        assert!(text.contains("reason={version}"));
    }
}
