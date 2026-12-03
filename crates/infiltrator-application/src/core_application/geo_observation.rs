use super::*;
use crate::geo_observation_application::GeoObservationApplication;

pub(super) fn install_geo_observation_application(
    application: &CoreApplication,
    owner: GeoObservationApplication,
) -> Result<(), Failure> {
    let mut slot = application
        .inner
        .geo_observation
        .write()
        .expect("geo observation application lock");
    if application.inner.closed.load(Ordering::Acquire) {
        return Err(closed_failure());
    }
    if slot.is_some() {
        return Err(Failure::new(
            ErrorCode::InvalidState,
            "geo observation application is already installed for this Core owner",
            false,
        ));
    }
    *slot = Some(owner);
    Ok(())
}

pub(super) fn geo_observation_application(
    application: &CoreApplication,
) -> Option<GeoObservationApplication> {
    application
        .inner
        .geo_observation
        .read()
        .expect("geo observation application lock")
        .clone()
}
