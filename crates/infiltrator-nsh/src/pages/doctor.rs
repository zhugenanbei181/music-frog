//! The Doctor page: the last diagnostics run from the host's doctor
//! snapshot. Running diagnostics and repairing a fixable check are
//! typed intents carrying the snapshot's own check ids; the page holds
//! no check state of its own. Bootstrap initialization, like the
//! diagnostic run beside it, is a header action dispatched as its
//! typed intent.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::doctor::DoctorStatus;
use infiltrator_contract::surface_snapshot::{DoctorCheckSnapshot, SurfaceSnapshot};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::store;

pub(crate) fn doctor() -> NavPage {
    let heading = store::tr("nav_doctor");
    let rows = computed(move || {
        let snapshot = store::snapshot();
        rows_for(&store::locale(), snapshot.as_ref())
    });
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
                                store::tr("doctor_diagnose_action"),
                                run_intent(),
                            ))
                            .child(action_button(
                                store::tr("doctor_btn_bootstrap"),
                                bootstrap_intent(),
                            ))
                            .child(
                                when(
                                    move || any_fixable.get(),
                                    move || {
                                        action_button(
                                            store::tr("doctor_btn_fix"),
                                            CommandIntent::RepairAllDoctorIssues,
                                        )
                                    },
                                )
                                .otherwise(view),
                            ),
                    )
                    .child(
                        text(move || {
                            let snapshot = store::snapshot();
                            summary_line(&store::locale(), snapshot.as_ref())
                        })
                        .text_color(move || theme().muted_foreground),
                    )
                    .child(
                        text(store::tr("doctor_suite_title"))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || theme().foreground),
                    )
                    .child(each(
                        move || rows.get(),
                        |row: &Row| row.key(),
                        |row, _depth| {
                            dynamic(move || {
                                let Row {
                                    check_id,
                                    label,
                                    detail,
                                    fix_available,
                                } = row.get();
                                check_row(check_id, label, detail, fix_available)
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
            store::tr("doctor_btn_fix"),
            repair_intent(&check_id),
        ));
    }
    row
}

/// A header/row action button dispatching one typed intent.
fn action_button(label: String, intent: CommandIntent) -> impl IntoElement {
    button()
        .on_press(move || {
            let intent = intent.clone();
            spawn(async move {
                if let Err(error) = store::dispatch(intent).await {
                    log::warn!("nsh doctor: dispatch failed: {error}");
                }
            });
        })
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .child(text(label).text_color(move || theme().foreground))
}

/// The typed repair intent for exactly this snapshot check.
fn repair_intent(check_id: &str) -> CommandIntent {
    CommandIntent::RepairDoctorIssue {
        check_id: check_id.to_owned(),
    }
}

/// Run intent, named so tests pin the header action.
fn run_intent() -> CommandIntent {
    CommandIntent::RunDoctorDiagnostics
}

/// Bootstrap intent, named so tests pin the header action.
fn bootstrap_intent() -> CommandIntent {
    CommandIntent::BootstrapDoctor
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
            PageStatus::Failed { failure } => {
                format!(
                    "{}: {}",
                    lang.text("shell_readout_unknown"),
                    failure.message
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
    use lurker_core_contract::error::Failure;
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
    fn intents_carry_the_snapshot_check_id() {
        assert_eq!(
            repair_intent("ports"),
            CommandIntent::RepairDoctorIssue {
                check_id: "ports".to_owned()
            }
        );
        assert_eq!(run_intent(), CommandIntent::RunDoctorDiagnostics);
        assert_eq!(bootstrap_intent(), CommandIntent::BootstrapDoctor);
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
