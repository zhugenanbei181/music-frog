//! The Dns page's panels: the cache-flush confirmation flow over
//! the shared cache actions machine and projection, and the probe
//! section (latency test + STUN egress) rendering the snapshot
//! probe reports through their shared projections. Neither panel
//! holds phase of its own; every answer comes from the model or
//! the readback.

use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::dns_cache::DnsCacheOperationId;
use infiltrator_contract::dns_latency::DnsLatencyReport;
use infiltrator_contract::stun_probe::StunProbeReport;
use infiltrator_contract::surface_snapshot::DnsPageSnapshot;
use infiltrator_presentation::dns_cache_actions::DnsCacheActions;
use infiltrator_presentation::dns_cache_projection::project_cache;
use infiltrator_presentation::dns_latency_projection::project_dns_latency;
use infiltrator_presentation::stun_projection::project_stun;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_ports::error::PortError;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::store;

/// Fold one dispatch result into the unit result the shared
/// cache actions machine finishes with: any produced/accepted
/// completion is success, a typed rejection travels through,
/// other host failures become an honest not-ready failure.
pub(super) fn cache_result(result: Result<CommandResult, PortError>) -> Result<(), Failure> {
    match result {
        Ok(_) => Ok(()),
        Err(PortError::Rejected(failure)) => Err(failure),
        Err(other) => Err(Failure::new(ErrorCode::NotReady, other.to_string(), true)),
    }
}

/// Dispatch one begun cache operation and fold its completion
/// back into the shared actions model.
fn run_cache_operation(actions: Signal<DnsCacheActions>, operation: DnsCacheOperationId) {
    spawn(async move {
        let intent = CommandIntent::ClearDnsCache { operation };
        let result = cache_result(store::dispatch(intent).await);
        actions.update(|model| {
            model.finish(operation, result);
        });
    });
}

/// Run one begun-step transition (confirm or retry) on the shared
/// model and dispatch the operation it allocates, if any.
fn run_cache_step(
    actions: Signal<DnsCacheActions>,
    step: fn(&mut DnsCacheActions) -> Result<DnsCacheOperationId, Failure>,
) {
    let mut pending = None;
    actions.update(|model| {
        pending = step(model).ok();
    });
    if let Some(operation) = pending {
        run_cache_operation(actions, operation);
    }
}

/// The cache-flow panel: the shared projection's status and
/// per-target result lines, plus confirm/retry/close buttons
/// exactly while the projection offers them.
pub(super) fn cache_panel(actions: Signal<DnsCacheActions>) -> impl IntoElement {
    let model = actions.get();
    let view_model = project_cache(&model, &Lang(&store::locale()));
    let mut panel = view()
        .flex_col()
        .gap_2()
        .px_3()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(text(view_model.status).text_color(move || theme().foreground))
        .child(text(view_model.results_label).text_color(move || theme().muted_foreground))
        .child(text(view_model.fake_ip).text_color(move || theme().muted_foreground))
        .child(text(view_model.system).text_color(move || theme().muted_foreground));
    let mut row = view().flex_row().gap_2();
    if view_model.confirm {
        row = row.child(
            button()
                .on_press(move || run_cache_step(actions, DnsCacheActions::confirm))
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(
                    text(move || store::tr("dns_cache_confirm"))
                        .text_color(move || theme().foreground),
                ),
        );
    }
    if view_model.retry {
        row = row.child(
            button()
                .on_press(move || run_cache_step(actions, DnsCacheActions::retry))
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(
                    text(move || store::tr("dns_cache_retry"))
                        .text_color(move || theme().foreground),
                ),
        );
    }
    if view_model.close {
        row = row.child(
            button()
                .on_press(move || {
                    actions.update(|model| {
                        model.cancel();
                    });
                })
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .child(
                    text(move || store::tr("dns_cache_close"))
                        .text_color(move || theme().foreground),
                ),
        );
    }
    panel = panel.child(row);
    panel
}

/// The typed intent that probes every configured nameserver's
/// latency now; the per-server results land in the snapshot's
/// latency report.
pub(super) fn latency_test_intent() -> CommandIntent {
    CommandIntent::TestDnsLatency
}

/// The typed intent that runs the STUN egress probe now; the
/// observation and its egress comparison land in the snapshot's
/// STUN report.
pub(super) fn stun_probe_intent() -> CommandIntent {
    CommandIntent::RunStunProbe
}

/// The latency report as display lines: the shared summary first,
/// then one line per probed server, or the shared empty line when
/// nothing was probed yet.
pub(super) fn latency_display_lines(locale: &str, report: &DnsLatencyReport) -> Vec<String> {
    let display = project_dns_latency(report, &Lang(locale));
    let mut lines = vec![display.summary];
    if display.rows.is_empty() {
        lines.push(display.empty);
    } else {
        lines.extend(
            display
                .rows
                .iter()
                .map(|row| format!("{} [{}] {}", row.address, row.tier, row.outcome)),
        );
    }
    lines
}

/// The STUN report as display lines: the shared status first,
/// then each non-empty fact line (server, egress comparison,
/// boundary note) the projection published.
pub(super) fn stun_display_lines(locale: &str, report: &StunProbeReport) -> Vec<String> {
    let display = project_stun(report, &Lang(locale));
    let mut lines = vec![display.status];
    for part in [display.server, display.comparison, display.boundary] {
        if !part.is_empty() {
            lines.push(part);
        }
    }
    lines
}

/// The probe row and the latest probe readback lines: latency
/// test and STUN egress buttons over their shared projections.
pub(super) fn probe_section(data: &DnsPageSnapshot) -> impl IntoElement {
    let mut section = view().flex_col().gap_2().child(
        view()
            .flex_row()
            .gap_2()
            .child(
                button()
                    .on_press(move || super::dispatch_intent(latency_test_intent()))
                    .px_3()
                    .py_1()
                    .rounded(move || theme().radius)
                    .bg(move || theme().sidebar_accent)
                    .child(
                        text(move || store::tr("runtime_delay_test_one"))
                            .text_color(move || theme().foreground),
                    ),
            )
            .child(
                button()
                    .on_press(move || super::dispatch_intent(stun_probe_intent()))
                    .px_3()
                    .py_1()
                    .rounded(move || theme().radius)
                    .child(
                        text(move || store::tr("dns_stun_egress_action"))
                            .text_color(move || theme().foreground),
                    ),
            ),
    );
    for line in latency_display_lines(&store::locale(), &data.latency) {
        section = section.child(text(line).text_color(move || theme().muted_foreground));
    }
    for line in stun_display_lines(&store::locale(), &data.stun) {
        section = section.child(text(line).text_color(move || theme().muted_foreground));
    }
    section
}
