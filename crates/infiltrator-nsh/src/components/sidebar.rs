//! NSH paints the shared registry; no second route table or icon pack.
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::responsive_viewport::SidebarForm;
use infiltrator_contract::shell_navigation::{
    NavigationGroup, NavigationItem, NavigationSurface, NavigationTarget, desktop_items,
};
use infiltrator_contract::shell_sidebar_preference::SidebarExpansionIntent;
use infiltrator_shared::effect_assets::canonical_icon_source;
use nsh_base::{button, theme};
use nsh_core::{element::ImageSrc, prelude::*};

use crate::components::{ui, ui_widgets};
use crate::{nav, route::Route, store};
use std::str::from_utf8;

pub(crate) fn sidebar(form: SidebarForm, toggle_available: bool) -> impl IntoElement {
    let Some(width) = form.width_px() else {
        return view();
    };
    let mut column = view().flex_col().gap_1().p_2();
    let mut last_group = None;
    for item in desktop_items(crate::SURFACE) {
        if form.shows_labels() && last_group != Some(item.group) {
            if last_group.is_some() {
                column = column.child(view().h(px(8.0)));
            }
            last_group = Some(item.group);
            let key = item.group.title_key();
            column = column.child(
                text(move || store::tr(key))
                    .text_size(ui::role_size(TextRole::Micro))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(|| theme().muted_foreground)
                    .px_3()
                    .py_1(),
            );
        }
        column = column.child(nav_row(item, form, Action::Destination));
    }
    let column = if toggle_available {
        // FlClash places one collapse affordance above the destination
        // list. It is the shell's own chrome, so it names its band for the
        // space receipt instead of being counted as a destination row, and
        // it sits above the first group heading so it reads as chrome
        // rather than as another destination.
        let collapsed = form == SidebarForm::Rail;
        // The shell's own toggle names the navigation column it moves,
        // not a bare "Collapse": a content disclosure on the same screen
        // (a proxy group, a rule section) has its own collapse word, and
        // two different actions must not share one accessible name.
        view()
            .flex_col()
            .gap_1()
            .child(
                button()
                    .test_id("shell-sidebar-toggle")
                    .on_press(toggle_sidebar)
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(|| theme().radius)
                    .accessibility_label(move || {
                        Some(
                            store::tr(if collapsed {
                                "nav_sidebar_show"
                            } else {
                                "nav_sidebar_hide"
                            })
                            .into(),
                        )
                    })
                    .child(ui_widgets::icon_svg(
                        if collapsed {
                            IconSemantic::ChevronRight
                        } else {
                            IconSemantic::ChevronLeft
                        },
                        14.0,
                        || theme().muted_foreground,
                    ))
                    .child(
                        when(
                            move || form != SidebarForm::Rail,
                            move || {
                                text(|| store::tr("nav_sidebar_hide"))
                                    .text_size(ui::role_size(TextRole::Micro))
                                    .text_color(|| theme().muted_foreground)
                            },
                        )
                        .otherwise(view),
                    ),
            )
            .child(ui_widgets::hairline())
            .child(column)
    } else {
        column
    };
    view()
        .test_id("shell-sidebar-column")
        .w(px(f32::from(width)))
        .border_r_1()
        .border_r_color(|| theme().sidebar_border)
        .bg(|| theme().sidebar)
        .child(scroll().flex_1().child(column))
}

/// Flip the owner's sidebar-expansion preference through its typed intent.
///
/// The sidebar paints what the owner published; it never keeps a local
/// expanded/collapsed copy of its own.
fn toggle_sidebar() {
    let command = store::dispatch(CommandIntent::ApplySidebarExpansion {
        intent: SidebarExpansionIntent::Toggle,
    });
    spawn(async move {
        if let Err(error) = command.await {
            log::warn!("nsh sidebar: toggle dispatch failed: {error}");
        }
    });
}

pub(crate) fn dock() -> impl IntoElement {
    let mut row = view()
        .test_id("shell-dock-band")
        .flex_row()
        .p_1()
        .gap_1()
        .border_t_1()
        .border_t_color(|| theme().border)
        .bg(|| theme().sidebar);
    for &item in NavigationItem::items(NavigationSurface::Dock) {
        row = row.child(nav_row(item, SidebarForm::BottomNav, Action::Destination));
    }
    row
}

/// Expose every non-dock destination on the landing screen of a
/// compact device. A native back gesture must return to the overview.
pub(crate) fn shortcuts() -> impl IntoElement {
    let mut links = view().flex_row().flex_wrap().gap_2();
    for item in desktop_items(crate::SURFACE) {
        if !NavigationItem::items(NavigationSurface::Dock)
            .iter()
            .any(|dock| dock.target == item.target)
        {
            links = links.child(nav_row(item, SidebarForm::Standard, Action::Shortcut));
        }
    }
    links
}

/// Additional destinations of the compact workspace. The shared dock
/// stays four items; this list is the observation group from the registry.
pub(crate) fn observation_links(trigger: ElementRef, expanded: Signal<bool>) -> impl IntoElement {
    let mut links = view().flex_row().flex_wrap().gap_2().px_3().pb_2();
    for item in desktop_items(crate::SURFACE)
        .into_iter()
        .filter(|item| item.group == NavigationGroup::Observation)
    {
        links = links.child(nav_row(
            item,
            SidebarForm::Standard,
            Action::CompactObservation { trigger, expanded },
        ));
    }
    links
}

#[derive(Clone, Copy)]
enum Action {
    Destination,
    Shortcut,
    CompactObservation {
        trigger: ElementRef,
        expanded: Signal<bool>,
    },
}

fn nav_row(item: NavigationItem, form: SidebarForm, action: Action) -> impl IntoElement {
    let route = route_for(item.target);
    let key = item.target.label_key();
    let selected = computed(move || nav::current().navigation_target() == item.target);
    let origin = element_ref();
    let id = match action {
        Action::Destination if form == SidebarForm::BottomNav => "shell-dock",
        Action::Destination => "shell-side",
        Action::Shortcut => "shell-shortcut",
        Action::CompactObservation { .. } => "shell-observation",
    };
    let ink = move || {
        if selected.get() {
            theme().primary
        } else {
            theme().sidebar_foreground
        }
    };
    let label_ink = move || {
        if selected.get() {
            theme().sidebar_foreground
        } else {
            theme().muted_foreground
        }
    };
    let mut row = button()
        .test_id(&format!("{id}-{}", item.id()))
        .element_ref(&origin)
        .accessibility_label(move || Some(store::tr(key).into()))
        .selected(move || selected.get())
        .on_press(move || match action {
            Action::Destination => nav::select_root(route, origin),
            Action::Shortcut => {
                nav::push_from(route, origin);
            }
            Action::CompactObservation { trigger, expanded } => {
                if !nav::push_from(route, trigger) {
                    trigger.focus();
                }
                expanded.set(false);
            }
        })
        .items_center()
        .gap_1()
        .py_2()
        .rounded(|| theme().radius)
        .bg(move || {
            if selected.get() {
                ui::active_nav_bg()
            } else if !matches!(action, Action::Destination) {
                theme().card
            } else {
                theme().sidebar
            }
        });
    if form == SidebarForm::BottomNav {
        row = row
            .flex_col()
            .flex_1()
            .min_h(move || ui::scaled_pt(48.0))
            .py(px(4.0));
    } else if form.shows_labels() {
        row = row.flex_row().gap_2().child(
            view()
                .absolute()
                .left(px(0.0))
                .top(px(6.0))
                .w(px(3.0))
                .h(px(16.0))
                .rounded(px(999.0))
                .bg(move || {
                    if selected.get() {
                        ui::accent_indicator()
                    } else {
                        Rgba {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 0.0,
                        }
                        .into()
                    }
                }),
        );
    } else {
        row = row.justify_center();
    }
    let icon = canonical_icon_source(item.icon.canonical_name()).and_then(|v| from_utf8(v).ok());
    if let Some(markup) = icon {
        row = row.child(
            svg(ImageSrc::svg_markup(markup))
                .w(px(18.0))
                .h(px(18.0))
                .text_color(ink),
        );
    }
    if form != SidebarForm::Rail || icon.is_none() {
        row = row.child(
            text(move || store::tr(key))
                .font_weight(FontWeight::MEDIUM)
                .text_color(label_ink),
        );
    }
    row
}

fn route_for(target: NavigationTarget) -> Route {
    match target {
        NavigationTarget::Shared(page) => Route::from_shell_page(page),
        NavigationTarget::SurfaceLocal(_) => Route::Traffic,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_rail_icons_and_folded_destinations_resolve() {
        for item in desktop_items(crate::SURFACE) {
            assert!(
                canonical_icon_source(item.icon.canonical_name()).is_some(),
                "{:?}",
                item.icon
            );
            assert_eq!(route_for(item.target).navigation_target(), item.target);
        }
        for route in Route::ALL {
            let _ = route.navigation_target();
        }
    }
}
