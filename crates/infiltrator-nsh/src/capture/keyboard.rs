//! Keyboard input injected through the surface's own controllers for capture.

use nsh_platform_linux::gtk4::{self, gdk, prelude::*};

/// Scrolls the page with the same Page Down key path the surface handles for
/// a user. Offscreen cards are culled from the widget tree, so a plan that
/// targets a card below the fold must first scroll it into view.
pub(super) fn page_down(window: &gtk4::Window) {
    use gtk4::gio::prelude::ListModelExt;
    let controllers = window.observe_controllers();
    for index in 0..controllers.n_items() {
        let Some(controller) = controllers
            .item(index)
            .and_downcast::<gtk4::EventControllerKey>()
        else {
            continue;
        };
        let _ = controller.emit_by_name::<bool>(
            "key-pressed",
            &[&gdk::Key::Page_Down, &0u32, &gdk::ModifierType::empty()],
        );
    }
}
