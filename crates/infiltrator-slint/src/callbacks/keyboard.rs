//! Slint window adapter for the command palette's shared shortcut.

use crate::{AppWindow, CommandPaletteKeys};
use infiltrator_contract::shortcuts::{KeyModifiers, ShortcutAction};
use slint::ComponentHandle;

pub(super) fn register(window: &AppWindow) {
    let keys = window.global::<CommandPaletteKeys>();
    let binding = ShortcutAction::OpenCommandPalette.default_binding();
    let is_macos = cfg!(target_os = "macos");
    keys.set_accelerator(binding.accelerator(is_macos).into());
    keys.on_matches_chord(move |text, ctrl, shift, alt, meta| {
        binding.enabled
            && binding.chord.matches(
                text.as_str(),
                KeyModifiers {
                    ctrl,
                    shift,
                    alt,
                    meta,
                },
                is_macos,
            )
    });
}
