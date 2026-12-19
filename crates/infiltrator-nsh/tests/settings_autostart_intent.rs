//! test-intent: behavior
//! Use the mounted NSH Settings autostart row. Only a synthetic owner:
//! no core, no network, no real files.

use infiltrator_contract::capability::{Availability, CapabilityStatus};
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{SettingsPageSnapshot, SurfaceSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::capability::Capability;
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageData;
use lurker_core_ports::error::PortError;
use nsh_core::prelude::{Size, px};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const AUTOSTART_ROW: &str = "id:setting-autostart";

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

fn fixture(autostart: Option<bool>) -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic autostart owner"),
    );
    snapshot.failure = None;
    snapshot.core.failure = None;
    snapshot.capabilities.entries.push(CapabilityStatus {
        capability: Capability::Autostart,
        availability: Availability::Supported,
    });
    snapshot.pages.settings = PageData::ready(SettingsPageSnapshot {
        close_to_tray: None,
        notifications_enabled: None,
        language: "zh-CN".into(),
        theme: "system".into(),
        autostart,
        system_proxy: false,
        lan_sharing: None,
        lan_security: None,
        ipv6_routing: None,
        pac: Default::default(),
        tun_enabled: None,
        tun_stack: None,
        tun_auto_route: None,
        tun_strict_route: None,
        controller_port: None,
        controller_revision: 0,
        log_level: None,
        core_channel: String::new(),
        mini_hud: Default::default(),
        refresh_current_profile_on_start: false,
        custom_accent_color: None,
        tray_icon_color_mode: Default::default(),
        sidebar_expansion: Default::default(),
        connection_view: Default::default(),
        core_channel_selection: None,
        webdav_credentials: None,
    });
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        submitted: Mutex::new(Vec::new()),
    })
}

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
    config.viewport = Size {
        width: px(1180.),
        height: px(1200.),
    };
    Headless::start(config).unwrap()
}

fn open_settings(app: &mut Headless) {
    app.wait_for("id:shell-side-settings").unwrap();
    app.press("id:shell-side-settings").unwrap();
    app.wait_for(AUTOSTART_ROW).unwrap();
}

#[test]
fn an_observed_registration_offers_the_typed_write() {
    let owner = fixture(Some(false));
    let mut app = start(owner.clone());
    open_settings(&mut app);
    app.press(AUTOSTART_ROW).unwrap();
    app.wait_until("the owner received the autostart write", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap()[0],
        CommandIntent::SetAutostart { enabled: true }
    );
}

#[test]
fn an_observed_registration_on_offers_the_typed_clear() {
    let owner = fixture(Some(true));
    let mut app = start(owner.clone());
    open_settings(&mut app);
    app.press(AUTOSTART_ROW).unwrap();
    app.wait_until("the owner received the autostart clear", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap()[0],
        CommandIntent::SetAutostart { enabled: false }
    );
}

#[test]
fn an_unobserved_registration_offers_no_write() {
    let owner = fixture(None);
    let mut app = start(owner.clone());
    open_settings(&mut app);
    assert!(app.press(AUTOSTART_ROW).is_err());
    assert!(owner.submitted.lock().unwrap().is_empty());
}
