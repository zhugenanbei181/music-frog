//! The band placement the pages read is published by the shared owner.
//!
//! A page, a resize or a zoom change asks the host to re-project the filter
//! band, so the value the tree reads always comes from
//! `infiltrator_presentation::page_chrome` rather than a rule a page kept.

use crate::{AppWindow, navigation_route, page_chrome_driver};
use slint::ComponentHandle;

pub(super) fn register(window: &AppWindow) {
    let weak = window.as_weak();
    window.on_page_chrome_band_changed(move || {
        if let Some(window) = weak.upgrade() {
            navigation_route::project_active(&window);
            page_chrome_driver::project(&window);
        }
    });
}
