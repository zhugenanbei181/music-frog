//! One owner-authored snapshot decoder shared by the Android UI clients.

use crate::{FfiErrorCode, FfiStringResult};
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use lurker_core_contract::error::{ErrorCode, Failure};

pub(super) fn decode(
    result: FfiStringResult,
    expected: SurfaceKind,
) -> Result<SurfaceSnapshot, Failure> {
    if result.status.code != FfiErrorCode::Ok {
        return Err(Failure::new(
            ErrorCode::NotReady,
            result
                .status
                .message
                .unwrap_or_else(|| "Android owner has not published a surface snapshot".to_owned()),
            true,
        ));
    }
    let json = result.value.ok_or_else(|| {
        Failure::new(
            ErrorCode::NotReady,
            "Android owner returned no surface snapshot",
            true,
        )
    })?;
    let snapshot = serde_json::from_str::<SurfaceSnapshot>(&json).map_err(|error| {
        Failure::new(
            ErrorCode::Internal,
            format!("Android owner snapshot could not be decoded: {error}"),
            true,
        )
    })?;
    if snapshot.surface != expected || snapshot.capabilities.host != HostKind::Android {
        return Err(Failure::new(
            ErrorCode::NotReady,
            "Android owner snapshot does not match this surface",
            true,
        ));
    }
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire(surface: SurfaceKind, host: HostKind) -> FfiStringResult {
        let mut snapshot =
            SurfaceSnapshot::unavailable(surface, host, Failure::unsupported("fixture"));
        snapshot.revision = 19;
        FfiStringResult::ok(Some(serde_json::to_string(&snapshot).unwrap()))
    }

    #[test]
    fn each_android_client_requires_its_own_owner_projection() {
        for surface in [SurfaceKind::NshAndroid, SurfaceKind::SlintAndroid] {
            let value = decode(wire(surface, HostKind::Android), surface).unwrap();
            assert_eq!(value.surface, surface);
            assert_eq!(value.revision, 19);
            assert!(decode(wire(surface, HostKind::Desktop), surface).is_err());
            assert!(decode(wire(SurfaceKind::NshDesktop, HostKind::Android), surface).is_err());
            assert!(decode(FfiStringResult::ok(None), surface).is_err());
            assert!(decode(FfiStringResult::ok(Some("bad json".into())), surface).is_err());
        }
        assert!(
            decode(
                wire(SurfaceKind::SlintAndroid, HostKind::Android),
                SurfaceKind::NshAndroid
            )
            .is_err()
        );
    }
}
