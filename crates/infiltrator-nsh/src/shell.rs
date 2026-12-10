//! The app shell: the sidebar beside the navigation stack. The sidebar
//! owns no page logic; the stack owns no destination list.

use nsh_base::nav_stack;
use nsh_core::prelude::*;

use crate::components::sidebar::sidebar;
use crate::pages::overview::overview;
use crate::{nav, pages, route::Route};

pub(crate) fn shell() -> impl IntoElement {
    view()
        .flex_row()
        .flex_1()
        .child(sidebar())
        .child(nav_stack().flex_1().child(overview()).child(each(
            nav::open_routes,
            |route: &Route| *route,
            |route, depth| {
                pages::page(route.get_untracked())
                    // Back on iOS and Android is the system's: it pops the page
                    // natively, and the route (with what is above it) follows.
                    .on_dismiss(move || nav::truncate(depth.get_untracked()))
            },
        )))
}
