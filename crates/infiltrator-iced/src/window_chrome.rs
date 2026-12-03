//! Iced host application of the shared window-chrome contract (DUAL-15-13).
//!
//! The desktop shell runs frameless: the OS title bar is replaced by the
//! mounted [`crate::view::chrome`] strip, whose press/double-click route to
//! the real winit drag path (`iced::window::drag`) and to the minimize /
//! maximize / close ops. The shape (strip height, double-click rule, shadow
//! availability) is owned by `infiltrator_contract::window_chrome`; this
//! module is the honest host report behind it.

use crate::types::message::bus::Message;
use iced::window;
use infiltrator_contract::window_chrome::{
    DesktopPlatformKind, NativeShadow, WindowChrome, WindowChromeSupport,
};

/// Both launchers permit the standard 720×480 compact acceptance viewport.
pub const MIN_WINDOW_SIZE: (f32, f32) = (360.0, 320.0);

/// The product's main window size. Every window the host presents — the
/// first one and the one a hidden host brings back — uses it.
pub const MAIN_WINDOW_SIZE: (f32, f32) = (1180.0, 780.0);

/// The host window op a chrome message asks for.
///
/// The mapping lives here (not inside the update chain) so a test can prove
/// every chrome message routes to one real op, and so the strip's intent is
/// readable without an iced runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChromeRequest {
    Drag,
    ToggleMaximize,
    Minimize,
    Close,
}

impl ChromeRequest {
    /// The request carried by a chrome message (`None` for other messages).
    pub const fn from_message(message: &Message) -> Option<Self> {
        match message {
            Message::WindowChromeDragRequested => Some(Self::Drag),
            Message::WindowChromeToggleMaximize => Some(Self::ToggleMaximize),
            Message::WindowChromeMinimize => Some(Self::Minimize),
            Message::WindowChromeClose => Some(Self::Close),
            _ => None,
        }
    }

    /// The real iced task for this request on a resolved window.
    pub fn task(self, id: window::Id) -> iced::Task<Message> {
        match self {
            Self::Drag => window::drag(id),
            Self::ToggleMaximize => window::toggle_maximize(id),
            Self::Minimize => window::minimize(id, true),
            // Closing goes through the orderly exit path in the update chain.
            Self::Close => iced::Task::none(),
        }
    }
}

/// The chrome shape this host runs: the modern frameless desktop shell for
/// the compiled desktop branch.
pub const fn chrome() -> WindowChrome {
    WindowChrome::frameless(DesktopPlatformKind::host())
}

/// What this host can actually do with the shared chrome shape.
///
/// `native_shadow` stays `Absent`: iced exposes no shadow knob, so the
/// frameless window does not get one requested on its behalf — the platform
/// decides, and the contract records that honestly.
pub fn support() -> WindowChromeSupport {
    WindowChromeSupport::Hosted {
        drag: true,
        minimize: true,
        maximize: true,
        native_shadow: NativeShadow::Absent,
    }
}

/// The iced window settings for the shared chrome shape. `decorations` comes
/// from the contract, so the OS title bar and the mounted strip can never
/// both appear (or both vanish).
///
/// `visible` is the host's startup decision: a silent start creates the
/// window off screen, so the product never flashes a window the user asked
/// not to see.
pub fn window_settings(size: (f32, f32), min_size: (f32, f32), visible: bool) -> window::Settings {
    window::Settings {
        size: size.into(),
        min_size: Some(min_size.into()),
        visible,
        decorations: chrome().os_decorations(),
        transparent: true,
        exit_on_close_request: false,
        ..Default::default()
    }
}

/// Present the product's main window.
///
/// A host that hid or closed its window (a silent start, or the tray's hide
/// path) brings the same shell back instead of a bare default window.
pub(crate) fn present_main_window() -> iced::Task<Message> {
    let (_, task) = window::open(window_settings(MAIN_WINDOW_SIZE, MIN_WINDOW_SIZE, true));
    task.map(|id| Message::WindowIdResolved(Some(id)))
}

#[cfg(test)]
#[path = "../tests/gui/window_chrome_tests.rs"]
mod tests;
