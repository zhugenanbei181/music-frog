//! Typed connection-view preference controls for the Connections page.
//!
//! The mode and the visible columns are the owner's persisted readback. A
//! press sends one typed intent and the page waits for the owner's next
//! snapshot before repainting.

use super::dispatch_intent;
use crate::components::ui_widgets;
use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::connection_view_preference::{
    ConnectionColumn, ConnectionViewIntent, ConnectionViewMode,
};
use infiltrator_domain::connection_view::{ConnectionGroupingMode, ConnectionSortKey};
use infiltrator_presentation::connection_grouping::{grouping_label_key, sort_label_key};
use infiltrator_presentation::connection_page_model::CONNECTION_SORT_OPTIONS;
use nsh_base::{button, input, theme};
use nsh_core::prelude::*;

/// Keep a visible and accessible name distinct from the existing input hint.
pub(super) fn search_control(query: Signal<String>, paused: Memo<bool>) -> impl IntoElement {
    let label = || store::tr("connections_search_input_label");
    view()
        .flex_col()
        .gap_1()
        .min_w(px(0.0))
        .child(
            text(label)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(ui_widgets::search_capsule(
            input()
                .test_id("connections-search")
                .label(label)
                .value(move || query.get())
                .readonly(move || paused.get())
                .on_change(move |text: &str| query.set(text.to_owned()))
                .placeholder(|| store::tr("connections_search_placeholder"))
                .style_with(|style| style.placeholder_color(|| theme().muted_foreground))
                .bg(|| theme().card)
                .text_color(|| theme().foreground)
                .focus_visible(|style| style.ring(px(2.0)).ring_color(|| theme().ring))
                .py_2(),
        ))
}

/// The six shared sort choices; the selected key is the surface's
/// own selection signal, exactly as the other surfaces select it.
pub(super) fn sort_switcher(
    sort_key: Signal<ConnectionSortKey>,
    paused: Memo<bool>,
) -> impl IntoElement {
    let mut switcher = ui_widgets::segmented_track();
    for option in CONNECTION_SORT_OPTIONS {
        let label_key = sort_label_key(option);
        switcher = switcher.child(ui_widgets::segmented_item(
            move || store::tr(label_key),
            move || sort_key.get() == option,
            move || paused.get(),
            move || sort_key.set(option),
        ));
    }
    switcher
}

/// The three shared grouping choices; the selected mode is the
/// surface's own selection signal, exactly as the sort key is.
pub(super) fn grouping_switcher(
    grouping: Signal<ConnectionGroupingMode>,
    paused: Memo<bool>,
) -> impl IntoElement {
    let mut switcher = ui_widgets::segmented_track();
    for mode in ConnectionGroupingMode::ALL {
        let label_key = grouping_label_key(mode);
        switcher = switcher.child(
            ui_widgets::segmented_item(
                move || store::tr(label_key),
                move || grouping.get() == mode,
                move || paused.get(),
                move || grouping.set(mode),
            )
            .test_id(&format!("connections-grouping-{}", mode.as_str())),
        );
    }
    switcher
}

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
