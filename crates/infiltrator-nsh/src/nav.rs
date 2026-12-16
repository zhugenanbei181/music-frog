//! Local presentation history over the permanently mounted Overview.
//! Frame identity, not a route's position, fences a native dismiss.

use crate::route::Route;
use nsh_core::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Screen {
    pub(crate) id: u64,
    pub(crate) route: Route,
}

#[derive(Clone, Copy)]
struct Entry {
    screen: Screen,
    origin: Option<ElementRef>,
}

#[derive(Clone, Default)]
struct Routes {
    frames: Vec<Entry>,
    next_id: u64,
}

impl Routes {
    fn current(&self) -> Route {
        self.frames
            .last()
            .map_or(Route::Overview, |entry| entry.screen.route)
    }

    fn parent(&self) -> Option<Route> {
        match self.frames.as_slice() {
            [] => None,
            [_] => Some(Route::Overview),
            [.., parent, _] => Some(parent.screen.route),
        }
    }

    fn append(&mut self, route: Route, origin: Option<ElementRef>) {
        self.next_id = self
            .next_id
            .checked_add(1)
            .expect("route identity exhausted");
        self.frames.push(Entry {
            screen: Screen {
                id: self.next_id,
                route,
            },
            origin,
        });
    }

    /// Returns whether a route changed and, on return to an ancestor, the
    /// control on that ancestor that opened the discarded branch.
    fn open(&mut self, route: Route, origin: Option<ElementRef>) -> (bool, Option<ElementRef>) {
        if self.current() == route {
            return (false, None);
        }
        let depth = if route == Route::Overview {
            Some(0)
        } else {
            self.frames
                .iter()
                .position(|entry| entry.screen.route == route)
                .map(|index| index + 1)
        };
        if let Some(depth) = depth {
            let origin = self.frames[depth].origin;
            self.frames.truncate(depth);
            return (true, origin);
        }
        self.append(route, origin);
        (true, None)
    }

    fn select_root(&mut self, route: Route, origin: ElementRef) {
        if route == Route::Overview {
            self.frames.clear();
        } else if self
            .frames
            .first()
            .is_some_and(|entry| entry.screen.route == route)
        {
            // Going to a destination's own root doesn't destroy its draft or
            // scroll view just because a child page was open above it.
            self.frames.truncate(1);
        } else {
            self.frames.clear();
            self.append(route, Some(origin));
        }
    }

    fn dismiss(&mut self, expected: Option<u64>) -> Option<Entry> {
        let frame = self.frames.last()?;
        if expected.is_some_and(|id| id != frame.screen.id) {
            return None;
        }
        self.frames.pop()
    }
}

fn routes() -> Signal<Routes> {
    global::<Routes>()
}

pub(crate) fn screens() -> Vec<Screen> {
    routes().with(|routes| routes.frames.iter().map(|entry| entry.screen).collect())
}

pub(crate) fn current() -> Route {
    routes().with(Routes::current)
}

pub(crate) fn back_destination() -> Option<Route> {
    routes().with(Routes::parent)
}

pub(crate) fn open_routes() -> Vec<Route> {
    routes().with(|routes| {
        routes
            .frames
            .iter()
            .map(|entry| entry.screen.route)
            .collect()
    })
}

pub(crate) fn push(route: Route) {
    open(route, None);
}

pub(crate) fn push_from(route: Route, origin: ElementRef) -> bool {
    open(route, Some(origin))
}

fn open(route: Route, origin: Option<ElementRef>) -> bool {
    let mut outcome = (false, None);
    routes().update(|routes| outcome = routes.open(route, origin));
    if let Some(origin) = outcome.1 {
        origin.focus();
    }
    outcome.0
}

pub(crate) fn select_root(route: Route, origin: ElementRef) {
    routes().update(|routes| routes.select_root(route, origin));
}

pub(crate) fn go_back(fallback: ElementRef) {
    dismiss(None, fallback);
}

pub(crate) fn dismiss_native(screen_id: u64, fallback: ElementRef) {
    dismiss(Some(screen_id), fallback);
}

fn dismiss(expected: Option<u64>, fallback: ElementRef) {
    let mut dismissed = None;
    routes().update(|routes| dismissed = routes.dismiss(expected));
    if let Some(entry) = dismissed {
        // An opener in replaced chrome doesn't survive a resize. Put the
        // keyboard into the current page instead of an off-screen button.
        entry
            .origin
            .filter(|origin| origin.node().is_some())
            .unwrap_or(fallback)
            .focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returning_to_an_ancestor_reuses_the_mounted_page() {
        let mut routes = Routes::default();
        assert!(!routes.open(Route::Overview, None).0);
        for route in [Route::Settings, Route::About, Route::Disclaimer] {
            assert!(routes.open(route, None).0);
        }
        let about = routes.frames[1].screen;
        assert!(routes.open(Route::About, None).0);
        assert_eq!(routes.frames.len(), 2);
        assert_eq!(routes.frames[1].screen, about);
        assert_eq!(routes.parent(), Some(Route::Settings));
    }

    #[test]
    fn a_retired_native_dismiss_does_not_pop_the_new_activation_of_the_same_route() {
        let mut routes = Routes::default();
        routes.open(Route::Settings, None);
        routes.open(Route::Dns, None);
        let first = routes.frames.last().unwrap().screen.id;
        assert!(routes.dismiss(Some(first)).is_some());
        routes.open(Route::Dns, None);
        assert!(routes.dismiss(Some(first)).is_none());
        assert_eq!(routes.current(), Route::Dns);
        let current = routes.frames.last().unwrap().screen.id;
        assert!(routes.dismiss(Some(current)).is_some());
        assert_eq!(routes.current(), Route::Settings);
    }
}
