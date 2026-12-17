//! One observed selection and its native catalog for one read-only command.
use super::Runtime;
use infiltrator_application::profile_application::ProfileApplication;
use infiltrator_composition::profile_catalog_read;
use infiltrator_domain::profiles::ProfileInfo;
use infiltrator_platform::defaults::DefaultCredentialStore;
use lurker_core_contract::active_profile_reference::{
    ActiveProfileReference, ActiveProfileReferenceRevision, ActiveProfileReferenceState,
};
use lurker_core_contract::identity::EngineId;
use std::path::{Path, PathBuf};

enum ObservedRead {
    Unselected(ActiveProfileReferenceRevision),
    Selected {
        reference: ActiveProfileReference,
        path: PathBuf,
    },
}

pub(crate) struct ReadCatalog {
    profiles: ProfileApplication,
    observed: ObservedRead,
}

impl Runtime {
    pub(crate) async fn profile_read_catalog(&self) -> anyhow::Result<ReadCatalog> {
        let fallback = self.config_manager()?.shared_engine_profile_store();
        let observed = ProfileApplication::new(fallback.clone())
            .active_profile_reference()
            .await?;
        let engine = match &observed {
            ActiveProfileReferenceState::Selected(reference) => reference.engine_id.clone(),
            ActiveProfileReferenceState::Unselected { .. } => EngineId::mihomo(),
        };
        let store =
            profile_catalog_read::for_engine(fallback, &engine, DefaultCredentialStore::default())?;
        let observed = match observed {
            ActiveProfileReferenceState::Selected(reference) => ObservedRead::Selected {
                path: store.layout().profile_document_path(
                    store.config_dir(),
                    reference.profile_id.as_str(),
                    store.document_extension().as_str(),
                ),
                reference,
            },
            ActiveProfileReferenceState::Unselected { revision } => {
                ObservedRead::Unselected(revision)
            }
        };
        Ok(ReadCatalog {
            profiles: ProfileApplication::new(store),
            observed,
        })
    }
}

impl ReadCatalog {
    pub(crate) fn current(&self) -> anyhow::Result<(&ActiveProfileReference, &Path)> {
        match &self.observed {
            ObservedRead::Selected { reference, path } => Ok((reference, path)),
            ObservedRead::Unselected(_) => {
                anyhow::bail!("no product-wide active profile is selected")
            }
        }
    }

    pub(crate) async fn list(&self) -> anyhow::Result<Vec<ProfileInfo>> {
        let profiles = self.profiles.list_profiles().await?;
        self.confirm_selection().await?;
        Ok(profiles)
    }

    pub(crate) async fn content(&self, name: &str) -> anyhow::Result<String> {
        // Do not load subscriptions or credentials from the rest of the catalog
        // merely to read the requested document.
        let content = self.profiles.store().load(name).await?;
        self.confirm_selection().await?;
        Ok(content)
    }

    // Do not emit the old catalog if another legitimate selection changed
    // during a possibly slow document or inventory read (including A→B→A).
    async fn confirm_selection(&self) -> anyhow::Result<()> {
        let matches = match (
            &self.observed,
            self.profiles.active_profile_reference().await?,
        ) {
            (
                ObservedRead::Selected { reference, .. },
                ActiveProfileReferenceState::Selected(current),
            ) => reference == &current,
            (
                ObservedRead::Unselected(expected),
                ActiveProfileReferenceState::Unselected { revision },
            ) => expected == &revision,
            _ => false,
        };
        if !matches {
            anyhow::bail!("active profile selection changed during the read; retry the command");
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "profile_read_test.rs"]
mod tests;
