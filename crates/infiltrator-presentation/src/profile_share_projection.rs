//! The single QR share projection over one profile card (FLPARITY-056).
//!
//! The input is the owner-published [`ProfileSnapshot`]; the payload text is the
//! contract's own desensitized Clash import URI, and the module grid is encoded
//! here so no surface ever re-encodes a QR or keeps a second copy of it.

use infiltrator_contract::profile_share::{ProfileShareFormat, ProfileSharePayload};
use infiltrator_contract::surface_snapshot::ProfileSnapshot;
use lurker_core_contract::error::{ErrorCode, Failure};
use qrcode::{Color, EcLevel, QrCode};

/// Error correction level the share QR carries. `M` keeps a phone-readable
/// symbol at the smallest version for a subscription URL.
const SHARE_EC_LEVEL: EcLevel = EcLevel::M;

/// One QR symbol as a row-major module grid, quiet zone included.
///
/// `modules` is `width * width` long and `true` means a dark module. The quiet
/// zone is part of the grid, so a surface that paints this matrix paints a
/// scannable symbol without adding a border of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QrMatrix {
    pub width: usize,
    pub modules: Vec<bool>,
}

impl QrMatrix {
    /// The module at `(column, row)`, `false` outside the symbol.
    pub fn is_dark(&self, column: usize, row: usize) -> bool {
        row.checked_mul(self.width)
            .and_then(|offset| offset.checked_add(column))
            .and_then(|index| self.modules.get(index))
            .copied()
            .unwrap_or(false)
    }

    /// The number of dark modules, used by tests to prove the grid is a real
    /// symbol rather than an empty matrix.
    pub fn dark_count(&self) -> usize {
        self.modules.iter().filter(|dark| **dark).count()
    }
}

/// The one QR share projection a surface may render for a profile card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileShareQrProjection {
    pub profile_name: String,
    /// The desensitized text encoded into the symbol, shown beside the QR so
    /// the shared fact is readable without a camera.
    pub import_uri: String,
    pub matrix: QrMatrix,
}

/// Project one profile card into its share QR, or an honest typed failure.
///
/// Only a remote subscription has a shareable source: a local or imported
/// profile has no URL to hand to another device, and an empty URL is reported
/// as `Unsupported` instead of encoding a blank symbol.
pub fn project_profile_share_qr(
    profile: &ProfileSnapshot,
) -> Result<ProfileShareQrProjection, Failure> {
    if profile.url.trim().is_empty() {
        return Err(Failure::new(
            ErrorCode::Unsupported,
            format!(
                "Profile '{}' has no subscription source to share as a QR code",
                profile.name
            ),
            false,
        ));
    }

    let payload = ProfileSharePayload::of(
        profile.id.clone(),
        profile.name.clone(),
        &profile.url,
        ProfileShareFormat::QrCode,
        None,
    );
    let import_uri = payload.to_clash_import_uri();
    let code = QrCode::with_error_correction_level(import_uri.as_bytes(), SHARE_EC_LEVEL).map_err(
        |error| {
            Failure::new(
                ErrorCode::InvalidInput,
                format!("The profile source is too long to encode as a QR code: {error}"),
                false,
            )
        },
    )?;

    Ok(ProfileShareQrProjection {
        profile_name: profile.name.clone(),
        import_uri,
        matrix: qr_matrix(&code),
    })
}

/// Read the symbol, including its quiet zone, into a row-major grid.
///
/// The quiet zone width is the encoder's own rule (4 modules for a normal
/// symbol, 2 for Micro QR), so the projection never hardcodes a border.
fn qr_matrix(code: &QrCode) -> QrMatrix {
    let quiet_zone = if code.version().is_micro() { 2 } else { 4 };
    let inner = code.width();
    let width = inner + quiet_zone * 2;
    let mut modules = vec![false; width * width];
    for row in 0..inner {
        for column in 0..inner {
            if code[(column, row)] == Color::Dark {
                let target = (row + quiet_zone) * width + column + quiet_zone;
                modules[target] = true;
            }
        }
    }
    QrMatrix { width, modules }
}

#[cfg(test)]
#[path = "profile_share_projection_tests.rs"]
mod tests;
