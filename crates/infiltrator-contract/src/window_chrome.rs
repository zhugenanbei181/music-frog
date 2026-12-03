//! Shared desktop window-chrome contract (DUAL-15-13).
//!
//! A frameless desktop window is a *host* capability: the OS decoration has to
//! be replaced by real draggable chrome, or the window becomes immovable. Both
//! surfaces therefore describe the same chrome shape here and report what
//! their host can actually do:
//!
//! * [`WindowChrome`] is the shared shape — decoration style, drag-strip
//!   height, double-click behaviour and where the shadow comes from;
//! * [`WindowChromeSupport`] is the per-host report — a host either implements
//!   the drag/minimize/maximize path, or states the typed reason it keeps the
//!   system decorations instead of shipping an unmovable frameless window.
//!
//! Native shadow is deliberately *not* claimed as programmable: neither Iced
//! nor Bevy exposes a shadow knob, so the contract records whether the style
//! keeps the platform's default shadow or loses it — it never promises a
//! custom shadow.

use serde::{Deserialize, Serialize};

/// Height of the draggable chrome strip on Windows, Linux and other desktops.
///
/// Pinned FlClash `lib/common/layout.dart::getWindowHeaderHeight` gives the
/// Windows/Linux branch 32dp. The macOS branch is a separate fact below; no
/// surface may keep its own copy of either number.
pub const CHROME_DRAG_STRIP_HEIGHT_WINDOWS_LINUX_PX: u32 = 32;

/// Height of the draggable chrome strip on the macOS desktop branch.
///
/// Pinned FlClash gives macOS 28dp. Kept separate from the Windows/Linux
/// branch so "one number for every desktop" cannot reappear.
pub const CHROME_DRAG_STRIP_HEIGHT_MACOS_PX: u32 = 28;

/// Backwards-compatible alias for the Windows/Linux branch.
///
/// New code must call [`WindowChrome::frameless`] or
/// [`DesktopPlatformKind::chrome_drag_strip_height_px`]; the alias exists only
/// so consumers that have not migrated yet cannot silently pick the macOS
/// value. It is the same constant, not a second source of truth.
pub const CHROME_DRAG_STRIP_HEIGHT_PX: u32 = CHROME_DRAG_STRIP_HEIGHT_WINDOWS_LINUX_PX;

/// The pointer interval inside which two presses on the chrome strip count as
/// a double click (and therefore toggle maximize).
pub const CHROME_DOUBLE_CLICK_INTERVAL_MS: u64 = 400;

/// Which decoration style the window runs with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowChromeStyle {
    /// No OS decorations: the surface must mount its own drag strip and
    /// minimize/maximize/close controls.
    Frameless,
    /// The OS keeps its title bar and buttons; no custom chrome is mounted.
    SystemDecorated,
}

/// Where the window shadow comes from on this style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NativeShadow {
    /// The platform draws its default shadow (macOS borderless windows and
    /// every decorated window keep it).
    PlatformDefault,
    /// The frameless surface has no platform shadow (the common X11/Wayland
    /// and Windows borderless case) and none is requested on its behalf.
    Absent,
}

/// The shared chrome shape both surfaces build their window from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowChrome {
    pub style: WindowChromeStyle,
    /// Draggable strip height in logical pixels (`0` for system decorations).
    pub drag_strip_height_px: u32,
    /// Whether a double click on the strip toggles maximize.
    pub double_click_maximizes: bool,
    pub native_shadow: NativeShadow,
}

impl WindowChrome {
    /// The modern frameless desktop shell for one desktop platform branch:
    /// custom strip, double-click maximize, no programmatic shadow.
    pub const fn frameless(platform: DesktopPlatformKind) -> Self {
        Self {
            style: WindowChromeStyle::Frameless,
            drag_strip_height_px: platform.chrome_drag_strip_height_px(),
            double_click_maximizes: true,
            native_shadow: NativeShadow::Absent,
        }
    }

    /// The frameless shell resolved for the platform this binary runs on.
    ///
    /// This is the compatibility entry point for hosts that already build a
    /// contract chrome before they have a `DesktopPlatformKind` value. It
    /// still resolves through the typed platform table; it is not a
    /// cross-platform constant.
    pub const FRAMELESS: Self = Self::frameless(DesktopPlatformKind::host());

    /// The conservative fallback: keep exactly what the OS provides.
    pub const SYSTEM: Self = Self {
        style: WindowChromeStyle::SystemDecorated,
        drag_strip_height_px: 0,
        double_click_maximizes: true,
        native_shadow: NativeShadow::PlatformDefault,
    };

    /// Whether the host window should ask the OS for decorations.
    pub const fn os_decorations(self) -> bool {
        matches!(self.style, WindowChromeStyle::SystemDecorated)
    }

    /// Whether the surface must mount its own strip + window controls.
    pub const fn needs_custom_controls(self) -> bool {
        matches!(self.style, WindowChromeStyle::Frameless)
    }

    /// The strip height a mounted chrome bar must reserve (`0` when the OS
    /// title bar still exists).
    pub const fn chrome_height_px(self) -> u32 {
        self.drag_strip_height_px
    }
}

/// What one host can honestly do with a frameless window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowChromeSupport {
    /// The host runs the frameless style with a real OS drag path.
    Hosted {
        /// `Window drag` (press-and-hold on the strip) is wired to the OS.
        drag: bool,
        minimize: bool,
        maximize: bool,
        native_shadow: NativeShadow,
    },
    /// The host cannot host frameless chrome; it keeps the system decorations
    /// and reports the typed boundary instead of mounting an immovable window.
    Unsupported { reason: &'static str },
}

impl WindowChromeSupport {
    /// Whether this host implements the frameless chrome path.
    pub const fn is_hosted(self) -> bool {
        matches!(self, Self::Hosted { .. })
    }

    /// Whether the OS drag path is wired (`false` on unsupported hosts).
    pub const fn drag(self) -> bool {
        match self {
            Self::Hosted { drag, .. } => drag,
            Self::Unsupported { .. } => false,
        }
    }

    /// Whether the host can toggle maximize (`false` when unsupported).
    pub const fn maximize(self) -> bool {
        match self {
            Self::Hosted { maximize, .. } => maximize,
            Self::Unsupported { .. } => false,
        }
    }

    /// The typed boundary of a host that keeps system decorations.
    pub const fn unsupported_reason(self) -> Option<&'static str> {
        match self {
            Self::Hosted { .. } => None,
            Self::Unsupported { reason } => Some(reason),
        }
    }

    /// Whether the host supports client-side decoration (CSD) rounded window clipping on Wayland.
    pub const fn supports_csd_rounding(self) -> bool {
        self.is_hosted()
    }
}

/// The live traffic speed capsule displayed inside the desktop title bar (FLPARITY-018).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TitleBarTrafficCapsule {
    pub upload_bytes_per_sec: u64,
    pub download_bytes_per_sec: u64,
    pub upload_text: String,
    pub download_text: String,
    pub compact_text: String,
    pub is_active: bool,
}

impl TitleBarTrafficCapsule {
    pub fn new(
        upload_bytes_per_sec: u64,
        download_bytes_per_sec: u64,
        upload_text: impl Into<String>,
        download_text: impl Into<String>,
        is_active: bool,
    ) -> Self {
        let upload_text = upload_text.into();
        let download_text = download_text.into();
        let compact_text = format!("↑ {}  ↓ {}", upload_text, download_text);
        Self {
            upload_bytes_per_sec,
            download_bytes_per_sec,
            upload_text,
            download_text,
            compact_text,
            is_active,
        }
    }

    pub fn idle() -> Self {
        Self::new(0, 0, "0 B/s", "0 B/s", false)
    }
}

impl Default for TitleBarTrafficCapsule {
    fn default() -> Self {
        Self::idle()
    }
}

/// Placement of window controls (minimize/maximize/close) across desktop OS archetypes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TitleBarControlsPlacement {
    /// macOS archetype: window traffic lights on the top-left.
    Left,
    /// Windows and Linux archetype: window controls on the top-right.
    Right,
}

/// Desktop platform family archetype for window chrome geometry and controls layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DesktopPlatformKind {
    Windows,
    MacOs,
    Linux,
    Other,
}

impl DesktopPlatformKind {
    /// The host desktop branch this binary runs on.
    ///
    /// Compile-target only: Linux X11/Wayland both use the Linux strip branch,
    /// and the desktop session still decides decoration and material.
    pub const fn host() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else if cfg!(target_os = "linux") {
            Self::Linux
        } else {
            Self::Other
        }
    }

    /// The frameless chrome strip height for this desktop branch.
    pub const fn chrome_drag_strip_height_px(self) -> u32 {
        match self {
            Self::MacOs => CHROME_DRAG_STRIP_HEIGHT_MACOS_PX,
            Self::Windows | Self::Linux | Self::Other => CHROME_DRAG_STRIP_HEIGHT_WINDOWS_LINUX_PX,
        }
    }

    pub const fn controls_placement(self) -> TitleBarControlsPlacement {
        match self {
            Self::MacOs => TitleBarControlsPlacement::Left,
            Self::Windows | Self::Linux | Self::Other => TitleBarControlsPlacement::Right,
        }
    }
}

/// Insets reserved for system or native custom caption buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TitleBarInsets {
    pub left_px: u16,
    pub right_px: u16,
    pub height_px: u16,
}

impl TitleBarInsets {
    pub const fn for_platform(platform: DesktopPlatformKind) -> Self {
        match platform {
            DesktopPlatformKind::MacOs => Self {
                left_px: 72,
                right_px: 16,
                height_px: platform.chrome_drag_strip_height_px() as u16,
            },
            DesktopPlatformKind::Windows
            | DesktopPlatformKind::Linux
            | DesktopPlatformKind::Other => Self {
                left_px: 16,
                right_px: 138,
                height_px: platform.chrome_drag_strip_height_px() as u16,
            },
        }
    }
}

/// Windows 11 Snap Layout API capability contract.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SnapLayoutSupport {
    Supported,
    Unsupported { reason: String },
}

impl SnapLayoutSupport {
    pub const fn is_supported(&self) -> bool {
        matches!(self, Self::Supported)
    }

    pub fn unsupported(reason: impl Into<String>) -> Self {
        Self::Unsupported {
            reason: reason.into(),
        }
    }

    pub fn unsupported_reason(&self) -> Option<&str> {
        match self {
            Self::Supported => None,
            Self::Unsupported { reason } => Some(reason.as_str()),
        }
    }
}

/// Unified title bar specification for frameless desktop shells (FLPARITY-018).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopTitleBarSpec {
    pub title: String,
    pub show_traffic_capsule: bool,
    pub traffic_capsule: TitleBarTrafficCapsule,
    pub controls_placement: TitleBarControlsPlacement,
    pub insets: TitleBarInsets,
    pub snap_layout: SnapLayoutSupport,
    pub double_click_maximizes: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frameless_style_owns_a_real_drag_strip() {
        let chrome = WindowChrome::FRAMELESS;
        assert_eq!(
            chrome.chrome_height_px(),
            DesktopPlatformKind::host().chrome_drag_strip_height_px()
        );
        assert!(!chrome.os_decorations());
        assert!(chrome.needs_custom_controls());
        assert!(chrome.double_click_maximizes);
        assert_eq!(chrome.native_shadow, NativeShadow::Absent);
    }

    #[test]
    fn every_desktop_platform_has_one_pinned_drag_strip_height() {
        assert_eq!(
            DesktopPlatformKind::Windows.chrome_drag_strip_height_px(),
            32
        );
        assert_eq!(DesktopPlatformKind::Linux.chrome_drag_strip_height_px(), 32);
        assert_eq!(DesktopPlatformKind::MacOs.chrome_drag_strip_height_px(), 28);
        assert_eq!(DesktopPlatformKind::Other.chrome_drag_strip_height_px(), 32);
        assert_eq!(
            CHROME_DRAG_STRIP_HEIGHT_PX,
            CHROME_DRAG_STRIP_HEIGHT_WINDOWS_LINUX_PX
        );
        assert_ne!(
            CHROME_DRAG_STRIP_HEIGHT_WINDOWS_LINUX_PX,
            CHROME_DRAG_STRIP_HEIGHT_MACOS_PX
        );
    }

    #[test]
    fn frameless_chrome_reads_the_platform_branch() {
        for platform in [
            DesktopPlatformKind::Windows,
            DesktopPlatformKind::Linux,
            DesktopPlatformKind::MacOs,
            DesktopPlatformKind::Other,
        ] {
            let chrome = WindowChrome::frameless(platform);
            assert_eq!(
                chrome.chrome_height_px(),
                platform.chrome_drag_strip_height_px(),
                "{platform:?}"
            );
            assert_eq!(chrome.style, WindowChromeStyle::Frameless);
        }
        assert_ne!(
            WindowChrome::frameless(DesktopPlatformKind::MacOs).chrome_height_px(),
            WindowChrome::frameless(DesktopPlatformKind::Windows).chrome_height_px()
        );
    }

    #[test]
    fn the_system_style_keeps_os_decorations_and_shadow() {
        let chrome = WindowChrome::SYSTEM;
        assert!(chrome.os_decorations());
        assert!(!chrome.needs_custom_controls());
        assert_eq!(chrome.chrome_height_px(), 0);
        assert_eq!(chrome.native_shadow, NativeShadow::PlatformDefault);
    }

    #[test]
    fn a_host_without_a_drag_path_reports_the_typed_boundary() {
        let hosted = WindowChromeSupport::Hosted {
            drag: true,
            minimize: true,
            maximize: true,
            native_shadow: NativeShadow::Absent,
        };
        assert!(hosted.is_hosted());
        assert!(hosted.drag());
        assert!(hosted.maximize());
        assert!(hosted.supports_csd_rounding());
        assert_eq!(hosted.unsupported_reason(), None);

        let unsupported = WindowChromeSupport::Unsupported {
            reason: "host-keeps-system-decorations",
        };
        assert!(!unsupported.is_hosted());
        assert!(!unsupported.drag());
        assert!(!unsupported.maximize());
        assert!(!unsupported.supports_csd_rounding());
        assert_eq!(
            unsupported.unsupported_reason(),
            Some("host-keeps-system-decorations")
        );
    }
    #[test]
    fn title_bar_traffic_capsule_formats_compact_string() {
        let capsule = TitleBarTrafficCapsule::new(1024, 2048, "1.0 KB/s", "2.0 KB/s", true);
        assert_eq!(capsule.upload_text, "1.0 KB/s");
        assert_eq!(capsule.download_text, "2.0 KB/s");
        assert_eq!(capsule.compact_text, "↑ 1.0 KB/s  ↓ 2.0 KB/s");
        assert!(capsule.is_active);

        let idle = TitleBarTrafficCapsule::idle();
        assert_eq!(idle.upload_bytes_per_sec, 0);
        assert_eq!(idle.download_bytes_per_sec, 0);
        assert_eq!(idle.compact_text, "↑ 0 B/s  ↓ 0 B/s");
        assert!(!idle.is_active);
    }

    #[test]
    fn platform_controls_placement_and_insets_match_desktop_archetypes() {
        assert_eq!(
            DesktopPlatformKind::MacOs.controls_placement(),
            TitleBarControlsPlacement::Left
        );
        assert_eq!(
            DesktopPlatformKind::Windows.controls_placement(),
            TitleBarControlsPlacement::Right
        );
        assert_eq!(
            DesktopPlatformKind::Linux.controls_placement(),
            TitleBarControlsPlacement::Right
        );

        let mac_insets = TitleBarInsets::for_platform(DesktopPlatformKind::MacOs);
        assert_eq!(mac_insets.left_px, 72);
        assert_eq!(mac_insets.height_px, 28);
        let win_insets = TitleBarInsets::for_platform(DesktopPlatformKind::Windows);
        assert_eq!(win_insets.right_px, 138);
        assert_eq!(win_insets.height_px, 32);
        assert_eq!(
            win_insets.height_px,
            DesktopPlatformKind::Windows.chrome_drag_strip_height_px() as u16
        );
        assert_eq!(
            mac_insets.height_px,
            DesktopPlatformKind::MacOs.chrome_drag_strip_height_px() as u16
        );
        for platform in [
            DesktopPlatformKind::Windows,
            DesktopPlatformKind::Linux,
            DesktopPlatformKind::MacOs,
            DesktopPlatformKind::Other,
        ] {
            assert_eq!(
                TitleBarInsets::for_platform(platform).height_px,
                platform.chrome_drag_strip_height_px() as u16,
                "{platform:?}"
            );
        }
    }
}
