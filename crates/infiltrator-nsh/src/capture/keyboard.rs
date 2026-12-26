//! Keyboard input injected through the surface's own controllers for capture.

use super::geometry::Bounds;
use super::gtk::{find_widget, ready_widget_id};
use super::scenario::Outcome;
use crate::route::Route;
use nsh_platform_linux::gtk4::{self, gdk, prelude::*};

fn page_key(window: &gtk4::Window, key: gdk::Key) {
    use gtk4::gio::prelude::ListModelExt;
    let controllers = window.observe_controllers();
    for index in 0..controllers.n_items() {
        let Some(controller) = controllers
            .item(index)
            .and_downcast::<gtk4::EventControllerKey>()
        else {
            continue;
        };
        let _ = controller
            .emit_by_name::<bool>("key-pressed", &[&key, &0u32, &gdk::ModifierType::empty()]);
    }
}

/// The scroll container mounted for a route, where the route has one.
/// The Rules page names each tab's pane differently (the List tab scrolls
/// `rules-viewport`, the Tracer tab its own `rules-tracer-viewport`, the
/// Providers tab its own), so the driver searches for the first one that
/// is actually mounted; other routes have one viewport each.
fn scroll_container(content: &gtk4::Widget, route: Route) -> Option<gtk4::Widget> {
    if route == Route::Rules {
        return [
            "rules-viewport",
            "rules-providers-viewport",
            "rules-tracer-viewport",
        ]
        .iter()
        .find_map(|id| find_widget(content, id));
    }
    find_widget(content, ready_widget_id(route))
}

/// Scrolls the page one directional step with the surface's own Page
/// Down / Page Up key path. The surface routes a scroll key to the
/// innermost scroll view around the *focused* widget, and only while the
/// focus is not a text field, which keeps its keys; with no focus it
/// falls back to the view under the pointer, and the capture pointer
/// never moves. Focus the scroll container view itself (NSH views are
/// unfocusable until focused), send the key, then clear focus again so
/// the settled frame shows no capture-only focus ring. Returns false
/// once the scroll budget is spent.
fn scroll_page(
    window: &gtk4::Window,
    route: Route,
    key: gdk::Key,
    scroll_attempts: &mut u32,
    max_scroll_steps: u32,
) -> bool {
    if *scroll_attempts >= max_scroll_steps {
        return false;
    }
    *scroll_attempts += 1;
    let grabbed = window.child().is_some_and(|content| {
        scroll_container(&content, route).is_some_and(|container| {
            container.set_focusable(true);
            let grabbed = container.grab_focus();
            if !grabbed {
                container.set_focusable(false);
            }
            grabbed
        })
    });
    if grabbed {
        page_key(window, key);
        RootExt::set_focus(window, Option::<&gtk4::Widget>::None);
    } else {
        // With no reachable scroll container the text field that was last
        // typed into would swallow the key: clear focus so the surface
        // falls back to the scroll view under the pointer.
        RootExt::set_focus(window, Option::<&gtk4::Widget>::None);
        page_key(window, key);
    }
    true
}

/// Scrolls the page toward a below-fold control with the surface's own
/// Page Down key path, routed by focusing the route's scroll container.
/// Returns false once the scroll budget is spent.
pub(super) fn scroll_toward(
    window: &gtk4::Window,
    route: Route,
    scroll_attempts: &mut u32,
    max_scroll_steps: u32,
) -> bool {
    scroll_page(
        window,
        route,
        gdk::Key::Page_Down,
        scroll_attempts,
        max_scroll_steps,
    )
}

/// Scrolls the page back up with Page Up, for a `Visible` anchor that
/// appeared above the viewport. Same focus routing as `scroll_toward`.
pub(super) fn scroll_back(
    window: &gtk4::Window,
    route: Route,
    scroll_attempts: &mut u32,
    max_scroll_steps: u32,
) -> bool {
    scroll_page(
        window,
        route,
        gdk::Key::Page_Up,
        scroll_attempts,
        max_scroll_steps,
    )
}

/// Scrolls toward a `Visible` anchor that exists but lies wholly outside
/// the viewport, so the driver reveals it before judging the frame. A
/// `Changed` anchor is never scrolled toward: the scroll itself would
/// change its pixels. Returns false when no scroll was needed or the
/// budget is spent.
#[allow(clippy::too_many_arguments)]
pub(super) fn reveal_offscreen(
    window: &gtk4::Window,
    route: Route,
    outcome: Outcome,
    raw_bounds: &Option<Bounds>,
    no_visible_region: bool,
    height: f32,
    scrolls: &mut u32,
    max_scroll_steps: u32,
) -> bool {
    if !matches!(outcome, Outcome::Visible { .. }) || !no_visible_region {
        return false;
    }
    let Some(rect) = raw_bounds else {
        return false;
    };
    if rect.y + rect.height <= 1.0 {
        scroll_back(window, route, scrolls, max_scroll_steps)
    } else if rect.y >= height - 1.0 {
        scroll_toward(window, route, scrolls, max_scroll_steps)
    } else {
        false
    }
}
