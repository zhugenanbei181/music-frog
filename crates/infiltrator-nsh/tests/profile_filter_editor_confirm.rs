//! test-intent: behavior
//! Drive the mounted NSH Profile subscription-filter editor: apply the
//! shared filter intent, discard a dirty draft without a write, and read
//! the owner's typed refusal. Only a synthetic owner; no real subscription,
//! network or profile file.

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
use lurker_core_contract::error::{ErrorCode, Failure};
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
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const ID: &str = "synthetic-filter-confirm-profile";
const CARD: &str = "text:Filter confirm fixture · Sub";
const FILTER: &str = "text:Filter";
const INCLUDE: &str = "text:Include keywords (regex, comma-separated, empty = all)";
const APPLY: &str = "text:Apply Filter";
const CANCEL: &str = "text:Cancel";
const REPORT: &str = "text:Filter applied: 1/3 nodes passed, 0 renamed, 0 deduplicated";

fn workspace() -> ProfileWorkspaceIdentity {
    ProfileWorkspaceIdentity::new(
        ProfileDocumentIdentity::new(
            ProfileId::new(ID).unwrap(),
            EngineId::mihomo(),
            ProfileDocumentSourceIdentity::new(
                ProfileDocumentSourceKind::Subscription,
                ProfileSourceId::new("synthetic-filter-confirm-source").unwrap(),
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

enum Reply {
    Accept,
    Reject(Failure),
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    reply: Mutex<Reply>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        self.submit_rendered(None, intent).await
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push((scope, intent.clone()));
        let rejection = match &*self.reply.lock().unwrap() {
            Reply::Accept => None,
            Reply::Reject(failure) => Some(failure.clone()),
        };
        if let Some(failure) = rejection {
            return Err(PortError::Rejected(failure));
        }
        let CommandIntent::SaveSubscriptionFilter {
            workspace_identity,
            filter,
        } = &intent
        else {
            panic!("this mounted filter confirmation forbids all other host operations");
        };
        let mut snapshot = self.snapshot.lock().unwrap();
        let card = &mut snapshot.pages.profiles.data.as_mut().unwrap().profiles[0];
        assert_eq!(card.filter_source, Ok(workspace_identity.clone()));
        let mut applied = workspace_identity.clone();
        applied.sidecar_revision = ProfileSidecarRevision::Present(
            ProfileDocumentRevision::new("synthetic-filter-confirm-after").unwrap(),
        );
        card.filter = filter.clone();
        card.filter_source = Ok(applied.clone());
        snapshot.revision += 1;
        drop(snapshot);
        Ok(CommandResult::Produced {
            request_id: RequestId(1),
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

fn fixture(reply: Reply) -> Arc<Owner> {
    let mut snapshot =
        SurfaceSnapshot::unavailable(SURFACE, HostKind::Desktop, Failure::unsupported("fixture"));
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.revision = 10;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("synthetic-filter-confirm-transport").unwrap(),
        None,
    ));
    snapshot.core.generation = 23;
    snapshot.core.session_token = Some(SessionToken::new(11));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.failure = None;
    snapshot.pages.profiles = PageData::ready(ProfilesPageSnapshot {
        profiles: vec![ProfileSnapshot {
            id: ID.into(),
            name: "Filter confirm fixture".into(),
            url: "https://filter-confirm.example.test/catalog".into(),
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
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        reply: Mutex::new(reply),
        submitted: Mutex::new(Vec::new()),
    })
}

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.viewport = Size {
        width: px(1180.0),
        height: px(960.0),
    };
    Headless::start(config).unwrap()
}

/// Open the profile row's filter editor and leave a dirty draft ready.
fn open_dirty_draft(app: &mut Headless, draft: &str) {
    app.wait_for("id:shell-side-profiles").unwrap();
    app.press("id:shell-side-profiles").unwrap();
    app.wait_for(CARD).unwrap();
    app.press(FILTER).unwrap();
    app.wait_for(INCLUDE).unwrap();
    app.type_text(INCLUDE, draft).unwrap();
    app.wait_for(APPLY).unwrap();
}

#[test]
fn mounted_profile_filter_apply_submits_the_shared_intent_and_reads_the_report() {
    let owner = fixture(Reply::Accept);
    let expected_scope = owner.snapshot.lock().unwrap().core.scope().unwrap();
    let mut app = start(owner.clone());
    open_dirty_draft(&mut app, "cedar");
    app.press(APPLY).unwrap();
    app.wait_until("the owner received the filter intent", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    let (scope, intent) = owner.submitted.lock().unwrap()[0].clone();
    assert_eq!(scope, Some(expected_scope));
    let CommandIntent::SaveSubscriptionFilter {
        workspace_identity,
        filter,
    } = &intent
    else {
        panic!("expected a typed subscription filter save, received {intent:?}");
    };
    assert_eq!(workspace_identity, &workspace());
    assert_eq!(filter, &filter_draft("cedar"));
    app.wait_for(REPORT).unwrap();
    let state = owner.snapshot.lock().unwrap();
    let card = &state.pages.profiles.data.as_ref().unwrap().profiles[0];
    assert_eq!(card.filter, filter_draft("cedar"));
}

#[test]
fn mounted_profile_filter_cancel_discards_the_draft_without_a_write() {
    let owner = fixture(Reply::Accept);
    let mut app = start(owner.clone());
    open_dirty_draft(&mut app, "cedar");
    app.press(CANCEL).unwrap();
    app.wait_for_gone(INCLUDE, WAIT).unwrap();
    assert_eq!(owner.submitted.lock().unwrap().len(), 0);
}

#[test]
fn mounted_profile_filter_owner_refusal_keeps_the_failed_editor_open() {
    let owner = fixture(Reply::Reject(Failure::new(
        ErrorCode::Storage,
        "fixture filter refused",
        true,
    )));
    let mut app = start(owner.clone());
    open_dirty_draft(&mut app, "cedar");
    app.press(APPLY).unwrap();
    app.wait_until("the owner received the filter intent", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    app.wait_for("text:/Filter settings were not applied: fixture filter refused/")
        .unwrap();
    // The failed editor stays mounted with its retry affordance, so the same
    // draft can be submitted again.
    app.wait_until("the failed editor stays mounted", WAIT, |screen| {
        screen.matches(APPLY).unwrap()
    })
    .unwrap();
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}
