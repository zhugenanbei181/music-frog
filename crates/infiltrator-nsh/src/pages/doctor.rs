//! The Doctor page: the last diagnostics run from the host's doctor
//! snapshot. The shared recovery reducer correlates one gesture with
//! its terminal. Only the owner's observation supplies diagnostic facts.

use infiltrator_contract::doctor::{DoctorAction, DoctorStatus};
use infiltrator_contract::surface_snapshot::{DoctorCheckSnapshot, SurfaceSnapshot};
use infiltrator_presentation::doctor_actions::{DoctorActionPhase, DoctorActionState};
use infiltrator_presentation::doctor_projection::watchdog_status_text;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageStatus;
use lurker_core_contract::redact::redact_line;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::store;

pub(crate) fn doctor() -> NavPage {
    let heading = store::tr("nav_doctor");
    let recovery = Recovery {
        state: signal((None, DoctorActionState::default())),
        page: Owner::current(),
    };
    let rows = computed(|| store::read(|snapshot| rows_for(&store::locale(), snapshot)));
    let any_fixable = computed(move || {
        store::snapshot().is_some_and(|snapshot| {
            snapshot
                .pages
                .doctor
                .data
                .as_ref()
                .is_some_and(|data| data.checks.iter().any(|check| check.fix_available))
        })
    });
    nav_page()
        .title(heading.clone())
        .header(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_3()
                .p_3()
                .border_b_1()
                .border_b_color(move || theme().border)
                .child(
                    text(move || store::tr("nav_doctor"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                ),
        )
        .child(
            scroll().test_id("doctor-viewport").flex_1().child(
                view()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(action_button(
                                recovery,
                                "doctor-diagnose",
                                "doctor_diagnose_action",
                                DoctorAction::Diagnose,
                            ))
                            .child(action_button(
                                recovery,
                                "doctor-bootstrap",
                                "doctor_btn_bootstrap",
                                DoctorAction::Bootstrap,
                            ))
                            .child(
                                when(
                                    move || any_fixable.get(),
                                    move || {
                                        action_button(
                                            recovery,
                                            "doctor-repair-all",
                                            "doctor_btn_fix",
                                            DoctorAction::RepairAll,
                                        )
                                    },
                                )
                                .otherwise(view),
                            ),
                    )
                    .child(recovery_feedback(recovery))
                    .child(
                        text(|| store::read(|s| summary_line(&store::locale(), s)))
                            .text_color(move || theme().muted_foreground),
                    )
                    .child(
                        text(store::tr("doctor_suite_title"))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || theme().foreground),
                    )
                    .child(
                        text(|| {
                            store::read(|s| {
                                s.map(|s| {
                                    watchdog_status_text(&s.core.watchdog, &Lang(&store::locale()))
                                })
                                .unwrap_or_else(|| store::tr("shell_readout_unknown"))
                            })
                        })
                        .text_color(|| theme().muted_foreground),
                    )
                    .child(each(
                        move || rows.get(),
                        |row: &Row| row.key(),
                        move |row, _depth| {
                            dynamic(move || {
                                let Row {
                                    check_id,
                                    label,
                                    detail,
                                    fix_available,
                                } = row.get();
                                check_row(recovery, check_id, label, detail, fix_available)
                            })
                        },
                    )),
            ),
        )
}

/// One diagnostics row: the check's own id for the repair intent, its
/// name, and its observed state word with detail/hint facts.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    check_id: String,
    label: String,
    detail: String,
    fix_available: bool,
}

impl Row {
    fn key(&self) -> String {
        format!("doctor:{}", self.check_id)
    }
}

fn check_row(
    recovery: Recovery,
    check_id: String,
    label: String,
    detail: String,
    fix_available: bool,
) -> impl IntoElement {
    let mut row = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .child(
            view()
                .flex_col()
                .gap_1()
                .child(text(label).text_color(move || theme().foreground))
                .child(text(detail).text_color(move || theme().muted_foreground)),
        );
    if fix_available {
        row = row.child(action_button(
            recovery,
            &format!("doctor-repair-{check_id}"),
            "doctor_repair_row",
            DoctorAction::RepairOne(check_id),
        ));
    }
    row
}

/// A retry belongs to the same rendered owner generation and the same check.
#[derive(Clone, Copy)]
struct Recovery {
    state: Signal<(Option<CoreScope>, DoctorActionState)>,
    page: Owner,
}

impl Recovery {
    fn read<T>(self, project: impl FnOnce(Option<&DoctorActionState>) -> T) -> T {
        let scope = store::read(|s| s?.core.scope());
        self.state.with(|(captured, actions)| {
            project((scope.is_some() && *captured == scope).then_some(actions))
        })
    }

    fn busy(self) -> bool {
        self.read(|actions| {
            actions.is_some_and(|a| matches!(&a.phase, DoctorActionPhase::Pending(_)))
        })
    }

    fn retry_action(self) -> Option<DoctorAction> {
        self.read(|actions| {
            let actions = actions.filter(|a| a.can_retry())?;
            match &actions.phase {
                DoctorActionPhase::Failed { retry_action, .. } => Some(retry_action.clone()),
                _ => None,
            }
        })
    }

    fn run(self, action: Option<DoctorAction>) {
        let selected = action.clone().or_else(|| self.retry_action());
        if self.busy() || !selected.as_ref().is_some_and(can_act) {
            return;
        }
        let scope = store::read(|s| s?.core.scope());
        let mut pending = None;
        self.state.update(|(captured, actions)| {
            if *captured != scope {
                *captured = scope.clone();
                *actions = DoctorActionState::default();
            }
            pending = match action {
                Some(action) => actions.begin(action),
                None => actions.begin_retry(),
            }
            .ok();
        });
        if let Some(pending) = pending {
            let command = store::dispatch(pending.action.intent());
            self.page.run(|| {
                spawn(async move {
                    let result = command.await.map(|_| ()).map_err(Failure::from);
                    if store::read(|s| s?.core.scope()) == scope {
                        self.state.update(|(captured, actions)| {
                            if *captured == scope {
                                actions.finish(pending.token, result);
                            }
                        });
                    }
                });
            });
        }
    }
}

fn can_act(action: &DoctorAction) -> bool {
    store::read(|snapshot| {
        let Some(s) = snapshot.filter(|s| s.core.scope().is_some()) else {
            return false;
        };
        let page = &s.pages.doctor;
        if matches!(
            page.status,
            PageStatus::Loading | PageStatus::Unavailable { .. }
        ) {
            return false;
        }
        match action {
            DoctorAction::Diagnose | DoctorAction::Bootstrap => true,
            DoctorAction::RepairAll | DoctorAction::RepairOne(_) => {
                page.data.as_ref().is_some_and(|report| {
                    report.checks.iter().any(|check| {
                        check.fix_available
                            && match action {
                                DoctorAction::RepairOne(id) => check.id == *id,
                                _ => true,
                            }
                    })
                })
            }
        }
    })
}

fn action_button(
    recovery: Recovery,
    id: &str,
    copy: &'static str,
    action: DoctorAction,
) -> impl IntoElement + use<> {
    let allowed = action.clone();
    button()
        .test_id(id)
        .disabled(move || recovery.busy() || !can_act(&allowed))
        .on_press(move || recovery.run(Some(action.clone())))
        .px_3()
        .py_1()
        .rounded(|| theme().radius)
        .child(text(move || store::tr(copy)).text_color(|| theme().foreground))
}

fn recovery_feedback(recovery: Recovery) -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .child(
            text(move || {
                recovery.read(|actions| match actions.map(|a| &a.phase) {
                    Some(DoctorActionPhase::Pending(_)) => store::tr("doctor_operation_pending"),
                    Some(DoctorActionPhase::Failed { failure, .. }) => {
                        redact_line(&failure.message, &[])
                    }
                    Some(DoctorActionPhase::Idle) | None => String::new(),
                })
            })
            .test_id("doctor-feedback")
            .text_color(|| theme().foreground),
        )
        .child(
            when(
                move || {
                    recovery
                        .retry_action()
                        .is_some_and(|action| can_act(&action))
                },
                move || {
                    button()
                        .test_id("doctor-retry")
                        .on_press(move || recovery.run(None))
                        .self_start()
                        .px_3()
                        .py_1()
                        .rounded(|| theme().radius)
                        .bg(|| theme().sidebar_accent)
                        .child(
                            text(|| store::tr("doctor_retry_action"))
                                .text_color(|| theme().foreground),
                        )
                },
            )
            .otherwise(view),
        )
}

/// Last-run time plus pass count over the observed checks.
fn summary_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let page = &snapshot.pages.doctor;
    let Some(data) = page.data.as_ref() else {
        return match &page.status {
            PageStatus::Unavailable { failure } | PageStatus::Failed { failure } => {
                format!(
                    "{}: {}",
                    lang.text("shell_readout_unknown"),
                    redact_line(&failure.message, &[])
                )
            }
            _ => lang.text("shell_readout_unknown").into_owned(),
        };
    };
    let passed = data
        .checks
        .iter()
        .filter(|check| check.state == DoctorStatus::Pass)
        .count();
    let last_run = if data.last_run.trim().is_empty() {
        lang.text("shell_readout_unknown").into_owned()
    } else {
        interpolate(
            lang.text("doctor_last_run_value").as_ref(),
            &[("time", data.last_run.trim())],
        )
    };
    format!("{last_run} · {passed}/{}", data.checks.len())
}

/// Every check row in snapshot order.
fn rows_for(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let Some(data) = snapshot.pages.doctor.data.as_ref() else {
        return Vec::new();
    };
    data.checks
        .iter()
        .map(|check| Row {
            check_id: check.id.clone(),
            label: check.name.clone(),
            detail: row_detail(check, &lang),
            fix_available: check.fix_available,
        })
        .collect()
}

fn status_word(lang: &Lang<'_>, status: DoctorStatus) -> String {
    let key = match status {
        DoctorStatus::Pass => "doctor_status_pass",
        DoctorStatus::Warn => "doctor_status_warn",
        DoctorStatus::Fail => "doctor_status_fail",
        DoctorStatus::Skip => "doctor_status_skip",
    };
    lang.text(key).into_owned()
}

fn row_detail(check: &DoctorCheckSnapshot, lang: &Lang<'_>) -> String {
    let mut parts = vec![format!(
        "{} · {}",
        status_word(lang, check.state),
        check.category
    )];
    if !check.detail.trim().is_empty() {
        parts.push(check.detail.trim().to_owned());
    }
    if let Some(hint) = check
        .hint
        .as_deref()
        .map(str::trim)
        .filter(|h| !h.is_empty())
    {
        parts.push(hint.to_owned());
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use infiltrator_contract::surface_snapshot::DoctorPageSnapshot;
    use lurker_core_contract::page::PageData;

    fn check(id: &str, state: DoctorStatus, fix_available: bool) -> DoctorCheckSnapshot {
        DoctorCheckSnapshot {
            kind: None,
            detail_copy_key: None,
            id: id.to_owned(),
            name: format!("Check {id}"),
            category: "core".to_owned(),
            state,
            detail: "observed detail".to_owned(),
            fix_available,
            hint: None,
        }
    }

    fn fixture_snapshot() -> SurfaceSnapshot {
        let mut snapshot = SurfaceSnapshot::unavailable(
            SurfaceKind::NshDesktop,
            HostKind::Desktop,
            Failure::unsupported("test host"),
        );
        snapshot.pages.doctor = PageData {
            status: PageStatus::Ready,
            data: Some(DoctorPageSnapshot {
                overall_healthy: false,
                last_run: "2026-12-11 10:00".to_owned(),
                checks: vec![
                    check("binary", DoctorStatus::Pass, false),
                    check("ports", DoctorStatus::Fail, true),
                ],
                report_started_at: None,
                report_finished_at: None,
            }),
        };
        snapshot
    }

    #[test]
    fn rows_carry_state_detail_and_fixability() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot));
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].check_id, "binary");
        assert!(rows[0].detail.contains("通过"), "{}", rows[0].detail);
        assert!(!rows[0].fix_available);
        assert_eq!(rows[1].check_id, "ports");
        assert!(rows[1].detail.contains("失败"), "{}", rows[1].detail);
        assert!(rows[1].fix_available);
        let line = summary_line("zh-CN", Some(&snapshot));
        assert!(line.contains("1/2"), "{line}");
        assert!(line.contains("2026-12-11"), "{line}");
    }

    #[test]
    fn without_a_snapshot_the_page_is_honestly_empty() {
        assert!(rows_for("zh-CN", None).is_empty());
        assert_eq!(
            summary_line("zh-CN", None),
            Lang("zh-CN").text("shell_readout_unknown")
        );
    }
}
