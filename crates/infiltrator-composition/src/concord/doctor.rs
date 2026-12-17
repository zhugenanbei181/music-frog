//! Shared passive availability check for the pinned Concord executable.
//! The Doctor owns selected-engine routing; the driver owns target and digest
//! verification. Neither desktop nor CLI should start the asset to inspect it.
use super::binary::ConcordBinary;
use infiltrator_contract::doctor::DoctorStatus;
use infiltrator_ports::doctor::{BinaryAvailability, SelectedBinaryProbe};
use lurker_core_contract::identity::EngineId;
use std::future::Future;
use std::pin::Pin;
#[cfg(unix)]
use tokio::fs::metadata;

impl SelectedBinaryProbe for ConcordBinary {
    fn engine_id(&self) -> EngineId {
        EngineId::concord()
    }

    fn observe(&self) -> Pin<Box<dyn Future<Output = BinaryAvailability> + Send + '_>> {
        Box::pin(async move {
            let selection = match self.resolve().await {
                Ok(selection) => selection,
                Err(error) => {
                    return BinaryAvailability {
                        status: DoctorStatus::Fail,
                        summary: "Pinned Concord binary is unavailable".into(),
                        detail: None,
                        hint: Some(error.to_string()),
                    };
                }
            };

            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let path = &selection.binary_path;
                match metadata(path).await {
                    Ok(metadata)
                        if metadata.is_file() && metadata.permissions().mode() & 0o111 != 0 => {}
                    Ok(_) => {
                        return BinaryAvailability {
                            status: DoctorStatus::Fail,
                            summary: "Pinned Concord binary is not an executable regular file"
                                .into(),
                            detail: Some(path.display().to_string()),
                            hint: Some(format!(
                                "Check the file and its execute permissions: {}",
                                path.display()
                            )),
                        };
                    }
                    Err(error) => {
                        return BinaryAvailability {
                            status: DoctorStatus::Fail,
                            summary: "Pinned Concord binary could not be inspected".into(),
                            detail: None,
                            hint: Some(format!("Cannot inspect {}: {error}", path.display())),
                        };
                    }
                }
            }

            BinaryAvailability {
                status: DoctorStatus::Pass,
                summary: "Official Concord binary matches its pinned SHA-256".into(),
                detail: Some(selection.binary_path.display().to_string()),
                hint: None,
            }
        })
    }
}
