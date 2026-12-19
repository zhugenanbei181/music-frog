//! Typed connection-view preference controls for the Connections page.
//!
//! The mode and the visible columns are the owner's persisted readback. A
//! press sends one typed intent and the page waits for the owner's next
//! snapshot before repainting.

use super::dispatch_intent;
use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::connection_view_preference::{
    ConnectionColumn, ConnectionViewIntent, ConnectionViewMode,
};
use nsh_base::{button, theme};
use nsh_core::prelude::*;

/// Typed connection-view controls. The mode and the selected columns come
/// only from the owner's persisted readback; a press sends a typed intent and
/// the page repaints when the owner publishes the new preference.
pub(super) fn connection_view_controls(paused: Memo<bool>) -> impl IntoElement {
    let preference = computed(|| {
        store::read(|snapshot| {
            snapshot
                .and_then(|snapshot| snapshot.pages.settings.data.as_ref())
                .map(|settings| settings.connection_view.clone())
        })
    });
    view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    button()
                        .test_id("connections-view-mode-list")
                        .disabled(move || paused.get() || preference.get().is_none())
                        .on_press(move || {
                            dispatch_intent(CommandIntent::ApplyConnectionViewPreference {
                                intent: ConnectionViewIntent::SetViewMode {
                                    mode: ConnectionViewMode::List,
                                },
                            });
                        })
                        .px_2()
                        .py_1()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .border_1()
                        .border_color(move || theme().border)
                        .child(text(store::tr("connection_view_mode_list")).text_color(
                            move || {
                                if paused.get() || preference.get().is_none() {
                                    theme().muted_foreground
                                } else {
                                    theme().foreground
                                }
                            },
                        )),
                )
                .child(
                    button()
                        .test_id("connections-view-mode-table")
                        .disabled(move || paused.get() || preference.get().is_none())
                        .on_press(move || {
                            dispatch_intent(CommandIntent::ApplyConnectionViewPreference {
                                intent: ConnectionViewIntent::SetViewMode {
                                    mode: ConnectionViewMode::Table,
                                },
                            });
                        })
                        .px_2()
                        .py_1()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .border_1()
                        .border_color(move || theme().border)
                        .child(text(store::tr("connection_view_mode_table")).text_color(
                            move || {
                                if paused.get() || preference.get().is_none() {
                                    theme().muted_foreground
                                } else {
                                    theme().foreground
                                }
                            },
                        )),
                ),
        )
        .child(
            button()
                .test_id("connections-view-reset-columns")
                .disabled(move || paused.get() || preference.get().is_none())
                .on_press(move || {
                    dispatch_intent(CommandIntent::ApplyConnectionViewPreference {
                        intent: ConnectionViewIntent::ResetColumns,
                    });
                })
                .px_2()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .border_1()
                .border_color(move || theme().border)
                .child(
                    text(store::tr("connection_view_reset_columns")).text_color(move || {
                        if paused.get() || preference.get().is_none() {
                            theme().muted_foreground
                        } else {
                            theme().foreground
                        }
                    }),
                ),
        )
        .child(
            button()
                .test_id("connections-view-toggle-status-column")
                .disabled(move || paused.get() || preference.get().is_none())
                .on_press(move || {
                    dispatch_intent(CommandIntent::ApplyConnectionViewPreference {
                        intent: ConnectionViewIntent::ToggleColumn {
                            column: ConnectionColumn::Status,
                        },
                    });
                })
                .px_2()
                .py_1()
                .rounded(move || theme().radius)
                .bg(move || theme().sidebar_accent)
                .border_1()
                .border_color(move || theme().border)
                .child(
                    text(move || {
                        let suffix = preference
                            .get()
                            .map(|preference| {
                                if preference
                                    .visible_columns
                                    .contains(ConnectionColumn::Status)
                                {
                                    " ✓"
                                } else {
                                    ""
                                }
                            })
                            .unwrap_or_default();
                        format!("{}{suffix}", store::tr("connection_column_status"))
                    })
                    .text_color(move || {
                        if paused.get() || preference.get().is_none() {
                            theme().muted_foreground
                        } else {
                            theme().foreground
                        }
                    }),
                ),
        )
}
