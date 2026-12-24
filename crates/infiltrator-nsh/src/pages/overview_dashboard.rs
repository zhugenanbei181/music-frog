//! Home dashboard cards drawn from the same hero and traffic models as Lumen.
//! Uses smooth Bézier SVG area sparklines, flag plates, and crisp numeric hierarchy.

use super::rates_line;
use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::ip_quality::IpQualityStatus;
use infiltrator_contract::public_ip::PublicIpProbeStatus;
use infiltrator_contract::shell_readout::ShellObservation;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::dashboard_hero_projection::{
    DashboardHeroProjection, QualityObservation, TrafficWaveformProjection,
};
use infiltrator_presentation::shell_readout::rate_copy;
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::capability::Capability;
use nsh_base::{button, theme};
use nsh_core::{element::ImageSrc, prelude::*};

const UNKNOWN: &str = "—";

pub(super) fn hero_facts() -> impl IntoElement {
    let hero = computed(|| store::read(|s| s.map(DashboardHeroProjection::from_snapshot)));
    let flag_code = computed(|| {
        store::read(|s| {
            s.and_then(|s| s.public_ip.country_code.clone())
                .filter(|c| !c.trim().is_empty())
        })
    });
    view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_3()
                        .child(dynamic(move || {
                            let code = flag_code.get();
                            let plate = code.as_deref().unwrap_or(UNKNOWN);
                            ui_widgets::flag_plate(code.as_deref(), plate, 28.0)
                        }))
                        .child(
                            view()
                                .test_id("overview-hero-egress")
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                // The egress IP and its country code are two
                                // observed facts, not one "IP · CC" clause:
                                // each keeps its own text node and style.
                                .child(
                                    text(move || {
                                        hero.with(|h| {
                                            h.as_ref().map_or_else(
                                                || UNKNOWN.to_owned(),
                                                |h| h.exit_ip.clone(),
                                            )
                                        })
                                    })
                                    .text_size(ui::role_size(TextRole::Display))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .tabular_nums()
                                    .text_color(|| theme().foreground),
                                )
                                .child(when(
                                    move || {
                                        hero.with(|h| {
                                            h.as_ref()
                                                .is_some_and(|h| !h.exit_country_code.is_empty())
                                        })
                                    },
                                    move || {
                                        text(move || {
                                            hero.with(|h| {
                                                h.as_ref().map_or_else(String::new, |h| {
                                                    h.exit_country_code.clone()
                                                })
                                            })
                                        })
                                        .test_id("overview-hero-country")
                                        .text_size(ui::role_size(TextRole::Caption))
                                        .text_color(|| theme().muted_foreground)
                                    },
                                )),
                        )
                        .child(
                            when(
                                move || {
                                    hero.with(|h| {
                                        h.as_ref().is_some_and(|h| {
                                            matches!(h.quality, QualityObservation::Observed(_))
                                        })
                                    })
                                },
                                move || {
                                    view()
                                        .test_id("overview-hero-ip-quality")
                                        .px_3()
                                        .py(px(3.0))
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
                        ),
                )
                .child(probe_controls()),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_3()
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
                )),
        )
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
                .flex_row()
                .items_center()
                .gap_1()
                .px_3()
                .py(px(5.0))
                .rounded(px(999.0))
                .bg(|| theme().card)
                .border_1()
                .border_color(|| theme().border)
                .child(ui_widgets::icon_svg(IconSemantic::Globe, 13.0, || {
                    theme().muted_foreground
                }))
                .child(
                    text(|| store::tr("traffic_probe_btn"))
                        .text_size(ui::role_size(TextRole::Caption))
                        .text_color(|| theme().foreground),
                ),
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
                .flex_row()
                .items_center()
                .gap_1()
                .px_3()
                .py(px(5.0))
                .rounded(px(999.0))
                .bg(|| theme().card)
                .border_1()
                .border_color(|| theme().border)
                .child(ui_widgets::icon_svg(IconSemantic::Refresh, 13.0, || {
                    theme().muted_foreground
                }))
                .child(
                    text(quality_label)
                        .text_size(ui::role_size(TextRole::Caption))
                        .text_color(|| theme().foreground),
                ),
        )
}

fn fact<L: Fn() -> String + 'static, F: Fn() -> String + 'static>(
    id: &str,
    label: L,
    value: F,
) -> impl IntoElement + use<L, F> {
    ui::sub_card()
        .min_w(move || ui::clamped_min_w_inset(140.0, 32.0))
        .flex_1()
        .px_3()
        .py(px(6.0))
        .gap(px(2.0))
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
                .tabular_nums()
                .text_color(|| theme().foreground),
        )
}

#[derive(Clone, Debug, PartialEq)]
struct Series {
    live_rate: String,
    peak: String,
    total: String,
    points: Vec<f32>,
}

impl Default for Series {
    fn default() -> Self {
        Self {
            live_rate: UNKNOWN.into(),
            peak: UNKNOWN.into(),
            total: UNKNOWN.into(),
            points: Vec::new(),
        }
    }
}

fn series(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> [Series; 2] {
    let Some(s) = snapshot else {
        return [Series::default(), Series::default()];
    };
    let lang = Lang(locale);
    let projection = TrafficWaveformProjection::from_snapshot(s);
    let window = &s.traffic_waveform;
    let current = window.generation == s.core.generation && !window.samples.is_empty();
    let live = (s.shell_readout.generation == s.core.generation
        && s.shell_readout.session_token == s.core.session_token)
        .then_some(&s.shell_readout);
    let rate_text = |obs: Option<&ShellObservation<f64>>| {
        obs.filter(|r| r.value().is_some())
            .map_or_else(|| UNKNOWN.into(), |r| rate_copy(r, &lang))
    };
    let result =
        |live_rate: String, peak: String, total: String, points: Vec<f32>, valid: bool| Series {
            live_rate,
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
            rate_text(live.map(|r| &r.upload_bps)),
            projection.peak_up_formatted,
            projection.total_up_formatted,
            projection.normalized_up_points,
            window
                .samples
                .iter()
                .all(|n| n.upload_bps.is_finite() && n.upload_bps >= 0.0),
        ),
        result(
            rate_text(live.map(|r| &r.download_bps)),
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
    let observed = computed(|| store::read(|s| series(&store::locale(), s)));
    let rates = computed(|| store::read(|s| rates_line(&store::locale(), s)));
    view()
        .flex_col()
        .gap_2()
        .child(
            view()
                .test_id("overview-live-traffic")
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    text(move || rates.with(|r| r.connections.clone()))
                        .text_size(ui::role_size(TextRole::Caption))
                        .text_color(|| theme().muted_foreground),
                )
                .child(when(
                    move || rates.with(|r| r.failure.is_some()),
                    move || {
                        text(move || rates.with(|r| r.failure.clone().unwrap_or_default()))
                            .text_size(ui::role_size(TextRole::Caption))
                            .text_color(|| theme().destructive)
                    },
                ))
                .child(ui_widgets::icon_svg(IconSemantic::Network, 13.0, || {
                    theme().muted_foreground
                })),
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
    let (index, figure, meta, tone, grad_id, arrow) = if upload {
        (
            0,
            "overview-wave-up",
            "overview-traffic-up-meta",
            Tone::Accent,
            "mf-wave-up",
            "↑",
        )
    } else {
        (
            1,
            "overview-wave-down",
            "overview-traffic-down-meta",
            Tone::Success,
            "mf-wave-down",
            "↓",
        )
    };
    // The label comes from the shared copy owner, resolved on every render
    // so a language switch repaints it.
    let label = move || {
        let labels = super::traffic_labels(&store::locale());
        if upload {
            labels.upload
        } else {
            labels.download
        }
    };
    let has_chart = move || observed.with(|data| !data[index].points.is_empty());
    ui::sub_card()
        .flex_1()
        .min_w(move || ui::clamped_min_w_inset(200.0, 32.0))
        .p_3()
        .gap_1()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_1()
                .child(
                    text(arrow)
                        .text_size(ui::role_size(TextRole::Caption))
                        .text_color(move || ui::tone_ink(tone)),
                )
                .child(
                    text(label)
                        .text_size(ui::role_size(TextRole::Caption))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(|| theme().muted_foreground),
                ),
        )
        .child(
            text(move || observed.with(|data| data[index].live_rate.clone()))
                .test_id(if upload {
                    "overview-traffic-up-rate"
                } else {
                    "overview-traffic-down-rate"
                })
                .text_size(ui::role_size(TextRole::NumericLarge))
                .font_weight(FontWeight::SEMIBOLD)
                .tabular_nums()
                .text_color(move || {
                    if upload {
                        theme().foreground
                    } else {
                        ui::tone_ink(tone)
                    }
                }),
        )
        .child(
            when(has_chart, move || {
                view()
                    .test_id(figure)
                    .w_full()
                    .h(px(62.0))
                    .child(dynamic(move || {
                        let stroke = ui::tone_hex(tone);
                        let markup = observed.with(|data| {
                            ui_widgets::sparkline_area(
                                &data[index].points,
                                &stroke,
                                grad_id,
                                280.0,
                                62.0,
                            )
                        });
                        svg(ImageSrc::svg_markup(&markup)).w_full().h(px(62.0))
                    }))
            })
            .otherwise(|| {
                view()
                    .h(px(62.0))
                    .items_center()
                    .justify_center()
                    .rounded(|| theme().radius)
                    .bg(|| theme().muted)
                    .child(text(UNKNOWN).text_color(|| theme().muted_foreground))
            }),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_3()
                .child(
                    text(move || {
                        observed.with(|data| {
                            let series = &data[index];
                            store::tr("峰值 {value}").replace("{value}", &series.peak)
                        })
                    })
                    .test_id(meta)
                    .text_size(ui::role_size(TextRole::Micro))
                    .text_color(|| theme().muted_foreground),
                )
                .child(
                    text(move || {
                        observed.with(|data| {
                            let series = &data[index];
                            store::tr("累计 {value}").replace("{value}", &series.total)
                        })
                    })
                    .text_size(ui::role_size(TextRole::Micro))
                    .text_color(|| theme().muted_foreground),
                ),
        )
}
