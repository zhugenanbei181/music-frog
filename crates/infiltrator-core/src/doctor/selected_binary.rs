//! Resolve the product selection before using a host-bound optional asset probe.
//! A malformed record or a different engine is not evidence about Mihomo.
use super::{ActiveProfileObservation, DoctorCheckMeta, DoctorCheckResult, DoctorEnv, checks};
use infiltrator_contract::doctor::DoctorStatus;
use infiltrator_ports::doctor::{BinaryAvailability, SelectedBinaryProbe};

pub(super) async fn check(
    env: &DoctorEnv,
    meta: &DoctorCheckMeta,
    probe: &dyn SelectedBinaryProbe,
) -> DoctorCheckResult {
    let evidence = match env.active_profile_observation().await {
        Ok(
            ActiveProfileObservation::Unselected
            | ActiveProfileObservation::SelectedForMihomo { .. },
        ) => {
            return checks::check_binary_available(env).await;
        }
        Ok(ActiveProfileObservation::SelectedForAnotherEngine { engine_id })
            if engine_id == probe.engine_id() =>
        {
            probe.observe().await
        }
        Ok(ActiveProfileObservation::SelectedForAnotherEngine { engine_id }) => {
            BinaryAvailability {
                status: DoctorStatus::Skip,
                summary: format!(
                    "No read-only binary check is registered on this host for selected engine '{}'",
                    engine_id.as_str()
                ),
                detail: None,
                hint: None,
            }
        }
        Err(_) => BinaryAvailability {
            status: DoctorStatus::Fail,
            summary:
                "Cannot read the active profile selection to determine which engine binary to check"
                    .into(),
            // Selection errors can contain arbitrary raw document text. Do not
            // echo it or recommend changing files belonging to another engine.
            detail: None,
            hint: None,
        },
    };
    DoctorCheckResult {
        id: meta.id.to_owned(),
        category: meta.category.to_owned(),
        status: evidence.status,
        summary: evidence.summary,
        detail: evidence.detail,
        hint: evidence.hint,
    }
}
