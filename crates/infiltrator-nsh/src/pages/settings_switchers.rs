//! The Settings page's core switchers: the log-level and
//! TUN-stack option rows. Both read their selection from the
//! owner's published readback and dispatch typed intents; this
//! module holds no second copy of either state.

use infiltrator_contract::command::{CommandIntent, CoreLogLevel};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::tun::TunStack;
use lurker_ui_presentation::copy::interpolate;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::store;

/// The owner's published raw core log level from the settings
/// readback; `None` is unobserved, never a guessed default.
pub(super) fn published_log_level_raw(snapshot: &SurfaceSnapshot) -> Option<String> {
    snapshot
        .pages
        .settings
        .data
        .as_ref()
        .and_then(|data| data.log_level.clone())
}

/// The typed log-level intent for one switcher press.
pub(super) fn log_level_intent(level: CoreLogLevel) -> CommandIntent {
    CommandIntent::SetCoreLogLevel { level }
}

/// The five shared core log levels; the parsed readback is
/// selected, and the current-value line shows the parsed level
/// uppercased, the raw readback, or unobserved.
pub(super) fn log_level_switcher(current_level: Memo<Option<String>>) -> impl IntoElement {
    let mut buttons = view().flex_row().flex_wrap().gap_2();
    for level in CoreLogLevel::ALL {
        buttons = buttons.child(
            button()
                .selected(move || {
                    current_level
                        .get()
                        .as_deref()
                        .and_then(CoreLogLevel::from_key)
                        == Some(level)
                })
                .disabled(move || current_level.with(Option::is_none))
                .on_press(move || super::dispatch_intent(log_level_intent(level)))
                .px_3()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .child(text(level.as_key().to_uppercase()).text_color(move || theme().foreground)),
        );
    }
    view()
        .flex_col()
        .gap_1()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_3()
                .child(
                    text(move || store::tr("settings_core_log_level_label"))
                        .text_color(move || theme().foreground),
                )
                .child(
                    text(move || {
                        let raw = current_level.get();
                        let shown = match raw.as_deref().and_then(CoreLogLevel::from_key) {
                            Some(level) => level.as_key().to_uppercase(),
                            None => raw.unwrap_or_else(|| store::tr("shell_readout_unknown")),
                        };
                        interpolate(
                            &store::tr("settings_log_level_value"),
                            &[("level", shown.as_str())],
                        )
                    })
                    .text_color(move || theme().muted_foreground),
                ),
        )
        .child(buttons)
}

/// The owner's published raw TUN protocol stack from the
/// settings readback; `None` is unobserved, never a guessed
/// default.
pub(super) fn published_tun_stack_raw(snapshot: &SurfaceSnapshot) -> Option<String> {
    snapshot
        .pages
        .settings
        .data
        .as_ref()
        .and_then(|data| data.tun_stack.clone())
}

/// The typed TUN-stack intent for one switcher press.
pub(super) fn tun_stack_intent(stack: TunStack) -> CommandIntent {
    CommandIntent::SetTunStack { stack }
}

/// The four shared TUN-stack choices from the contract catalog;
/// the parsed readback is selected. A reference-only entry (LWIP)
/// renders inert: selected when the readback names it, but never
/// pressable, so this surface can never send it to the core.
pub(super) fn tun_stack_switcher(current_stack: Memo<Option<String>>) -> impl IntoElement {
    let mut buttons = view().flex_row().flex_wrap().gap_2();
    for choice in TunStack::choices() {
        let stack = choice.stack;
        let mut entry = button()
            .selected(move || {
                current_stack.get().as_deref().and_then(TunStack::parse) == Some(stack)
            })
            .px_3()
            .py_1()
            .rounded(move || theme().radius)
            .bg(move || theme().sidebar_accent)
            .child(text(stack.label()).text_color(move || theme().foreground));
        if choice.selectable {
            entry = entry
                .disabled(move || current_stack.with(Option::is_none))
                .on_press(move || super::dispatch_intent(tun_stack_intent(stack)));
        }
        buttons = buttons.child(entry);
    }
    view()
        .flex_col()
        .gap_1()
        .child(
            text(move || store::tr("settings_tun_protocol_label"))
                .text_color(move || theme().foreground),
        )
        .child(buttons)
}
