//! `window_chrome` unit tests (mounted from `src/window_chrome.rs`): the
//! frameless host report agrees with the shared chrome contract and with the
//! mounted view strip's height.

use super::*;
use crate::view::chrome::{mounted_strip_height_px, strip_height_px};

#[test]
fn the_iced_strip_reads_the_host_contract_branch() {
    assert_eq!(
        chrome().chrome_height_px(),
        DesktopPlatformKind::host().chrome_drag_strip_height_px()
    );
    assert_eq!(
        strip_height_px(),
        DesktopPlatformKind::host().chrome_drag_strip_height_px() as f32
    );
    assert_eq!(
        mounted_strip_height_px(),
        DesktopPlatformKind::host().chrome_drag_strip_height_px() as u16
    );
}
