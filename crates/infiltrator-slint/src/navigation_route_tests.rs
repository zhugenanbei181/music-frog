//! test-intent: behavior

use super::page_for_target;
use crate::surface::harness::SurfaceHarness;
use crate::{
    AppWindow, LumenTheme, NavigationForm, ProfileCard, lumen_projection, mobile_dock_driver,
    slint_model,
};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::shell_navigation::{
    NavigationItem, NavigationSurface, desktop_items, destination_for_route,
};
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use lurker_core_contract::error::Failure;
use slint::platform::{Key, PointerEventButton, WindowEvent, update_timers_and_animations};
use slint::{ComponentHandle, LogicalPosition, Model, PhysicalSize, Window};

#[test]
fn every_published_destination_has_one_matching_slint_route() {
    let sidebar = desktop_items(SurfaceKind::SlintDesktop);
    let dock = NavigationItem::items(NavigationSurface::Dock);
    for item in sidebar.iter().chain(dock) {
        let page = page_for_target(item.target).unwrap();
        assert_eq!(destination_for_route(page), Some(item.target), "{page}");
        assert_ne!(
            item.id(),
            page,
            "an activation must not pass the lowercase id"
        );
    }
}

#[test]
fn slint_navigation_mounts_profiles_and_settings_by_pointer_and_keyboard() {
    // Standard and icon-rail desktop windows, then an actual bottom-nav form.
    for (width, form) in [
        (1180, NavigationForm::Standard),
        (720, NavigationForm::Rail),
        (390, NavigationForm::BottomNav),
    ] {
        let surface = SurfaceHarness::new(None).unwrap();
        let app = surface.window();
        let window = app.window();
        app.show().unwrap();
        window.dispatch_event(WindowEvent::WindowActiveChanged(true));
        window.set_size(PhysicalSize::new(width, 740));
        // A real backend settles changed-width handlers before its next repaint.
        update_timers_and_animations();
        lumen_projection::project_initial(app, "en-US", None, SurfaceKind::SlintDesktop);
        mobile_dock_driver::install(app);
        let mut owner = SurfaceSnapshot::unavailable(
            SurfaceKind::SlintDesktop,
            HostKind::Desktop,
            Failure::unsupported("fixture does not start a Core"),
        );
        owner.language_settings.preference = Some(LanguagePreference::English);
        surface.publish_snapshot(owner.clone());
        assert_eq!(app.get_active_destination(), "overview");
        app.set_profiles(slint_model(vec![
            profile("fixture-juniper", "Juniper"),
            profile("fixture-redwood", "Redwood"),
        ]));

        // Observe the laid-out chrome before dispatching input to the real UI.
        window.take_snapshot().unwrap();
        assert_eq!(app.get_navigation_form(), form, "viewport {width}");
        click(window, profiles_target(app, form));
        assert_eq!(app.get_page(), "Config", "viewport {width}");
        assert_eq!(app.get_active_destination(), "profiles", "viewport {width}");

        // Changing the card model changes pixels *inside the scrolling body*;
        // a correct title over an empty body cannot satisfy this assertion.
        let populated = body_pixels(app);
        app.set_profiles(slint_model(Vec::new()));
        assert!(
            populated
                .iter()
                .zip(body_pixels(app))
                .filter(|(a, b)| **a != *b)
                .count()
                > 250,
            "profile data did not reach the painted body at viewport {width}"
        );

        // Poll the same owner readback after the click, and repaint so a
        // replaced repeater would discard the focused Profiles row now.
        let sidebar = app.get_navigation_items();
        let dock = app.get_dock_items();
        surface.publish_snapshot(owner);
        window.take_snapshot().unwrap();

        // The next genuine Tab stop is still Settings; Return activates it
        // without a pointer move, even after the owner has refreshed.
        key(window, Key::Tab);
        key(window, Key::Return);
        assert_eq!(
            app.get_page(),
            "Settings",
            "viewport {width} after owner readback"
        );
        assert!(
            app.get_navigation_items() == sidebar && app.get_dock_items() == dock,
            "equivalent readback replaced the mounted navigation at viewport {width}"
        );
        assert_eq!(app.get_active_destination(), "settings", "viewport {width}");
        let pixels = body_pixels(app);
        assert!(
            pixels.iter().filter(|pixel| **pixel != pixels[0]).count() > 250,
            "Settings did not paint its real controls at viewport {width}"
        );
    }
}

/// Read each visible form's geometry and the destination position from its
/// projected rows. A rail with no toggle must not use another form's receipt.
fn profiles_target(app: &AppWindow, form: NavigationForm) -> LogicalPosition {
    let theme = app.global::<LumenTheme>();
    if form == NavigationForm::BottomNav {
        let items = app.get_dock_items();
        let index = items
            .iter()
            .position(|row| row.destination == "profiles")
            .unwrap();
        let width = app.get_viewport_width();
        let dock_width =
            (width - 2. * theme.get_page_padding()).min(theme.get_bottom_bar_max_width());
        let padding = theme.get_bottom_bar_padding();
        let tab = (dock_width - 2. * padding) / items.row_count() as f32;
        let x = (width - dock_width) / 2. + padding + tab * (index as f32 + 0.5);
        let y = app.window().size().height as f32
            - theme.get_bottom_bar_inset()
            - theme.get_bottom_bar_height() / 2.;
        LogicalPosition::new(x, y)
    } else {
        let items = app.get_navigation_items();
        let index = items.iter().position(|row| row.id == "profiles").unwrap();
        let row = theme.get_rail_row_height();
        let start = if theme.get_sidebar_toggle_available() {
            app.get_receipt_chrome().sidebar_toggle
        } else {
            theme.get_rail_vertical_inset()
        };
        LogicalPosition::new(
            theme.get_rail_width() / 2.,
            start + index as f32 * (row + theme.get_rail_item_gap()) + row / 2.,
        )
    }
}

fn profile(id: &str, name: &str) -> ProfileCard {
    ProfileCard {
        id: id.into(),
        name: name.into(),
        ..ProfileCard::default()
    }
}

fn click(window: &Window, position: LogicalPosition) {
    let button = PointerEventButton::Left;
    window.dispatch_event(WindowEvent::PointerPressed { position, button });
    window.dispatch_event(WindowEvent::PointerReleased { position, button });
    update_timers_and_animations();
}

fn key(window: &Window, key: Key) {
    window.dispatch_event(WindowEvent::KeyPressed { text: key.into() });
    window.dispatch_event(WindowEvent::KeyReleased { text: key.into() });
    update_timers_and_animations();
}

fn body_pixels(app: &AppWindow) -> Vec<u32> {
    let frame = app.window().take_snapshot().unwrap();
    let body = app.get_capture_page_clip();
    let x0 = body.left as usize + 8;
    let x1 = ((body.left + body.width) as usize).min(frame.width() as usize);
    let y0 = body.top as usize + 80;
    let y1 = ((body.top + body.height) as usize)
        .min(frame.height() as usize)
        .min(y0 + 230);
    assert!(x0 < x1 && y0 < y1, "the page had no readable body viewport");
    let pixels = frame.as_slice();
    let stride = frame.width() as usize;
    (y0..y1)
        .flat_map(|y| &pixels[y * stride + x0..y * stride + x1])
        .map(|pixel| u32::from_ne_bytes([pixel.r, pixel.g, pixel.b, pixel.a]))
        .collect()
}
