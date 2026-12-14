//! One native row and the two scrollports enclosing it. No inferred row heights.
use super::DemoSettings;
use crate::capture_scenario::CarriedScenario;
use crate::{AppWindow, CaptureConnection, CaptureRect};
use infiltrator_contract::shell_receipt::primary_content::PrimaryContent;
use slint::{ComponentHandle, Model};

pub(super) fn requested(settings: &DemoSettings) -> bool {
    settings.enabled
        && settings.marker.is_some()
        && settings.page == "Connections"
        && settings.scenario.as_deref() == Some(CarriedScenario::ConnectionsSearchHighlight.name())
}

pub(super) fn enable(window: &AppWindow, settings: &DemoSettings) {
    window
        .global::<CaptureConnection>()
        .set_enabled(requested(settings));
}

pub(super) fn observe(window: &AppWindow, settings: &DemoSettings) -> PrimaryContent {
    if !requested(settings) {
        return PrimaryContent::NotRequested;
    }
    let probe = window.global::<CaptureConnection>().get_first();
    if window.get_page().as_str() != "Connections"
        || window.get_connection_show_closed()
        || window.window().scale_factor() != 1.0
        || probe.key.is_empty()
        || !window
            .get_connections()
            .row_data(0)
            .is_some_and(|row| row.id == probe.key)
    {
        return PrimaryContent::Unmeasured;
    }
    let size = window.window().size();
    let viewport = CaptureRect {
        left: 0.0,
        top: 0.0,
        width: size.width as f32,
        height: size.height as f32,
    };
    measure(
        probe.bounds,
        [viewport, window.get_capture_page_clip(), probe.clip],
    )
}

fn measure(row: CaptureRect, clips: [CaptureRect; 3]) -> PrimaryContent {
    let valid = |r: &CaptureRect| {
        [
            r.left,
            r.top,
            r.width,
            r.height,
            r.top + r.height,
            r.left + r.width,
        ]
        .into_iter()
        .all(f32::is_finite)
            && r.width > 0.0
            && r.height > 0.0
    };
    if !valid(&row) || !clips.iter().all(valid) {
        return PrimaryContent::Unmeasured;
    }
    let mut left = row.left;
    let mut right = row.left + row.width;
    for clip in clips {
        left = left.max(clip.left);
        right = right.min(clip.left + clip.width);
        if left >= right || row.top < clip.top || row.top + row.height > clip.top + clip.height {
            return PrimaryContent::Hidden;
        }
    }
    PrimaryContent::Visible {
        first_row_y_px: row.top.round() as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(top: f32, height: f32) -> CaptureRect {
        CaptureRect {
            left: 1.0,
            top,
            width: 90.0,
            height,
        }
    }
    fn clips() -> [CaptureRect; 3] {
        [rect(0.0, 480.0), rect(50.0, 320.0), rect(240.0, 180.0)]
    }
    #[test]
    fn both_nested_scrollports_must_fit_the_entire_row() {
        assert_eq!(
            measure(rect(240.0, 48.0), clips()),
            PrimaryContent::Visible {
                first_row_y_px: 240
            }
        );
        assert_eq!(measure(rect(239.0, 48.0), clips()), PrimaryContent::Hidden);
        assert_eq!(measure(rect(323.0, 48.0), clips()), PrimaryContent::Hidden);
        assert_eq!(
            measure(rect(f32::NAN, 48.0), clips()),
            PrimaryContent::Unmeasured
        );
        let mut empty = clips();
        empty[2].height = 0.0;
        assert_eq!(
            measure(rect(240.0, 48.0), empty),
            PrimaryContent::Unmeasured
        );
    }
}
