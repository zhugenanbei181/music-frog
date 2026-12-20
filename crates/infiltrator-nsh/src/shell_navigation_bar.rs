//! Integrated desktop title bar and workspace sub-navigation header.
//! Brand identity and live rates live in the title bar (leaving the sidebar
//! strictly navigation-only). On compact viewports, observations fold cleanly
//! behind a header trigger while Back stays inline.

use crate::components::sidebar::observation_links;
use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::{nav, store};
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::responsive_viewport::SidebarForm;
use infiltrator_contract::shell_navigation::NavigationGroup;
use infiltrator_contract::shell_readout::ShellObservation;
use infiltrator_presentation::shell_readout::rate_copy;
use infiltrator_shared::locales::Lang;
use lurker_ui_presentation::copy::interpolate;
use nsh_base::{button, theme, title_bar};
use nsh_core::prelude::*;

/// Single integrated 42px desktop title bar replacing the system gray bar.
pub(super) fn desktop_title_bar(
    form: Memo<SidebarForm>,
    preview: Signal<bool>,
    search_opener: ElementRef,
) -> impl IntoElement {
    let show_rates = move || form.get().shows_labels();
    title_bar()
        .min_h(px(42.0))
        .py(px(4.0))
        .bg(|| theme().sidebar)
        .border_b_1()
        .border_b_color(|| theme().sidebar_border)
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
                .px_4()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(ui::status_dot(|| Tone::Accent))
                        .child(
                            text(|| crate::SURFACE.product_name().to_owned())
                                .text_size(ui::role_size(TextRole::Caption))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(|| theme().foreground),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(when(show_rates, live_rate_pill).otherwise(view))
                        .child(search_button(preview, search_opener)),
                ),
        )
}

/// Workspace navigation strip: inline Back + page heading (and observation
/// switcher on compact viewports). Search moves to the desktop title bar so
/// nothing repeats.
pub(super) fn bar(
    form: Memo<SidebarForm>,
    workspace: ElementRef,
    preview: Signal<bool>,
    search_opener: ElementRef,
) -> impl IntoElement {
    let compact = move || !form.get().has_column();
    let open = signal(false);
    let menu_trigger = element_ref();
    let can_go_back = || {
        !cfg!(any(target_os = "android", target_os = "ios")) && nav::back_destination().is_some()
    };
    effect(move || {
        if !compact() {
            open.set(false);
        }
    });

    view()
        .flex_col()
        .bg(|| theme().background)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_3()
                .px_4()
                .pt_3()
                .pb_2()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .child(when(can_go_back, move || back_button(workspace)).otherwise(view))
                        .child(
                            text(|| store::tr(nav::current().page_label_key()))
                                .text_size(ui::role_size(TextRole::Display))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(|| theme().foreground),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            when(compact, move || {
                                button()
                                    .test_id("shell-observations-toggle")
                                    .element_ref(&menu_trigger)
                                    .expanded(move || Some(open.get()))
                                    .on_press(move || open.update(|value| *value = !*value))
                                    .px_3()
                                    .py_1()
                                    .rounded(px(999.0))
                                    .bg(|| theme().card)
                                    .border_1()
                                    .border_color(|| theme().border)
                                    .child(
                                        text(|| {
                                            store::tr(NavigationGroup::Observation.title_key())
                                        })
                                        .text_size(ui::role_size(TextRole::Caption))
                                        .text_color(|| theme().foreground),
                                    )
                            })
                            .otherwise(view),
                        )
                        .child(
                            when(
                                move || !is_desktop() && compact(),
                                move || search_button(preview, search_opener),
                            )
                            .otherwise(view),
                        ),
                ),
        )
        .child(
            when(
                move || compact() && open.get(),
                move || observation_links(menu_trigger, open),
            )
            .otherwise(view),
        )
}

fn live_rate_pill() -> impl IntoElement {
    let rates = computed(|| {
        store::read(|snapshot| {
            let locale = store::locale();
            let lang = Lang(&locale);
            let live = snapshot.filter(|s| {
                s.shell_readout.generation == s.core.generation
                    && s.shell_readout.session_token == s.core.session_token
            });
            let fmt = |obs: Option<&ShellObservation<f64>>| {
                obs.filter(|v| v.value().is_some())
                    .map_or_else(|| "—".to_owned(), |v| rate_copy(v, &lang))
            };
            let up = fmt(live.map(|s| &s.shell_readout.upload_bps));
            let down = fmt(live.map(|s| &s.shell_readout.download_bps));
            (up, down)
        })
    });
    view()
        .test_id("shell-titlebar-rates")
        .flex_row()
        .items_center()
        .gap_2()
        .px_3()
        .py(px(4.0))
        .rounded(px(999.0))
        .bg(|| theme().card)
        .border_1()
        .border_color(|| theme().border)
        .child(
            text(move || format!("↑ {}", rates.with(|r| r.0.clone())))
                .text_size(ui::role_size(TextRole::Micro))
                .font_weight(FontWeight::MEDIUM)
                .text_color(|| ui::tone_ink(Tone::Accent)),
        )
        .child(
            text(move || format!("↓ {}", rates.with(|r| r.1.clone())))
                .text_size(ui::role_size(TextRole::Micro))
                .font_weight(FontWeight::MEDIUM)
                .text_color(|| ui::tone_ink(Tone::Success)),
        )
}

fn search_button(preview: Signal<bool>, opener: ElementRef) -> impl IntoElement {
    button()
        .test_id("shell-navigation-search")
        .element_ref(&opener)
        .on_press(move || preview.set(true))
        .flex_row()
        .items_center()
        .gap_2()
        .px_3()
        .py(px(5.0))
        .rounded(px(999.0))
        .bg(|| theme().card)
        .border_1()
        .border_color(|| theme().border)
        .focus_visible(|style| {
            style
                .bg(|| theme().sidebar_accent)
                .ring(px(2.0))
                .ring_color(|| theme().ring)
        })
        .child(ui_widgets::icon_svg(IconSemantic::Search, 13.0, || {
            theme().muted_foreground
        }))
        .child(
            text(|| store::tr("nav_preview_search"))
                .text_size(ui::role_size(TextRole::Caption))
                .text_color(|| theme().muted_foreground),
        )
}

fn back_button(workspace: ElementRef) -> impl IntoElement {
    button()
        .test_id("shell-back")
        .on_press(move || nav::go_back(workspace))
        .flex_row()
        .items_center()
        .gap_1()
        .px_2()
        .py(px(4.0))
        .rounded(px(999.0))
        .bg(|| theme().card)
        .border_1()
        .border_color(|| theme().border)
        .focus_visible(|style| {
            style
                .bg(|| theme().sidebar_accent)
                .ring(px(2.0))
                .ring_color(|| theme().ring)
        })
        .child(ui_widgets::icon_svg(
            IconSemantic::ChevronLeft,
            14.0,
            || theme().foreground,
        ))
        .child(
            text(back_label)
                .text_size(ui::role_size(TextRole::Caption))
                .text_color(|| theme().foreground),
        )
}

fn back_label() -> String {
    let page = nav::back_destination().unwrap_or_default();
    interpolate(
        &store::tr("nav_back_to"),
        &[("page", &store::tr(page.page_label_key()))],
    )
}
