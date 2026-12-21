//! test-intent: behavior
//! Drive the mounted NSH Profile aggregator wizard: preview a merged
//! profile through the typed intent and then create it, discard the
//! draft through the real Cancel control, and read the owner's typed
//! refusal. Only a synthetic owner; no real subscription, network or
//! profile file.

use infiltrator_contract::aggregator::{AggregationDocument, AggregationReport};
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{
    ProfileSnapshot, ProfilesPageSnapshot, SurfaceSnapshot,
};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageData;
use lurker_core_contract::profile_protection::ProfileWriteProtection;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{Size, px};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const ORIGIN: &str = "origin-aggregator-id";
const TARGET: &str = "Merged target";
const OPEN: &str = "text:Multi-Profile Aggregator";
const TARGET_INPUT: &str = "id:aggregation-target";
const PREVIEW: &str = "text:Preview Aggregation";
const SAVE: &str = "text:Save as New Profile";
const CANCEL: &str = "text:Cancel";
static BOOT: Mutex<()> = Mutex::new(());

enum Reply {
    Accept,
    Reject(Failure),
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    reply: Mutex<Reply>,
    submitted: Mutex<Vec<CommandIntent>>,
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the surface must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        _scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push(intent.clone());
        let rejection = match &*self.reply.lock().unwrap() {
            Reply::Accept => None,
            Reply::Reject(failure) => Some(failure.clone()),
        };
        if let Some(failure) = rejection {
            return Err(PortError::Rejected(failure));
        }
        match &intent {
            CommandIntent::PreviewProfileAggregation { draft } => {
                let mut snapshot = self.snapshot.lock().unwrap();
                snapshot.pages.profiles.data.as_mut().unwrap().aggregation =
                    Some(AggregationReport {
                        draft: draft.clone(),
                        total_nodes: 1,
                        source_count: 1,
                        yaml: AggregationDocument::mihomo_yaml("proxies: []\n"),
                        ..Default::default()
                    });
                snapshot.revision += 1;
            }
            CommandIntent::CreateAggregatedProfile { .. } => {}
            other => panic!("this mounted aggregator forbids all other host operations: {other:?}"),
        }
        Ok(CommandResult::Completed {
            request_id: RequestId(1),
        })
    }
}

fn profile() -> ProfileSnapshot {
    ProfileSnapshot {
        id: ORIGIN.into(),
        name: "Origin catalog".into(),
        url: "https://test.example/origin".into(),
        updated_at: "2026-07-10T01:00:00Z".into(),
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
        auto_reload_core: true,
        filter: Default::default(),
        filter_source: Err(Failure::unsupported("not exercised")),
        write_protection: ProfileWriteProtection::Editable,
    }
}

fn fixture(reply: Reply) -> Arc<Owner> {
    let mut snapshot =
        SurfaceSnapshot::unavailable(SURFACE, HostKind::Desktop, Failure::unsupported("fixture"));
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.revision = 10;
    snapshot.failure = None;
    snapshot.pages.profiles = PageData::ready(ProfilesPageSnapshot {
        profiles: vec![profile()],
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

struct Fixture {
    app: Headless,
    owner: Arc<Owner>,
    _boot: MutexGuard<'static, ()>,
}

fn start(reply: Reply) -> Fixture {
    let boot = BOOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let owner = fixture(reply);
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.viewport = Size {
        width: px(1180.0),
        height: px(960.0),
    };
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:shell-side-profiles").unwrap();
    app.press("id:shell-side-profiles").unwrap();
    // The aggregator trigger only mounts on the Profiles page.
    app.wait_for(OPEN).unwrap();
    Fixture {
        app,
        owner,
        _boot: boot,
    }
}

fn open_wizard_with_target(app: &mut Headless) {
    app.press(OPEN).unwrap();
    app.wait_for(TARGET_INPUT).unwrap();
    app.type_text(TARGET_INPUT, TARGET).unwrap();
    app.wait_for(PREVIEW).unwrap();
}

#[test]
fn mounted_aggregator_preview_then_create_submit_typed_intents() {
    let mut fixture = start(Reply::Accept);
    open_wizard_with_target(&mut fixture.app);
    fixture.app.press(PREVIEW).unwrap();
    fixture
        .app
        .wait_until("the owner received the preview intent", WAIT, |_| {
            fixture.owner.submitted.lock().unwrap().len() == 1
        })
        .unwrap();
    let preview = fixture.owner.submitted.lock().unwrap()[0].clone();
    let CommandIntent::PreviewProfileAggregation { draft } = &preview else {
        panic!("expected a typed aggregation preview");
    };
    assert_eq!(draft.target_name, TARGET);
    assert_eq!(draft.source_profiles, [ORIGIN]);

    fixture.app.wait_for(SAVE).unwrap();
    fixture.app.press(SAVE).unwrap();
    fixture
        .app
        .wait_until("the owner received the create intent", WAIT, |_| {
            fixture.owner.submitted.lock().unwrap().len() == 2
        })
        .unwrap();
    let created = fixture.owner.submitted.lock().unwrap()[1].clone();
    let CommandIntent::CreateAggregatedProfile { draft } = &created else {
        panic!("expected a typed aggregated-profile create");
    };
    assert_eq!(draft.target_name, TARGET);
    assert_eq!(draft.source_profiles, [ORIGIN]);
    // The accepted create closes the wizard.
    fixture.app.wait_for_gone(TARGET_INPUT, WAIT).unwrap();
}

#[test]
fn mounted_aggregator_cancel_discards_the_draft_without_a_write() {
    let mut fixture = start(Reply::Accept);
    open_wizard_with_target(&mut fixture.app);
    fixture.app.press(CANCEL).unwrap();
    fixture.app.wait_for_gone(TARGET_INPUT, WAIT).unwrap();
    assert!(fixture.owner.submitted.lock().unwrap().is_empty());
}

#[test]
fn mounted_aggregator_owner_refusal_keeps_the_failed_wizard_open() {
    let mut fixture = start(Reply::Reject(Failure::new(
        ErrorCode::Storage,
        "fixture aggregation refused by owner",
        true,
    )));
    open_wizard_with_target(&mut fixture.app);
    fixture.app.press(PREVIEW).unwrap();
    fixture
        .app
        .wait_until("the owner received the preview intent", WAIT, |_| {
            fixture.owner.submitted.lock().unwrap().len() == 1
        })
        .unwrap();
    fixture
        .app
        .wait_for("text:/fixture aggregation refused by owner/")
        .unwrap();
    // The failed wizard stays mounted with its retry affordance.
    fixture.app.wait_for(PREVIEW).unwrap();
    assert_eq!(fixture.owner.submitted.lock().unwrap().len(), 1);
}
