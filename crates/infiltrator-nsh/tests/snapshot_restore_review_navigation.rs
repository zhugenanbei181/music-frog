//! test-intent: behavior
//! Mount the real Sync and Editor controls over a synthetic, read-only owner.
//! A genuine Prepare result opens the review, but these tests never press Restore.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::profile_document::ProfileDocumentSnapshot;
use infiltrator_contract::profile_editor_read::{
    ProfileEditorReadSnapshot, ProfileEditorSnapshot, ProfileReadStatus,
};
use infiltrator_contract::snapshot_history::{
    SNAPSHOT_DEFAULT_KEEP, SnapshotEntry, SnapshotHistorySnapshot,
};
use infiltrator_contract::snapshot_restore::{
    SnapshotRestoreIdentity, SnapshotRestoreReview, SnapshotRestoreTarget,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{
    ProfileSnapshot, ProfilesPageSnapshot, SurfaceSnapshot,
};
use infiltrator_contract::sync::SyncStatus;
use infiltrator_contract::sync_snapshot::{SnapshotItemSnapshot, SyncPageSnapshot};
use infiltrator_domain::myers_diff::compute_diff;
use infiltrator_domain::profile_source::hash_document_bytes;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::{PageData, PageStatus};
use lurker_core_contract::profile_document_identity::{
    ProfileDocumentIdentity, ProfileDocumentRevision, ProfileDocumentSourceIdentity,
    ProfileDocumentSourceKind, ProfileFormatId, ProfileId, ProfileSchemaVersion,
    ProfileSidecarRevision, ProfileSourceId, ProfileWorkspaceIdentity,
};
use lurker_core_contract::profile_protection::ProfileWriteProtection;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(3);
const PROFILE: &str = "synthetic-review-profile";
const SNAPSHOT_ID: &str = "synthetic-opaque-review-snapshot";
const BEFORE: &str = "mixed-port: 7890\n";
const AFTER: &str = "mixed-port: 7891\n";
const REVIEW_BUTTON: &str = "text:Review snapshot";
const REVIEW_TITLE: &str = "text:Review snapshot restoration";
const CONFIRM: &str = "text:Restore profile";
const SYNC_BODY: &str = "id:sync-summary";
const REPLACEMENT_ACCOUNT: &str = "Account: replacement-scope-fixture";
const HISTORY_FAILURE: &str = "fixture withheld the local snapshot inventory";
const HISTORY_NOTICE: &str =
    "text:Snapshot history unavailable: fixture withheld the local snapshot inventory";
static MOUNT: Mutex<()> = Mutex::new(());

fn target() -> SnapshotRestoreTarget {
    SnapshotRestoreTarget {
        profile: PROFILE.into(),
        snapshot_id: SNAPSHOT_ID.into(),
    }
}

fn document_load() -> CommandIntent {
    CommandIntent::LoadProfileDocument {
        profile: Some(PROFILE.into()),
    }
}

fn history_load() -> CommandIntent {
    CommandIntent::LoadSnapshotHistory {
        profile: Some(PROFILE.into()),
        keep: SNAPSHOT_DEFAULT_KEEP,
    }
}

fn prepare() -> CommandIntent {
    CommandIntent::PrepareSnapshotRestore { target: target() }
}

fn workspace() -> ProfileWorkspaceIdentity {
    ProfileWorkspaceIdentity::new(
        ProfileDocumentIdentity::new(
            ProfileId::new(PROFILE).unwrap(),
            EngineId::mihomo(),
            ProfileDocumentSourceIdentity::new(
                ProfileDocumentSourceKind::Local,
                ProfileSourceId::new("synthetic-review-source").unwrap(),
            ),
            ProfileDocumentRevision::new(hash_document_bytes(BEFORE)).unwrap(),
            ProfileFormatId::new("mihomo-yaml").unwrap(),
            ProfileSchemaVersion::new(1).unwrap(),
        ),
        ProfileSidecarRevision::Absent,
    )
}

fn review() -> SnapshotRestoreReview {
    SnapshotRestoreReview {
        identity: SnapshotRestoreIdentity {
            owner: 21,
            sequence: 1,
            snapshot_hash: hash_document_bytes(AFTER),
            workspace_identity: workspace(),
        },
        target: target(),
        before_yaml: BEFORE.into(),
        restored_yaml: AFTER.into(),
        difference: compute_diff(BEFORE, AFTER, PROFILE, PROFILE).with_source_path(SNAPSHOT_ID),
    }
}

fn history() -> SnapshotHistorySnapshot {
    let mut history = SnapshotHistorySnapshot::empty(PROFILE);
    history.entries.push(SnapshotEntry {
        id: SNAPSHOT_ID.into(),
        file_name: "synthetic-preview.yaml".into(),
        timestamp_millis: 0,
        sha256: hash_document_bytes(AFTER),
        is_newest: true,
        is_duplicate: false,
    });
    history
}

fn snapshot() -> SurfaceSnapshot {
    let mut state = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic preview fixture"),
    );
    state.language_settings.preference = Some(LanguagePreference::English);
    state.revision = 10;
    state.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("synthetic-restore-activation").unwrap(),
        None,
    ));
    state.core.generation = 7;
    state.core.session_token = Some(SessionToken::new(11));
    state.core.lifecycle = CoreLifecycle::Running;
    state.core.failure = None;
    state.pages.sync = PageData::ready(SyncPageSnapshot {
        status: SyncStatus::Configured,
        server_url: String::new(),
        username: "original-scope-fixture".into(),
        last_sync: None,
        auto_sync: false,
        conflict: None,
        snapshots: vec![SnapshotItemSnapshot {
            profile: PROFILE.into(),
            id: SNAPSHOT_ID.into(),
            timestamp: "1970-01-01T00:00:00Z".into(),
            device: "synthetic history row".into(),
            size_bytes: None,
        }],
        history_status: PageStatus::Ready,
    });
    state.pages.profiles = PageData::ready(ProfilesPageSnapshot {
        profiles: vec![ProfileSnapshot {
            id: PROFILE.into(),
            name: "Restore review fixture".into(),
            url: String::new(),
            updated_at: String::new(),
            upload_bytes: None,
            download_bytes: None,
            total_bytes: None,
            is_active: true,
            user_agent: String::new(),
            insecure_skip_verify: false,
            etag: None,
            last_modified: None,
            has_backup: false,
            cron_expression: None,
            auto_update_enabled: false,
            update_interval_hours: None,
            next_update: None,
            auto_reload_core: false,
            filter: Default::default(),
            filter_source: Err(Failure::unsupported("local preview fixture")),
            write_protection: ProfileWriteProtection::Editable,
        }],
        auto_update_interval_hours: 0,
        updating: false,
        aggregation: None,
        aggregation_templates: Vec::new(),
        aggregation_templates_available: false,
        snapshot_history: Some(history()),
        apply_transaction: None,
        named_overrides: Default::default(),
    });
    let identity = workspace();
    state.profile_editor = ProfileEditorSnapshot {
        document: Some(ProfileDocumentSnapshot::new(
            identity.clone(),
            BEFORE,
            ProfileWriteProtection::Editable,
        )),
        read: ProfileEditorReadSnapshot {
            profile: Some(PROFILE.into()),
            observed_workspace_identity: Some(identity.clone()),
            verified_workspace_identity: Some(identity),
            document: ProfileReadStatus::Ready,
            ..Default::default()
        },
        options: None,
        snapshot_history: Some(history()),
    };
    state
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    requests: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the mounted application must send the rendered scope")
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let request_id = {
            let mut requests = self.requests.lock().unwrap();
            requests.push((scope.clone(), intent.clone()));
            RequestId::new(requests.len() as u64)
        };
        let state = self.snapshot.lock().unwrap();
        assert_eq!(scope, state.core.scope());
        let output = if intent == prepare() {
            CommandOutput::SnapshotRestorePrepared(Box::new(review()))
        } else if intent == document_load() {
            CommandOutput::ProfileDocumentLoaded(Box::new(
                state.profile_editor.document.clone().unwrap(),
            ))
        } else if intent == history_load() {
            CommandOutput::SnapshotHistoryLoaded(history())
        } else {
            // Includes either phase of any real restore or any sync transfer.
            panic!("this read-only UI rehearsal cannot invoke {intent:?}");
        };
        Ok(CommandResult::Produced {
            request_id,
            output: Box::new(output),
        })
    }
}

fn pressable_confirm(screen: &Screen) -> bool {
    screen.press_target(CONFIRM).unwrap().is_some()
}

struct Fixture {
    app: Headless,
    owner: Arc<Owner>,
    original_scope: CoreScope,
    _mount: MutexGuard<'static, ()>,
}

impl Fixture {
    fn new() -> Self {
        let mount = MOUNT.lock().unwrap_or_else(|error| error.into_inner());
        let observed = snapshot();
        let original_scope = observed.core.scope().unwrap();
        let owner = Arc::new(Owner {
            snapshot: Mutex::new(observed),
            requests: Mutex::new(Vec::new()),
        });
        queue_host(owner.clone());
        let mut config = EngineConfig::new(Root::of::<App>());
        config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
        config.environment.os = Os::Linux;
        config.environment.idiom = Idiom::Desktop;
        let mut app = Headless::start(config).unwrap();
        app.wait_for("id:shell-workspace").unwrap();
        assert!(app.window_state("main").unwrap().unwrap().visible);
        app.set_viewport(Size {
            width: px(1180.0),
            height: px(960.0),
        })
        .unwrap();
        Self {
            app,
            owner,
            original_scope,
            _mount: mount,
        }
    }

    fn open_sync(&mut self) {
        self.app.wait_for("id:shell-side-settings").unwrap();
        self.app.press("id:shell-side-settings").unwrap();
        self.app.wait_for("id:settings-link-cmd_nav_sync").unwrap();
        self.app.press("id:settings-link-cmd_nav_sync").unwrap();
        self.app.wait_for(SYNC_BODY).unwrap();
    }

    fn open_editor_history(&mut self) {
        self.app.wait_for("id:shell-side-profiles").unwrap();
        self.app.press("id:shell-side-profiles").unwrap();
        self.app
            .wait_for(&format!("id:profile-activate-{PROFILE}"))
            .unwrap();
        self.app.wait_for("text:Edit").unwrap();
        self.app.press("text:Edit").unwrap();
        self.app.wait_for("text:Config Editor").unwrap();
        self.app.wait_for("text:Profile history").unwrap();
        self.app.press("text:Profile history").unwrap();
    }

    fn prepare_in_visible_history(&mut self) {
        self.app.wait_for(REVIEW_BUTTON).unwrap();
        self.app.press(REVIEW_BUTTON).unwrap();
        self.expect_current_review();
    }

    fn expect_current_review(&mut self) {
        self.app.wait_for(REVIEW_TITLE).unwrap();
        self.app
            .wait_until(
                "the exact prepared review and its available control",
                WAIT,
                |screen| {
                    // The review publishes each fact in its own field, so
                    // each is asserted where it appears instead of requiring
                    // all three inside one glued sentence.
                    pressable_confirm(screen) && {
                        let shows = |needle: &str| {
                            screen.layout_nodes().iter().any(|node| {
                                !node.hidden
                                    && node.text.as_ref().is_some_and(|view| {
                                        view.text.visible_text().contains(needle)
                                    })
                            })
                        };
                        shows(SNAPSHOT_ID) && shows(BEFORE.trim()) && shows(AFTER.trim())
                    }
                },
            )
            .unwrap();
    }

    fn owner_update(&self, update: impl FnOnce(&mut SurfaceSnapshot)) {
        let mut state = self.owner.snapshot.lock().unwrap();
        update(&mut state);
        state.revision += 1;
    }

    fn expect_requests(&self, intents: impl IntoIterator<Item = CommandIntent>) {
        let expected: Vec<_> = intents
            .into_iter()
            .map(|intent| (Some(self.original_scope.clone()), intent))
            .collect();
        assert_eq!(
            *self.owner.requests.lock().unwrap(),
            expected,
            "navigation and owner changes may not send a Restore"
        );
    }

    fn expect_unavailable_confirm(&mut self, context: &str) {
        self.app
            .wait_until("the previous Restore affordance retires", WAIT, |screen| {
                !pressable_confirm(screen)
            })
            .unwrap_or_else(|error| panic!("{context}: {error}"));
        self.expect_requests([prepare()]);
    }
}

#[test]
fn the_same_scope_review_follows_the_user_from_editor_history_into_sync() {
    let mut fixture = Fixture::new();
    fixture.open_editor_history();
    fixture.prepare_in_visible_history();
    fixture.expect_requests([document_load(), history_load(), prepare()]);

    fixture.open_sync();
    fixture.expect_current_review();
    fixture.expect_requests([document_load(), history_load(), prepare()]);
}

#[test]
fn a_prepared_review_cannot_offer_restore_to_a_replacement_core_scope() {
    let mut fixture = Fixture::new();
    fixture.open_sync();
    fixture.prepare_in_visible_history();
    fixture.expect_requests([prepare()]);
    fixture.owner_update(|state| {
        // Keep the exact same host, instance, profile, workspace and snapshot
        // in both readbacks. Only the live activation changes.
        state.core.generation += 1;
        state.core.session_token = Some(SessionToken::new(12));
        state.pages.sync.data.as_mut().unwrap().username = "replacement-scope-fixture".into();
    });
    assert_ne!(
        fixture.owner.snapshot.lock().unwrap().core.scope().as_ref(),
        Some(&fixture.original_scope)
    );
    fixture
        .app
        .wait_for(&format!("text:{REPLACEMENT_ACCOUNT}"))
        .unwrap();
    assert!(fixture.app.screen().matches(SYNC_BODY).unwrap());
    fixture.expect_requests([prepare()]);
    fixture.expect_unavailable_confirm(
        "the retired Core's review is still pressable after the observed switch",
    );
}

#[test]
fn a_prepared_sync_review_cannot_offer_restore_from_failed_history() {
    let mut fixture = Fixture::new();
    fixture.open_sync();
    fixture.prepare_in_visible_history();
    fixture.owner_update(|state| {
        // Leave the main Sync page Ready, same scope, same cached row.
        let sync = state.pages.sync.data.as_mut().unwrap();
        sync.history_status = PageStatus::Failed {
            failure: Failure::new(ErrorCode::Storage, HISTORY_FAILURE, true),
        };
        assert_eq!(sync.snapshots[0].id, SNAPSHOT_ID);
    });
    fixture.app.wait_for(HISTORY_NOTICE).unwrap();
    assert!(fixture.app.screen().matches(SYNC_BODY).unwrap());
    assert!(!fixture.app.screen().matches(REVIEW_BUTTON).unwrap());
    fixture.expect_requests([prepare()]);
    fixture.expect_unavailable_confirm(
        "the old review is still pressable after its visible history Failed",
    );
}

#[path = "snapshot_restore_review_navigation/authority.rs"]
mod authority;

#[path = "snapshot_restore_review_navigation/workspace_revision.rs"]
mod workspace_revision;
