//! The first primary data row in a surface's native capture.
//!
//! A row's top is in window pixels at the capture's 1x scale. A physical
//! observation says nothing about a design percentage; that policy belongs
//! to the page-structure export, not to any individual surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrimaryContent {
    /// The route has no applicable probe. Do not invent a positive receipt.
    #[default]
    NotRequested,
    /// The probe has not resolved a unique row; do not publish this frame.
    Unmeasured,
    /// The mounted row is clipped by its enclosing scrollports or the window.
    Hidden,
    /// A complete vertical row is visible (horizontal table scrolling is allowed).
    Visible { first_row_y_px: u32 },
}

impl PrimaryContent {
    /// Return the separate content record without changing CAPTURE_CHROME.
    pub fn to_marker_line(self) -> Option<String> {
        match self {
            Self::NotRequested | Self::Unmeasured => None,
            Self::Hidden => Some("CAPTURE_CONTENT state=hidden\n".to_owned()),
            Self::Visible { first_row_y_px } => Some(format!(
                "CAPTURE_CONTENT state=visible first_row_y_px={first_row_y_px}\n"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PrimaryContent;

    #[test]
    fn unmeasured_rows_cannot_be_serialized_as_visible() {
        assert_eq!(PrimaryContent::NotRequested.to_marker_line(), None);
        assert_eq!(PrimaryContent::Unmeasured.to_marker_line(), None);
        assert_eq!(
            PrimaryContent::Hidden.to_marker_line().as_deref(),
            Some("CAPTURE_CONTENT state=hidden\n")
        );
        assert_eq!(
            PrimaryContent::Visible {
                first_row_y_px: 347
            }
            .to_marker_line()
            .as_deref(),
            Some("CAPTURE_CONTENT state=visible first_row_y_px=347\n")
        );
    }
}
