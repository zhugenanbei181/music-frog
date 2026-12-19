//! test-intent: behavior
//! The mounted Connections page must use the owner's persisted connection
//! view preference and send only typed `ApplyConnectionViewPreference` intents.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::connection_view_preference::{
    ConnectionColumn, ConnectionViewIntent, ConnectionViewMode,
};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{SettingsPageSnapshot, SurfaceSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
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

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<CommandIntent>>,
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _intent: CommandIntent) -> Result<CommandResult, PortError> {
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

fn fixture() -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic connection view owner"),
    );
    snapshot.failure = None;
    snapshot.pages.settings = PageData::ready(SettingsPageSnapshot {
        close_to_tray: None,
        notifications_enabled: None,
        language: "zh-CN".into(),
        theme: "system".into(),
        autostart: None,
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

fn open_connections(app: &mut Headless) {
    app.wait_for("id:shell-side-connections").unwrap();
    app.press("id:shell-side-connections").unwrap();
    app.wait_for("id:connections-view-mode-table").unwrap();
}

#[test]
fn the_owner_published_mode_and_columns_drive_the_controls() {
    let owner = fixture();
    let mut app = start(owner.clone());
    open_connections(&mut app);
    assert!(app.press("id:connections-view-mode-table").is_ok());
    app.wait_until("the owner received the table mode", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap()[0],
        CommandIntent::ApplyConnectionViewPreference {
            intent: ConnectionViewIntent::SetViewMode {
                mode: ConnectionViewMode::Table,
            },
        }
    );
}

#[test]
fn the_column_toggle_and_reset_are_typed_intents() {
    let owner = fixture();
    let mut app = start(owner.clone());
    open_connections(&mut app);
    app.press("id:connections-view-toggle-status-column")
        .unwrap();
    app.wait_until("the owner received the column toggle", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap()[0],
        CommandIntent::ApplyConnectionViewPreference {
            intent: ConnectionViewIntent::ToggleColumn {
                column: ConnectionColumn::Status,
            },
        }
    );
    app.press("id:connections-view-reset-columns").unwrap();
    app.wait_until("the owner received the column reset", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 2
    })
    .unwrap();
    assert_eq!(
        owner.submitted.lock().unwrap()[1],
        CommandIntent::ApplyConnectionViewPreference {
            intent: ConnectionViewIntent::ResetColumns,
        }
    );
}

#[test]
fn an_unobserved_preference_offers_no_local_write() {
    let owner = fixture();
    {
        let mut snapshot = owner.snapshot.lock().unwrap();
        snapshot.pages.settings = PageData::unavailable(Failure::unsupported("no settings owner"));
    }
    let mut app = start(owner.clone());
    open_connections(&mut app);
    assert!(app.press("id:connections-view-mode-table").is_err());
    assert!(owner.submitted.lock().unwrap().is_empty());
}
