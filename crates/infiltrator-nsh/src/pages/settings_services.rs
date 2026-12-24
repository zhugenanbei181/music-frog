//! Port-conflict and service-mode sections of the Settings page.
//!
//! The owner's readback is formatted by the shared projections and every
//! action is a typed intent; this module renders, it never derives a status.

use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::port_conflict::PortConflictSnapshot;
use infiltrator_contract::service_mode::{ServiceModeSnapshot, ServiceModeState};
use infiltrator_presentation::settings_status_projection::{
    format_port_conflicts, format_service_mode,
};
use infiltrator_shared::locales::Lang;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

/// The typed port-conflict probe/repair intent.
pub(super) fn port_conflict_intent() -> CommandIntent {
    CommandIntent::RepairPortConflicts
}

/// The shared port-conflict formatter's lines: one line per
/// probed binding, or the single not-probed line when the owner
/// has not probed yet.
pub(super) fn port_conflict_lines(locale: &str, snapshot: &PortConflictSnapshot) -> Vec<String> {
    format_port_conflicts(snapshot, &Lang(locale))
        .lines()
        .map(str::to_owned)
        .collect()
}

/// The port-conflict section: title, the probe/repair button, and
/// one line per formatted conflict from the owner readback.
pub(super) fn port_conflict_section(lines: Memo<Vec<String>>) -> impl IntoElement {
    let busy = signal(false);
    view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_3()
                .child(
                    text(move || store::tr("settings_port_conflict_title"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
                    button()
                        .test_id("settings-port-conflict-repair")
                        .disabled(move || busy.get() || !store::read(|s| s.is_some()))
                        .on_press(move || store::run_once(busy, port_conflict_intent()))
                        .px_3()
                        .py_1()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(move || store::tr("settings_port_conflict_probe_action"))
                                .text_color(move || theme().foreground),
                        ),
                ),
        )
        .child(view().test_id("settings-port-conflict-lines").child(each(
            move || lines.get(),
            |line: &String| line.clone(),
            |line, _depth| text(line.get_untracked()).text_color(move || theme().muted_foreground),
        )))
}

/// The typed service-mode preparation intent.
pub(super) fn service_mode_intent() -> CommandIntent {
    CommandIntent::PrepareServiceMode
}

/// The shared service-mode formatter over one readback.
pub(super) fn service_mode_line(locale: &str, snapshot: &ServiceModeSnapshot) -> String {
    format_service_mode(snapshot, &Lang(locale))
}

/// Do not offer preparation on unsupported or unavailable hosts.
pub(super) fn service_mode_actionable(snapshot: &ServiceModeSnapshot) -> bool {
    !matches!(
        snapshot.state,
        ServiceModeState::Ready | ServiceModeState::Unavailable | ServiceModeState::Unsupported
    )
}

/// The service-mode section: the formatted platform/state line
/// plus the preparation button while the readback is not Ready.
pub(super) fn service_mode_section() -> impl IntoElement {
    let busy = signal(false);
    let line = computed(move || {
        store::snapshot()
            .map(|snapshot| service_mode_line(&store::locale(), &snapshot.service_mode))
    });
    let actionable = computed(move || {
        store::snapshot().is_some_and(|snapshot| service_mode_actionable(&snapshot.service_mode))
    });
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_3()
        .child(
            text(move || {
                line.get()
                    .unwrap_or_else(|| store::tr("shell_readout_unknown"))
            })
            .text_color(move || theme().muted_foreground),
        )
        .child(
            when(
                move || actionable.get(),
                move || {
                    button()
                        .disabled(move || busy.get())
                        .on_press(move || store::run_once(busy, service_mode_intent()))
                        .px_3()
                        .py_1()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(move || store::tr("core_prepare_service_action"))
                                .text_color(move || theme().foreground),
                        )
                },
            )
            .otherwise(view),
        )
}
