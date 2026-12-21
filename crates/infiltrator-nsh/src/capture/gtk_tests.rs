//! Unit tests for the GTK capture driver's bounds and pixel-outcome logic.

use super::{Bounds, RenderedFrame, anchor_changed, changed_region_bounds, clip_to_viewport};

fn frame(width: u32, height: u32, pixel: [u8; 4]) -> RenderedFrame {
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for _ in 0..width as usize * height as usize {
        pixels.extend_from_slice(&pixel);
    }
    RenderedFrame {
        png: Vec::new(),
        pixels,
        width,
        height,
        stride: width as usize * 4,
    }
}

fn bounds(x: f32, y: f32, width: f32, height: f32) -> Bounds {
    Bounds {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn changed_requires_a_pixel_difference_inside_the_anchor() {
    let baseline = frame(64, 64, [0, 0, 0, 255]);
    let mut changed_outside = frame(64, 64, [0, 0, 0, 255]);
    changed_outside.pixels[..4].copy_from_slice(&[255, 0, 0, 255]);
    let anchor = Some(bounds(16.0, 16.0, 20.0, 20.0));
    assert!(!anchor_changed(&baseline, &changed_outside, anchor, anchor));

    let mut changed_inside = frame(64, 64, [0, 0, 0, 255]);
    let index: usize = (20 * 64 + 20) * 4;
    changed_inside.pixels[index..index + 4].copy_from_slice(&[255, 0, 0, 255]);
    assert!(anchor_changed(&baseline, &changed_inside, anchor, anchor));
}

#[test]
fn changed_uses_the_result_anchor_union_and_never_falls_back_to_the_window() {
    let baseline = frame(64, 64, [0, 0, 0, 255]);
    let mut changed = frame(64, 64, [0, 0, 0, 255]);
    let outside_index: usize = (40 * 64 + 40) * 4;
    changed.pixels[outside_index..outside_index + 4].copy_from_slice(&[255, 0, 0, 255]);
    assert!(!anchor_changed(
        &baseline,
        &changed,
        Some(bounds(0.0, 0.0, 8.0, 8.0)),
        Some(bounds(16.0, 16.0, 8.0, 8.0)),
    ));
    assert!(!anchor_changed(&baseline, &changed, None, None));
}

#[test]
fn changed_sees_removed_rows_after_the_result_anchor_shrinks() {
    let baseline = frame(64, 64, [0, 0, 0, 255]);
    let mut shrunk = frame(64, 64, [0, 0, 0, 255]);
    let removed_row_index: usize = (20 * 64 + 10) * 4;
    shrunk.pixels[removed_row_index..removed_row_index + 4].copy_from_slice(&[255, 0, 0, 255]);
    assert!(anchor_changed(
        &baseline,
        &shrunk,
        Some(bounds(0.0, 0.0, 64.0, 32.0)),
        Some(bounds(0.0, 0.0, 64.0, 8.0)),
    ));
    assert_eq!(
        changed_region_bounds(
            Some(bounds(0.0, 366.0, 908.0, 414.0)),
            Some(bounds(0.0, 366.0, 908.0, 63.0)),
            (1180, 780),
        ),
        Some(bounds(1.0, 366.0, 907.0, 413.0))
    );
}

#[test]
fn viewport_clip_keeps_the_visible_rows_of_an_overflowing_anchor() {
    let clipped = clip_to_viewport(bounds(180.0, 270.0, 928.0, 600.0), (1180, 780))
        .expect("visible portion exists");
    assert_eq!(clipped, bounds(180.0, 270.0, 928.0, 509.0));
    assert_eq!(
        clip_to_viewport(bounds(40.0, 30.0, 100.0, 80.0), (720, 480)),
        Some(bounds(40.0, 30.0, 100.0, 80.0))
    );
    assert_eq!(
        clip_to_viewport(bounds(0.0, 0.0, 720.0, 480.0), (720, 480)),
        Some(bounds(1.0, 1.0, 718.0, 478.0))
    );
    assert_eq!(
        clip_to_viewport(bounds(80.0, 439.0, 624.0, 41.0), (720, 480)),
        Some(bounds(80.0, 439.0, 624.0, 40.0))
    );
    assert_eq!(
        clip_to_viewport(bounds(0.0, 790.0, 100.0, 50.0), (1180, 780)),
        None
    );
    assert_eq!(
        clip_to_viewport(bounds(-200.0, 10.0, 100.0, 100.0), (1180, 780)),
        None
    );
}
