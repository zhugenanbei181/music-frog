//! Native Shell (NSH) surface for MusicFrog Infiltrator.
//!
//! This crate is the cross-platform Shell surface: a pure-Rust NSH app (no
//! JavaScript VM is linked) that presents the same contract read model as
//! Slint and emits the same typed intents. The surface owns
//! no business fact: it renders what the host publishes through
//! [`store::NshHostState`] and submits what the user presses through
//! [`store::NshHost::submit`].

mod components;
mod nav;
mod pages;
pub mod route;
mod scrollbars;
pub mod shell;
pub mod store;

use infiltrator_contract::surface::SurfaceKind;
use nsh_base::theme;
use nsh_core::{
    desktop::{TitleBarControls, TitleBarOptions, TitleBarStyle, WindowAttributes},
    element::desktop::window,
    prelude::*,
};
use pages::sync::review::authority::observe_review_origin;

#[cfg(all(
    target_os = "linux",
    feature = "desktop-backend",
    feature = "capture-tools"
))]
use nsh_core::desktop::WindowFrameStyle;

/// The host and the view must agree on the owner-authored snapshot identity.
#[cfg(target_os = "android")]
pub const SURFACE: SurfaceKind = SurfaceKind::NshAndroid;
#[cfg(not(target_os = "android"))]
pub const SURFACE: SurfaceKind = SurfaceKind::NshDesktop;

/// The app's UI set (`nsh.json` `"rust"`).
#[native_module("infiltrator/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

#[cfg(all(
    target_os = "linux",
    feature = "desktop-backend",
    feature = "capture-tools"
))]
pub mod capture;

#[cfg(feature = "capture-tools")]
use std::sync::Mutex;

#[cfg(feature = "capture-tools")]
static INITIAL_ROUTE: Mutex<Option<route::Route>> = Mutex::new(None);

/// Queue a route to open immediately after the root mounts. Used exclusively
/// by the `capture-tools` headless screenshot harness.
#[cfg(feature = "capture-tools")]
pub fn queue_initial_route(route: route::Route) {
    if let Ok(mut slot) = INITIAL_ROUTE.lock() {
        *slot = Some(route);
    }
}

#[cfg(feature = "capture-tools")]
fn install_queued_route() {
    let queued = INITIAL_ROUTE.lock().ok().and_then(|mut slot| slot.take());
    if let Some(route) = queued
        && route != route::Route::Overview
    {
        nav::push(route);
    }
}

/// The app's root: the whole surface, on the theme's background. On the
/// desktops it renders in the window it declares; off them the root's view
/// is the app's screen, as a phone's window is the app.
#[component]
pub fn App() -> impl IntoElement {
    // A host queued from the main thread is installed here, on the engine
    // thread where the signal lives, and its first snapshot is in flight
    // before the first frame settles.
    effect(store::install_queued_host);
    #[cfg(feature = "capture-tools")]
    effect(install_queued_route);
    effect(scrollbars::install);
    observe_review_origin();
    let content = || {
        view()
            .flex_1()
            .bg(move || theme().background)
            .child(shell::shell())
    };
    // One declaration everywhere: off the desktops `window()` shows its
    // content in the app's one surface.
    let win = window().id("main").content(content);
    if cfg!(any(target_os = "android", target_os = "ios")) {
        win
    } else {
        let mut bar = TitleBarOptions::default();
        bar.style = TitleBarStyle::Hidden;
        bar.height = Some(px(42.0));
        bar.controls = TitleBarControls::System;
        let mut attrs = WindowAttributes::default();
        attrs.title_bar = Some(bar);
        #[cfg(all(
            target_os = "linux",
            feature = "desktop-backend",
            feature = "capture-tools"
        ))]
        if capture::active() {
            attrs.frame = Some(WindowFrameStyle::None);
            attrs.shadow = Some(false);
            // A resizable GTK window paints client-side resize edges, and
            // those edges are pixels the compositor screenshot carries but the
            // product's own render does not. The space-utilization judge
            // measures the compositor frame, so an edge would be charged to
            // the navigation column as if the shell had painted chrome
            // there. A capture window is never dragged by the user, so it
            // does not need the resize grips.
            attrs.resizable = Some(false);
        }
        win.attributes(attrs)
    }
}
