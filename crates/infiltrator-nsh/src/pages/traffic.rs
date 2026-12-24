//! The Traffic page (surface-local): live rates through the shared
//! traffic readout projection plus the owner's rolling
//! traffic history as dual-series bars. Sizes only reflect host-supplied
//! normalized fractions, with actual byte counts alongside. Clearing
//! history is the typed `ClearTrafficHistory` intent, shown only when the owner recorded data.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::traffic_history::TrafficBarSnapshot;
use infiltrator_presentation::traffic_readout::{
    TrafficFreshness, TrafficReadout, project_traffic_readout,
};
use infiltrator_shared::byte_units::format_bytes;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::identity::CoreScope;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::ImageSrc, element::NavPage, prelude::*};
use std::sync::Weak;

use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::store;

pub(crate) fn traffic() -> NavPage {
    let heading = store::tr("nav_traffic");
    let live = computed(move || {
        let locale = store::locale();
        store::read(|s| live_summary(&locale, s))
    });
    let rows = computed(move || {
        let locale = store::locale();
        store::read(|s| rows_for(&locale, s))
    });
    let can_review_clear = computed(|| clear_source().is_some());
    let clear_requested = signal(None::<ClearReview>);
    effect(move || {
        let observed = clear_source();
        if clear_requested.with_untracked(|staged| staged.is_some() && staged != &observed) {
            // The review belongs to the old source, even if the button
            // temporarily disappeared before the next owner publication.
            clear_requested.set(None);
        }
    });
    nav_page().title(heading.clone()).child(
        scroll().flex_1().child(
            view()
                .flex_col()
                .gap_3()
                .p_4()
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
                                .gap_2()
                                .child(rate_card(
                                    "↑",
                                    "overview_upload",
                                    Tone::Accent,
                                    move || live.with(|l| l.upload.clone()),
                                ))
                                .child(rate_card(
                                    "↓",
                                    "overview_download",
                                    Tone::Success,
                                    move || live.with(|l| l.download.clone()),
                                )),
                        )
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    when(
                                        move || live.with(|l| !l.status.is_empty()),
                                        move || {
                                            ui::reactive_badge(
                                                move || live.with(|l| l.status.clone()),
                                                move || freshness_tone(live.with(|l| l.freshness)),
                                            )
                                        },
                                    )
                                    .otherwise(view),
                                )
                                .child(
                                    when(
                                        move || can_review_clear.get(),
                                        move || clear_button(clear_requested),
                                    )
                                    .otherwise(view),
                                ),
                        ),
                )
                .child(waveform())
                .child(each(
                    move || rows.get(),
                    |row: &Row| row.key(),
                    |row, _depth| match row.get_untracked() {
                        Row::Section { title, figures } => view()
                            .pt_1()
                            .flex_col()
                            .gap_1()
                            .child(
                                text(title)
                                    .text_size(ui::role_size(TextRole::Caption))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(move || theme().muted_foreground),
                            )
                            .child(figure_row(figures)),
                        Row::Entry {
                            label,
                            figures,
                            bars,
                        } => ui::row_card()
                            .flex_col()
                            .gap_2()
                            .px_3()
                            .py(px(10.0))
                            .child(
                                view()
                                    .flex_row()
                                    .flex_wrap()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        text(label)
                                            .text_size(ui::role_size(TextRole::Caption))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(move || theme().foreground),
                                    )
                                    .child(figure_row(figures)),
                            )
                            .when_some(bars, |v, bars| v.child(history_chart(bars))),
                    },
                )),
        ),
    )
}

#[derive(Clone, Debug, PartialEq)]
struct LiveSummary {
    upload: String,
    download: String,
    status: String,
    freshness: TrafficFreshness,
}

fn live_summary(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> LiveSummary {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return LiveSummary {
            upload: "—".into(),
            download: "—".into(),
            status: String::new(),
            freshness: TrafficFreshness::Unobserved,
        };
    };
    let TrafficReadout {
        upload_display,
        download_display,
        freshness,
        failure,
        status,
        ..
    } = project_traffic_readout(&snapshot.shell_readout, &snapshot.traffic_waveform, &lang);
    LiveSummary {
        upload: upload_display,
        download: download_display,
        status: if failure.is_empty() { status } else { failure },
        freshness,
    }
}

fn freshness_tone(freshness: TrafficFreshness) -> Tone {
    match freshness {
        TrafficFreshness::Current => Tone::Success,
        TrafficFreshness::Stale => Tone::Warning,
        TrafficFreshness::Failed => Tone::Danger,
        TrafficFreshness::Unobserved => Tone::Neutral,
    }
}

fn rate_card(
    arrow: &'static str,
    label_key: &'static str,
    tone: Tone,
    value: impl Fn() -> String + 'static,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(2.0))
        .min_w(px(170.0))
        .px_3()
        .py_2()
        .rounded(px(11.0))
        .bg(move || ui::tint(tone))
        .border_1()
        .border_color(move || ui::tone_border(tone))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_1()
                .child(
                    text(arrow)
                        .text_size(ui::role_size(TextRole::Micro))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || ui::tone_ink(tone)),
                )
                .child(
                    text(move || store::tr(label_key))
                        .text_size(ui::role_size(TextRole::Micro))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(|| theme().muted_foreground),
                ),
        )
        .child(
            text(value)
                .text_size(ui::role_size(TextRole::BodyLarge))
                .font_weight(FontWeight::SEMIBOLD)
                .tabular_nums()
                .text_color(|| theme().foreground),
        )
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Bars {
    up: f32,
    down: f32,
}

impl Bars {
    fn new(up: f32, down: f32) -> Self {
        let clamp = |n: f32| {
            if n.is_finite() {
                n.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        Self {
            up: clamp(up),
            down: clamp(down),
        }
    }
}

fn history_chart(bars: Bars) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(4.0))
        .w_full()
        .child(track_bar(bars.up, Tone::Accent))
        .child(track_bar(bars.down, Tone::Success))
}

fn track_bar(fraction: f32, tone: Tone) -> impl IntoElement {
    view()
        .w_full()
        .h(px(4.0))
        .rounded(px(999.0))
        .bg(move || theme().muted)
        .overflow_hidden()
        .child(
            view()
                .h_full()
                .w(relative(fraction.clamp(0.0, 1.0)))
                .rounded(px(999.0))
                .bg(move || ui::tone_ink(tone)),
        )
}

/// The host owns the sample window. Give both directions the same scale
/// and keep each timeline slot reactive as the rolling window advances.
fn waveform_bars(snapshot: &SurfaceSnapshot) -> Vec<(usize, Bars)> {
    let window = &snapshot.traffic_waveform;
    if !window.is_drawable() {
        return vec![];
    }
    let peak = window
        .samples
        .iter()
        .flat_map(|s| [s.upload_bps, s.download_bps])
        .filter(|n| n.is_finite())
        .fold(0.0, f64::max);
    let scale = if peak > 0.0 { peak } else { 1.0 };
    window
        .samples
        .iter()
        .enumerate()
        .map(|(index, s)| {
            (
                index,
                Bars::new(
                    (s.upload_bps / scale) as f32,
                    (s.download_bps / scale) as f32,
                ),
            )
        })
        .collect()
}

fn waveform() -> impl IntoElement {
    let samples = computed(move || store::read(|s| s.map(waveform_bars)).unwrap_or_default());
    when(
        move || samples.with(|s| !s.is_empty()),
        move || {
            view()
                .flex_col()
                .gap_2()
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_3()
                        .child(legend_chip(Tone::Accent, "↑", "overview_upload"))
                        .child(legend_chip(Tone::Success, "↓", "overview_download")),
                )
                .child(
                    view()
                        .test_id("traffic-waveform")
                        .w_full()
                        .h(px(160.0))
                        .p_3()
                        .rounded(px(12.0))
                        .bg(move || theme().card)
                        .border_1()
                        .border_color(move || theme().border)
                        .child(dynamic(move || {
                            let bars = samples.get();
                            let up: Vec<f32> = bars.iter().map(|(_, bar)| bar.up).collect();
                            let down: Vec<f32> = bars.iter().map(|(_, bar)| bar.down).collect();
                            let markup = ui_widgets::sparkline_dual_area(
                                &up,
                                &down,
                                &ui::tone_hex(Tone::Accent),
                                &ui::tone_hex(Tone::Success),
                                720.0,
                                136.0,
                            );
                            svg(ImageSrc::svg_markup(&markup)).w_full().h_full()
                        })),
                )
        },
    )
    .otherwise(view)
}

fn legend_chip(tone: Tone, arrow: &'static str, label_key: &'static str) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(ui::status_dot(move || tone))
        .child(
            text(move || format!("{arrow} {}", store::tr(label_key)))
                .text_size(ui::role_size(TextRole::Caption))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || ui::tone_ink(tone)),
        )
}

#[derive(Clone)]
struct ClearReview {
    host: Weak<dyn store::NshHost>,
    scope: CoreScope,
}

impl PartialEq for ClearReview {
    fn eq(&self, other: &Self) -> bool {
        self.host.ptr_eq(&other.host) && self.scope == other.scope
    }
}

fn clear_source() -> Option<ClearReview> {
    let (host, scope) = store::observed_host_scope()?;
    let scope = scope?;
    store::read(|s| s.is_some_and(history_has_data)).then_some(ClearReview { host, scope })
}

fn clear_button(confirmation: Signal<Option<ClearReview>>) -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(
            button()
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .on_press(move || {
                    let current = clear_source();
                    let Some(review) = confirmation.get_untracked() else {
                        confirmation.set(current);
                        return;
                    };
                    // Capture the validated host/activation on this press,
                    // before the spawned task or reactive update can rebind.
                    let command = (current.as_ref() == Some(&review))
                        .then(|| store::dispatch(clear_intent()));
                    confirmation.set(None);
                    if let Some(command) = command {
                        spawn(async move {
                            let _ = command.await;
                        });
                    }
                })
                .child(
                    text(move || {
                        store::tr(if confirmation.with(Option::is_some) {
                            "common_confirm"
                        } else {
                            "traffic_clear_history_btn"
                        })
                    })
                    .text_color(move || theme().destructive),
                ),
        )
        .child(
            when(
                move || confirmation.with(Option::is_some),
                move || {
                    button()
                        .on_press(move || confirmation.set(None))
                        .px_2()
                        .py_1()
                        .child(
                            text(move || store::tr("btn_cancel"))
                                .text_color(move || theme().foreground),
                        )
                },
            )
            .otherwise(view),
        )
}

/// One direction of a traffic figure. The direction is the typed fact; the
/// formatted byte count is its value, and each renders in its own chip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrafficDirection {
    Upload,
    Download,
}

impl TrafficDirection {
    const fn icon(self) -> IconSemantic {
        match self {
            Self::Upload => IconSemantic::ArrowUp,
            Self::Download => IconSemantic::ArrowDown,
        }
    }

    const fn tone(self) -> Tone {
        match self {
            Self::Upload => Tone::Accent,
            Self::Download => Tone::Success,
        }
    }
}

/// One traffic figure: a direction and its formatted byte count.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TrafficFigure {
    direction: TrafficDirection,
    bytes: String,
}

fn figures(upload: String, download: String) -> Vec<TrafficFigure> {
    vec![
        TrafficFigure {
            direction: TrafficDirection::Upload,
            bytes: upload,
        },
        TrafficFigure {
            direction: TrafficDirection::Download,
            bytes: download,
        },
    ]
}

/// One rendered line: a section header with its totals, or one history
/// bucket entry with its own figure fields.
#[derive(Clone, Debug, PartialEq)]
enum Row {
    Section {
        title: String,
        figures: Vec<TrafficFigure>,
    },
    Entry {
        label: String,
        figures: Vec<TrafficFigure>,
        bars: Option<Bars>,
    },
}

impl Row {
    fn key(&self) -> String {
        match self {
            Self::Section { title, figures } => format!("section:{title}:{figures:?}"),
            Self::Entry {
                label,
                figures,
                bars,
            } => format!("entry:{label}:{figures:?}:{bars:?}"),
        }
    }
}

fn figure_row(figures: Vec<TrafficFigure>) -> impl IntoElement {
    let mut row = view().flex_row().flex_wrap().items_center().gap_2();
    for figure in figures {
        let TrafficFigure { direction, bytes } = figure;
        row = row.child(ui_widgets::numeric_action_label(
            direction.icon(),
            TextRole::NumericSmall,
            move || ui::tone_ink(direction.tone()),
            move || bytes.clone(),
        ));
    }
    row
}

/// The typed intent that clears the owner's recorded history.
fn clear_intent() -> CommandIntent {
    CommandIntent::ClearTrafficHistory
}

/// Whether the owner recorded any history worth clearing.
fn history_has_data(snapshot: &SurfaceSnapshot) -> bool {
    let history = &snapshot.traffic_history;
    // The owner projects 24 chart slots even without any recorded bucket.
    // Only its record-presence flags distinguish that grid from real history,
    // including a recorded interval whose byte totals were actually zero.
    history.today_has_data || history.week_has_data
}

/// Today and week sections from the owner's history bars, in order.
/// With no recorded history the page says so instead of drawing
/// empty sections.
fn rows_for(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let history = &snapshot.traffic_history;
    if !history_has_data(snapshot) {
        return vec![Row::Entry {
            bars: None,
            label: lang.text("traffic_no_stats").into_owned(),
            figures: Vec::new(),
        }];
    }
    let mut rows = Vec::new();
    if history.today_has_data && !history.today_bars.is_empty() {
        rows.push(Row::Section {
            title: lang.text("traffic_24h").into_owned(),
            figures: figures(
                format_bytes(history.today_upload_bytes),
                format_bytes(history.today_download_bytes),
            ),
        });
        for bar in &history.today_bars {
            rows.push(bar_row(bar));
        }
    }
    if history.week_has_data && !history.week_bars.is_empty() {
        rows.push(Row::Section {
            title: lang.text("traffic_7d").into_owned(),
            figures: figures(
                format_bytes(history.week_upload_bytes),
                format_bytes(history.week_download_bytes),
            ),
        });
        for bar in &history.week_bars {
            rows.push(bar_row(bar));
        }
        rows.push(Row::Entry {
            bars: None,
            label: lang.text("traffic_week_average").into_owned(),
            figures: figures(
                format_bytes(history.week_average_upload_bytes),
                format_bytes(history.week_average_download_bytes),
            ),
        });
    }
    rows
}

fn bar_row(bar: &TrafficBarSnapshot) -> Row {
    Row::Entry {
        bars: Some(Bars::new(bar.upload_fraction, bar.download_fraction)),
        label: bar.label.clone(),
        figures: figures(
            format_bytes(bar.upload_bytes),
            format_bytes(bar.download_bytes),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::shell_readout::ShellObservation;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use infiltrator_contract::traffic_history::{
        TrafficBarSnapshot, TrafficHistorySnapshot, TrafficUsageBucket,
    };
    use lurker_core_contract::error::Failure;

    fn bar(label: &str, upload: u64, download: u64) -> TrafficBarSnapshot {
        TrafficBarSnapshot {
            label: label.to_owned(),
            upload_bytes: upload,
            download_bytes: download,
            ..Default::default()
        }
    }

    fn fixture_snapshot() -> SurfaceSnapshot {
        let mut snapshot = SurfaceSnapshot::unavailable(
            SurfaceKind::NshDesktop,
            HostKind::Desktop,
            Failure::unsupported("test host"),
        );
        snapshot.shell_readout.upload_bps = ShellObservation::Current(2048.0);
        snapshot.shell_readout.download_bps = ShellObservation::Current(4096.0);
        snapshot.traffic_history = TrafficHistorySnapshot {
            today_has_data: true,
            today_upload_bytes: 1024,
            today_download_bytes: 2048,
            today_bars: vec![bar("08:00", 512, 1024)],
            ..Default::default()
        };
        snapshot
    }

    #[test]
    fn waveform_shares_scale_and_uses_finite_lengths() {
        use infiltrator_contract::traffic_waveform::TrafficSample;
        let mut snapshot = fixture_snapshot();
        assert!(waveform_bars(&snapshot).is_empty());
        for (up, down) in [(512.0, 1024.0), (f64::NAN, -1.0)] {
            snapshot.traffic_waveform.samples.push(TrafficSample {
                sampled_at_epoch_ms: None,
                upload_bps: up,
                download_bps: down,
            });
        }
        assert_eq!(
            waveform_bars(&snapshot),
            vec![(0, Bars::new(0.5, 1.0)), (1, Bars::new(0.0, 0.0))]
        );
        assert_eq!(Bars::new(f32::INFINITY, 1.5), Bars::new(0.0, 1.0));
    }

    #[test]
    fn rows_carry_today_section_and_bar_facts() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot));
        assert_eq!(rows.len(), 2);
        match &rows[0] {
            Row::Section { title, figures } => {
                assert_eq!(*title, Lang("zh-CN").text("traffic_24h"));
                assert!(
                    figures.iter().any(|fact| fact.bytes.contains("KB")),
                    "{figures:?}"
                );
            }
            other => panic!("first row must be the today section: {other:?}"),
        }
        match &rows[1] {
            Row::Entry { label, figures, .. } => {
                assert_eq!(label, "08:00");
                assert!(
                    figures.iter().any(|fact| fact.bytes.contains("512 B")),
                    "{figures:?}"
                );
            }
            other => panic!("second row must be the bar: {other:?}"),
        }
        assert!(history_has_data(&snapshot));
        assert_eq!(clear_intent(), CommandIntent::ClearTrafficHistory);
        assert!(
            live_summary("zh-CN", Some(&snapshot))
                .upload
                .contains("KB/s")
        );
    }

    #[test]
    fn an_empty_history_says_so_instead_of_drawing_sections() {
        let snapshot = SurfaceSnapshot::unavailable(
            SurfaceKind::NshDesktop,
            HostKind::Desktop,
            Failure::unsupported("test host"),
        );
        let rows = rows_for("zh-CN", Some(&snapshot));
        assert_eq!(rows.len(), 1);
        assert!(!history_has_data(&snapshot));
        assert!(rows_for("zh-CN", None).is_empty());
        let unobserved = live_summary("zh-CN", None);
        assert!(unobserved.upload.contains('—') && unobserved.download.contains('—'));
    }

    #[test]
    fn placeholder_chart_slots_are_not_records_but_a_recorded_zero_interval_is() {
        let mut snapshot = fixture_snapshot();
        snapshot.traffic_history = TrafficHistorySnapshot {
            today_bars: (0..24)
                .map(|hour| bar(&format!("{hour:02}:00"), 0, 0))
                .collect(),
            ..Default::default()
        };
        let rows = rows_for("en", Some(&snapshot));
        assert_eq!(rows.len(), 1);
        assert!(matches!(
            &rows[0],
            Row::Entry { label, bars: None, .. } if label == "No traffic statistics available"
        ));
        assert!(!history_has_data(&snapshot));

        snapshot.traffic_history.buckets.push(TrafficUsageBucket {
            day: "2026-12-17".into(),
            hour: 14,
            ..Default::default()
        });
        snapshot.traffic_history.today_has_data = true;
        snapshot.traffic_history.week_has_data = true;
        assert!(history_has_data(&snapshot));
        assert!(matches!(
            &rows_for("en", Some(&snapshot))[15],
            Row::Entry { label, figures, bars: Some(_) }
                if label == "14:00"
                    && figures.len() == 2
                    && figures[0].direction == TrafficDirection::Upload
                    && figures[0].bytes == "0 B"
                    && figures[1].direction == TrafficDirection::Download
                    && figures[1].bytes == "0 B"
        ));
    }

    #[test]
    fn week_only_history_does_not_draw_a_today_placeholder_chart() {
        let mut snapshot = fixture_snapshot();
        snapshot.traffic_history = TrafficHistorySnapshot {
            week_has_data: true,
            week_upload_bytes: 1024,
            week_bars: vec![bar("Yesterday", 1024, 0)],
            today_bars: (0..24)
                .map(|hour| bar(&format!("{hour:02}:00"), 0, 0))
                .collect(),
            ..Default::default()
        };
        assert!(history_has_data(&snapshot));
        let rows = rows_for("en", Some(&snapshot));
        assert_eq!(rows.len(), 3, "{rows:?}");
        assert!(matches!(
            &rows[1],
            Row::Entry { label, figures, .. }
                if label == "Yesterday" && figures.iter().any(|fact| fact.bytes.contains("KB"))
        ));
    }

    #[test]
    fn week_section_appends_the_daily_average_row() {
        let mut snapshot = fixture_snapshot();
        snapshot.traffic_history.week_has_data = true;
        snapshot.traffic_history.week_upload_bytes = 7000;
        snapshot.traffic_history.week_download_bytes = 14000;
        snapshot.traffic_history.week_average_upload_bytes = 1000;
        snapshot.traffic_history.week_average_download_bytes = 2000;
        snapshot.traffic_history.week_bars = vec![bar("Mon", 1000, 2000)];
        let rows = rows_for("zh-CN", Some(&snapshot));
        match rows.last() {
            Some(Row::Entry { label, figures, .. }) => {
                assert_eq!(
                    *label,
                    Lang("zh-CN").text("traffic_week_average").into_owned()
                );
                assert!(
                    figures.iter().any(|fact| fact.bytes.contains("1000 B")),
                    "{figures:?}"
                );
                assert!(
                    figures.iter().any(|fact| fact.bytes.contains("1.95 KB")),
                    "{figures:?}"
                );
            }
            other => panic!("last row must be the week average: {other:?}"),
        }
    }
}
