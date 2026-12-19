//! test-intent: behavior
//! The Rules providers head offers Geo database upgrade only when the
//! owner's capability matrix advertises it, and submits the typed intent
//! with the rendered Core scope.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::core_capabilities::{
    AdapterCapabilityDecision, AdapterRevision, CoreCapabilityEntry, CoreCapabilityMatrix,
    CoreCapabilityScope, CoreCapabilitySnapshot, CoreOperation, EngineCapabilityDecision,
    GeoOperation, HostCapabilityDecision,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{RulesPageSnapshot, SurfaceSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{
    CoreIdentity, CoreInstanceId, CoreScope, CoreVersion, EngineId,
};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const PROVIDERS: &str = "id:rules-tab-providers";
const GEO_UPGRADE: &str = "id:rules-geo-upgrade";

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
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
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.submitted.lock().unwrap().push((scope, intent));
        Ok(CommandResult::Completed {
            request_id: RequestId(1),
        })
    }
}

fn fixture(geo_supported: bool) -> Arc<Owner> {
    let host = HostKind::Desktop;
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        host,
        Failure::unsupported("synthetic Geo upgrade owner"),
    );
    let version = CoreVersion::new("1.19.12").unwrap();
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("rules-geo-upgrade-fixture").unwrap(),
        Some(version.clone()),
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.session_token = Some(SessionToken::new(41));
    snapshot.core.generation = 3;
    snapshot.core.failure = None;
    snapshot.pages.rules = PageData::ready(RulesPageSnapshot {
        document: None,
        total_rules: 0,
        default_action: "DIRECT".into(),
        providers: Vec::new(),
        rules: Vec::new(),
        tracer: Default::default(),
        mrs_acceleration: Default::default(),
        hit_audit: None,
        rule_publish_limit: 0,
        provider_cache: Default::default(),
        etag_support: Default::default(),
        json_documents: Vec::new(),
    });
    let decision = if geo_supported {
        EngineCapabilityDecision::Supported
    } else {
        EngineCapabilityDecision::Unsupported {
            reason: "fixture has no Geo upgrade".into(),
        }
    };
    let matrix = CoreCapabilityMatrix::new(
        CoreCapabilityScope::new(
            EngineId::mihomo(),
            Some(version),
            host,
            AdapterRevision::new(1),
        ),
        vec![CoreCapabilityEntry::new(
            CoreOperation::Geo(GeoOperation::UpdateDatabases),
            decision,
            HostCapabilityDecision::Supported,
            AdapterCapabilityDecision::Supported,
        )],
    )
    .unwrap();
    snapshot.core_capability_snapshot =
        PageData::ready(CoreCapabilitySnapshot::from_matrix(&matrix));
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
    })
}

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.viewport = Size {
        width: px(1120.),
        height: px(860.),
    };
    Headless::start(config).unwrap()
}

fn open_providers(app: &mut Headless) {
    app.wait_for("id:shell-side-rules").unwrap();
    app.press("id:shell-side-rules").unwrap();
    app.wait_for(PROVIDERS).unwrap();
    app.press(PROVIDERS).unwrap();
}

#[test]
fn a_capable_owner_offers_the_typed_geo_upgrade() {
    let owner = fixture(true);
    let scope = owner.snapshot.lock().unwrap().core.scope();
    let mut app = start(owner.clone());
    open_providers(&mut app);
    app.wait_for(GEO_UPGRADE).unwrap();
    app.press(GEO_UPGRADE).unwrap();
    app.wait_until("the owner received the Geo upgrade", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    let (submitted_scope, intent) = owner.submitted.lock().unwrap()[0].clone();
    assert_eq!(submitted_scope, scope);
    assert_eq!(intent, CommandIntent::UpgradeGeoDatabases);
}

#[test]
fn an_unable_owner_offers_no_geo_upgrade() {
    let owner = fixture(false);
    let mut app = start(owner.clone());
    open_providers(&mut app);
    assert!(app.press(GEO_UPGRADE).is_err());
    assert!(owner.submitted.lock().unwrap().is_empty());
}
