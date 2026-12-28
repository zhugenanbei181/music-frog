//! test-intent: behavior
//! Mounted NSH Settings TUN MTU probe: only the rendered Core scope is
//! submitted, and the action stays disabled when the owner cannot probe.

use async_trait::async_trait;
use infiltrator_contract::capability::{Availability, CapabilitySnapshot, CapabilityStatus};
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::mtu::{MtuNegotiationSnapshot, MtuProbeState};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::capability::Capability;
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
const PROBE: &str = "id:tun-mtu-probe";
const SETTINGS: &str = "id:shell-side-settings";

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the MTU probe must submit the rendered Core scope");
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

fn snapshot(tun_supported: bool, mtu: MtuNegotiationSnapshot) -> SurfaceSnapshot {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic mtu owner"),
    );
    snapshot.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("settings-mtu-probe").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 24;
    snapshot.core.session_token = Some(SessionToken::new(7));
    snapshot.core.failure = None;
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.mtu = mtu;
    snapshot.capabilities = CapabilitySnapshot::new(
        HostKind::Desktop,
        1,
        if tun_supported {
            vec![CapabilityStatus {
                capability: Capability::Tun,
                availability: Availability::Supported,
            }]
        } else {
            Vec::new()
        },
    );
    snapshot
}

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
    config.viewport = size(px(1180.0), px(780.0));
    Headless::start(config).unwrap()
}

fn reveal_in_scroll(app: &mut Headless, selector: &str) {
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
    app.wait_for(SETTINGS).unwrap();
    app.press(SETTINGS).unwrap();
    app.wait_for(PROBE).unwrap();
    reveal_in_scroll(app, PROBE);
}

#[test]
fn mounted_mtu_probe_dispatches_the_typed_probe_with_the_rendered_scope() {
    let owner = Arc::new(Owner {
        snapshot: Mutex::new(snapshot(true, MtuNegotiationSnapshot::default())),
        submitted: Mutex::new(Vec::new()),
    });
    let expected_scope = owner.snapshot.lock().unwrap().core.scope().unwrap();
    let mut app = start(owner.clone());
    open_settings(&mut app);
    assert!(app.screen().enabled(PROBE).unwrap());
    app.press(PROBE).unwrap();
    app.wait_until("the owner received the MTU probe", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    let (scope, intent) = owner.submitted.lock().unwrap()[0].clone();
    assert_eq!(scope, Some(expected_scope));
    assert_eq!(intent, CommandIntent::ProbeTunMtu);
}

#[test]
fn mounted_mtu_probe_is_disabled_without_tun_support_or_while_unsupported() {
    for (tun_supported, mtu) in [
        (false, MtuNegotiationSnapshot::default()),
        (
            true,
            MtuNegotiationSnapshot {
                state: MtuProbeState::Unsupported,
                ..MtuNegotiationSnapshot::default()
            },
        ),
        (
            true,
            MtuNegotiationSnapshot {
                state: MtuProbeState::Probing,
                ..MtuNegotiationSnapshot::default()
            },
        ),
    ] {
        let owner = Arc::new(Owner {
            snapshot: Mutex::new(snapshot(tun_supported, mtu)),
            submitted: Mutex::new(Vec::new()),
        });
        let mut app = start(owner.clone());
        open_settings(&mut app);
        assert!(!app.screen().enabled(PROBE).unwrap());
        assert!(app.press(PROBE).is_err());
        assert!(owner.submitted.lock().unwrap().is_empty());
    }
}
