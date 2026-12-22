//! Runtime speedtest details and history from the owner's published snapshot.
//!
//! Both views are read-only projections of the shared speedtest data; the
//! only local state is which modal the user opened.

use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_presentation::speedtest_detail_projection::{listing, project_details};
use infiltrator_presentation::speedtest_summary_projection::{history_lines, metrics_label};
use infiltrator_shared::locales::Lang;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, dialog, theme};
use nsh_core::prelude::*;
use nsh_core::{AccessibilityRole, Color};

use crate::components::ui;
use crate::components::ui_widgets;
use crate::store;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpeedtestDialog {
    Closed,
    Details,
    History,
}

pub(super) fn section() -> impl IntoElement {
    let open_dialog = signal(SpeedtestDialog::Closed);
    let summary = computed(|| {
        let locale = store::locale();
        let lang = Lang(&locale);
        store::read(|snapshot| {
            snapshot.map(|snapshot| metrics_label(snapshot.speedtest.results.first(), &lang))
        })
    });
    let details_copy = computed(|| {
        let locale = store::locale();
        let lang = Lang(&locale);
        store::read(|snapshot| {
            let Some(snapshot) = snapshot else {
                return lang.text("speedtest_detail_empty").into_owned();
            };
            listing(&project_details(&snapshot.speedtest), &|key| {
                lang.text(key).into_owned()
            })
        })
    });
    let history_copy = computed(|| {
        let locale = store::locale();
        let lang = Lang(&locale);
        store::read(|snapshot| {
            let lines = snapshot
                .map(|snapshot| history_lines(&snapshot.speedtest, &lang))
                .unwrap_or_default();
            if lines.is_empty() {
                vec![lang.text("speedtest_history_empty").into_owned()]
            } else {
                lines
            }
        })
    });
    let summary_line = move || {
        summary
            .get()
            .unwrap_or_else(|| store::tr("shell_readout_unknown"))
    };
    view()
        .flex_col()
        .gap_2()
        .child(
            ui::surface_card()
                .test_id("runtime-speedtest")
                .p_3()
                .gap_2()
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            view()
                                .flex_col()
                                .gap_1()
                                .min_w(px(0.0))
                                .child(
                                    text(|| store::tr("speedtest_title"))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(|| theme().foreground),
                                )
                                .child(
                                    text(summary_line)
                                        .test_id("runtime-speedtest-summary")
                                        .text_size(ui::role_size(TextRole::Caption))
                                        .text_color(|| theme().muted_foreground),
                                ),
                        )
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(action_button(
                                    "runtime-speedtest-details-open",
                                    IconSemantic::ListChecks,
                                    "speedtest_detail_open",
                                    move || open_dialog.set(SpeedtestDialog::Details),
                                ))
                                .child(action_button(
                                    "runtime-speedtest-history-open",
                                    IconSemantic::Activity,
                                    "speedtest_history_title",
                                    move || open_dialog.set(SpeedtestDialog::History),
                                )),
                        ),
                ),
        )
        .child(
            when(
                move || open_dialog.get() == SpeedtestDialog::Details,
                move || details_dialog(open_dialog, details_copy),
            )
            .otherwise(view),
        )
        .child(
            when(
                move || open_dialog.get() == SpeedtestDialog::History,
                move || history_dialog(open_dialog, history_copy),
            )
            .otherwise(view),
        )
}

fn action_button(
    test_id: &'static str,
    icon: IconSemantic,
    label_key: &'static str,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .on_press(on_press)
        .px_3()
        .py_2()
        .rounded(|| theme().radius)
        .bg(|| theme().sidebar_accent)
        .focus_visible(|style| style.ring(px(2.0)).ring_color(|| theme().ring))
        .child(ui_widgets::action_label(
            icon,
            TextRole::Caption,
            || theme().foreground,
            move || store::tr(label_key),
        ))
}

fn close_button(open_dialog: Signal<SpeedtestDialog>) -> impl IntoElement {
    button()
        .test_id("runtime-speedtest-dialog-close")
        .on_press(move || open_dialog.set(SpeedtestDialog::Closed))
        .px_3()
        .py_2()
        .rounded(|| theme().radius)
        .bg(|| theme().sidebar_accent)
        .focus_visible(|style| style.ring(px(2.0)).ring_color(|| theme().ring))
        .child(
            text(|| store::tr("btn_cancel"))
                .text_size(ui::role_size(TextRole::Caption))
                .text_color(|| theme().foreground),
        )
}

fn details_dialog(open_dialog: Signal<SpeedtestDialog>, copy: Memo<String>) -> impl IntoElement {
    dialog()
        .test_id("runtime-speedtest-details")
        .role(AccessibilityRole::Dialog)
        .label(|| store::tr("speedtest_detail_title"))
        .auto_focus(true)
        .close_on_escape(true)
        .close_on_backdrop_press(false)
        .close_on_swipe(false)
        .on_cancel(move || open_dialog.set(SpeedtestDialog::Closed))
        .child(
            view()
                .flex_1()
                .items_center()
                .justify_center()
                .p_4()
                .bg(Color::rgba(0, 0, 0, 128))
                .child(
                    view()
                        .w_full()
                        .max_w(px(560.0))
                        .flex_col()
                        .gap_3()
                        .p_4()
                        .rounded(|| theme().radius)
                        .bg(|| theme().card)
                        .child(
                            text(|| store::tr("speedtest_detail_title"))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(|| theme().foreground),
                        )
                        .child(
                            scroll().h(px(260.0)).child(
                                text(move || copy.get())
                                    .test_id("runtime-speedtest-details-copy")
                                    .text_size(ui::role_size(TextRole::Caption))
                                    .text_color(|| theme().foreground),
                            ),
                        )
                        .child(
                            view()
                                .flex_row()
                                .justify_end()
                                .child(close_button(open_dialog)),
                        ),
                ),
        )
}

fn history_dialog(
    open_dialog: Signal<SpeedtestDialog>,
    copy: Memo<Vec<String>>,
) -> impl IntoElement {
    dialog()
        .test_id("runtime-speedtest-history")
        .role(AccessibilityRole::Dialog)
        .label(|| store::tr("speedtest_history_title"))
        .auto_focus(true)
        .close_on_escape(true)
        .close_on_backdrop_press(false)
        .close_on_swipe(false)
        .on_cancel(move || open_dialog.set(SpeedtestDialog::Closed))
        .child(
            view()
                .flex_1()
                .items_center()
                .justify_center()
                .p_4()
                .bg(Color::rgba(0, 0, 0, 128))
                .child(
                    view()
                        .w_full()
                        .max_w(px(560.0))
                        .flex_col()
                        .gap_3()
                        .p_4()
                        .rounded(|| theme().radius)
                        .bg(|| theme().card)
                        .child(
                            text(|| store::tr("speedtest_history_title"))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(|| theme().foreground),
                        )
                        .child(
                            scroll().h(px(260.0)).child(
                                text(move || copy.get().join("\n\n"))
                                    .test_id("runtime-speedtest-history-copy")
                                    .text_size(ui::role_size(TextRole::Caption))
                                    .text_color(|| theme().foreground),
                            ),
                        )
                        .child(
                            view()
                                .flex_row()
                                .justify_end()
                                .child(close_button(open_dialog)),
                        ),
                ),
        )
}
