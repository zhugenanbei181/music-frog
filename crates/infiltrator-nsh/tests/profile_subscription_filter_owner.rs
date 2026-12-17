//! test-intent: behavior
//! A real Profiles card's filter form over two synthetic Core activations.
//! The owner only records and applies typed filter intents in memory.

#[path = "profile_subscription_filter_owner/late_receipt.rs"]
mod late_receipt;

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::subscription_filter_result::{FilterReport, SubscriptionFilterApplied};
use infiltrator_contract::subscription_import::SubscriptionFilterDraft;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{
    ProfileSnapshot, ProfilesPageSnapshot, SurfaceSnapshot,
};
use infiltrator_domain::profile_source::hash_document_bytes;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::profile_document_identity::{
    ProfileDocumentIdentity, ProfileDocumentRevision, ProfileDocumentSourceIdentity,
    ProfileDocumentSourceKind, ProfileFormatId, ProfileId, ProfileSchemaVersion,
    ProfileSidecarRevision, ProfileSourceId, ProfileWorkspaceIdentity,
};
use lurker_core_contract::profile_protection::ProfileWriteProtection;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{Size, px};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

const WAIT: Duration = Duration::from_secs(4);
const ID: &str = "synthetic-filter-same-profile";
const FIRST: &str = "text:First filter fixture · Sub";
const REPLACEMENT: &str = "text:Replacement filter fixture · Sub";
const FILTER: &str = "text:Filter";
const INCLUDE: &str = "text:Include keywords (regex, comma-separated, empty = all)";
const APPLY: &str = "text:Apply Filter";
const CANCEL: &str = "text:Cancel";
const A_DRAFT: &str = "cedar";
const B_DRAFT: &str = "willow";
const APPLIED: &str = "text:Filter applied: 1/3 nodes passed, 0 renamed, 0 deduplicated";
static MOUNT: Mutex<()> = Mutex::new(());

fn workspace() -> ProfileWorkspaceIdentity {
    ProfileWorkspaceIdentity::new(
        ProfileDocumentIdentity::new(
            ProfileId::new(ID).unwrap(),
            EngineId::mihomo(),
            ProfileDocumentSourceIdentity::new(
                ProfileDocumentSourceKind::Subscription,
                ProfileSourceId::new("synthetic-filter-shared-source").unwrap(),
            ),
            ProfileDocumentRevision::new(hash_document_bytes("proxies: []\n")).unwrap(),
            ProfileFormatId::new("mihomo-yaml").unwrap(),
            ProfileSchemaVersion::new(1).unwrap(),
        ),
        ProfileSidecarRevision::Absent,
    )
}

fn filter_draft(include: &str) -> SubscriptionFilterDraft {
    SubscriptionFilterDraft {
        include: include.into(),
        ..Default::default()
    }
}

fn published() -> SurfaceSnapshot {
    let mut snapshot =
        SurfaceSnapshot::unavailable(SURFACE, HostKind::Desktop, Failure::unsupported("fixture"));
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.revision = 10;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("synthetic-filter-transport").unwrap(),
        None,
    ));
    snapshot.core.generation = 23;
    snapshot.core.session_token = Some(SessionToken::new(11));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.failure = None;
    snapshot.pages.profiles = PageData::ready(ProfilesPageSnapshot {
        profiles: vec![ProfileSnapshot {
            id: ID.into(),
            name: "First filter fixture".into(),
            url: "https://filter-fixture.example.test/catalog".into(),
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
            filter: SubscriptionFilterDraft::default(),
            filter_source: Ok(workspace()),
            write_protection: ProfileWriteProtection::RemoteSubscription,
        }],
        auto_update_interval_hours: 0,
        updating: false,
        aggregation: None,
        aggregation_templates: Vec::new(),
        aggregation_templates_available: false,
        snapshot_history: None,
        apply_transaction: None,
        named_overrides: Default::default(),
    });
    snapshot
}

struct Published {
    snapshot: SurfaceSnapshot,
    attempts: Vec<(Option<CoreScope>, CommandIntent)>,
}

struct Owner(Mutex<Published>);

impl Owner {
    fn replace_activation(&self) -> CoreScope {
        let mut state = self.0.lock().unwrap();
        let previous = state.snapshot.core.scope().unwrap();
        state.snapshot.revision += 1;
        state.snapshot.core.generation += 1;
        state.snapshot.core.session_token = Some(SessionToken::new(12));
        let card = &mut state
            .snapshot
            .pages
            .profiles
            .data
            .as_mut()
            .unwrap()
            .profiles[0];
        assert_eq!(card.id, ID);
        assert_eq!(card.filter_source, Ok(workspace()));
        assert!(card.filter.is_empty());
        card.name = "Replacement filter fixture".into();
        let scope = state.snapshot.core.scope().unwrap();
        assert_ne!(scope, previous);
        scope
    }
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.0.lock().unwrap().snapshot.clone())
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        self.submit_rendered(None, intent).await
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let mut state = self.0.lock().unwrap();
        // Count all attempts before the fake can reject anything. In
        // particular, it must not enforce the UI's draft-author boundary.
        state.attempts.push((scope.clone(), intent.clone()));
        let request_id = RequestId::new(state.attempts.len() as u64);
        assert_eq!(scope, state.snapshot.core.scope());
        let CommandIntent::SaveSubscriptionFilter {
            workspace_identity,
            filter,
        } = intent
        else {
            panic!("this mounted filter replay forbids all other host operations");
        };
        let card = &mut state
            .snapshot
            .pages
            .profiles
            .data
            .as_mut()
            .unwrap()
            .profiles[0];
        assert_eq!(card.filter_source, Ok(workspace_identity.clone()));
        let mut applied = workspace_identity;
        applied.sidecar_revision = ProfileSidecarRevision::Present(
            ProfileDocumentRevision::new("synthetic-filter-after-apply").unwrap(),
        );
        card.filter = filter;
        card.filter_source = Ok(applied.clone());
        state.snapshot.revision += 1;
        Ok(CommandResult::Produced {
            request_id,
            output: Box::new(CommandOutput::SubscriptionFilterApplied(
                SubscriptionFilterApplied {
                    workspace_identity: applied,
                    report: FilterReport {
                        total_input: 3,
                        passed: 1,
                        ..Default::default()
                    },
                },
            )),
        })
    }
}

fn open_filter(app: &mut Headless) {
    app.press(FILTER).unwrap();
    app.wait_for(INCLUDE).unwrap();
    assert_eq!(app.screen().input_field_text(INCLUDE).unwrap(), Some(""));
}

fn draft(app: &mut Headless, include: &str) {
    app.type_text(INCLUDE, include).unwrap();
    assert_eq!(
        app.screen()
            .input_field_text(&format!("text:{include}"))
            .unwrap(),
        Some(include)
    );
    app.wait_for(APPLY).unwrap();
    assert!(app.screen().press_target(APPLY).unwrap().is_some());
}

fn open_draft_on_a() -> (MutexGuard<'static, ()>, Headless, Arc<Owner>) {
    let mount = MOUNT.lock().unwrap_or_else(|error| error.into_inner());
    let owner = Arc::new(Owner(Mutex::new(Published {
        snapshot: published(),
        attempts: Vec::new(),
    })));
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:shell-workspace").unwrap();
    app.set_viewport(Size {
        width: px(1180.0),
        height: px(960.0),
    })
    .unwrap();
    app.wait_for("id:shell-side-profiles").unwrap();
    app.press("id:shell-side-profiles").unwrap();
    app.wait_for(FIRST).unwrap();
    open_filter(&mut app);
    draft(&mut app, A_DRAFT);
    assert!(owner.0.lock().unwrap().attempts.is_empty());
    (mount, app, owner)
}

#[test]
fn subscription_filter_draft_cannot_be_applied_to_a_replacement_activation() {
    let (_mount, mut app, owner) = open_draft_on_a();
    owner.replace_activation();
    app.wait_for(REPLACEMENT).unwrap();
    app.wait_for_gone(FIRST, WAIT).unwrap();

    // Exercise the actual control only if it is still live. A correctly
    // retired control is not replaced with a direct submission.
    let stale_apply = app.screen().press_target(APPLY).unwrap().is_some();
    if stale_apply {
        app.press(APPLY).unwrap();
    }
    app.wait(Duration::from_millis(100)).unwrap();
    let owner = owner.0.lock().unwrap();
    assert_eq!(
        owner.attempts,
        [],
        "an older unsent filter reached the synthetic replacement owner"
    );
    assert!(!stale_apply, "the previous draft still offered Apply");
    let card = &owner
        .snapshot
        .pages
        .profiles
        .data
        .as_ref()
        .unwrap()
        .profiles[0];
    assert!(card.filter.is_empty());
    assert_eq!(card.filter_source, Ok(workspace()));
}

#[test]
fn subscription_filter_reopened_on_the_replacement_uses_its_new_draft_and_receipt() {
    let (_mount, mut app, owner) = open_draft_on_a();
    let new_scope = owner.replace_activation();
    app.wait_for(REPLACEMENT).unwrap();
    if app.screen().press_target(CANCEL).unwrap().is_some() {
        // The owner may dismiss the retired panel automatically. If it
        // remains mounted, dismiss it through the real row control first.
        app.press(CANCEL).unwrap();
        app.wait_for_gone(CANCEL, WAIT).unwrap();
    }
    open_filter(&mut app);
    draft(&mut app, B_DRAFT);
    assert!(owner.0.lock().unwrap().attempts.is_empty());
    app.press(APPLY).unwrap();
    app.wait_for(APPLIED).unwrap();
    let owner = owner.0.lock().unwrap();
    assert_eq!(
        owner.attempts,
        [(
            Some(new_scope),
            CommandIntent::SaveSubscriptionFilter {
                workspace_identity: workspace(),
                filter: filter_draft(B_DRAFT),
            },
        )],
    );
    let card = &owner
        .snapshot
        .pages
        .profiles
        .data
        .as_ref()
        .unwrap()
        .profiles[0];
    assert_eq!(card.filter, filter_draft(B_DRAFT));
    assert_ne!(card.filter_source, Ok(workspace()));
}
