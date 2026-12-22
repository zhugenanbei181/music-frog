//! Higher-level cross-page NSH UI primitives built over `theme()`, `ui::Tone`,
//! and canonical `infiltrator_shared` assets (Lucide SVGs, flags, mascot).
//! No business state lives here; every interactive widget forwards intents.

use crate::components::ui::{self, Tone};
use crate::store;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_shared::assets::mascot_hero_png;
use infiltrator_shared::country_flags::country_flag_svg;
use infiltrator_shared::effect_assets::canonical_icon_source;
use nsh_base::{ButtonElement, button, theme};
use nsh_core::{AccessibilityState, Checked, element::ImageSrc, prelude::*};
use std::fmt::Write;
use std::str::from_utf8;
use std::sync::OnceLock;

/// Render a canonical Lucide SVG icon sized in points and tinted by `color`.
pub(crate) fn icon_svg(
    semantic: IconSemantic,
    size_px: f32,
    color: impl Fn() -> AdaptiveColor + 'static,
) -> impl IntoElement {
    let markup = canonical_icon_source(semantic.canonical_name())
        .and_then(|bytes| from_utf8(bytes).ok())
        .unwrap_or("");
    svg(ImageSrc::svg_markup(markup))
        .w(px(size_px))
        .h(px(size_px))
        .text_color(color)
}

/// Compact rounded-square icon tile used in Settings lists and KPI headers.
pub(crate) fn icon_tile(semantic: IconSemantic, tone: Tone, size_px: f32) -> impl IntoElement {
    let icon_size = (size_px * 0.52).round();
    view()
        .w(px(size_px))
        .h(px(size_px))
        .rounded(px(9.0))
        .items_center()
        .justify_center()
        .bg(move || ui::tint(tone))
        .border_1()
        .border_color(move || ui::tone_border(tone))
        .child(icon_svg(semantic, icon_size, move || ui::tone_ink(tone)))
}

/// Icon + label row for button content: the canonical glyph carries the
/// affordance while the label text node keeps the button's accessible name.
/// `ink` tints both glyph and text so a press target reads as one unit.
pub(crate) fn action_label(
    icon: IconSemantic,
    role: TextRole,
    ink: impl Fn() -> AdaptiveColor + Copy + 'static,
    label: impl Fn() -> String + 'static,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .child(icon_svg(icon, 13.0, ink))
        .child(text(label).text_size(ui::role_size(role)).text_color(ink))
}

/// Icon + label row whose label is a figure: the digits keep one width, so
/// a live counter never shifts the row it sits in.
pub(crate) fn numeric_action_label(
    icon: IconSemantic,
    role: TextRole,
    ink: impl Fn() -> AdaptiveColor + Copy + 'static,
    label: impl Fn() -> String + 'static,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .child(icon_svg(icon, 13.0, ink))
        .child(
            text(label)
                .text_size(ui::role_size(role))
                .tabular_nums()
                .text_color(ink),
        )
}

/// One metric as a tinted card: canonical icon + caption label over a large
/// sembold value. Shared by the Rules statistics grid and the Connections
/// header so live counters never render as concatenated prose lines.
pub(crate) fn metric_card(
    icon: IconSemantic,
    tone: Tone,
    label_key: &'static str,
    value: impl Fn() -> String + 'static,
) -> impl IntoElement {
    view()
        .flex_col()
        .flex_1()
        .min_w(px(150.0))
        .gap(px(3.0))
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
                .gap(px(5.0))
                .child(icon_svg(icon, 14.0, move || ui::tone_ink(tone)))
                .child(
                    text(move || store::tr(label_key))
                        .text_size(ui::role_size(TextRole::Micro))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || theme().muted_foreground),
                ),
        )
        .child(
            text(value)
                .text_size(ui::role_size(TextRole::NumericDense))
                .font_weight(FontWeight::SEMIBOLD)
                .tabular_nums()
                .text_color(move || theme().foreground),
        )
}

/// Reusable visual pill switch track & thumb (reactive across all 4 skins).
pub(crate) fn switch_track(
    checked: impl Fn() -> bool + Copy + 'static,
    enabled: impl Fn() -> bool + Copy + 'static,
) -> impl IntoElement {
    view()
        .w(px(38.0))
        .h(px(21.0))
        .p(px(2.0))
        .flex_row()
        .items_center()
        .pl(move || if checked() { px(19.0) } else { px(2.0) })
        .rounded(px(999.0))
        .border_1()
        .border_color(move || {
            if checked() {
                ui::tone_border(Tone::Accent)
            } else {
                theme().border
            }
        })
        .bg(move || {
            if checked() {
                theme().primary
            } else {
                theme().muted
            }
        })
        .child(
            view()
                .w(px(15.0))
                .h(px(15.0))
                .rounded(px(999.0))
                .bg(move || {
                    if checked() {
                        theme().primary_foreground
                    } else if enabled() {
                        theme().foreground
                    } else {
                        theme().muted_foreground
                    }
                }),
        )
}

/// Pill-shaped toggle switch with theme-adaptive track and crisp sliding thumb.
#[allow(dead_code)]
pub(crate) fn toggle_switch(
    test_id: &str,
    checked: impl Fn() -> bool + Copy + 'static,
    disabled: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .role(AccessibilityRole::Switch)
        .disabled(disabled)
        .accessibility_state(move || AccessibilityState {
            checked: Some(if checked() {
                Checked::True
            } else {
                Checked::False
            }),
            ..AccessibilityState::default()
        })
        .on_press(on_press)
        .rounded(px(999.0))
        .focus_visible(|style| style.ring(px(2.0)).ring_color(|| theme().ring))
        .child(switch_track(checked, move || !disabled()))
}

/// Compact linear progress bar (0.0..=1.0) painted with semantic tokens.
pub(crate) fn progress_bar(
    fraction: impl Fn() -> f32 + 'static,
    tone: Tone,
    height_px: f32,
) -> impl IntoElement {
    view()
        .w_full()
        .h(px(height_px))
        .rounded(px(999.0))
        .bg(|| theme().muted)
        .overflow_hidden()
        .child(
            view()
                .h_full()
                .w(move || {
                    let v = fraction();
                    let clamped = if v.is_finite() {
                        v.clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    relative(clamped)
                })
                .rounded(px(999.0))
                .bg(move || ui::tone_ink(tone)),
        )
}

/// Recessed rounded capsule track that groups mutually exclusive segmented options.
pub(crate) fn segmented_track() -> View {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .max_w(relative(1.0))
        .min_w(px(0.0))
        .gap(px(2.0))
        .p(px(3.0))
        .rounded(px(16.0))
        .bg(|| theme().background)
        .border_1()
        .border_color(|| theme().border)
}

/// One pill option inside a [`segmented_track`].
pub(crate) fn segmented_item(
    label: impl Fn() -> String + 'static,
    active: impl Fn() -> bool + Copy + 'static,
    disabled: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    button()
        .selected(active)
        .disabled(disabled)
        .on_press(on_press)
        .px_3()
        .py(px(4.0))
        .rounded(px(999.0))
        .border_1()
        .border_color(move || {
            if active() {
                ui::tone_border(Tone::Accent)
            } else {
                transparent_black().into()
            }
        })
        .bg(move || {
            if active() {
                ui::active_nav_bg()
            } else {
                transparent_black().into()
            }
        })
        .focus_visible(|style| {
            style
                .bg(|| theme().sidebar_accent)
                .ring(px(2.0))
                .ring_color(|| theme().ring)
        })
        .child(
            text(label)
                .text_size(ui::role_size(TextRole::Caption))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if active() {
                        ui::tone_ink(Tone::Accent)
                    } else if disabled() {
                        theme().muted_foreground
                    } else {
                        theme().foreground
                    }
                }),
        )
}

/// The plate height of a 4:3 country flag whose width is `side`.
const fn flag_plate_height(side: f32) -> f32 {
    side * 3.0 / 4.0
}

/// Full-bleed 4:3 country flag rectangle (`side` wide, `side * 3 / 4` tall).
///
/// A resolved flag is the whole visual: square corners, no clip, no border.
/// The only state that paints a ground is the missing-flag fallback, which
/// keeps the same 4:3 rectangle and shows the neutral country-code plate.
pub(crate) fn flag_plate(code: Option<&str>, plate_label: &str, side: f32) -> View {
    let height = flag_plate_height(side);
    if let Some(code) = code
        && let Some(markup) = country_flag_svg(code).and_then(|bytes| from_utf8(bytes).ok())
    {
        return view()
            .w(px(side))
            .h(px(height))
            .child(svg(ImageSrc::svg_markup(markup)).w(px(side)).h(px(height)));
    }
    let label = plate_label.to_owned();
    view()
        .w(px(side))
        .h(px(height))
        .px(px(3.0))
        .items_center()
        .justify_center()
        .bg(|| theme().muted)
        .child(
            text(label)
                .text_size(ui::role_size(TextRole::Micro))
                .font_weight(FontWeight::MEDIUM)
                .text_color(|| theme().muted_foreground),
        )
}

fn smooth_curve(points: &[f32], w: f32, h: f32) -> String {
    let pad_top = 3.0_f32;
    let pad_bot = 1.0_f32;
    let usable_h = (h - pad_top - pad_bot).max(4.0);
    let count = points.len();
    let mut coords: Vec<(f32, f32)> = Vec::with_capacity(count.max(2));
    if count == 0 {
        let y = h - pad_bot;
        coords.push((0.0, y));
        coords.push((w, y));
    } else if count == 1 {
        let y = pad_top + (1.0 - points[0].clamp(0.0, 1.0)) * usable_h;
        coords.push((0.0, y));
        coords.push((w, y));
    } else {
        let step = w / ((count - 1) as f32);
        for (i, value) in points.iter().enumerate() {
            let v = if value.is_finite() {
                value.clamp(0.0, 1.0)
            } else {
                0.0
            };
            coords.push((i as f32 * step, pad_top + (1.0 - v) * usable_h));
        }
    }
    let n = coords.len();
    let mut slopes = Vec::with_capacity(n - 1);
    for pair in coords.windows(2) {
        let dx = (pair[1].0 - pair[0].0).max(1e-3);
        slopes.push((pair[1].1 - pair[0].1) / dx);
    }
    let mut tangents = vec![0.0_f32; n];
    tangents[0] = slopes[0];
    tangents[n - 1] = slopes[n - 2];
    for index in 1..n - 1 {
        let (previous, next) = (slopes[index - 1], slopes[index]);
        if previous * next <= 0.0 {
            tangents[index] = 0.0;
        } else {
            tangents[index] = 2.0 * previous * next / (previous + next);
        }
    }
    // Monotone cubic Hermite tangents: smooth C1 joins without overshooting
    // peaks or inventing valleys between flat samples.
    for index in 0..n - 1 {
        let slope = slopes[index];
        if slope == 0.0 {
            tangents[index] = 0.0;
            tangents[index + 1] = 0.0;
            continue;
        }
        let a = tangents[index] / slope;
        let b = tangents[index + 1] / slope;
        let magnitude = a * a + b * b;
        if magnitude > 9.0 {
            let scale = 3.0 / magnitude.sqrt();
            tangents[index] = scale * a * slope;
            tangents[index + 1] = scale * b * slope;
        }
    }
    let mut line = String::with_capacity(n * 36);
    let _ = write!(line, "M {:.2} {:.2}", coords[0].0, coords[0].1);
    for index in 0..n - 1 {
        let (x0, y0) = coords[index];
        let (x1, y1) = coords[index + 1];
        let dx = x1 - x0;
        let c1x = x0 + dx / 3.0;
        let c1y = y0 + tangents[index] * dx / 3.0;
        let c2x = x1 - dx / 3.0;
        let c2y = y1 - tangents[index + 1] * dx / 3.0;
        let _ = write!(
            line,
            " C {c1x:.2} {c1y:.2}, {c2x:.2} {c2y:.2}, {x1:.2} {y1:.2}"
        );
    }
    line
}

fn area_path(line: &str, width: f32, height: f32) -> String {
    format!("{line} L {width:.2} {height:.2} L 0 {height:.2} Z")
}

/// Smooth cubic-Bézier SVG area sparkline rendered crisply across all backends.
pub(crate) fn sparkline_area(
    points: &[f32],
    stroke_hex: &str,
    grad_id: &str,
    width: f32,
    height: f32,
) -> String {
    let w = width.max(20.0);
    let h = height.max(16.0);
    let line = smooth_curve(points, w, h);
    let area = area_path(&line, w, h);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w:.0} {h:.0}\" preserveAspectRatio=\"none\">\
         <defs><linearGradient id=\"{grad_id}\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\">\
         <stop offset=\"0%\" stop-color=\"{stroke_hex}\" stop-opacity=\"0.32\"/>\
         <stop offset=\"100%\" stop-color=\"{stroke_hex}\" stop-opacity=\"0.02\"/>\
         </linearGradient></defs>\
         <path d=\"{area}\" fill=\"url(#{grad_id})\"/>\
         <path d=\"{line}\" fill=\"none\" stroke=\"{stroke_hex}\" stroke-width=\"1.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\" shape-rendering=\"geometricPrecision\"/>\
         </svg>"
    )
}

/// Two smooth cubic-Bézier area series sharing one band, used by the Traffic
/// live waveform so upload and download read on the same scale without bars.
pub(crate) fn sparkline_dual_area(
    up: &[f32],
    down: &[f32],
    up_hex: &str,
    down_hex: &str,
    width: f32,
    height: f32,
) -> String {
    let w = width.max(20.0);
    let h = height.max(16.0);
    let up_line = smooth_curve(up, w, h);
    let down_line = smooth_curve(down, w, h);
    let up_area = area_path(&up_line, w, h);
    let down_area = area_path(&down_line, w, h);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w:.0} {h:.0}\" preserveAspectRatio=\"none\">\
         <defs>\
         <linearGradient id=\"mf-traffic-up\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\">\
         <stop offset=\"0%\" stop-color=\"{up_hex}\" stop-opacity=\"0.26\"/>\
         <stop offset=\"100%\" stop-color=\"{up_hex}\" stop-opacity=\"0.02\"/>\
         </linearGradient>\
         <linearGradient id=\"mf-traffic-down\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\">\
         <stop offset=\"0%\" stop-color=\"{down_hex}\" stop-opacity=\"0.24\"/>\
         <stop offset=\"100%\" stop-color=\"{down_hex}\" stop-opacity=\"0.02\"/>\
         </linearGradient>\
         </defs>\
         <path d=\"{down_area}\" fill=\"url(#mf-traffic-down)\"/>\
         <path d=\"{up_area}\" fill=\"url(#mf-traffic-up)\"/>\
         <path d=\"{down_line}\" fill=\"none\" stroke=\"{down_hex}\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" shape-rendering=\"geometricPrecision\"/>\
         <path d=\"{up_line}\" fill=\"none\" stroke=\"{up_hex}\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" shape-rendering=\"geometricPrecision\"/>\
         </svg>"
    )
}

/// Slint-style grouped navigation list row with icon tile, title, subtitle and chevron.
pub(crate) fn nav_row(
    test_id: &str,
    opener: ElementRef,
    semantic: IconSemantic,
    tone: Tone,
    title: impl Fn() -> String + 'static,
    subtitle: impl Fn() -> String + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .element_ref(&opener)
        .on_press(on_press)
        .w_full()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_3()
        .px_2()
        .py(px(10.0))
        .rounded(|| theme().radius)
        .focus_visible(|style| {
            style
                .bg(|| theme().sidebar_accent)
                .ring(px(2.0))
                .ring_color(|| theme().ring)
        })
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .flex_1()
                .min_w(px(0.0))
                .child(icon_tile(semantic, tone, 34.0))
                .child(
                    view()
                        .flex_col()
                        .gap(px(2.0))
                        .flex_1()
                        .min_w(px(0.0))
                        .child(
                            text(title)
                                .text_size(ui::role_size(TextRole::Body))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(|| theme().foreground),
                        )
                        .child(
                            text(subtitle)
                                .text_size(ui::role_size(TextRole::Caption))
                                .text_color(|| theme().muted_foreground),
                        ),
                ),
        )
        .child(icon_svg(IconSemantic::ChevronRight, 16.0, || {
            theme().muted_foreground
        }))
}

/// Rounded capsule search shell with leading magnifier icon around any styled input.
pub(crate) fn search_capsule(input_child: impl IntoElement) -> impl IntoElement {
    view()
        .flex_1()
        .flex_row()
        .items_center()
        .gap_2()
        .px_3()
        .rounded(px(999.0))
        .bg(|| theme().card)
        .border_1()
        .border_color(|| theme().border)
        .child(icon_svg(IconSemantic::Search, 15.0, || {
            theme().muted_foreground
        }))
        .child(view().flex_1().min_w(px(0.0)).child(input_child))
}

/// Canonical MusicFrog hero mascot PNG encoded once into a `data:` URI.
fn mascot_data_uri() -> &'static str {
    static URI: OnceLock<String> = OnceLock::new();
    URI.get_or_init(|| {
        let bytes = mascot_hero_png();
        let mut out = String::with_capacity(22 + bytes.len().div_ceil(3) * 4);
        out.push_str("data:image/png;base64,");
        encode_base64(bytes, &mut out);
        out
    })
}

fn encode_base64(input: &[u8], out: &mut String) {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut chunks = input.chunks_exact(3);
    for chunk in &mut chunks {
        let n = ((chunk[0] as u32) << 16) | ((chunk[1] as u32) << 8) | (chunk[2] as u32);
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        out.push(TABLE[(n & 0x3f) as usize] as char);
    }
    let rem = chunks.remainder();
    if rem.len() == 1 {
        let n = (rem[0] as u32) << 16;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push('=');
        out.push('=');
    } else if rem.len() == 2 {
        let n = ((rem[0] as u32) << 16) | ((rem[1] as u32) << 8);
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        out.push('=');
    }
}

/// Circular MusicFrog mascot emblem with an accent border ring.
pub(crate) fn mascot_emblem(size_px: f32) -> impl IntoElement {
    view()
        .w(px(size_px))
        .h(px(size_px))
        .rounded(px(999.0))
        .overflow_hidden()
        .border_1()
        .border_color(|| ui::tone_border(Tone::Accent))
        .bg(|| ui::tint(Tone::Accent))
        .child(
            image(ImageSrc::from(mascot_data_uri()))
                .w(px(size_px))
                .h(px(size_px)),
        )
}

/// Subtle horizontal hairline divider inside grouped cards.
pub(crate) fn hairline() -> impl IntoElement {
    view().w_full().h(px(1.0)).bg(|| theme().border)
}

/// Collapsible section toggle button with trailing chevron.
pub(crate) fn disclosure_header(
    test_id: &str,
    label: impl Fn() -> String + 'static,
    expanded: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .on_press(on_press)
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .px_3()
        .py_2()
        .rounded(|| theme().radius)
        .bg(|| theme().card)
        .border_1()
        .border_color(|| theme().border)
        .focus_visible(|style| {
            style
                .bg(|| theme().sidebar_accent)
                .ring(px(2.0))
                .ring_color(|| theme().ring)
        })
        .child(
            text(label)
                .text_size(ui::role_size(TextRole::Caption))
                .font_weight(FontWeight::MEDIUM)
                .text_color(|| theme().foreground),
        )
        .child(
            when(expanded, || {
                icon_svg(IconSemantic::ChevronUp, 14.0, || theme().muted_foreground)
            })
            .otherwise(|| icon_svg(IconSemantic::ChevronDown, 14.0, || theme().muted_foreground)),
        )
}

#[cfg(test)]
mod tests {
    use super::{flag_plate_height, sparkline_area, sparkline_dual_area};

    #[test]
    fn flag_plate_height_keeps_the_4_3_rectangle() {
        assert!((flag_plate_height(22.0) / 22.0 - 0.75).abs() < f32::EPSILON);
        assert!((flag_plate_height(28.0) / 28.0 - 0.75).abs() < f32::EPSILON);
        assert_eq!(flag_plate_height(28.0), 21.0);
    }

    #[test]
    fn sparklines_emit_finite_monotone_cubic_labels() {
        let area = sparkline_area(
            &[0.1, 0.9, 0.1, f32::NAN, 0.6],
            "#22aa88",
            "mf-test",
            280.0,
            62.0,
        );
        assert!(area.contains(" C "));
        assert!(!area.contains("NaN"));
        assert!(area.contains("shape-rendering=\"geometricPrecision\""));
        let dual = sparkline_dual_area(
            &[0.2, 0.8, 0.2],
            &[0.8, 0.2, 0.8],
            "#22aa88",
            "#3366cc",
            720.0,
            136.0,
        );
        assert!(!dual.contains("NaN"));
        assert!(dual.contains("mf-traffic-up"));
        assert!(dual.contains("mf-traffic-down"));
    }
}
