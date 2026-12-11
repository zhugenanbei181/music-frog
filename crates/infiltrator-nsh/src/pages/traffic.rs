//! The Traffic page (surface-local): live rates through the shared
//! traffic readout projection plus the owner's rolling
//! traffic-history buckets as text rows.
//! The waveform/bar charts of the other surfaces are not drawn here
//! yet; the same bucket facts render as rows so no number is invented
//! or hidden. Clearing history is the typed `ClearTrafficHistory`
//! intent, shown only when the owner recorded data.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::traffic_history::TrafficBarSnapshot;
use infiltrator_presentation::traffic_readout::project_traffic_readout;
use infiltrator_shared::byte_units::format_bytes;
use infiltrator_shared::locales::Lang;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::store;

pub(crate) fn traffic() -> NavPage {
    let heading = store::tr("nav_traffic");
    let rows = computed(move || {
        let snapshot = store::snapshot();
        rows_for(&store::locale(), snapshot.as_ref())
    });
    let has_history =
        computed(move || store::snapshot().is_some_and(|snapshot| history_has_data(&snapshot)));
    nav_page()
        .title(heading.clone())
        .header(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .p_3()
                .border_b_1()
                .border_b_color(move || theme().border)
                .child(
                    text(move || store::tr("nav_traffic"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
                    when(
                        move || has_history.get(),
                        move || {
                            let mut action = button()
                                .px_3()
                                .py_1()
                                .rounded(move || theme().radius)
                                .child(
                                    text(store::tr("traffic_clear_history_btn"))
                                        .text_color(move || theme().foreground),
                                );
                            action = action.on_press(|| {
                                spawn(async move {
                                    if let Err(error) = store::dispatch(clear_intent()).await {
                                        log::warn!("nsh traffic: dispatch failed: {error}");
                                    }
                                });
                            });
                            action
                        },
                    )
                    .otherwise(view),
                ),
        )
        .child(
            view()
                .flex_1()
                .gap_2()
                .p_4()
                .child(
                    text(move || {
                        let snapshot = store::snapshot();
                        live_line(&store::locale(), snapshot.as_ref())
                    })
                    .text_color(move || theme().foreground),
                )
                .child(each(
                    move || rows.get(),
                    |row: &Row| row.key(),
                    |row, _depth| match row.get_untracked() {
                        Row::Section { title } => view().child(
                            text(title)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        ),
                        Row::Entry { label, detail } => view()
                            .flex_col()
                            .gap_1()
                            .px_3()
                            .py_1()
                            .child(text(label).text_color(move || theme().foreground))
                            .child(text(detail).text_color(move || theme().muted_foreground)),
                    },
                )),
        )
}

/// One rendered line: a section header or one history bucket entry.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Section { title: String },
    Entry { label: String, detail: String },
}

impl Row {
    fn key(&self) -> String {
        match self {
            Self::Section { title } => format!("section:{title}"),
            Self::Entry { label, detail } => format!("entry:{label}:{detail}"),
        }
    }
}

/// The typed intent that clears the owner's recorded history.
fn clear_intent() -> CommandIntent {
    CommandIntent::ClearTrafficHistory
}

/// Whether the owner recorded any history worth clearing.
fn history_has_data(snapshot: &SurfaceSnapshot) -> bool {
    let history = &snapshot.traffic_history;
    history.today_has_data
        || history.week_has_data
        || !history.buckets.is_empty()
        || !history.today_bars.is_empty()
        || !history.week_bars.is_empty()
}

/// Live up/down rates through the shared traffic readout
/// projection over the owner's shell readout and waveform:
/// unobserved reads as the dash, peaks and freshness status ride
/// along when the projection publishes them.
fn live_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return format!(
            "{} — · {} —",
            lang.text("overview_upload"),
            lang.text("overview_download")
        );
    };
    let readout =
        project_traffic_readout(&snapshot.shell_readout, &snapshot.traffic_waveform, &lang);
    let mut line = format!(
        "{} {} · {} {}",
        lang.text("overview_upload"),
        readout.upload_display,
        lang.text("overview_download"),
        readout.download_display
    );
    if let Some(peak) = readout.upload_peak {
        line.push_str(&format!(" · ↑ {peak}"));
    }
    if let Some(peak) = readout.download_peak {
        line.push_str(&format!(" · ↓ {peak}"));
    }
    if !readout.status.is_empty() {
        line.push_str(&format!(" · {}", readout.status));
    }
    line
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
            label: lang.text("traffic_no_stats").into_owned(),
            detail: String::new(),
        }];
    }
    let mut rows = Vec::new();
    if !history.today_bars.is_empty() {
        rows.push(Row::Section {
            title: format!(
                "{} · {} {} · {} {}",
                lang.text("traffic_24h"),
                lang.text("overview_upload"),
                format_bytes(history.today_upload_bytes),
                lang.text("overview_download"),
                format_bytes(history.today_download_bytes)
            ),
        });
        for bar in &history.today_bars {
            rows.push(bar_row(bar));
        }
    }
    if !history.week_bars.is_empty() {
        rows.push(Row::Section {
            title: format!(
                "{} · {} {} · {} {}",
                lang.text("traffic_7d"),
                lang.text("overview_upload"),
                format_bytes(history.week_upload_bytes),
                lang.text("overview_download"),
                format_bytes(history.week_download_bytes)
            ),
        });
        for bar in &history.week_bars {
            rows.push(bar_row(bar));
        }
        if history.week_has_data {
            rows.push(Row::Entry {
                label: lang.text("traffic_week_average").into_owned(),
                detail: format!(
                    "\u{2191} {} \u{00b7} \u{2193} {}",
                    format_bytes(history.week_average_upload_bytes),
                    format_bytes(history.week_average_download_bytes)
                ),
            });
        }
    }
    rows
}

fn bar_row(bar: &TrafficBarSnapshot) -> Row {
    Row::Entry {
        label: bar.label.clone(),
        detail: format!(
            "↑ {} · ↓ {}",
            format_bytes(bar.upload_bytes),
            format_bytes(bar.download_bytes)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::shell_readout::ShellObservation;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use infiltrator_contract::traffic_history::{TrafficBarSnapshot, TrafficHistorySnapshot};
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
    fn rows_carry_today_section_and_bar_facts() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot));
        assert_eq!(rows.len(), 2);
        match &rows[0] {
            Row::Section { title } => {
                assert!(title.contains("KB"), "{title}");
            }
            other => panic!("first row must be the today section: {other:?}"),
        }
        match &rows[1] {
            Row::Entry { label, detail } => {
                assert_eq!(label, "08:00");
                assert!(detail.contains("512 B"), "{detail}");
            }
            other => panic!("second row must be the bar: {other:?}"),
        }
        assert!(history_has_data(&snapshot));
        assert_eq!(clear_intent(), CommandIntent::ClearTrafficHistory);
        assert!(live_line("zh-CN", Some(&snapshot)).contains("KB/s"));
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
        assert!(live_line("zh-CN", None).contains('—'));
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
            Some(Row::Entry { label, detail }) => {
                assert_eq!(
                    *label,
                    Lang("zh-CN").text("traffic_week_average").into_owned()
                );
                assert!(detail.contains("1000 B"), "{detail}");
                assert!(detail.contains("1.95 KB"), "{detail}");
            }
            other => panic!("last row must be the week average: {other:?}"),
        }
    }
}
