//! The typed dialog views for the Proxies custom-node and share-link
//! preview flows. Rendering only reads the owner's published protocol studio
//! readback and dispatches the typed transitions owned by the parent module.

use super::{
    CustomNodeForm, CustomNodeOp, CustomNodePhase, ProtocolDialog, UriImportForm, UriImportPhase,
    custom_status_text, draft_summary, observed_studio, prepare_custom_node, preview_summary,
    report_summary, save_custom_node, submit_uri_import, uri_status_text,
};
use crate::components::field::styled_input;
use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::store;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use nsh_base::{button, dialog, theme};
use nsh_core::prelude::*;
use nsh_core::{AccessibilityRole, Color};

fn modal_shell(
    id: &'static str,
    label_key: &'static str,
    cancel: impl Fn() + 'static,
    close_on_escape: impl Fn() -> bool + 'static,
    body: impl IntoElement,
) -> impl IntoElement {
    dialog()
        .test_id(id)
        .role(AccessibilityRole::Dialog)
        .label(|| store::tr(label_key))
        .close_on_escape(close_on_escape)
        .close_on_backdrop_press(false)
        .close_on_swipe(false)
        .on_cancel(cancel)
        .child(
            view()
                .flex_1()
                .items_center()
                .justify_center()
                .p_4()
                .bg(Color::rgba(0, 0, 0, 96))
                .child(
                    view()
                        .w_full()
                        .max_w(px(560.0))
                        .flex_col()
                        .gap(px(16.0))
                        .p(px(20.0))
                        .rounded(px(16.0))
                        .bg(move || theme().card)
                        .border_1()
                        .border_color(move || theme().border)
                        .child(body),
                ),
        )
}

fn modal_header(icon: IconSemantic, title_key: &'static str) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .child(ui_widgets::icon_tile(icon, Tone::Accent, 36.0))
        .child(
            text(|| store::tr(title_key))
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(ui::role_size(TextRole::BodyLarge))
                .text_color(|| theme().foreground),
        )
}

fn text_field(
    label_key: &'static str,
    test_id: &'static str,
    value: impl Fn() -> String + 'static,
    disabled: impl Fn() -> bool + 'static,
    on_change: impl Fn(String) + 'static,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(5.0))
        .flex_1()
        .min_w(px(200.0))
        .child(
            text(|| store::tr(label_key))
                .text_size(ui::role_size(TextRole::Micro))
                .font_weight(FontWeight::MEDIUM)
                .text_color(|| theme().muted_foreground),
        )
        .child(
            styled_input()
                .test_id(test_id)
                .value(value)
                .disabled(disabled)
                .on_change(move |text: &str| on_change(text.to_owned()))
                .px_3()
                .py_2(),
        )
}

fn status_banner(
    test_id: &'static str,
    copy: impl Fn() -> String + 'static,
    tone: impl Fn() -> Tone + Copy + 'static,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .w_full()
        .px_3()
        .py(px(9.0))
        .rounded(px(10.0))
        .bg(move || ui::tint(tone()))
        .border_1()
        .border_color(move || ui::tone_border(tone()))
        .child(ui::status_dot(tone))
        .child(
            text(copy)
                .test_id(test_id)
                .flex_1()
                .min_w(px(0.0))
                .text_size(ui::role_size(TextRole::Caption))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || ui::tone_ink(tone())),
        )
}

fn has_readback() -> bool {
    observed_studio().is_some_and(|studio| {
        studio.draft.is_some()
            || studio.uri_preview.is_some()
            || studio.report.is_some()
            || studio.last_error.is_some()
    })
}

fn report_tone() -> Tone {
    match observed_studio().and_then(|studio| studio.report) {
        Some(report) if report.is_valid() => Tone::Success,
        Some(_) => Tone::Danger,
        None => Tone::Neutral,
    }
}

fn report_badge(test_id: &'static str) -> impl IntoElement {
    view()
        .px_2()
        .py(px(2.0))
        .rounded(px(999.0))
        .bg(move || ui::tint(report_tone()))
        .border_1()
        .border_color(|| ui::tone_border(report_tone()))
        .child(
            text(move || {
                let locale = store::locale();
                let studio = observed_studio();
                report_summary(&locale, studio.as_ref())
            })
            .test_id(test_id)
            .text_size(ui::role_size(TextRole::Micro))
            .font_weight(FontWeight::MEDIUM)
            .text_color(|| ui::tone_ink(report_tone())),
        )
}

fn readback_panel(
    draft_id: &'static str,
    preview_id: &'static str,
    report_id: &'static str,
) -> impl IntoElement {
    ui::sub_card()
        .w_full()
        .gap_2()
        .p_3()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text(move || {
                        let locale = store::locale();
                        let studio = observed_studio();
                        draft_summary(&locale, studio.as_ref())
                    })
                    .test_id(draft_id)
                    .text_size(ui::role_size(TextRole::Caption))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(|| theme().foreground),
                )
                .child(report_badge(report_id)),
        )
        .child(
            view()
                .w_full()
                .min_w(px(0.0))
                .px_3()
                .py_2()
                .rounded(px(9.0))
                .bg(move || theme().muted)
                .child(
                    text(move || {
                        let locale = store::locale();
                        let studio = observed_studio();
                        preview_summary(&locale, studio.as_ref())
                    })
                    .test_id(preview_id)
                    .w_full()
                    .min_w(px(0.0))
                    .text_size(ui::role_size(TextRole::Micro))
                    .text_color(|| theme().muted_foreground),
                ),
        )
}

fn footer_button(
    test_id: &'static str,
    label: impl Fn() -> String + 'static,
    enabled: impl Fn() -> bool + Copy + 'static,
    primary: bool,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .disabled(move || !enabled())
        .on_press(on_press)
        .px(px(14.0))
        .py(px(8.0))
        .rounded(px(9.0))
        .border_1()
        .border_color(move || {
            if primary && enabled() {
                theme().primary
            } else {
                theme().border
            }
        })
        .bg(move || {
            if primary && enabled() {
                theme().primary
            } else if primary {
                theme().muted
            } else {
                theme().card
            }
        })
        .focus_visible(|style| style.ring(px(2.0)).ring_color(|| theme().ring))
        .child(
            text(label)
                .text_size(ui::role_size(TextRole::Caption))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if primary && enabled() {
                        theme().primary_foreground
                    } else if primary {
                        theme().muted_foreground
                    } else {
                        theme().foreground
                    }
                }),
        )
}

pub(super) fn custom_node_dialog(
    form: Signal<CustomNodeForm>,
    panel: Signal<ProtocolDialog>,
) -> impl IntoElement {
    let pending = computed(move || form.with(CustomNodeForm::is_pending));
    let can_prepare = computed(move || form.with(CustomNodeForm::can_prepare));
    let can_save = computed(move || {
        form.with(CustomNodeForm::can_save)
            && observed_studio().is_some_and(|studio| studio.draft.is_some())
    });
    let cancel = move || {
        if form.with(CustomNodeForm::is_pending) {
            return;
        }
        form.update(CustomNodeForm::reset);
        panel.set(ProtocolDialog::Closed);
    };
    let status_tone = move || match form.with(|state| state.phase.clone()) {
        CustomNodePhase::Editing => Tone::Neutral,
        CustomNodePhase::Pending { .. } => Tone::Accent,
        CustomNodePhase::Staged | CustomNodePhase::Saved { .. } => Tone::Success,
        CustomNodePhase::Refused { .. } => Tone::Danger,
    };
    let save_enabled = move || can_save.get();
    modal_shell(
        "proxies-custom-node-modal",
        "custom_node_title",
        cancel,
        move || {
            !form.with_untracked(|state| matches!(state.phase, CustomNodePhase::Pending { .. }))
        },
        view()
            .flex_col()
            .gap(px(16.0))
            .child(modal_header(IconSemantic::Plus, "custom_node_title"))
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_3()
                    .child(text_field(
                        "custom_node_name",
                        "proxies-custom-node-name",
                        move || form.with(|state| state.name.clone()),
                        move || pending.get(),
                        move |value| form.update(move |state| state.edit_name(value)),
                    ))
                    .child(text_field(
                        "custom_node_server",
                        "proxies-custom-node-server",
                        move || form.with(|state| state.server.clone()),
                        move || pending.get(),
                        move |value| form.update(move |state| state.edit_server(value)),
                    ))
                    .child(text_field(
                        "custom_node_type",
                        "proxies-custom-node-type",
                        move || form.with(|state| state.node_type.clone()),
                        move || pending.get(),
                        move |value| form.update(move |state| state.edit_type(value)),
                    ))
                    .child(text_field(
                        "custom_node_port",
                        "proxies-custom-node-port",
                        move || form.with(|state| state.port.clone()),
                        move || pending.get(),
                        move |value| form.update(move |state| state.edit_port(value)),
                    )),
            )
            .child(status_banner(
                "proxies-custom-node-status",
                move || {
                    let locale = store::locale();
                    form.with(|state| custom_status_text(&locale, &state.phase))
                },
                status_tone,
            ))
            .child(
                when(has_readback, move || {
                    readback_panel(
                        "proxies-custom-node-draft",
                        "proxies-custom-node-preview",
                        "proxies-custom-node-report",
                    )
                })
                .otherwise(view),
            )
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        button()
                            .test_id("proxies-custom-node-cancel")
                            .disabled(move || pending.get())
                            .on_press(cancel)
                            .px(px(14.0))
                            .py(px(8.0))
                            .rounded(px(9.0))
                            .border_1()
                            .border_color(|| theme().border)
                            .bg(move || theme().card)
                            .focus_visible(|style| style.ring(px(2.0)).ring_color(|| theme().ring))
                            .child(
                                text(|| store::tr("btn_cancel"))
                                    .text_size(ui::role_size(TextRole::Caption))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(|| theme().foreground),
                            ),
                    )
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(footer_button(
                                "proxies-custom-node-prepare",
                                move || {
                                    if form.with(|state| {
                                        matches!(
                                            state.phase,
                                            CustomNodePhase::Refused {
                                                operation: CustomNodeOp::Prepare,
                                                ..
                                            }
                                        )
                                    }) {
                                        store::tr("common_retry")
                                    } else {
                                        store::tr("protocol_form_prepare")
                                    }
                                },
                                move || can_prepare.get(),
                                true,
                                move || prepare_custom_node(form),
                            ))
                            .child(footer_button(
                                "proxies-custom-node-save",
                                move || {
                                    if form.with(|state| {
                                        matches!(
                                            state.phase,
                                            CustomNodePhase::Refused {
                                                operation: CustomNodeOp::Save,
                                                ..
                                            }
                                        )
                                    }) {
                                        store::tr("common_retry")
                                    } else {
                                        store::tr("protocol_form_save")
                                    }
                                },
                                save_enabled,
                                true,
                                move || save_custom_node(form),
                            )),
                    ),
            ),
    )
}

pub(super) fn uri_import_dialog(
    form: Signal<UriImportForm>,
    panel: Signal<ProtocolDialog>,
) -> impl IntoElement {
    let pending = computed(move || form.with(UriImportForm::is_pending));
    let can_submit = computed(move || form.with(UriImportForm::can_submit));
    let cancel = move || {
        if form.with(UriImportForm::is_pending) {
            return;
        }
        form.update(UriImportForm::reset);
        panel.set(ProtocolDialog::Closed);
    };
    let status_tone = move || match form.with(|state| state.phase.clone()) {
        UriImportPhase::Editing => Tone::Neutral,
        UriImportPhase::Pending { .. } => Tone::Accent,
        UriImportPhase::Previewed => Tone::Success,
        UriImportPhase::Refused { .. } => Tone::Danger,
    };
    let submit_enabled = move || can_submit.get();
    modal_shell(
        "proxies-uri-import-modal",
        "proxies_add_node_title",
        cancel,
        move || !form.with_untracked(UriImportForm::is_pending),
        view()
            .flex_col()
            .gap(px(16.0))
            .child(modal_header(IconSemantic::Plug, "proxies_add_node_title"))
            .child(
                view()
                    .flex_col()
                    .gap(px(5.0))
                    .w_full()
                    .child(
                        text(|| store::tr("protocol_form_uri_input"))
                            .text_size(ui::role_size(TextRole::Micro))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(|| theme().muted_foreground),
                    )
                    .child(
                        styled_input()
                            .test_id("proxies-uri-import-input")
                            .placeholder(|| store::tr("custom_node_uri_placeholder"))
                            .value(move || form.with(|state| state.uri.clone()))
                            .disabled(move || pending.get())
                            .on_change(move |value: &str| {
                                let value = value.to_owned();
                                form.update(move |state| state.edit_uri(value));
                            })
                            .px_3()
                            .py_2(),
                    ),
            )
            .child(status_banner(
                "proxies-uri-import-status",
                move || {
                    let locale = store::locale();
                    form.with(|state| uri_status_text(&locale, &state.phase))
                },
                status_tone,
            ))
            .child(
                when(has_readback, move || {
                    readback_panel(
                        "proxies-uri-import-draft",
                        "proxies-uri-import-preview",
                        "proxies-uri-import-report",
                    )
                })
                .otherwise(view),
            )
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        button()
                            .test_id("proxies-uri-import-cancel")
                            .disabled(move || pending.get())
                            .on_press(cancel)
                            .px(px(14.0))
                            .py(px(8.0))
                            .rounded(px(9.0))
                            .border_1()
                            .border_color(|| theme().border)
                            .bg(move || theme().card)
                            .focus_visible(|style| style.ring(px(2.0)).ring_color(|| theme().ring))
                            .child(
                                text(|| store::tr("btn_cancel"))
                                    .text_size(ui::role_size(TextRole::Caption))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(|| theme().foreground),
                            ),
                    )
                    .child(footer_button(
                        "proxies-uri-import-submit",
                        move || {
                            if form
                                .with(|state| matches!(state.phase, UriImportPhase::Refused { .. }))
                            {
                                store::tr("common_retry")
                            } else {
                                store::tr("custom_node_btn_import_uri")
                            }
                        },
                        submit_enabled,
                        true,
                        move || submit_uri_import(form),
                    )),
            ),
    )
}
