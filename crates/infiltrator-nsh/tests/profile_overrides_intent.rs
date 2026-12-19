//! test-intent: behavior
//! The Profiles named-override section renders only the owner's catalog and
//! submits typed create/update/bind/reorder/delete intents.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::named_override::{
    NamedOverride, NamedOverrideCatalog, NamedOverrideId, ProfileOverrideBinding,
};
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
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const ORIGIN: &str = "origin-profile-id";
const ALPHA: &str = "alpha-override";
const BETA: &str = "beta-override";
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

fn named(id: &str, name: &str, content: &str) -> NamedOverride {
    NamedOverride {
        id: NamedOverrideId::new(id).unwrap(),
        name: name.into(),
        content: content.into(),
        updated_at: "2026-07-10T01:00:00Z".into(),
    }
}

fn fixture() -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic named override owner"),
    );
    snapshot.failure = None;
    let mut bindings = BTreeMap::new();
    bindings.insert(
        ORIGIN.to_owned(),
        vec![
            ProfileOverrideBinding {
                override_id: NamedOverrideId::new(ALPHA).unwrap(),
                enabled: true,
                order: 0,
            },
            ProfileOverrideBinding {
                override_id: NamedOverrideId::new(BETA).unwrap(),
                enabled: false,
                order: 1,
            },
        ],
    );
    snapshot.pages.profiles = PageData::ready(ProfilesPageSnapshot {
        profiles: vec![profile()],
        auto_update_interval_hours: 0,
        updating: false,
        aggregation: None,
        aggregation_templates: Vec::new(),
        aggregation_templates_available: false,
        snapshot_history: None,
        apply_transaction: None,
        named_overrides: NamedOverrideCatalog {
            overrides: vec![
                named(ALPHA, "Alpha", "alpha: true"),
                named(BETA, "Beta", "beta: true"),
            ],
            profile_bindings: bindings,
            revision: 7,
        },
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

fn start() -> Fixture {
    let boot = BOOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let owner = fixture();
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

fn wait_submitted(fixture: &mut Fixture, count: usize) {
    fixture
        .app
        .wait_until("the owner received the override intent", WAIT, |_| {
            fixture.owner.submitted.lock().unwrap().len() == count
        })
        .unwrap();
}

#[test]
fn create_and_update_submit_typed_named_overrides() {
    let mut fixture = start();
    fixture.app.wait_for("id:profile-override-name").unwrap();
    fixture
        .app
        .type_text("id:profile-override-name", "Gamma")
        .unwrap();
    fixture
        .app
        .type_text("id:profile-override-content", "gamma: true")
        .unwrap();
    fixture.app.press("id:profile-override-create").unwrap();
    wait_submitted(&mut fixture, 1);
    assert_eq!(
        fixture.owner.submitted.lock().unwrap()[0],
        CommandIntent::CreateNamedOverride {
            name: "Gamma".to_owned(),
            content: "gamma: true".to_owned(),
        }
    );

    fixture
        .app
        .press(&format!("id:profile-override-edit-{ALPHA}"))
        .unwrap();
    fixture
        .app
        .wait_for("id:profile-override-edit-content")
        .unwrap();
    fixture
        .app
        .clear("id:profile-override-edit-content")
        .unwrap();
    fixture
        .app
        .type_text("id:profile-override-edit-content", "alpha: false")
        .unwrap();
    fixture.app.press("id:profile-override-save").unwrap();
    wait_submitted(&mut fixture, 2);
    assert_eq!(
        fixture.owner.submitted.lock().unwrap()[1],
        CommandIntent::UpdateNamedOverride {
            id: ALPHA.to_owned(),
            name: None,
            content: Some("alpha: false".to_owned()),
        }
    );
}

#[test]
fn bind_and_reorder_use_the_observed_active_profile_order() {
    let mut fixture = start();
    fixture
        .app
        .wait_for(&format!("id:profile-override-bind-{BETA}"))
        .unwrap();
    fixture
        .app
        .press(&format!("id:profile-override-bind-{BETA}"))
        .unwrap();
    wait_submitted(&mut fixture, 1);
    fixture
        .app
        .press(&format!("id:profile-override-bind-{ALPHA}"))
        .unwrap();
    wait_submitted(&mut fixture, 2);
    fixture
        .app
        .press(&format!("id:profile-override-up-{BETA}"))
        .unwrap();
    wait_submitted(&mut fixture, 3);
    fixture
        .app
        .press(&format!("id:profile-override-down-{ALPHA}"))
        .unwrap();
    wait_submitted(&mut fixture, 4);
    assert_eq!(
        fixture.owner.submitted.lock().unwrap().clone(),
        vec![
            CommandIntent::SetProfileOverrideBinding {
                profile_id: ORIGIN.to_owned(),
                override_id: BETA.to_owned(),
                enabled: true,
            },
            CommandIntent::SetProfileOverrideBinding {
                profile_id: ORIGIN.to_owned(),
                override_id: ALPHA.to_owned(),
                enabled: false,
            },
            CommandIntent::ReorderProfileOverrides {
                profile_id: ORIGIN.to_owned(),
                order: vec![BETA.to_owned(), ALPHA.to_owned()],
            },
            CommandIntent::ReorderProfileOverrides {
                profile_id: ORIGIN.to_owned(),
                order: vec![BETA.to_owned(), ALPHA.to_owned()],
            },
        ]
    );
}

#[test]
fn deleting_a_named_override_submits_only_its_id() {
    let mut fixture = start();
    fixture
        .app
        .wait_for(&format!("id:profile-override-delete-{ALPHA}"))
        .unwrap();
    fixture
        .app
        .press(&format!("id:profile-override-delete-{ALPHA}"))
        .unwrap();
    wait_submitted(&mut fixture, 1);
    assert_eq!(
        fixture.owner.submitted.lock().unwrap()[0],
        CommandIntent::DeleteNamedOverride {
            id: ALPHA.to_owned(),
        }
    );
}
