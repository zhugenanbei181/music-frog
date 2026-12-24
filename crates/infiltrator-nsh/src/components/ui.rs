//! Shared NSH presentation primitives built strictly over the active
//! `ResolvedThemePalette` and `theme()` tokens. No second color source or
//! business truth lives here.

use crate::shell::navigation_form;
use crate::store;
use infiltrator_contract::design_resources::{TextRole, typeface};
use infiltrator_contract::design_tokens::{
    RgbaToken, SkinCorePalette, skin_core, skin_interaction,
};
use infiltrator_contract::responsive_viewport::{PAGE_PADDING_PX, ViewportTier, card_spacing_px};
use infiltrator_contract::theme::ThemeSkin;
use nsh_base::theme;
use nsh_core::prelude::*;

const FONT_SCALE_MIN: f32 = 0.85;
const FONT_SCALE_MAX: f32 = 2.0;

/// Authoritative text size resolved from the shared typography contract.
pub(crate) const fn role_size(role: TextRole) -> Points {
    px(typeface(role).size_px)
}

/// Active responsive viewport tier from the shared contract breakpoints.
pub(crate) fn viewport_tier() -> ViewportTier {
    ViewportTier::from_width(window().width.0)
}

/// Shared outer page gutter from `infiltrator_contract::responsive_viewport`.
pub(crate) const fn page_padding() -> Points {
    px(PAGE_PADDING_PX as f32)
}

fn viewport_width_u16() -> u16 {
    let w = window().width.0;
    if !w.is_finite() || w <= 0.0 {
        0
    } else {
        w.min(f32::from(u16::MAX)) as u16
    }
}

/// Shared card seam (`8 / 12 / 16` pt) resolved for the active viewport width.
pub(crate) fn card_spacing_u16() -> u16 {
    card_spacing_px(viewport_width_u16())
}

/// Shared card seam as reactive [`Points`].
pub(crate) fn card_spacing() -> Points {
    px(f32::from(card_spacing_u16()))
}

fn clamp_scaled_pt(base_pt: f32, scale: f32) -> f32 {
    let safe_scale = if scale.is_finite() && scale > 0.0 {
        scale.clamp(FONT_SCALE_MIN, FONT_SCALE_MAX)
    } else {
        1.0
    };
    base_pt * safe_scale
}

/// Scale chrome/touch/badge minimum dimensions with the OS accessibility `font_scale()`.
pub(crate) fn scaled_pt(base_pt: f32) -> Points {
    px(clamp_scaled_pt(base_pt, font_scale()))
}

fn compute_content_width(window_width: f32, nav_width: f32, horizontal_gutter: f32) -> f32 {
    if !window_width.is_finite() || window_width <= 0.0 {
        return 0.0;
    }
    (window_width - nav_width.max(0.0) - horizontal_gutter.max(0.0)).max(0.0)
}

fn compute_clamped_min_w(preferred_px: f32, budget_px: f32) -> f32 {
    if !budget_px.is_finite() || budget_px <= 0.0 {
        return 0.0;
    }
    preferred_px.max(0.0).min(budget_px)
}

fn content_width_px() -> f32 {
    let nav_w = f32::from(navigation_form().width_px().unwrap_or(0));
    compute_content_width(window().width.0, nav_w, f32::from(PAGE_PADDING_PX) * 2.0)
}

/// Clamp a card minimum width to the live page body width so phones never overflow.
pub(crate) fn clamped_min_w(preferred_px: f32) -> Points {
    px(compute_clamped_min_w(preferred_px, content_width_px()))
}

/// Clamp a nested control/sub-card minimum width after subtracting container padding.
pub(crate) fn clamped_min_w_inset(preferred_px: f32, extra_inset_px: f32) -> Points {
    let budget = (content_width_px() - extra_inset_px.max(0.0)).max(0.0);
    px(compute_clamped_min_w(preferred_px, budget))
}

/// Semantic visual emphasis derived from the contract palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
}

fn core_and_dark() -> (SkinCorePalette, bool) {
    store::read(|snapshot| match snapshot {
        Some(snapshot) => (
            snapshot.theme_readback.palette.core,
            snapshot.theme_readback.skin.is_dark(),
        ),
        None => (skin_core(ThemeSkin::Dark), true),
    })
}

fn to_rgba(token: RgbaToken, alpha: f32) -> Rgba {
    Rgba {
        r: token.r,
        g: token.g,
        b: token.b,
        a: alpha,
    }
}

fn tone_token(core: SkinCorePalette, tone: Tone) -> RgbaToken {
    match tone {
        Tone::Neutral => core.ink_dim,
        Tone::Accent => core.accent,
        Tone::Success => core.success,
        Tone::Warning => core.warning,
        Tone::Danger => core.danger,
    }
}

/// Translucent tinted background derived from the active skin's semantic color.
pub(crate) fn tint(tone: Tone) -> AdaptiveColor {
    let (core, is_dark) = core_and_dark();
    let alpha = match (tone, is_dark) {
        (Tone::Neutral, true) => 0.14,
        (Tone::Neutral, false) => 0.10,
        (_, true) => 0.18,
        (_, false) => 0.12,
    };
    to_rgba(tone_token(core, tone), alpha).into()
}

/// Subtle translucent border matching a semantic tone.
pub(crate) fn tone_border(tone: Tone) -> AdaptiveColor {
    let (core, is_dark) = core_and_dark();
    let alpha = if is_dark { 0.42 } else { 0.34 };
    to_rgba(tone_token(core, tone), alpha).into()
}

/// High-contrast foreground ink for a semantic tone.
pub(crate) fn tone_ink(tone: Tone) -> AdaptiveColor {
    let (core, _) = core_and_dark();
    match tone {
        Tone::Neutral => to_rgba(core.ink, 1.0).into(),
        _ => to_rgba(tone_token(core, tone), 1.0).into(),
    }
}

/// `#RRGGBB` hex string for a semantic tone (used inside inline vector charts).
pub(crate) fn tone_hex(tone: Tone) -> String {
    let (core, _) = core_and_dark();
    let token = match tone {
        Tone::Neutral => core.ink_dim,
        _ => tone_token(core, tone),
    };
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        byte(token.r),
        byte(token.g),
        byte(token.b)
    )
}

/// Calm translucent fill for active sidebar and selected navigation rows.
pub(crate) fn active_nav_bg() -> AdaptiveColor {
    let (core, is_dark) = core_and_dark();
    to_rgba(core.accent, if is_dark { 0.16 } else { 0.11 }).into()
}

/// Primary accent indicator fill (vertical left rail bar, active dots).
pub(crate) fn accent_indicator() -> AdaptiveColor {
    let (core, _) = core_and_dark();
    to_rgba(core.accent, 1.0).into()
}

/// The modal veil behind every dialog: the interaction palette's published
/// `scrim` for the active skin.
///
/// `SkinInteractionPalette::scrim` in
/// `infiltrator_contract::design_tokens` is the single owner of this fact.
/// The live value is the owner's readback palette
/// (`theme_readback.palette.interaction.scrim`); before the first snapshot the
/// documented cold-start skin (dark) supplies the same token. No page may
/// paint its own black veil.
pub(crate) fn modal_scrim() -> AdaptiveColor {
    let token = store::read(|snapshot| {
        snapshot.map_or_else(
            || skin_interaction(ThemeSkin::Dark).scrim,
            |snapshot| snapshot.theme_readback.palette.interaction.scrim,
        )
    });
    to_rgba(token, token.a).into()
}

/// Standard bordered surface card container.
pub(crate) fn surface_card() -> View {
    view()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
}

/// Compact bordered row card container.
pub(crate) fn row_card() -> View {
    view()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
}

/// Compact recessed metric / sub-panel container.
pub(crate) fn sub_card() -> View {
    view()
        .flex_col()
        .gap_1()
        .rounded(move || theme().radius)
        .bg(move || theme().background)
        .border_1()
        .border_color(move || theme().border)
        .p_3()
}

/// Static semantic pill badge.
pub(crate) fn badge(label: impl Into<SharedString>, tone: Tone) -> impl IntoElement {
    let label = label.into();
    view()
        .px_2()
        .py(px(2.0))
        .rounded(px(999.0))
        .bg(move || tint(tone))
        .border_1()
        .border_color(move || tone_border(tone))
        .child(
            text(label)
                .text_size(role_size(TextRole::Micro))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || tone_ink(tone)),
        )
}

/// Reactive semantic pill badge whose copy and tone follow live signals.
pub(crate) fn reactive_badge(
    label: impl Fn() -> String + 'static,
    tone: impl Fn() -> Tone + Copy + 'static,
) -> impl IntoElement {
    view()
        .px_2()
        .py(px(2.0))
        .rounded(px(999.0))
        .bg(move || tint(tone()))
        .border_1()
        .border_color(move || tone_border(tone()))
        .child(
            text(label)
                .text_size(role_size(TextRole::Micro))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || tone_ink(tone())),
        )
}

/// Small solid status dot for running/stopped/level indicators.
pub(crate) fn status_dot(tone: impl Fn() -> Tone + 'static) -> impl IntoElement {
    view()
        .w(px(7.0))
        .h(px(7.0))
        .rounded(px(999.0))
        .bg(move || tone_ink(tone()))
}

/// Subtle semantic classification for rule targets (presentation only).
pub(crate) fn rule_target_tone(target: &str) -> Tone {
    match target.trim().to_ascii_uppercase().as_str() {
        "DIRECT" => Tone::Success,
        "REJECT" | "REJECT-DROP" => Tone::Danger,
        "PROXY" | "GLOBAL" | "SELECT" => Tone::Accent,
        _ => Tone::Neutral,
    }
}

/// Subtle semantic classification for rule types (presentation only).
pub(crate) fn rule_type_tone(rule_type: &str) -> Tone {
    match rule_type.trim().to_ascii_uppercase().as_str() {
        "DOMAIN" | "DOMAIN-SUFFIX" | "DOMAIN-KEYWORD" | "DOMAIN-REGEX" => Tone::Accent,
        "GEOIP" | "GEOSITE" | "IP-CIDR" | "IP-CIDR6" | "SRC-IP-CIDR" => Tone::Warning,
        "RULE-SET" => Tone::Success,
        "MATCH" => Tone::Neutral,
        _ => Tone::Neutral,
    }
}

/// Semantic tone for log levels (presentation only).
pub(crate) fn log_level_tone(level: &str) -> Tone {
    match level.trim().to_ascii_uppercase().as_str() {
        "ERROR" | "FATAL" | "ERR" => Tone::Danger,
        "WARN" | "WARNING" => Tone::Warning,
        "INFO" => Tone::Accent,
        "DEBUG" | "TRACE" => Tone::Neutral,
        _ => Tone::Neutral,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_scale_helper_clamps_extremes_and_rejects_non_finite() {
        assert_eq!(clamp_scaled_pt(20.0, 1.0), 20.0);
        assert_eq!(clamp_scaled_pt(20.0, 1.5), 30.0);
        assert_eq!(clamp_scaled_pt(20.0, 0.2), 17.0);
        assert_eq!(clamp_scaled_pt(20.0, 3.5), 40.0);
        assert_eq!(clamp_scaled_pt(20.0, f32::NAN), 20.0);
        assert_eq!(clamp_scaled_pt(20.0, f32::INFINITY), 20.0);
        assert_eq!(clamp_scaled_pt(20.0, -1.0), 20.0);
    }

    #[test]
    fn content_width_and_min_w_prevent_mobile_overflow() {
        assert_eq!(compute_content_width(390.0, 0.0, 32.0), 358.0);
        assert_eq!(compute_content_width(720.0, 64.0, 32.0), 624.0);
        assert_eq!(compute_content_width(1180.0, 220.0, 32.0), 928.0);
        assert_eq!(compute_content_width(0.0, 220.0, 32.0), 0.0);
        assert_eq!(compute_clamped_min_w(540.0, 358.0), 358.0);
        assert_eq!(compute_clamped_min_w(540.0, 928.0), 540.0);
        assert_eq!(compute_clamped_min_w(330.0, 328.0), 328.0);
        assert_eq!(compute_clamped_min_w(200.0, 0.0), 0.0);
        assert_eq!(page_padding(), px(f32::from(PAGE_PADDING_PX)));
    }
}
