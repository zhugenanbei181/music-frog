//! The Dns page's panels: the cache-flush confirmation flow over
//! the shared cache actions machine and projection, and the probe
//! section (latency test + STUN egress) rendering the snapshot
//! probe reports through their shared projections. Neither panel
//! holds phase of its own; every answer comes from the model or
//! the readback.

use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::dns_cache::DnsCacheOperationId;
use infiltrator_contract::dns_latency::DnsLatencyReport;
use infiltrator_contract::dns_leak::{DnsLeakOperation, DnsLeakReport, DnsLeakStatus};
use infiltrator_contract::stun_probe::StunProbeReport;
use infiltrator_contract::surface_snapshot::DnsPageSnapshot;
use infiltrator_presentation::dns_cache_actions::DnsCacheActions;
use infiltrator_presentation::dns_cache_projection::project_cache;
use infiltrator_presentation::dns_latency_projection::project_dns_latency;
use infiltrator_presentation::dns_leak_projection::{LeakRow, LeakTone, project_leak};
use infiltrator_presentation::stun_projection::project_stun;
use infiltrator_shared::dns_observation::DnsObservationTone;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_ports::error::PortError;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::store;

/// Fold one dispatch result into the unit result the shared
/// cache actions machine finishes with: any produced/accepted
/// completion is success, a typed rejection travels through,
/// other host failures become an honest not-ready failure.
pub(super) fn cache_result(result: Result<CommandResult, PortError>) -> Result<(), Failure> {
    match result {
        Ok(CommandResult::Rejected { failure, .. }) => Err(failure),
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
pub(super) fn cache_panel(actions: Signal<DnsCacheActions>, page: Owner) -> impl IntoElement {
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
    let mut row = view().flex_row().flex_wrap().gap_2();
    if view_model.confirm {
        row = row.child(
            button()
                .test_id("dns-fake-ip-flush-confirm")
                .on_press(move || page.run(|| run_cache_step(actions, DnsCacheActions::confirm)))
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
                .test_id("dns-fake-ip-flush-retry")
                .on_press(move || page.run(|| run_cache_step(actions, DnsCacheActions::retry)))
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

/// The latency report as display lines: the shared summary first, then the
/// shared empty line when nothing was probed yet. Each probed server is
/// rendered by `latency_rows` as three fields of its own, so no address
/// appears twice.
pub(super) fn latency_display_lines(locale: &str, report: &DnsLatencyReport) -> Vec<String> {
    let display = project_dns_latency(report, &Lang(locale));
    let mut lines = vec![display.summary];
    if display.rows.is_empty() {
        lines.push(display.empty);
    }
    lines
}

/// The latency report as its rows: each server's address, tier and outcome
/// are three fields of their own, so a slow server reads as a slow server
/// and not as one sentence that glues three facts together.
fn latency_rows(locale: &str, report: &DnsLatencyReport) -> Vec<LatencyRowView> {
    let display = project_dns_latency(report, &Lang(locale));
    display
        .rows
        .iter()
        .map(|row| LatencyRowView {
            address: row.address.clone(),
            tier: row.tier.clone(),
            outcome: row.outcome.clone(),
            tone: row.tone,
        })
        .collect()
}

/// One probed server's three facts, each one a field of its own.
struct LatencyRowView {
    address: String,
    tier: String,
    outcome: String,
    tone: DnsObservationTone,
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
            .flex_wrap()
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
    for row in latency_rows(&store::locale(), &data.latency) {
        let mut facts = view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                text(row.address.clone())
                    .text_size(ui::role_size(TextRole::Micro))
                    .text_color(move || theme().foreground),
            )
            .child(ui::badge(row.tier.clone(), observation_tone(row.tone)));
        if !row.outcome.is_empty() {
            facts = facts.child(
                text(row.outcome.clone())
                    .text_size(ui::role_size(TextRole::Micro))
                    .text_color(move || theme().muted_foreground),
            );
        }
        section = section.child(facts);
    }
    for line in stun_display_lines(&store::locale(), &data.stun) {
        section = section.child(text(line).text_color(move || theme().muted_foreground));
    }
    section
}

/// The shared observation tone as the surface's semantic tone.
fn observation_tone(tone: DnsObservationTone) -> Tone {
    match tone {
        DnsObservationTone::Neutral => Tone::Neutral,
        DnsObservationTone::Success => Tone::Success,
        DnsObservationTone::Warning => Tone::Warning,
        DnsObservationTone::Danger => Tone::Danger,
    }
}

/// Independent from the profile-backed page: a failed DNS configuration
/// read must not hide the last probe or prevent a supported retry.
fn leak_intent(report: &DnsLeakReport) -> Option<CommandIntent> {
    if matches!(report.status, DnsLeakStatus::Unsupported { .. })
        || matches!(report.operation, DnsLeakOperation::Running)
    {
        None
    } else {
        Some(CommandIntent::TestDnsLeak)
    }
}

/// The shared leak tone as the surface's semantic tone.
fn leak_tone(tone: LeakTone) -> Tone {
    match tone {
        LeakTone::Neutral => Tone::Neutral,
        LeakTone::Success => Tone::Success,
        LeakTone::Warning => Tone::Warning,
        LeakTone::Danger => Tone::Danger,
    }
}

pub(super) fn leak_section() -> impl IntoElement {
    let report = computed(|| store::read(|s| s.map(|s| s.dns_leak.clone())));
    let display = computed(move || {
        report.with(|r| r.as_ref().map(|r| project_leak(r, &Lang(&store::locale()))))
    });
    ui::surface_card()
        .gap_2()
        .p_4()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text(|| store::tr("dns_leak_probe_title"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(|| theme().foreground),
                )
                .child(
                    when(
                        move || report.with(|r| r.as_ref().and_then(leak_intent).is_some()),
                        move || {
                            button()
                                .test_id("dns-leak-probe")
                                .px_3()
                                .py_2()
                                .rounded(|| theme().radius)
                                .bg(|| theme().sidebar_accent)
                                .border_1()
                                .border_color(|| theme().border)
                                .on_press(move || {
                                    if let Some(intent) =
                                        report.with(|r| r.as_ref().and_then(leak_intent))
                                    {
                                        super::dispatch_intent(intent);
                                    }
                                })
                                .child(ui_widgets::action_label(
                                    IconSemantic::Target,
                                    TextRole::Body,
                                    || theme().foreground,
                                    move || {
                                        store::tr(
                                            if report.with(|r| {
                                                matches!(
                                                    r.as_ref().map(|r| &r.operation),
                                                    Some(DnsLeakOperation::Failed { .. })
                                                )
                                            }) {
                                                "dns_leak_btn_retry"
                                            } else {
                                                "dns_leak_btn_run"
                                            },
                                        )
                                    },
                                ))
                        },
                    )
                    .otherwise(view),
                ),
        )
        .child(
            view()
                .flex_col()
                .gap_1()
                .child(
                    text(move || {
                        display.with(|d| {
                            d.as_ref()
                                .map(|d| {
                                    let mut lines = vec![d.conclusion.clone(), d.sources.clone()];
                                    if d.rows.is_empty() {
                                        lines.push(d.empty.clone());
                                    }
                                    lines.extend(d.feedback.clone());
                                    lines.join("\n")
                                })
                                .unwrap_or_else(|| store::tr("shell_readout_unknown"))
                        })
                    })
                    .text_color(|| theme().muted_foreground),
                )
                .child(view().flex_col().gap_1().child(each(
                    move || {
                        display.with(|d| d.as_ref().map(|d| d.rows.clone()).unwrap_or_default())
                    },
                    |row: &LeakRow| format!("{}:{}", row.resolver, row.authority),
                    // The key names the row (resolver:authority); every fact it
                    // shows is read inside `dynamic`, so a changed outcome or
                    // tone under the same key re-renders instead of freezing.
                    |row, _| {
                        dynamic(move || {
                            let row = row.get();
                            let key = row.resolver.replace(['.', ':'], "-");
                            let authority_id = format!("dns-leak-authority-{key}");
                            let resolver_id = format!("dns-leak-resolver-{key}");
                            view()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(ui::status_dot(move || leak_tone(row.tone)))
                                .child(
                                    text(row.authority.clone())
                                        .test_id(&authority_id)
                                        .text_size(ui::role_size(TextRole::Micro))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(move || theme().foreground),
                                )
                                .child(
                                    text(row.resolver.clone())
                                        .test_id(&resolver_id)
                                        .text_size(ui::role_size(TextRole::Micro))
                                        .text_color(|| theme().muted_foreground),
                                )
                                .child(
                                    text(row.outcome.clone())
                                        .text_size(ui::role_size(TextRole::Micro))
                                        .text_color(|| theme().muted_foreground),
                                )
                        })
                    },
                ))),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn leak_probe_has_no_duplicate_or_unsupported_action() {
        let mut report = DnsLeakReport::default();
        assert_eq!(leak_intent(&report), Some(CommandIntent::TestDnsLeak));
        report.operation = DnsLeakOperation::Running;
        assert_eq!(leak_intent(&report), None);
        report.operation = DnsLeakOperation::Failed {
            failure: Failure::unsupported("no readback"),
        };
        assert_eq!(leak_intent(&report), Some(CommandIntent::TestDnsLeak));
        assert_eq!(leak_intent(&DnsLeakReport::unsupported("no probe")), None);
    }
}
