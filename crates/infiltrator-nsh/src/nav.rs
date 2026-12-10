//! The navigation stack's state: pages open over the Overview, bottom to
//! top. Putting a route in pushes its page, taking it out pops it. This is
//! presentation state only; which row is active is the contract's answer.

use crate::route::Route;
use nsh_core::prelude::*;

#[derive(Clone, Default)]
struct Routes(Vec<Route>);

fn routes() -> Signal<Routes> {
    global::<Routes>()
}

/// The routes over the Overview (tracked where it is read).
pub(crate) fn open_routes() -> Vec<Route> {
    routes().with(|routes| routes.0.clone())
}

/// Leaves `depth` pages over the Overview: the user went back natively.
pub(crate) fn truncate(depth: usize) {
    routes().update(|routes| routes.0.truncate(depth));
}

/// Opens `route` over the current stack; opening the route already on
/// top opens nothing more. In-page links (Tools entries, About
/// buttons) push so the native back action returns here.
pub(crate) fn push(route: Route) {
    routes().update(|routes| {
        if routes.0.last() != Some(&route) {
            routes.0.push(route);
        }
    });
}

/// Replaces the whole stack: sidebar navigation swaps the destination,
/// it does not stack every visit.
pub(crate) fn replace_with(route: Route) {
    routes().update(|routes| {
        routes.0 = if route == Route::Overview {
            Vec::new()
        } else {
            vec![route]
        };
    });
}
