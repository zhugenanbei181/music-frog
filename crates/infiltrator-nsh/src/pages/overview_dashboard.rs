//! Home dashboard cards drawn from the same hero and traffic models as Lumen.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::TextRole;
use infiltrator_contract::ip_quality::IpQualityStatus;
use infiltrator_contract::public_ip::PublicIpProbeStatus;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::dashboard_hero_projection::{
    DashboardHeroProjection, QualityObservation, TrafficWaveformProjection,
};
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::capability::Capability;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

use super::rates_line;
use crate::components::ui::{self, Tone};
use crate::store;

const UNKNOWN: &str = "—";

pub(super) fn hero_facts() -> impl IntoElement {
    let hero = computed(|| store::read(|s| s.map(DashboardHeroProjection::from_snapshot)));
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_3()
        .child(fact(
            "overview-hero-egress",
            || store::tr("overview_current_ip"),
            move || {
                hero.with(|h| {
                    h.as_ref().map_or_else(
                        || UNKNOWN.to_owned(),
                        |h| {
                            if h.exit_country_code.is_empty() {
                                h.exit_ip.clone()
                            } else {
                                format!("{} · {}", h.exit_ip, h.exit_country_code)
                            }
                        },
                    )
                })
            },
        ))
        .child(fact(
            "overview-hero-uptime",
            || Lang(&store::locale()).tr("运行时长").into_owned(),
            move || {
                hero.with(|h| {
                    h.as_ref()
                        .map_or(UNKNOWN, |h| h.fact_row.uptime.value.text())
                        .to_owned()
                })
            },
        ))
        .child(fact(
            "overview-hero-organization",
            || Lang(&store::locale()).tr("组织").into_owned(),
            move || {
                hero.with(|h| {
                    h.as_ref()
                        .map_or(UNKNOWN, |h| h.fact_row.organization.value.text())
                        .to_owned()
                })
            },
        ))
        .child(
            when(
                move || {
                    hero.with(|h| {
                        h.as_ref()
                            .is_some_and(|h| matches!(h.quality, QualityObservation::Observed(_)))
                    })
                },
                move || {
                    view()
                        .test_id("overview-hero-ip-quality")
                        .px_3()
                        .py_1()
                        .rounded(px(999.0))
                        .bg(|| ui::tint(Tone::Success))
                        .border_1()
                        .border_color(|| ui::tone_border(Tone::Success))
                        .child(
                            text(move || {
                                hero.with(|h| {
                                    h.as_ref()
                                        .map(|h| store::tr(h.quality.copy_key()))
                                        .unwrap_or_default()
                                })
                            })
                            .text_size(ui::role_size(TextRole::Caption))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(|| ui::tone_ink(Tone::Success)),
                        )
                },
            )
            .otherwise(view),
        )
        .child(probe_controls())
}

fn probe_controls() -> impl IntoElement {
    let ip_busy = signal(false);
    let quality_busy = signal(false);
    let can_probe = computed(|| {
        store::read(|s| {
            s.is_some_and(|s| {
                s.capabilities.supports(Capability::Speedtest)
                    && !matches!(
                        s.public_ip.status,
                        PublicIpProbeStatus::Probing | PublicIpProbeStatus::Unsupported
                    )
            })
        })
    });
    let can_probe_quality = computed(|| {
        store::read(|s| {
            s.is_some_and(|s| {
                s.capabilities.supports(Capability::Speedtest)
                    && !matches!(
                        s.ip_quality.status,
                        IpQualityStatus::Probing | IpQualityStatus::Unsupported
                    )
            })
        })
    });
    let quality_label = move || {
        store::read(|s| match s.map(|s| &s.ip_quality.status) {
            Some(IpQualityStatus::Failed(_)) => store::tr("common_retry"),
            _ => store::tr("refresh"),
        })
    };
    view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(
            button()
                .test_id("overview-hero-ip-probe")
                .disabled(move || ip_busy.get() || !can_probe.get())
                .on_press(move || {
                    if can_probe.get_untracked() {
                        store::run_once(ip_busy, CommandIntent::RefreshPublicIpProbe);
                    }
                })
                .px_3()
                .py_1()
                .rounded(|| theme().radius)
                .bg(|| theme().sidebar_accent)
                .child(text(|| store::tr("traffic_probe_btn")).text_color(|| theme().foreground)),
        )
        .child(
            button()
                .test_id("overview-hero-ip-quality-refresh")
                .disabled(move || quality_busy.get() || !can_probe_quality.get())
                .on_press(move || {
                    if can_probe_quality.get_untracked() {
                        store::run_once(quality_busy, CommandIntent::RefreshIpQuality { ip: None });
                    }
                })
                .px_3()
                .py_1()
                .rounded(|| theme().radius)
                .bg(|| theme().sidebar_accent)
                .child(text(quality_label).text_color(|| theme().foreground)),
        )
}

fn fact<L: Fn() -> String + 'static, F: Fn() -> String + 'static>(
    id: &str,
    label: L,
    value: F,
) -> impl IntoElement + use<L, F> {
    ui::sub_card()
        .min_w(px(120.0))
        .flex_1()
        .child(
            text(label)
                .text_size(ui::role_size(TextRole::Micro))
                .text_color(|| theme().muted_foreground),
        )
        .child(
            text(value)
                .test_id(id)
                .text_size(ui::role_size(TextRole::BodyLarge))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
}

#[derive(Clone, Debug, PartialEq)]
struct Series {
    peak: String,
    total: String,
    points: Vec<f32>,
}

impl Default for Series {
    fn default() -> Self {
        Self {
            peak: UNKNOWN.into(),
            total: UNKNOWN.into(),
            points: Vec::new(),
        }
    }
}

fn series(snapshot: Option<&SurfaceSnapshot>) -> [Series; 2] {
    let Some(s) = snapshot else {
        return [Series::default(), Series::default()];
    };
    let projection = TrafficWaveformProjection::from_snapshot(s);
    let window = &s.traffic_waveform;
    let current = window.generation == s.core.generation && !window.samples.is_empty();
    let result = |peak: String, total: String, points: Vec<f32>, valid: bool| Series {
        peak: if current && valid {
            peak
        } else {
            UNKNOWN.into()
        },
        total: if s.traffic_history.today_has_data {
            total
        } else {
            UNKNOWN.into()
        },
        points: if current && valid && window.is_drawable() {
            points
        } else {
            vec![]
        },
    };
    [
        result(
            projection.peak_up_formatted,
            projection.total_up_formatted,
            projection.normalized_up_points,
            window
                .samples
                .iter()
                .all(|n| n.upload_bps.is_finite() && n.upload_bps >= 0.0),
        ),
        result(
            projection.peak_down_formatted,
            projection.total_down_formatted,
            projection.normalized_down_points,
            window
                .samples
                .iter()
                .all(|n| n.download_bps.is_finite() && n.download_bps >= 0.0),
        ),
    ]
}

pub(super) fn traffic_cards() -> impl IntoElement {
    let observed = computed(|| store::read(series));
    view()
        .flex_col()
        .gap_3()
        .child(
            text(|| store::read(|s| rates_line(&store::locale(), s)))
                .test_id("overview-live-traffic")
                .text_color(|| theme().muted_foreground),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_3()
                .child(traffic_series(observed, true))
                .child(traffic_series(observed, false)),
        )
}

fn traffic_series(observed: Memo<[Series; 2]>, upload: bool) -> impl IntoElement {
    let (index, label, figure, meta) = if upload {
        (
            0,
            "overview_upload",
            "overview-wave-up",
            "overview-traffic-up-meta",
        )
    } else {
        (
            1,
            "overview_download",
            "overview-wave-down",
            "overview-traffic-down-meta",
        )
    };
    let has_chart = move || observed.with(|data| !data[index].points.is_empty());
    let slots = computed(move || {
        observed.with(|data| {
            data[index]
                .points
                .iter()
                .copied()
                .enumerate()
                .collect::<Vec<_>>()
        })
    });
    let tint = move || {
        if upload {
            theme().chart_1
        } else {
            theme().chart_2
        }
    };
    view()
        .flex_1()
        .min_w(px(140.0))
        .flex_col()
        .gap_2()
        .bg(|| theme().background)
        .border_1()
        .border_color(|| theme().border)
        .rounded(|| theme().radius)
        .p_3()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text(move || store::tr(label))
                        .text_size(ui::role_size(TextRole::Caption))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(|| theme().foreground),
                )
                .child(view().w(px(8.0)).h(px(8.0)).rounded(px(999.0)).bg(tint)),
        )
        .child(
            when(has_chart, move || {
                view()
                    .test_id(figure)
                    .flex_row()
                    .items_end()
                    .gap(px(1.0))
                    .h(px(44.0))
                    .bg(|| theme().muted)
                    .child(each(
                        move || slots.get(),
                        |slot: &(usize, f32)| slot.0,
                        move |slot, _| {
                            view()
                                .flex_1()
                                .h(move || relative(slot.get().1.clamp(0.0, 1.0)))
                                .bg(tint)
                        },
                    ))
            })
            .otherwise(|| {
                view()
                    .h(px(44.0))
                    .items_center()
                    .justify_center()
                    .bg(|| theme().muted)
                    .child(text(UNKNOWN).text_color(|| theme().muted_foreground))
            }),
        )
        .child(
            text(move || {
                observed.with(|data| {
                    let series = &data[index];
                    let peak = store::tr("峰值 {value}").replace("{value}", &series.peak);
                    let total = store::tr("累计 {value}").replace("{value}", &series.total);
                    format!("{peak} · {total}")
                })
            })
            .test_id(meta)
            .text_color(|| theme().muted_foreground),
        )
}
