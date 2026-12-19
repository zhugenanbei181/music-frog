//! test-intent: behavior
//! The mounted Settings probe editor uses only the owner's readback and
//! submits the typed `SetRuntimeProbeSettings` write.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::runtime_settings::{RuntimeProbeSettings, RuntimeProbeSettingsState};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{px, size};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const URL: &str = "id:settings-runtime-probe-url";
const TIMEOUT: &str = "id:settings-runtime-probe-timeout";
const APPLY: &str = "id:settings-runtime-probe-apply";
const STATUS: &str = "id:settings-runtime-probe-status";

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
        if let CommandIntent::SetRuntimeProbeSettings { settings } = &intent {
            let mut snapshot = self.snapshot.lock().unwrap();
            snapshot.probe_settings = RuntimeProbeSettingsState::Available {
                settings: settings.clone(),
            };
            snapshot.revision += 1;
        }
        self.submitted.lock().unwrap().push(intent);
        Ok(CommandResult::Completed {
            request_id: RequestId(1),
        })
    }
}

fn fixture(state: RuntimeProbeSettingsState) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic probe settings owner"),
    );
    snapshot.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("runtime-probe-settings-fixture").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 4;
    snapshot.core.session_token = Some(SessionToken::new(7));
    snapshot.core.failure = None;
    snapshot.probe_settings = state;
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
    })
}

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
    config.viewport = size(px(1180.0), px(780.0));
    Headless::start(config).unwrap()
}

fn reveal_in_settings(app: &mut Headless, selector: &str) {
    let actual_layout = |screen: &Screen| {
        let id = screen.id(selector).unwrap();
        let nodes = screen.layout_nodes();
        let field = nodes.iter().find(|node| node.id == id).unwrap();
        let mut ancestor = field;
        while let Some(parent) = nodes.iter().find(|node| node.id == ancestor.parent) {
            if parent.scroll.is_some() {
                return (parent.id, parent.bounds, field.bounds.center());
            }
            ancestor = parent;
        }
        panic!("{selector} is not inside the real Settings scroll view");
    };
    let (scroll, viewport, center) = actual_layout(app.screen());
    if !viewport.contains(&center) {
        app.scroll(&format!("view:{scroll}"), center.y - viewport.center().y)
            .unwrap();
    }
    let (_, viewport, center) = actual_layout(app.screen());
    assert!(
        viewport.contains(&center),
        "{selector} center {center:?} is still outside Settings viewport {viewport:?}"
    );
}

fn open_settings(app: &mut Headless) {
    app.wait_for("id:shell-side-settings").unwrap();
    app.press("id:shell-side-settings").unwrap();
    app.wait_for(STATUS).unwrap();
}

#[test]
fn an_edit_submits_the_typed_settings_and_waits_for_the_owner_readback() {
    let original = RuntimeProbeSettings::new("https://probe.example.test/check", 5000)
        .expect("fixture settings are valid");
    let owner = fixture(RuntimeProbeSettingsState::Available { settings: original });
    let mut app = start(owner.clone());
    open_settings(&mut app);

    reveal_in_settings(&mut app, URL);
    app.clear(URL).unwrap();
    app.type_text(URL, "https://probe.example.test/changed")
        .unwrap();
    reveal_in_settings(&mut app, TIMEOUT);
    app.clear(TIMEOUT).unwrap();
    app.type_text(TIMEOUT, "7500").unwrap();
    reveal_in_settings(&mut app, APPLY);
    app.press(APPLY).unwrap();
    app.wait_until("the owner received the probe settings", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap()[0],
        CommandIntent::SetRuntimeProbeSettings {
            settings: RuntimeProbeSettings::new("https://probe.example.test/changed", 7500)
                .expect("edited settings are valid"),
        }
    );
}

#[test]
fn an_unavailable_probe_settings_state_offers_no_apply() {
    let owner = fixture(RuntimeProbeSettingsState::default());
    let mut app = start(owner.clone());
    open_settings(&mut app);
    assert!(app.press(APPLY).is_err());
    assert!(owner.submitted.lock().unwrap().is_empty());
}
