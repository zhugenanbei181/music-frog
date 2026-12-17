//! test-intent: behavior
//! Reproduce the Editor History command/readback seam using the actual
//! Desktop Core command dispatcher and ProductSurfaceReader. Only the
//! process and storage adapters are in memory; no SurfaceSnapshot is edited.

use async_trait::async_trait;
use infiltrator_application::command_application::CommandApplication;
use infiltrator_application::core_application::CoreApplication;
use infiltrator_application::profile_application::ProfileApplication;
use infiltrator_application::settings_application::SettingsApplication;
use infiltrator_application::snapshot_application::SnapshotApplication;
use infiltrator_composition::surface_reader::ProductSurfaceReader;
use infiltrator_composition::tokio_application_runtime;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::core_identity::CoreCommandRequest;
use infiltrator_contract::profile_editor_read::ProfileReadStatus;
use infiltrator_contract::snapshot_history::{SNAPSHOT_DEFAULT_KEEP, SnapshotHistorySnapshot};
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_domain::snapshots::{SnapshotMeta, content_hash};
use infiltrator_ports::profile_store::ProfileStore;
use infiltrator_ports::snapshot_store::SnapshotStore;
use infiltrator_ports::surface::SurfaceReader;
use infiltrator_test_support::core_process_fixtures::CoreCaptureProcess;
use infiltrator_test_support::language_choice_fixtures::LanguageCaptureStore;
use infiltrator_test_support::profile_store_fixtures::{
    CAPTURE_LARGE_PROFILE, CAPTURE_PROFILE, ProfileStoreCapture,
};
use lurker_core_contract::identity::{CoreScope, EngineId};
use lurker_core_contract::page::{PageStatus, SurfaceOrigin};
use lurker_core_ports::error::PortError;
use mihomo_config::profile_document_codec::MihomoProfileConfigurationCodec;
use std::path::Path;
use std::sync::Arc;

const ACTIVE: &str = CAPTURE_PROFILE;
const EDITED: &str = CAPTURE_LARGE_PROFILE;
const ACTIVE_SNAPSHOT: &str = "/memory/snapshots/capture-profile/active.yaml";
const EDITED_SNAPSHOT: &str = "/memory/snapshots/capture-large-profile/edited.yaml";

struct HistoryOnly;

#[async_trait]
impl SnapshotStore for HistoryOnly {
    fn engine_id(&self) -> EngineId {
        EngineId::mihomo()
    }

    async fn list(&self, profile: &str) -> Result<Vec<SnapshotMeta>, PortError> {
        let (path, content) = match profile {
            ACTIVE => (ACTIVE_SNAPSHOT, "mode: rule\n"),
            EDITED => (EDITED_SNAPSHOT, "mode: global\n"),
            _ => return Err(PortError::NotFound(profile.into())),
        };
        Ok(vec![SnapshotMeta {
            profile: profile.into(),
            path: path.into(),
            timestamp: Default::default(),
            sha256: content_hash(content.as_bytes()),
        }])
    }

    async fn save(&self, _: &str, _: &str) -> Result<SnapshotMeta, PortError> {
        panic!("the history-read test does not create a backup");
    }

    async fn read(&self, _: &str, _: &Path) -> Result<String, PortError> {
        panic!("listing history must not open snapshot content");
    }

    async fn delete(&self, _: &str, _: &Path) -> Result<(), PortError> {
        panic!("the history-read test does not prune or delete a backup");
    }
}

async fn execute(
    core: &CoreApplication,
    scope: &CoreScope,
    intent: CommandIntent,
) -> CommandOutput {
    let terminal = core
        .execute_scoped(CoreCommandRequest {
            scope: scope.clone(),
            intent: intent.clone(),
        })
        .await;
    assert_eq!(terminal.scope.as_ref(), Some(scope));
    terminal
        .result
        .into_output()
        .unwrap_or_else(|failure| panic!("fixture command {intent:?} failed: {failure:?}"))
}

async fn load_history(
    core: &CoreApplication,
    scope: &CoreScope,
    profile: Option<&str>,
) -> SnapshotHistorySnapshot {
    execute(
        core,
        scope,
        CommandIntent::LoadSnapshotHistory {
            profile: profile.map(str::to_owned),
            keep: SNAPSHOT_DEFAULT_KEEP,
        },
    )
    .await
    .into_snapshot_history()
    .unwrap()
}

fn assert_active_history(snapshot: &SurfaceSnapshot, expected: &SnapshotHistorySnapshot) {
    assert_eq!(snapshot.surface, SurfaceKind::NshDesktop);
    assert_eq!(snapshot.origin, SurfaceOrigin::Live);
    assert_eq!(snapshot.pages.sync.status, PageStatus::Ready);
    let sync = snapshot.pages.sync.data.as_ref().unwrap();
    assert_eq!(sync.history_status, PageStatus::Ready);
    let [active] = sync.snapshots.as_slice() else {
        panic!("Sync must have only the active profile's snapshot");
    };
    assert_eq!(active.profile, ACTIVE);
    assert_eq!(active.id, ACTIVE_SNAPSHOT);
    assert_eq!(snapshot.pages.profiles.status, PageStatus::Ready);
    let profiles = snapshot.pages.profiles.data.as_ref().unwrap();
    assert_eq!(profiles.snapshot_history.as_ref(), Some(expected));
}

#[tokio::test]
async fn explicit_inactive_editor_history_reaches_desktop_readback_without_retargeting_sync() {
    let profiles_store = Arc::new(ProfileStoreCapture::new());
    let active_reference = profiles_store
        .read_active_profile_reference()
        .await
        .unwrap();
    assert_eq!(profiles_store.get_current().await.unwrap(), ACTIVE);
    let profile = ProfileApplication::new(profiles_store.clone())
        .with_document_codec(Arc::new(MihomoProfileConfigurationCodec::new()));
    let snapshots = SnapshotApplication::new(profiles_store.clone(), Arc::new(HistoryOnly));
    let process = Arc::new(CoreCaptureProcess::default());
    let core = Arc::new(CoreApplication::new(
        process.clone(),
        process.clone(),
        tokio_application_runtime().unwrap(),
    ));
    core.install_command_handler(Arc::new(
        CommandApplication::new()
            .with_profile(profile.clone())
            .with_snapshots(snapshots.clone()),
    ));
    let reader =
        ProductSurfaceReader::new(core.clone(), SurfaceKind::NshDesktop, HostKind::Desktop)
            .with_profiles(profile)
            .with_snapshots(snapshots.clone())
            .with_settings(SettingsApplication::new(Arc::new(
                LanguageCaptureStore::default(),
            )));
    let scope = core.snapshot().scope().unwrap();

    // This is the current-profile branch the Sync refresh uses when omitting
    // an explicit profile. Keep A's history in the same owner's map.
    let a = load_history(&core, &scope, None).await;
    assert_eq!(a.profile, ACTIVE);
    assert_eq!(a.entries[0].id, ACTIVE_SNAPSHOT);
    let initial = reader.read().await.unwrap();
    assert_active_history(&initial, &a);
    assert!(initial.profile_editor.snapshot_history.is_none());

    // The actual Editor picker first selects the document, then its History
    // tab asks for that explicit profile. Neither means "activate profile".
    let document = execute(
        &core,
        &scope,
        CommandIntent::LoadProfileDocument {
            profile: Some(EDITED.into()),
        },
    )
    .await
    .into_profile_document()
    .unwrap();
    assert_eq!(
        document.workspace_identity.document.profile_id.as_str(),
        EDITED
    );
    let uncached = reader.read().await.unwrap();
    assert_active_history(&uncached, &a);
    assert_eq!(
        uncached.profile_editor.read.verified_workspace(),
        Some(&document.workspace_identity)
    );
    assert!(
        uncached.profile_editor.snapshot_history.is_none(),
        "a selected but not-yet-observed B must not inherit A's cached history"
    );

    let b = load_history(&core, &scope, Some(EDITED)).await;
    assert_eq!(b.profile, EDITED);
    assert_eq!(b.entries[0].id, EDITED_SNAPSHOT);
    assert_eq!(snapshots.history_observation(EDITED), Some(b.clone()));
    assert_eq!(snapshots.history_observation(ACTIVE).as_ref(), Some(&a));

    let observed = reader.read().await.unwrap();
    assert_active_history(&observed, &a);
    assert_eq!(observed.core.scope().as_ref(), Some(&scope));
    assert_eq!(
        observed.profile_editor.read.profile.as_deref(),
        Some(EDITED)
    );
    assert_eq!(
        observed.profile_editor.read.document,
        ProfileReadStatus::Ready
    );
    assert_eq!(
        observed
            .profile_editor
            .read
            .verified_workspace_identity
            .as_ref(),
        Some(&document.workspace_identity)
    );
    assert_eq!(observed.profile_editor.snapshot_history.as_ref(), Some(&b));
    assert_eq!(
        observed.profile_editor.verified_snapshot_history(),
        Some(&b)
    );

    // Model a separate actor replacing only B's bytes in the in-memory
    // fixture. The same ID is insufficient while the previously observed
    // document identity no longer matches the freshly verified workspace.
    profiles_store
        .save_inactive_profile(
            EDITED,
            "mode: global
mixed-port: 7899
",
        )
        .await
        .unwrap();
    let unverified = reader.read().await.unwrap();
    assert_active_history(&unverified, &a);
    assert_eq!(
        unverified.profile_editor.read.profile.as_deref(),
        Some(EDITED)
    );
    assert_eq!(
        unverified
            .profile_editor
            .read
            .observed_workspace_identity
            .as_ref(),
        Some(&document.workspace_identity)
    );
    assert!(
        unverified
            .profile_editor
            .read
            .verified_workspace_identity
            .as_ref()
            .is_some_and(|workspace| workspace != &document.workspace_identity)
    );
    assert!(unverified.profile_editor.snapshot_history.is_none());

    execute(
        &core,
        &scope,
        CommandIntent::LoadProfileDocument {
            profile: Some(ACTIVE.into()),
        },
    )
    .await
    .into_profile_document()
    .unwrap();
    let switched = reader.read().await.unwrap();
    assert_active_history(&switched, &a);
    assert_eq!(
        switched.profile_editor.verified_snapshot_history(),
        Some(&a)
    );
    assert_eq!(profiles_store.get_current().await.unwrap(), ACTIVE);
    assert_eq!(
        profiles_store
            .read_active_profile_reference()
            .await
            .unwrap(),
        active_reference
    );
    assert_eq!(process.start_count(), 0);
    core.close().await.unwrap();
}
