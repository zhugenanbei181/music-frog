//! Shared styled primitives for text inputs and compact inline controls.
//! Every input reads `theme()` tokens from one place so dark, light, forest
//! and AMOLED skins never render unreadable text or invisible borders.

use nsh_base::{Input, input, theme};
use nsh_core::prelude::*;

/// Create a text input styled against the active `theme()` tokens.
pub(crate) fn styled_input() -> Input {
    input()
        .bg(move || theme().background)
        .text_color(move || theme().foreground)
        .style_with(|style| style.placeholder_color(move || theme().muted_foreground))
        .border_1()
        .border_color(move || theme().border)
        .rounded(move || theme().radius)
        .focus_visible(|style| style.ring(px(2.0)).ring_color(move || theme().ring))
        .px_3()
        .py_2()
}

/// Create a borderless transparent input for composite shells such as search capsules.
pub(crate) fn bare_input() -> Input {
    input()
        .bg(transparent_black())
        .text_color(move || theme().foreground)
        .style_with(|style| style.placeholder_color(move || theme().muted_foreground))
        .focus_visible(|style| style.ring(px(2.0)).ring_color(move || theme().ring))
}
