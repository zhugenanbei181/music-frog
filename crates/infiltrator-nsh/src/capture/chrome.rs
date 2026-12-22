//! The chrome geometry a captured NSH frame really painted.
//!
//! The space-utilization judge measures pixels, so the numbers it builds its
//! measurement box from must be the numbers that drew those pixels. It used
//! to refuse NSH frames outright: the surface published no `CAPTURE_CHROME`
//! line, so the judge had nothing to measure and said so.
//!
//! So this module reads the same facts back out of the live window, the way
//! the Slint host does: the navigation column this frame really reserved, the
//! leading its rows give away, where its destination stack really ends, the
//! margin the page body keeps, and the air the shell keeps above and below
//! the body. Every one of those is read from a widget that painted it, never
//! recomputed from a remembered padding - a shell that moved its own gutter
//! would otherwise leave the judge measuring a box no surface drew.
//!
//! The vocabulary is the contract's: `ShellChromeFacts` and its
//! `to_marker_line`, so the writer here, the contract's key list and the
//! judge's reader all check one declared set of names.

use infiltrator_contract::responsive_viewport::SidebarForm;
use infiltrator_contract::shell_receipt::ShellChromeFacts;
use infiltrator_contract::shell_sidebar_preference::SidebarExpansionPreference;
use nsh_platform_linux::gtk4::{self, prelude::*};

/// The widget name of the column the shell reserved beside the page body.
pub(super) const SIDEBAR_COLUMN: &str = "shell-sidebar-column";
/// The widget name of the bar the shell reserved below the page body.
pub(super) const DOCK_BAND: &str = "shell-dock-band";
/// The widget name of the page body itself.
pub(super) const WORKSPACE: &str = "shell-workspace";
/// The widget name of the shell's collapse/expand affordance.
pub(super) const SIDEBAR_TOGGLE: &str = "shell-sidebar-toggle";
/// The seam the column keeps between the affordance and the destinations.
const SIDEBAR_TOGGLE_SEAM_PX: f32 = 8.0;

/// The chrome this window is painting right now, or `None` when the frame
/// cannot describe itself.
///
/// A frame that measures nothing is not judged by a default: the judge
/// refuses it, which is the honest outcome for a frame whose geometry could
/// not be read.
pub(super) fn shell_chrome_facts(
    content: &gtk4::Widget,
    preference: SidebarExpansionPreference,
    touch_surface: bool,
    form: SidebarForm,
) -> Option<ShellChromeFacts> {
    let window_width = content.width();
    let window_height = content.height();
    if window_width <= 0 || window_height <= 0 {
        return None;
    }
    let column = find_visible(content, SIDEBAR_COLUMN);
    let dock = find_visible(content, DOCK_BAND);

    // A form that reserves a column really drew one; a form that reserves a
    // bar really drew one. The shell's own paint decides, so a receipt can
    // never describe a column the pixels do not show.
    let nav_column_px = match column {
        Some(column) => column.width().max(0) as u16,
        None => 0,
    };
    let dock_band_px = match dock {
        Some(dock) => dock.height().max(0) as u16,
        None => 0,
    };
    // The form and the pixels are one fact seen from two edges: a column the
    // shell did not draw means the form reserves none, however wide the
    // contract says that form is.
    let nav_form = match (nav_column_px > 0, dock_band_px > 0) {
        (true, false) => form,
        (false, true) => SidebarForm::BottomNav,
        _ => form,
    };
    // The stack end is where the last painted destination row ends. The rows
    // carry a stable name per destination, so the driver reads the lowest
    // one and reports its bottom edge.
    let nav_stack_bottom_px = nav_stack_bottom(content);
    // A labelled column indents its rows from the column's left edge; the
    // leading is the ground it gives away before the first glyph.
    let nav_content_offset_px = if nav_form.shows_labels() {
        nav_content_offset(content, nav_column_px)
    } else {
        0
    };
    // The page body sits below the shell's navigation strip: the strip is
    // chrome, the body is what pages paint into. Its own gutter and the air
    // around it are measured from that body, never from a remembered padding.
    let body = page_body(content);
    let page_margin_px = body
        .as_ref()
        .map(|body| page_margin(content, body))
        .unwrap_or(0);
    let (shell_top_air_px, shell_bottom_air_px) = body
        .as_ref()
        .map(|body| shell_air(content, body))
        .unwrap_or((0, 0));
    let sidebar_toggle_px = sidebar_toggle(content);

    Some(ShellChromeFacts {
        nav_form,
        nav_column_px,
        nav_stack_bottom_px,
        nav_content_offset_px,
        page_margin_px,
        shell_top_air_px,
        shell_bottom_air_px,
        dock_band_px,
        scale_percent: 100,
        sidebar_expansion: preference,
        touch_surface,
        sidebar_toggle_px,
    })
}

/// The band the collapse/expand affordance occupies, in window pixels.
///
/// Zero when the shell painted no affordance: the exported variant decides
/// whether one exists, and the receipt states what the pixels show.
///
/// The band reaches the top of the first destination row, because the
/// affordance is chrome *above* the destinations: everything it paints is
/// part of that chrome, and nothing it paints may be read as the column's
/// first navigation glyph. The Slint host publishes the same band the same
/// way, so the judge reads one rule for both surfaces.
fn sidebar_toggle(content: &gtk4::Widget) -> u16 {
    let Some(toggle) = find_visible(content, SIDEBAR_TOGGLE) else {
        return 0;
    };
    let Some(rect) = toggle.compute_bounds(content) else {
        return 0;
    };
    let toggle_bottom = rect.y() + rect.height();
    // The first destination row below the affordance owns the band's end.
    let first_destination = nav_rows(content)
        .into_iter()
        .filter(|(_, bottom, _)| *bottom >= toggle_bottom)
        .map(|(_, _, top)| top)
        .fold(None, |acc: Option<f32>, top| {
            Some(acc.map_or(top, |seen: f32| seen.min(top)))
        });
    let band = match first_destination {
        Some(top) => top,
        None => toggle_bottom + SIDEBAR_TOGGLE_SEAM_PX,
    };
    band.round().max(0.0) as u16
}

/// The shell's destination rows: each row's name, its bottom edge and its
/// top edge, in window pixels.
fn nav_rows(content: &gtk4::Widget) -> Vec<(String, f32, f32)> {
    let mut rows = Vec::new();
    for row in descendants(content) {
        let name = row.widget_name();
        if !name.starts_with("shell-side-") && !name.starts_with("shell-dock-") {
            continue;
        }
        if !row.is_visible() || !row.is_mapped() {
            continue;
        }
        let Some(rect) = row.compute_bounds(content) else {
            continue;
        };
        if rect.width() <= 0.0 {
            continue;
        }
        rows.push((
            name.to_string(),
            (rect.y() + rect.height()).round(),
            rect.y().round(),
        ));
    }
    rows
}

/// The page body: the stack of screens below the shell's navigation strip.
///
/// The workspace holds the strip and then the stack; the body is the second
/// child, so a frame measures the screens rather than the shell's header.
fn page_body(content: &gtk4::Widget) -> Option<gtk4::Widget> {
    let workspace = find_visible(content, WORKSPACE)?;
    let strip = workspace.first_child()?;
    strip
        .next_sibling()
        .filter(|body| body.is_visible() && body.is_mapped())
}

/// The bottom edge of the lowest painted destination row, in window pixels.
///
/// The rows are the shell's own destination buttons; the lowest one is the
/// end of the navigation stack. A form that reserves no column owns no
/// vertical stack, so it states 0 for both.
fn nav_stack_bottom(content: &gtk4::Widget) -> u16 {
    nav_rows(content)
        .into_iter()
        .map(|(_, bottom, _)| bottom)
        .fold(0.0f32, f32::max)
        .max(0.0) as u16
}

/// The leading a labelled column gives away before its first glyph.
///
/// The rows indent their icons from the column's left edge; the ground
/// between the column's edge and the first icon box is the leading.
fn nav_content_offset(content: &gtk4::Widget, nav_column_px: u16) -> u16 {
    if nav_column_px == 0 {
        return 0;
    }
    let mut leftmost = f32::MAX;
    for row in descendants(content) {
        let name = row.widget_name();
        if !name.starts_with("shell-side-") {
            continue;
        }
        if !row.is_visible() || !row.is_mapped() {
            continue;
        }
        let Some(rect) = row.compute_bounds(content) else {
            continue;
        };
        if rect.width() <= 0.0 {
            continue;
        }
        let edge = rect.x().round();
        if edge < leftmost {
            leftmost = edge;
        }
    }
    if leftmost == f32::MAX {
        return 0;
    }
    (leftmost.max(0.0) as u16).min(nav_column_px)
}

/// The page body's own horizontal gutter, measured from where its content
/// starts against the body's edge.
///
/// The first indent inside the body is the gutter the page paid before it
/// painted anything: a surface that moved its own padding would move this
/// number, and the judge would measure the box that was really drawn.
fn page_margin(content: &gtk4::Widget, body: &gtk4::Widget) -> u16 {
    let Some(body_rect) = body.compute_bounds(content) else {
        return 0;
    };
    let body_left = body_rect.x().round() as i32;
    let mut leftmost = i32::MAX;
    for widget in descendants(body) {
        if !widget.is_visible() || !widget.is_mapped() {
            continue;
        }
        let Some(rect) = widget.compute_bounds(content) else {
            continue;
        };
        if rect.width() <= 0.0 {
            continue;
        }
        let edge = rect.x().round() as i32;
        if edge > body_left && edge < leftmost {
            leftmost = edge;
        }
    }
    if leftmost == i32::MAX {
        return 0;
    }
    (leftmost - body_left).max(0) as u16
}

/// The air the shell keeps above and below the measured page body.
///
/// The measured box is the body the pages paint into; the shell's own bands
/// sit outside it and are never charged to a page.
fn shell_air(content: &gtk4::Widget, body: &gtk4::Widget) -> (u16, u16) {
    let Some(rect) = body.compute_bounds(content) else {
        return (0, 0);
    };
    let top = rect.y().round().max(0.0) as u16;
    let bottom = ((content.height() as f32) - rect.y() - rect.height())
        .round()
        .max(0.0) as u16;
    (top, bottom)
}

/// The first visible, mapped widget with this name.
fn find_visible(root: &gtk4::Widget, name: &str) -> Option<gtk4::Widget> {
    for widget in descendants(root) {
        if widget.widget_name() == name && widget.is_visible() && widget.is_mapped() {
            return Some(widget);
        }
    }
    None
}

/// The widget tree under this one, parents before children.
fn descendants(root: &gtk4::Widget) -> Vec<gtk4::Widget> {
    let mut found = vec![root.clone()];
    let mut child = root.first_child();
    while let Some(widget) = child {
        found.extend(descendants(&widget));
        child = widget.next_sibling();
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_receipt_carries_every_declared_key() {
        // The contract's own writer is the one that knows the key list; a
        // receipt built here must round-trip through it unchanged.
        let facts = ShellChromeFacts {
            nav_form: SidebarForm::Standard,
            nav_column_px: 240,
            nav_stack_bottom_px: 502,
            nav_content_offset_px: 8,
            page_margin_px: 16,
            shell_top_air_px: 40,
            shell_bottom_air_px: 20,
            dock_band_px: 0,
            scale_percent: 100,
            sidebar_expansion: SidebarExpansionPreference::Expanded,
            touch_surface: false,
            sidebar_toggle_px: 0,
        };
        let line = facts.to_marker_line();
        for key in [
            "nav_form=",
            "nav_column_px=",
            "nav_stack_bottom_px=",
            "nav_content_offset_px=",
            "page_margin_px=",
            "shell_top_air_px=",
            "shell_bottom_air_px=",
            "dock_band_px=",
            "scale_percent=",
            "sidebar_expansion=",
            "touch_surface=",
            "sidebar_toggle_px=",
        ] {
            assert!(line.contains(key), "{key} missing from {line}");
        }
    }
}
