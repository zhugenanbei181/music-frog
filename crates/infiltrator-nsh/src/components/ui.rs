//! Shared NSH presentation primitives built strictly over the active
//! `ResolvedThemePalette` and `theme()` tokens. No second color source or
//! business truth lives here.

use crate::store;
use infiltrator_contract::design_resources::{TextRole, typeface};
use infiltrator_contract::design_tokens::{RgbaToken, SkinCorePalette, skin_core};
use infiltrator_contract::theme::ThemeSkin;
use nsh_base::theme;
use nsh_core::prelude::*;

/// Authoritative text size resolved from the shared typography contract.
pub(crate) const fn role_size(role: TextRole) -> Points {
    px(typeface(role).size_px)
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

/// Decompose a rule line into `(type, payload, target)` purely for display.
pub(crate) fn parse_rule_display(raw: &str) -> Option<(&str, &str, &str)> {
    let mut parts = raw.split(',');
    let kind = parts.next()?.trim();
    if kind.is_empty() {
        return None;
    }
    let second = parts.next()?.trim();
    match parts.next() {
        Some(target) => Some((kind, second, target.trim())),
        None if kind.eq_ignore_ascii_case("MATCH") => Some((kind, "", second)),
        None => None,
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
