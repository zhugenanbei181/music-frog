//! The Proxies page's multi-round probe band.
//!
//! The band consumes the owner's published speedtest state: the run's
//! identity, its phase and its concurrency. Every control submits one typed
//! intent and renders the owner's readback; the page keeps no phase,
//! progress or concurrency of its own.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::speedtest::{
    SpeedtestConcurrency, SpeedtestPhase, SpeedtestRounds, SpeedtestSnapshot, SpeedtestTarget,
};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::outbound::identity::SnapshotRevision;
use lurker_core_contract::outbound::probe::OutboundProbeBatchScope;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::store;

const MAX_CONCURRENCY: u8 = 30;

/// The shared speedtest facts of one published snapshot.
fn observed_speedtest(snapshot: Option<&SurfaceSnapshot>) -> Option<SpeedtestSnapshot> {
    snapshot.map(|snapshot| snapshot.speedtest.clone())
}

/// The inventory revision the probe target is fenced to.
fn inventory_revision(snapshot: Option<&SurfaceSnapshot>) -> Option<SnapshotRevision> {
    let inventory = snapshot?.outbound_inventory.data.as_ref()?;
    Some(inventory.revision())
}

/// The target of one multi-round probe over the observed inventory.
fn speedtest_target(snapshot: Option<&SurfaceSnapshot>) -> Option<SpeedtestTarget> {
    let snapshot = snapshot?;
    let scope = snapshot.core.scope()?;
    let revision = inventory_revision(Some(snapshot))?;
    SpeedtestTarget::new(
        scope,
        revision,
        OutboundProbeBatchScope::All,
        SpeedtestRounds::DEFAULT,
    )
    .ok()
}

/// Whether the owner can be asked for a probe over the observed inventory.
///
/// The surface builds the target from the owner's own scope and inventory
/// revision; whether the engine supports the probe is the owner's decision,
/// and a refusal arrives as a typed failure rather than a hidden control.
fn can_start(snapshot: Option<&SurfaceSnapshot>) -> bool {
    speedtest_target(snapshot).is_some()
}

/// The phase copy of the owner's published run.
fn phase_copy(catalog: &Lang<'_>, snapshot: Option<&SpeedtestSnapshot>) -> String {
    let Some(snapshot) = snapshot else {
        return catalog.tr("speedtest_phase_idle").into_owned();
    };
    catalog
        .tr(match snapshot.state.phase() {
            SpeedtestPhase::Idle => "speedtest_phase_idle",
            SpeedtestPhase::Probing => "speedtest_phase_probing",
            SpeedtestPhase::CancelRequested => "speedtest_phase_cancel_requested",
            SpeedtestPhase::Completed => "speedtest_phase_completed",
            SpeedtestPhase::Cancelled => "speedtest_phase_cancelled",
            SpeedtestPhase::Failed { .. } => "speedtest_phase_failed",
            SpeedtestPhase::Unavailable { .. } => "speedtest_phase_unavailable",
        })
        .into_owned()
}

/// The badge tone of the owner's published phase (typed, never parsed
/// back out of the localized phase copy).
fn phase_tone(snapshot: Option<&SpeedtestSnapshot>) -> Tone {
    let Some(snapshot) = snapshot else {
        return Tone::Neutral;
    };
    match snapshot.state.phase() {
        SpeedtestPhase::Idle | SpeedtestPhase::Cancelled => Tone::Neutral,
        SpeedtestPhase::Probing => Tone::Accent,
        SpeedtestPhase::CancelRequested => Tone::Warning,
        SpeedtestPhase::Completed => Tone::Success,
        SpeedtestPhase::Failed { .. } | SpeedtestPhase::Unavailable { .. } => Tone::Danger,
    }
}

pub(super) fn band() -> impl IntoElement {
    let busy = signal(false);
    let snapshot = computed(store::snapshot);
    let speedtest = computed(move || observed_speedtest(snapshot.get().as_ref()));
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .max_w(relative(1.0))
        .min_w(px(0.0))
        .gap_2()
        .child(
            text(|| store::tr("speedtest_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(
            view()
                .test_id("proxies-speedtest-phase")
                .child(ui::reactive_badge(
                    move || {
                        let locale = store::locale();
                        phase_copy(&Lang(&locale), speedtest.get().as_ref())
                    },
                    move || phase_tone(speedtest.get().as_ref()),
                )),
        )
        .child(
            button()
                .test_id("proxies-speedtest-start")
                .disabled(move || busy.get() || !can_start(snapshot.get().as_ref()))
                .on_press(move || {
                    if busy.get_untracked() {
                        return;
                    }
                    let Some(target) = speedtest_target(snapshot.get().as_ref()) else {
                        return;
                    };
                    busy.set(true);
                    let command = store::dispatch(CommandIntent::StartSpeedtest { target });
                    spawn(async move {
                        let _ = command.await;
                        busy.set(false);
                    });
                })
                .px_3()
                .py_1()
                .rounded(|| theme().radius)
                .bg(|| theme().primary)
                .child(ui_widgets::action_label(
                    IconSemantic::Zap,
                    TextRole::Body,
                    || theme().primary_foreground,
                    || store::tr("speedtest_btn_start"),
                )),
        )
        .child(
            button()
                .test_id("proxies-speedtest-cancel")
                .disabled(move || {
                    busy.get()
                        || !speedtest
                            .get()
                            .is_some_and(|speedtest| speedtest.state.is_running())
                })
                .on_press(move || {
                    if busy.get_untracked() {
                        return;
                    }
                    let Some(run_id) = speedtest.get().and_then(|s| s.state.run_id()) else {
                        return;
                    };
                    busy.set(true);
                    let command = store::dispatch(CommandIntent::CancelSpeedtestRun { run_id });
                    spawn(async move {
                        let _ = command.await;
                        busy.set(false);
                    });
                })
                .px_3()
                .py_1()
                .rounded(|| theme().radius)
                .bg(|| theme().sidebar_accent)
                .child(ui_widgets::action_label(
                    IconSemantic::Square,
                    TextRole::Body,
                    || theme().foreground,
                    || store::tr("speedtest_cancel"),
                )),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(2.0))
                .px(px(2.0))
                .py(px(2.0))
                .rounded(px(999.0))
                .bg(|| theme().background)
                .border_1()
                .border_color(|| theme().border)
                .child(
                    button()
                        .test_id("proxies-speedtest-concurrency-down")
                        .disabled(move || {
                            busy.get() || !speedtest.get().is_some_and(|s| s.concurrency.get() > 1)
                        })
                        .on_press(move || {
                            if busy.get_untracked() {
                                return;
                            }
                            let Some(concurrency) = speedtest.get().map(|s| s.concurrency) else {
                                return;
                            };
                            let Some(next) =
                                SpeedtestConcurrency::new(concurrency.get().saturating_sub(1)).ok()
                            else {
                                return;
                            };
                            busy.set(true);
                            let command = store::dispatch(CommandIntent::SetSpeedtestConcurrency {
                                concurrency: next,
                            });
                            spawn(async move {
                                let _ = command.await;
                                busy.set(false);
                            });
                        })
                        .px_2()
                        .py(px(2.0))
                        .child(text("-").text_color(|| theme().foreground)),
                )
                .child(
                    text(move || {
                        let concurrency = speedtest
                            .get()
                            .map(|speedtest| speedtest.concurrency.get())
                            .unwrap_or_default();
                        format!("{} {concurrency}", store::tr("speedtest_concurrency_label"))
                    })
                    .test_id("proxies-speedtest-concurrency")
                    .text_color(|| theme().muted_foreground),
                )
                .child(
                    button()
                        .test_id("proxies-speedtest-concurrency-up")
                        .disabled(move || {
                            busy.get()
                                || !speedtest
                                    .get()
                                    .is_some_and(|s| s.concurrency.get() < MAX_CONCURRENCY)
                        })
                        .on_press(move || {
                            if busy.get_untracked() {
                                return;
                            }
                            let Some(concurrency) = speedtest.get().map(|s| s.concurrency) else {
                                return;
                            };
                            let Some(next) =
                                SpeedtestConcurrency::new(concurrency.get().saturating_add(1)).ok()
                            else {
                                return;
                            };
                            busy.set(true);
                            let command = store::dispatch(CommandIntent::SetSpeedtestConcurrency {
                                concurrency: next,
                            });
                            spawn(async move {
                                let _ = command.await;
                                busy.set(false);
                            });
                        })
                        .px_2()
                        .py(px(2.0))
                        .child(text("+").text_color(|| theme().foreground)),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use lurker_core_contract::error::Failure;

    fn snapshot_with_speedtest(concurrency: u8) -> SurfaceSnapshot {
        let mut snapshot = SurfaceSnapshot::unavailable(
            SurfaceKind::NshDesktop,
            HostKind::Desktop,
            Failure::unsupported("test host"),
        );
        snapshot.speedtest.concurrency =
            SpeedtestConcurrency::new(concurrency).expect("valid concurrency");
        snapshot
    }

    #[test]
    fn an_unobserved_snapshot_reads_as_an_idle_run() {
        let lang = Lang("zh-CN");
        assert_eq!(
            phase_copy(&lang, None),
            lang.tr("speedtest_phase_idle").into_owned()
        );
    }

    #[test]
    fn phase_tones_follow_the_typed_phase_not_the_copy() {
        assert_eq!(phase_tone(None), Tone::Neutral);
        let snapshot = snapshot_with_speedtest(4);
        assert_eq!(phase_tone(Some(&snapshot.speedtest)), Tone::Neutral);
    }

    #[test]
    fn the_target_needs_an_observed_inventory_revision() {
        let snapshot = snapshot_with_speedtest(4);
        assert!(inventory_revision(Some(&snapshot)).is_none());
        assert!(speedtest_target(Some(&snapshot)).is_none());
        assert!(!can_start(Some(&snapshot)));
    }
}
