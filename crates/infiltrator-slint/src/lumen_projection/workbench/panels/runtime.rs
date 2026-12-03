//! The business panels of the runtime workbench page.

use super::Panel;
use super::PanelControl;
use crate::surface::action::workbench::IP_QUALITY_REFRESH;
use crate::surface::business::BusinessId;
use infiltrator_contract::ip_quality::IpQualityStatus;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::speedtest_detail_projection::project_details;
use infiltrator_presentation::speedtest_summary_projection::{history_lines, metrics_label};
use infiltrator_shared::locales::Lang;
use lurker_ui_presentation::copy::TextCatalog;

fn format_bps(bps: &f64) -> String {
    let bps = *bps;
    if bps >= 1024.0 * 1024.0 {
        format!("{:.2} MB/s", bps / (1024.0 * 1024.0))
    } else if bps >= 1024.0 {
        format!("{:.1} KB/s", bps / 1024.0)
    } else {
        format!("{:.0} B/s", bps)
    }
}

/// The business panels the runtime page carries.
pub(super) fn panels(snapshot: &SurfaceSnapshot, catalog: &Lang<'_>) -> Vec<Panel> {
    let readout = &snapshot.shell_readout;
    let upload = readout
        .upload_bps
        .value()
        .map(format_bps)
        .unwrap_or_else(|| catalog.text("shell_readout_unknown").into_owned());
    let download = readout
        .download_bps
        .value()
        .map(format_bps)
        .unwrap_or_else(|| catalog.text("shell_readout_unknown").into_owned());
    let public_ip = snapshot.public_ip.ip.clone().unwrap_or_default();
    let ip_quality_button = ip_quality_refresh_button(snapshot, catalog);
    let speedtest = &snapshot.speedtest;
    let details = project_details(speedtest);
    let history = history_lines(speedtest, catalog);
    let metrics = metrics_label(speedtest.results.first(), catalog);
    let failure = snapshot
        .shell_readout
        .rate_failure
        .as_ref()
        .map(|failure| failure.message.clone());
    let empty = speedtest.recent_history.is_empty();
    let stale_note = catalog
        .text("shell_readout_stale")
        .replace("{value}", "0 B/s");

    vec![
        {
            let mut panel = Panel::new(
                BusinessId::RuntimeTelemetryObservation,
                catalog.text("runtime_title"),
                format!("↑ {upload} · ↓ {download}"),
                vec![stale_note, public_ip],
            );
            panel.failure = failure.clone();
            panel.controls.push(ip_quality_button);
            panel
        },
        Panel::new(
            BusinessId::SpeedtestProgressCancel,
            catalog.text("speedtest_title"),
            metrics,
            vec![
                catalog.text("speedtest_start_action").into_owned(),
                catalog.text("speedtest_phase_probing").into_owned(),
            ],
        ),
        {
            let mut panel = Panel::new(
                BusinessId::SpeedtestDetailsModal,
                catalog.text("speedtest_detail_title"),
                catalog.text("speedtest_detail_open").into_owned(),
                vec![
                    details.rows.len().to_string(),
                    catalog.text("speedtest_detail_targets").into_owned(),
                ],
            );
            panel.failure = failure.clone();
            panel
        },
        {
            let mut panel = Panel::new(
                BusinessId::SpeedtestHistoryComparison,
                catalog.text("speedtest_history_title"),
                history.len().to_string(),
                history,
            );
            panel.failure = failure;
            panel.empty = empty;
            panel
        },
    ]
}

/// The typed refresh control of the owner-published IP quality.
///
/// The owner's lifecycle status alone decides whether a refresh can start and
/// what the control says. No local stage flag or cache age guess enters the
/// decision.
fn ip_quality_refresh_button(snapshot: &SurfaceSnapshot, catalog: &Lang<'_>) -> PanelControl {
    let enabled = !matches!(
        snapshot.ip_quality.status,
        IpQualityStatus::Probing | IpQualityStatus::Unsupported
    );
    let label = match &snapshot.ip_quality.status {
        IpQualityStatus::Unknown => catalog.text("ip_quality_refresh"),
        IpQualityStatus::Probing => catalog.text("ip_quality_probing"),
        IpQualityStatus::Ready => catalog.text("ip_quality_refresh"),
        IpQualityStatus::Cooldown => catalog.text("ip_quality_refresh_cooldown"),
        IpQualityStatus::RateLimited => catalog.text("ip_quality_refresh_rate_limited"),
        IpQualityStatus::Failed(_) => catalog.text("ip_quality_retry"),
        IpQualityStatus::Unsupported => catalog.text("ip_quality_unsupported"),
    };
    PanelControl {
        id: IP_QUALITY_REFRESH,
        label: label.into_owned(),
        enabled,
    }
}
