use super::*;
use crate::traffic_history_application::TrafficHistoryApplication;

pub(super) fn install_traffic_history_application(
    application: &CoreApplication,
    owner: TrafficHistoryApplication,
) -> Result<(), Failure> {
    let mut slot = application
        .inner
        .traffic_history
        .write()
        .expect("traffic history application lock");
    if application.inner.closed.load(Ordering::Acquire) {
        return Err(closed_failure());
    }
    if slot.is_some() {
        return Err(Failure::new(
            ErrorCode::InvalidState,
            "traffic history application is already installed for this Core owner",
            false,
        ));
    }
    *slot = Some(owner);
    Ok(())
}

pub(super) fn traffic_history_application(
    application: &CoreApplication,
) -> Option<TrafficHistoryApplication> {
    application
        .inner
        .traffic_history
        .read()
        .expect("traffic history application lock")
        .clone()
}
