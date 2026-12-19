//! Single unified navigation header outside individual page scroll views.
//! Combines the active page title, inline Back button (when pushed) and the
//! right-aligned page search trigger into one compact strip.
use crate::components::ui;
use infiltrator_contract::design_resources::IconSemantic;
use infiltrator_contract::design_resources::TextRole;
use infiltrator_contract::responsive_viewport::SidebarForm;
use infiltrator_contract::shell_navigation::NavigationGroup;
use infiltrator_shared::effect_assets::canonical_icon_source;
use lurker_ui_presentation::copy::interpolate;
use nsh_base::{button, theme};
use nsh_core::{element::ImageSrc, prelude::*};
use std::str::from_utf8;

use crate::components::sidebar::observation_links;
use crate::{nav, store};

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

    when(
        move || compact() || can_go_back() || is_desktop(),
        move || {
            view()
                .flex_col()
                .border_b_1()
                .border_b_color(|| theme().border)
                .bg(|| theme().background)
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .px_4()
                        .py_2()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap_3()
                                .child(
                                    when(can_go_back, move || back_button(workspace))
                                        .otherwise(view),
                                )
                                .child(
                                    text(|| store::tr(nav::current().page_label_key()))
                                        .text_size(ui::role_size(TextRole::Heading))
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
                                            .rounded(|| theme().radius)
                                            .bg(|| theme().card)
                                            .border_1()
                                            .border_color(|| theme().border)
                                            .child(
                                                text(|| {
                                                    store::tr(
                                                        NavigationGroup::Observation.title_key(),
                                                    )
                                                })
                                                .text_size(ui::role_size(TextRole::Caption))
                                                .text_color(|| theme().foreground),
                                            )
                                    })
                                    .otherwise(view),
                                )
                                .child(
                                    when(is_desktop, move || search_button(preview, search_opener))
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
        },
    )
    .otherwise(view)
}

fn search_button(preview: Signal<bool>, opener: ElementRef) -> impl IntoElement {
    let mut trigger = button()
        .test_id("shell-navigation-search")
        .element_ref(&opener)
        .on_press(move || preview.set(true))
        .flex_row()
        .items_center()
        .gap_2()
        .px_3()
        .py(px(6.0))
        .rounded(|| theme().radius)
        .bg(|| theme().card)
        .border_1()
        .border_color(|| theme().border)
        .focus_visible(|style| {
            style
                .bg(|| theme().sidebar_accent)
                .ring(px(2.0))
                .ring_color(|| theme().ring)
        });
    if let Some(markup) = canonical_icon_source(IconSemantic::Search.canonical_name())
        .and_then(|bytes| from_utf8(bytes).ok())
    {
        trigger = trigger.child(
            svg(ImageSrc::svg_markup(markup))
                .w(px(14.0))
                .h(px(14.0))
                .text_color(|| theme().muted_foreground),
        );
    }
    trigger.child(
        text(|| store::tr("nav_preview_search"))
            .text_size(ui::role_size(TextRole::Caption))
            .text_color(|| theme().muted_foreground),
    )
}

fn back_button(workspace: ElementRef) -> impl IntoElement {
    let mut back = button()
        .test_id("shell-back")
        .on_press(move || nav::go_back(workspace))
        .flex_row()
        .items_center()
        .gap_1()
        .px_2()
        .py(px(5.0))
        .rounded(|| theme().radius)
        .bg(|| theme().card)
        .border_1()
        .border_color(|| theme().border)
        .focus_visible(|style| {
            style
                .bg(|| theme().sidebar_accent)
                .ring(px(2.0))
                .ring_color(|| theme().ring)
        });
    if let Some(markup) = canonical_icon_source(IconSemantic::ChevronLeft.canonical_name())
        .and_then(|bytes| from_utf8(bytes).ok())
    {
        back = back.child(
            svg(ImageSrc::svg_markup(markup))
                .w(px(15.0))
                .h(px(15.0))
                .text_color(|| theme().foreground),
        );
    }
    back.child(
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
