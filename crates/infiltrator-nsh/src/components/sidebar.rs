//! The desktop sidebar: the navigation rows this surface mounts.
//!
//! The row set is the shared registry's answer for this surface
//! (`desktop_items(SurfaceKind::NshDesktop)`); this module renders it and
//! turns a press into a route. It owns no destination list of its own.

use infiltrator_contract::shell_navigation::{NavigationItem, NavigationTarget, desktop_items};
use infiltrator_contract::surface::SurfaceKind;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

use crate::nav;
use crate::route::Route;
use crate::store;

/// The sidebar column: every destination the contract hands this surface,
/// in registry order, grouped by the registry's own groups.
pub(crate) fn sidebar() -> impl IntoElement {
    let mut column = view()
        .flex_col()
        .gap_1()
        .p_3()
        .border_r_1()
        .border_r_color(move || theme().border)
        .bg(move || theme().sidebar);
    let mut last_group = None;
    for item in desktop_items(SurfaceKind::NshDesktop) {
        if last_group != Some(item.group) {
            last_group = Some(item.group);
            let heading_key = item.group.title_key();
            column = column.child(
                text(move || store::tr(heading_key))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || theme().muted_foreground)
                    .px_2()
                    .py_1(),
            );
        }
        column = column.child(nav_row(item));
    }
    column
}

/// One sidebar row. The label is the contract's copy key resolved through
/// the shared localizer; the selected state is the contract's destination
/// answer for the route on top of the stack.
fn nav_row(item: NavigationItem) -> impl IntoElement {
    let route = route_for(item.target);
    let label_key = item.target.label_key();
    let selected = computed(move || {
        let current = nav::open_routes().last().copied().unwrap_or_default();
        current.navigation_target() == item.target
    });
    button()
        .selected(move || selected.get())
        .on_press(move || nav::replace_with(route))
        .px_3()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(text(move || store::tr(label_key)).text_color(move || theme().sidebar_foreground))
}

/// The route a registry destination mounts on this surface. A shared page
/// maps through `ShellPage`; the traffic row is the one surface-local
/// destination this surface owns.
fn route_for(target: NavigationTarget) -> Route {
    match target {
        NavigationTarget::Shared(page) => Route::from_shell_page(page),
        NavigationTarget::SurfaceLocal(_) => Route::Traffic,
    }
}
