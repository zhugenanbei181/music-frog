//! The rail's adaptive density when capability gating removes destinations.
//!
//! The desktop reference fixes one row at 44px / 4px gap / 24px icon. That is
//! the correct rhythm for the full eight-destination stack, but the owner can
//! legitimately hide Proxies or Logs when their runtime facts are unavailable.
//! On a 720x480 rail the remaining six destinations then leave 26.7% of the
//! window below the stack at the reference rhythm, over the exported 18% short
//! window cap; stretching only the row height would push the largest internal
//! ground band over 8%.
//!
//! The density is therefore selected from the *visible* row count, not from a
//! local boolean or a page name. The larger rail density grows the row and its
//! icon together, keeping the maximum ground band unchanged while moving the
//! stack's last ink down into the window. The reference density remains the
//! default and the labelled sidebar never changes.

/// One rail density, in baseline pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RailNavigationDensity {
    pub row_height_px: f32,
    pub row_gap_px: f32,
    pub icon_px: f32,
}

/// The reference row rhythm shared with the Slint surface.
pub const REFERENCE_RAIL_DENSITY: RailNavigationDensity = RailNavigationDensity {
    row_height_px: 44.0,
    row_gap_px: 4.0,
    icon_px: 24.0,
};

/// The seven-row rhythm: four extra row pixels keep the 4px gap and move the
/// final glyph below the short-window tail cap without growing internal air.
pub const SEVEN_ROW_RAIL_DENSITY: RailNavigationDensity = RailNavigationDensity {
    row_height_px: 48.0,
    row_gap_px: 4.0,
    icon_px: 24.0,
};

/// The capability-reduced rhythm for six or fewer rows. The pitch grows from
/// 52px to 60px, while the icon grows from 24px to 32px; the painted gap stays
/// 28px, so the densest internal ground band does not increase. The gap is
/// folded into the row box so a six-row stack reaches the short-window floor.
pub const REDUCED_RAIL_DENSITY: RailNavigationDensity = RailNavigationDensity {
    row_height_px: 60.0,
    row_gap_px: 0.0,
    icon_px: 32.0,
};

/// Select the rail density from the number of destinations the capability
/// owner actually mounted.
pub const fn rail_navigation_density(visible_rows: usize) -> RailNavigationDensity {
    if visible_rows >= 8 {
        REFERENCE_RAIL_DENSITY
    } else if visible_rows == 7 {
        SEVEN_ROW_RAIL_DENSITY
    } else {
        REDUCED_RAIL_DENSITY
    }
}

/// The labelled sidebar's row height. The reference 44px rhythm is correct
/// for seven or eight destinations; a six-row capability-reduced stack on a
/// 780px window needs four more pixels per row to stay under the exported 50%
/// tail cap, while its internal ground remains well below 8%. Labels and the
/// 4px gap do not change.
pub const fn labelled_navigation_row_height(visible_rows: usize) -> f32 {
    if visible_rows <= 6 { 48.0 } else { 44.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_full_stack_keeps_the_reference_rhythm() {
        assert_eq!(rail_navigation_density(8), REFERENCE_RAIL_DENSITY);
        assert_eq!(rail_navigation_density(9), REFERENCE_RAIL_DENSITY);
    }

    #[test]
    fn seven_rows_use_the_bounded_extra_four_pixels() {
        assert_eq!(rail_navigation_density(7), SEVEN_ROW_RAIL_DENSITY);
    }

    #[test]
    fn a_capability_reduced_stack_folds_the_gap_into_the_row() {
        assert_eq!(rail_navigation_density(6), REDUCED_RAIL_DENSITY);
        assert_eq!(rail_navigation_density(1), REDUCED_RAIL_DENSITY);
    }

    #[test]
    fn the_reduced_densities_keep_the_same_painted_icon_gap() {
        assert_eq!(
            REFERENCE_RAIL_DENSITY.row_height_px + REFERENCE_RAIL_DENSITY.row_gap_px
                - REFERENCE_RAIL_DENSITY.icon_px,
            24.0
        );
        for density in [SEVEN_ROW_RAIL_DENSITY, REDUCED_RAIL_DENSITY] {
            assert_eq!(
                density.row_height_px + density.row_gap_px - density.icon_px,
                28.0
            );
        }
    }

    #[test]
    fn a_six_row_labelled_sidebar_gets_only_the_four_pixel_lift() {
        assert_eq!(labelled_navigation_row_height(6), 48.0);
        assert_eq!(labelled_navigation_row_height(7), 44.0);
        assert_eq!(labelled_navigation_row_height(8), 44.0);
    }
}
