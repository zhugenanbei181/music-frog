//! Rendered-bounds arithmetic shared by the capture driver and its
//! keyboard scroll routing.

use nsh_platform_linux::gtk4;
use nsh_platform_linux::gtk4::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Bounds {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) width: f32,
    pub(super) height: f32,
}

/// A widget's allocation relative to `content`, or `None` when GTK has
/// no non-empty allocation for it.
pub(super) fn bounds_in(content: &gtk4::Widget, widget: &gtk4::Widget) -> Option<Bounds> {
    let rect = widget.compute_bounds(content)?;
    let bounds = Bounds {
        x: rect.x(),
        y: rect.y(),
        width: rect.width(),
        height: rect.height(),
    };
    (bounds.width > 0.0 && bounds.height > 0.0).then_some(bounds)
}

/// The part of `widget` GTK actually paints, relative to `content`: its
/// allocation intersected with every clipping ancestor (overflow hidden)
/// between it and `content`. A widget allocated below a scroll
/// container's visible bottom edge keeps its full allocation and stays
/// visible and mapped, so neither the visibility flags nor a
/// window-only clip can tell it apart from a painted control — yet not
/// one of its pixels reaches the frame. `None` means nothing of the
/// widget is painted at all.
pub(super) fn effective_bounds(content: &gtk4::Widget, widget: &gtk4::Widget) -> Option<Bounds> {
    let mut visible = bounds_in(content, widget)?;
    let mut ancestor = widget.parent();
    while let Some(parent) = ancestor {
        if parent == *content {
            break;
        }
        if matches!(parent.overflow(), gtk4::Overflow::Hidden) {
            let clip = bounds_in(content, &parent)?;
            let x = visible.x.max(clip.x);
            let y = visible.y.max(clip.y);
            let r = (visible.x + visible.width).min(clip.x + clip.width);
            let b = (visible.y + visible.height).min(clip.y + clip.height);
            if r > x && b > y {
                visible = Bounds {
                    x,
                    y,
                    width: r - x,
                    height: b - y,
                };
            } else {
                return None;
            }
        }
        ancestor = parent.parent();
    }
    Some(visible)
}
