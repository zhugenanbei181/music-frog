//! Selected Concord asset diagnostics. Do not start an executable or validate
//! a runtime profile just to observe availability.

use infiltrator_composition::concord::binary::ConcordBinary;
use infiltrator_core::doctor::{BinaryAvailability, DoctorStatus, SelectedBinaryProbe};
use lurker_core_contract::identity::EngineId;
use std::future::Future;
use std::pin::Pin;
#[cfg(unix)]
use tokio::fs::metadata;

pub(super) struct ConcordBinaryProbe(pub(super) ConcordBinary);

impl SelectedBinaryProbe for ConcordBinaryProbe {
    fn engine_id(&self) -> EngineId {
        EngineId::concord()
    }

    fn observe(&self) -> Pin<Box<dyn Future<Output = BinaryAvailability> + Send + '_>> {
        Box::pin(async move {
            let selection = match self.0.resolve().await {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{create_dir_all, read, write};

    #[tokio::test]
    async fn wrong_concord_digest_is_a_failing_diagnostic() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let probe = ConcordBinaryProbe(ConcordBinary::new(root.path().canonicalize()?));
        let Ok(path) = probe.0.path() else {
            assert_eq!(probe.observe().await.status, DoctorStatus::Fail);
            return Ok(());
        };
        create_dir_all(path.parent().unwrap())?;
        write(&path, b"inert synthetic bytes, not an executable")?;
        let result = probe.observe().await;
        assert_eq!(result.status, DoctorStatus::Fail);
        assert!(result.summary.contains("Concord"));
        assert!(
            result
                .hint
                .as_deref()
                .is_some_and(|hint| hint.contains("Concord binary SHA-256 mismatch"))
        );
        assert_eq!(read(path)?, b"inert synthetic bytes, not an executable");
        Ok(())
    }
}
