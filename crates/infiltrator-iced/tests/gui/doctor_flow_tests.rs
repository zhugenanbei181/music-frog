//! Doctor 体检面板的消息处理与状态迁移（headless：单测从不发起真实 HTTP，
//! 只驱动 `Result` 消息；demo 拦截在 dispatcher 层验证）。
//! Mounted via `src/test_mounts.rs` (crate root).
//! test-intent: behavior

use crate::state::AppState;
use crate::types::message::bus::Message;
use infiltrator_contract::doctor::{
    BootstrapReport, BootstrapStep, DoctorAction, DoctorCheckResult, DoctorFixAction,
    DoctorFixReport, DoctorReport, DoctorStatus,
};
use infiltrator_presentation::doctor_actions::DoctorActionPhase;
use lurker_core_contract::error::InfiltratorError;

fn check(id: &str, status: DoctorStatus) -> DoctorCheckResult {
    DoctorCheckResult {
        id: id.to_string(),
        category: "config".to_string(),
        status,
        summary: format!("summary of {id}"),
        detail: None,
        hint: Some(format!("hint for {id}")),
    }
}

fn report(checks: Vec<DoctorCheckResult>) -> DoctorReport {
    DoctorReport {
        started_at: 1,
        finished_at: 2,
        checks,
    }
}

/// The action the shared phase machine is currently running.
fn running_action(state: &AppState) -> Option<DoctorAction> {
    match &state.diag.doctor.action.phase {
        DoctorActionPhase::Pending(pending) => Some(pending.action.clone()),
        DoctorActionPhase::Idle | DoctorActionPhase::Failed { .. } => None,
    }
}

#[test]
fn test_run_doctor_enters_the_shared_pending_phase_and_report_ready_stores_report() {
    let (mut state, _) = AppState::new();
    let _ = state.update(Message::RunDoctor);
    assert_eq!(
        running_action(&state),
        Some(DoctorAction::Diagnose),
        "RunDoctor enters the shared pending phase"
    );
    assert!(state.diag.doctor.failure().is_none());

    let sample = report(vec![
        check("config.settings_parse", DoctorStatus::Pass),
        check("config.configs_dir", DoctorStatus::Warn),
        check("process.pidfile", DoctorStatus::Fail),
        check("network.controller", DoctorStatus::Skip),
    ]);
    let _ = state.update(Message::DoctorReportReady(Ok(sample)));

    assert_eq!(state.diag.doctor.action.phase, DoctorActionPhase::Idle);
    let stored = state.diag.doctor.report.as_ref().expect("report stored");
    assert_eq!(stored.checks.len(), 4);
    assert_eq!(stored.count_by_status(DoctorStatus::Pass), 1);
    assert_eq!(stored.count_by_status(DoctorStatus::Warn), 1);
    assert_eq!(stored.count_by_status(DoctorStatus::Fail), 1);
    assert_eq!(stored.count_by_status(DoctorStatus::Skip), 1);
}

#[test]
fn test_run_doctor_is_guarded_while_busy() {
    let (mut state, _) = AppState::new();
    let _ = state.update(Message::RunDoctor);
    // busy 期间重复触发不改变状态（节流），也不会清掉在途标记。
    let _ = state.update(Message::RunDoctor);
    assert_eq!(running_action(&state), Some(DoctorAction::Diagnose));
    let _ = state.update(Message::RunDoctorFix);
    assert_eq!(
        running_action(&state),
        Some(DoctorAction::Diagnose),
        "a different operation cannot overlap the active check"
    );
}

#[test]
fn test_doctor_report_error_surfaces_in_panel_and_clears_busy() {
    let (mut state, _) = AppState::new();
    let _ = state.update(Message::RunDoctor);
    let _ = state.update(Message::DoctorReportReady(Err(InfiltratorError::Internal(
        "connection refused".to_string(),
    ))));

    assert!(
        state
            .diag
            .doctor
            .failure()
            .is_some_and(|failure| failure.message.contains("connection refused")),
        "panel error must surface the transport failure"
    );
    assert!(!state.diag.doctor.is_busy());
    assert!(state.diag.doctor.report.is_none());
}

#[test]
fn test_doctor_report_error_keeps_previous_report_visible() {
    let (mut state, _) = AppState::new();
    let _ = state.update(Message::DoctorReportReady(Ok(report(vec![check(
        "config.settings_parse",
        DoctorStatus::Pass,
    )]))));
    // 刷新失败（服务已停）时保留上一份报告，并进入面板失败阶段。
    let _ = state.update(Message::RunDoctor);
    let _ = state.update(Message::DoctorReportReady(Err(InfiltratorError::Internal(
        "closed".to_string(),
    ))));
    assert!(
        state.diag.doctor.report.is_some(),
        "previous report must stay visible"
    );
    assert!(state.diag.doctor.failure().is_some());
}

#[test]
fn test_doctor_fix_transitions_and_clears_busy() {
    let (mut state, _) = AppState::new();
    let _ = state.update(Message::RunDoctorFix);
    assert_eq!(running_action(&state), Some(DoctorAction::RepairAll));

    let fixed = DoctorFixReport {
        actions: vec![DoctorFixAction {
            id: "config.configs_dir".to_string(),
            summary: "created configs dir".to_string(),
        }],
    };
    let _ = state.update(Message::DoctorFixApplied(Ok(fixed)));
    assert_eq!(state.diag.doctor.action.phase, DoctorActionPhase::Idle);
    assert!(state.diag.doctor.failure().is_none());
}

#[test]
fn test_doctor_fix_error_sets_panel_error() {
    let (mut state, _) = AppState::new();
    let _ = state.update(Message::RunDoctorFix);
    let _ = state.update(Message::DoctorFixApplied(Err(InfiltratorError::Internal(
        "fix failed".to_string(),
    ))));
    assert!(matches!(
        &state.diag.doctor.action.phase,
        DoctorActionPhase::Failed { .. }
    ));
    assert!(state.diag.doctor.failure().is_some());
}

#[test]
fn test_bootstrap_transitions_and_clears_busy() {
    let (mut state, _) = AppState::new();
    let _ = state.update(Message::RunBootstrap);
    assert_eq!(running_action(&state), Some(DoctorAction::Bootstrap));

    let bootstrapped = BootstrapReport {
        steps: vec![BootstrapStep {
            id: "configs_dir".to_string(),
            executed: true,
            detail: "created".to_string(),
        }],
    };
    let _ = state.update(Message::BootstrapFinished(Ok(bootstrapped)));
    assert_eq!(state.diag.doctor.action.phase, DoctorActionPhase::Idle);
    assert!(state.diag.doctor.failure().is_none());

    // Err 分支进入失败阶段并保留可见错误。
    let _ = state.update(Message::RunBootstrap);
    let _ = state.update(Message::BootstrapFinished(Err(InfiltratorError::Internal(
        "bootstrap failed".to_string(),
    ))));
    assert!(matches!(
        &state.diag.doctor.action.phase,
        DoctorActionPhase::Failed { .. }
    ));
    assert!(state.diag.doctor.failure().is_some());
}

#[test]
fn test_doctor_actions_are_noop_in_demo_mode() {
    let (mut state, _) = AppState::new();
    state.shell.demo = true;
    for message in [
        Message::RunDoctor,
        Message::RunDoctorFix,
        Message::RunBootstrap,
    ] {
        let _ = state.update(message.clone());
    }
    assert_eq!(state.diag.doctor.action.phase, DoctorActionPhase::Idle);
}

#[test]
fn test_the_doctor_panel_reads_the_shared_action_phase() {
    // The panel keeps no phase of its own: the busy flag, the failure and
    // the running action all come from the shared stage machine, so the
    // surface cannot contradict the owner.
    let (mut state, _) = AppState::new();
    assert!(!state.diag.doctor.is_busy());
    assert!(state.diag.doctor.current_action().is_none());

    let _ = state.update(Message::RunDoctor);
    assert!(state.diag.doctor.is_busy());
    assert_eq!(
        state.diag.doctor.current_action(),
        Some(&DoctorAction::Diagnose)
    );

    let _ = state.update(Message::DoctorReportReady(Err(InfiltratorError::Internal(
        "boom".to_string(),
    ))));
    assert!(!state.diag.doctor.is_busy());
    assert!(state.diag.doctor.failure().is_some());
}

#[test]
fn test_doctor_status_badge_mapping() {
    use crate::view::components::BadgeKind;
    use crate::view::doctor::status_badge_kind;
    use infiltrator_presentation::doctor_projection::status_key;
    use infiltrator_shared::locales::{Lang, Localizer};
    assert_eq!(status_badge_kind(DoctorStatus::Pass), BadgeKind::Success);
    assert_eq!(status_badge_kind(DoctorStatus::Warn), BadgeKind::Warning);
    assert_eq!(status_badge_kind(DoctorStatus::Fail), BadgeKind::Danger);
    assert_eq!(status_badge_kind(DoctorStatus::Skip), BadgeKind::Neutral);
    assert_eq!(
        Lang("en-US").tr(status_key(DoctorStatus::Pass)).as_ref(),
        "PASS"
    );
    assert_eq!(
        Lang("en-US").tr(status_key(DoctorStatus::Warn)).as_ref(),
        "WARN"
    );
    assert_eq!(
        Lang("en-US").tr(status_key(DoctorStatus::Fail)).as_ref(),
        "FAIL"
    );
    assert_eq!(
        Lang("en-US").tr(status_key(DoctorStatus::Skip)).as_ref(),
        "SKIP"
    );
}

#[test]
fn test_doctor_report_deserializes_admin_api_shape() {
    // 与 /admin/api/doctor 的 JSON 形状（DoctorRunResponse flatten report）
    // 对齐：exit_code 是额外键，反序列化必须忽略。
    let raw = serde_json::json!({
        "started_at": 100,
        "finished_at": 200,
        "exit_code": 1,
        "checks": [
            {
                "id": "config.settings_parse",
                "category": "config",
                "status": "pass",
                "summary": "App settings file parses as TOML",
                "detail": null,
                "hint": null
            },
            {
                "id": "config.configs_dir",
                "category": "config",
                "status": "fail",
                "summary": "Configs directory exists"
            }
        ]
    });
    let parsed: DoctorReport = serde_json::from_value(raw).expect("admin shape must parse");
    assert_eq!(parsed.checks.len(), 2);
    assert_eq!(parsed.checks[0].status, DoctorStatus::Pass);
    assert_eq!(parsed.checks[1].status, DoctorStatus::Fail);
    assert!(parsed.checks[1].hint.is_none(), "hint/detail are optional");
    assert_eq!(parsed.count_by_status(DoctorStatus::Fail), 1);
}
