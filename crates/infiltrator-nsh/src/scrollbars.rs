//! One native floating indicator theme for all desktop scroll views and
//! lists. Hover, scroll, drag and reduced motion stay toolkit-owned.
use infiltrator_contract::scrollbar::ScrollbarMetrics;
use infiltrator_contract::surface::SurfaceKind;
use nsh_base::{ScrollbarLook, ScrollbarMode, ScrollbarTheme, set_scrollbar_theme};
use nsh_core::{PropertyValue, StyleKey, element::Style, prelude::px};

fn desktop_theme(metrics: ScrollbarMetrics) -> ScrollbarTheme {
    // The bar overlays the viewport. Reserve a 16-point hit strip, but
    // paint just the canonical thumb inside it, next to the outer edge.
    let gutter = metrics.content_gutter_px;
    let margin = metrics.thumb_margin_px;
    let inner = (gutter - margin - metrics.track_width_px).max(0.0);
    let look = |track: String, thumb: &'static str| {
        let mut look = ScrollbarLook::default();
        look.class = Some(track.into());
        look.thumb_class = Some(thumb.into());
        look.thumb_style = Style::default()
            .with(
                StyleKey::BorderRadius,
                PropertyValue::Points(px(metrics.thumb_radius_px)),
            )
            .with(
                StyleKey::Opacity,
                PropertyValue::Number(metrics.active_opacity.into()),
            );
        look
    };
    let mut bars = ScrollbarTheme::default();
    bars.mode = ScrollbarMode::Hover;
    bars.min_thumb_length = px(metrics.min_thumb_length_px);
    bars.motion.enter = f64::from(metrics.fade_duration_ms);
    bars.motion.exit = f64::from(metrics.fade_duration_ms);
    bars.vertical = Some(look(
        format!("absolute top-0 right-0 bottom-0 w-[{gutter}px] pl-[{inner}px] pr-[{margin}px]"),
        "w-full bg-foreground",
    ));
    bars.horizontal = Some(look(
        format!("absolute left-0 right-0 bottom-0 h-[{gutter}px] pt-[{inner}px] pb-[{margin}px]"),
        "h-full bg-foreground",
    ));
    bars
}

pub(super) fn install() {
    // Keep platform indicators on touch-only Android surfaces.
    if crate::SURFACE == SurfaceKind::NshDesktop {
        set_scrollbar_theme(Some(desktop_theme(ScrollbarMetrics::DEFAULT)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_native_axes_use_the_auto_hiding_contract() {
        let metrics = ScrollbarMetrics::DEFAULT;
        let bars = desktop_theme(metrics);
        assert_eq!(bars.mode, ScrollbarMode::Hover);
        assert_eq!(metrics.idle_opacity, 0.0);
        assert_eq!(bars.min_thumb_length, px(metrics.min_thumb_length_px));
        assert_eq!(bars.motion.enter, f64::from(metrics.fade_duration_ms));
        assert_eq!(bars.motion.exit, bars.motion.enter);
        assert!(bars.vertical.unwrap().class.unwrap().contains("w-[16px]"));
        assert!(bars.horizontal.unwrap().class.unwrap().contains("h-[16px]"));
    }
}
