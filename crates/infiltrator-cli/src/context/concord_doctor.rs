//! CLI regression for a wrong digest in the shared passive asset check.
#[cfg(test)]
mod tests {
    use infiltrator_composition::concord::binary::ConcordBinary;
    use infiltrator_contract::doctor::DoctorStatus;
    use infiltrator_ports::doctor::SelectedBinaryProbe;
    use std::fs::{create_dir_all, read, write};

    #[tokio::test]
    async fn wrong_concord_digest_is_a_failing_diagnostic() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let probe = ConcordBinary::new(root.path().canonicalize()?);
        let Ok(path) = probe.path() else {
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
