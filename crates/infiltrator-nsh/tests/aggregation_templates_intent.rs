//! test-intent: behavior
//! The Profiles aggregation templates are the owner's published catalog:
//! save, delete and re-aggregate submit only typed intents naming that row.

use infiltrator_contract::aggregator::{AggregationDraft, AggregationTemplate};
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{
    ProfileSnapshot, ProfilesPageSnapshot, SurfaceSnapshot,
};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageData;
use lurker_core_contract::profile_protection::ProfileWriteProtection;
use lurker_core_ports::error::PortError;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const ORIGIN: &str = "origin-profile-id";
static BOOT: Mutex<()> = Mutex::new(());

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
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
        self.submitted.lock().unwrap().push(intent);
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

fn fixture(available: bool) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic aggregation template owner"),
    );
    snapshot.failure = None;
    snapshot.pages.profiles = PageData::ready(ProfilesPageSnapshot {
        profiles: vec![profile()],
        auto_update_interval_hours: 0,
        updating: false,
        aggregation: None,
        aggregation_templates: vec![AggregationTemplate {
            name: "Nightly".into(),
            draft: AggregationDraft {
                source_profiles: vec![ORIGIN.into()],
                target_name: "Existing merge".into(),
                ..Default::default()
            },
            updated_at: "2026-07-10T02:00:00Z".into(),
        }],
        aggregation_templates_available: available,
        snapshot_history: None,
        apply_transaction: None,
        named_overrides: Default::default(),
    });
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
    })
}

struct Fixture {
    app: Headless,
    owner: Arc<Owner>,
    _boot: MutexGuard<'static, ()>,
}

fn start(available: bool) -> Fixture {
    let boot = BOOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let owner = fixture(available);
    queue_host(owner.clone());
    let mut app = Headless::start(EngineConfig::new(Root::of::<App>())).unwrap();
    app.wait_for("核心概览").unwrap();
    app.press("配置订阅").unwrap();
    app.wait_for("Origin catalog · 订阅").unwrap();
    Fixture {
        app,
        owner,
        _boot: boot,
    }
}

#[test]
fn template_rows_submit_delete_and_reaggregate() {
    let mut fixture = start(true);
    fixture
        .app
        .wait_for("id:aggregation-template-delete-Nightly")
        .unwrap();
    fixture
        .app
        .press("id:aggregation-template-delete-Nightly")
        .unwrap();
    fixture
        .app
        .wait_until("the owner received the template deletion", WAIT, |_| {
            fixture.owner.submitted.lock().unwrap().len() == 1
        })
        .unwrap();
    assert_eq!(
        fixture.owner.submitted.lock().unwrap()[0],
        CommandIntent::DeleteAggregationTemplate {
            name: "Nightly".to_owned(),
        }
    );

    fixture
        .app
        .press("id:aggregation-template-reaggregate-Nightly")
        .unwrap();
    fixture
        .app
        .wait_until("the owner received the re-aggregation", WAIT, |_| {
            fixture.owner.submitted.lock().unwrap().len() == 2
        })
        .unwrap();
    assert_eq!(
        fixture.owner.submitted.lock().unwrap()[1],
        CommandIntent::ReAggregateProfile {
            template_name: "Nightly".to_owned(),
        }
    );
}

#[test]
fn saving_a_template_uses_the_wizard_draft() {
    let mut fixture = start(true);
    fixture.app.press("多订阅配置聚合器").unwrap();
    fixture.app.wait_for("id:aggregation-target").unwrap();
    fixture
        .app
        .type_text("id:aggregation-target", "Merged target")
        .unwrap();
    fixture
        .app
        .wait_for("id:aggregation-template-name")
        .unwrap();
    fixture
        .app
        .type_text("id:aggregation-template-name", "Weekly")
        .unwrap();
    fixture
        .app
        .wait_for("id:aggregation-template-save")
        .unwrap();
    fixture.app.press("id:aggregation-template-save").unwrap();
    fixture
        .app
        .wait_until("the owner received the template save", WAIT, |_| {
            fixture.owner.submitted.lock().unwrap().len() == 1
        })
        .unwrap();
    let CommandIntent::SaveAggregationTemplate { name, draft } =
        &fixture.owner.submitted.lock().unwrap()[0]
    else {
        panic!("expected a template save");
    };
    assert_eq!(name, "Weekly");
    assert_eq!(draft.target_name, "Merged target");
    assert_eq!(draft.source_profiles, [ORIGIN]);
}

#[test]
fn an_unavailable_template_library_offers_no_write() {
    let mut fixture = start(false);
    assert!(
        fixture
            .app
            .press("id:aggregation-template-delete-Nightly")
            .is_err()
    );
    assert!(fixture.owner.submitted.lock().unwrap().is_empty());
}
