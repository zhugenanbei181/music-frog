//! test-intent: behavior
//! Drive the mounted NSH Settings LAN-security row and port-conflict repair
//! section. Only a synthetic owner: no sockets, core process, or real files.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::lan::LanSecuritySnapshot;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::port_conflict::{PortBinding, PortConflict, PortConflictSnapshot};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{SettingsPageSnapshot, SurfaceSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{
    CoreIdentity, CoreInstanceId, CoreScope, CoreVersion, EngineId,
};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::{px, size};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const LAN_ROW: &str = "id:setting-lan_security_auth";
const PORT_REPAIR: &str = "role:button[检查并避让]";

enum Reply {
    Accept,
    Reject(Failure),
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    reply: Mutex<Reply>,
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
        self.submitted.lock().unwrap().push((scope, intent.clone()));
        let rejection = match &*self.reply.lock().unwrap() {
            Reply::Accept => None,
            Reply::Reject(failure) => Some(failure.clone()),
        };
        if let Some(failure) = rejection {
            return Err(PortError::Rejected(failure));
        }
        let mut snapshot = self.snapshot.lock().unwrap();
        match &intent {
            CommandIntent::SetLanSecurity {
                authentication_enabled,
                ..
            } => {
                if let Some(security) = snapshot
                    .pages
                    .settings
                    .data
                    .as_mut()
                    .and_then(|data| data.lan_security.as_mut())
                {
                    security.authentication_enabled = *authentication_enabled;
                    security.revision += 1;
                }
                snapshot.revision += 1;
            }
            CommandIntent::RepairPortConflicts => {
                for conflict in &mut snapshot.port_conflicts.conflicts {
                    conflict.available = true;
                }
                snapshot.port_conflicts.revision += 1;
                snapshot.revision += 1;
            }
            _ => {}
        }
        Ok(CommandResult::Completed {
            request_id: RequestId(1),
        })
    }
}

fn core_snapshot() -> SurfaceSnapshot {
    let mut snapshot = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("synthetic settings owner"),
    );
    snapshot.failure = None;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("settings-lan-port").unwrap(),
        Some(CoreVersion::new("1.19.12").unwrap()),
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.generation = 24;
    snapshot.core.session_token = Some(SessionToken::new(7));
    snapshot.core.failure = None;
    snapshot.language_settings.preference = Some(LanguagePreference::SimplifiedChinese);
    snapshot
}

fn settings_page(lan_security: Option<LanSecuritySnapshot>) -> SettingsPageSnapshot {
    SettingsPageSnapshot {
        close_to_tray: None,
        notifications_enabled: None,
        language: "zh-CN".into(),
        theme: "system".into(),
        autostart: None,
        system_proxy: false,
        lan_sharing: None,
        lan_security,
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
    }
}

fn port_conflict(available: bool) -> PortConflictSnapshot {
    PortConflictSnapshot {
        revision: 1,
        conflicts: vec![PortConflict {
            binding: PortBinding::MixedProxy,
            port: 7890,
            available,
            owner_pid: Some(4242),
            owner_name: Some("mihomo".to_owned()),
            can_release: false,
        }],
    }
}

fn owner(snapshot: SurfaceSnapshot, reply: Reply) -> Arc<Owner> {
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        reply: Mutex::new(reply),
        submitted: Mutex::new(Vec::new()),
    })
}

fn start(owner: Arc<Owner>) -> Headless {
    queue_host(owner);
    let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
    config.viewport = size(px(1180.0), px(780.0));
    Headless::start(config).unwrap()
}

fn open_settings(app: &mut Headless, selector: &str) {
    app.wait_for("id:shell-side-settings").unwrap();
    app.press("id:shell-side-settings").unwrap();
    app.wait_for(selector).unwrap();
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

/// The row `selector` names reads `text`: its accessible name, or the
/// description it publishes for the state that is no longer glued onto the
/// name (the switch's own checked state is the policy fact).
fn see_at(app: &mut Headless, selector: &str, text: &str) {
    app.wait_until(&format!("{selector} contains {text}"), WAIT, |screen| {
        screen
            .accessibility(Some(selector))
            .ok()
            .flatten()
            .is_some_and(|node| {
                node.name.contains(text)
                    || node
                        .description
                        .as_deref()
                        .is_some_and(|description| description.contains(text))
            })
    })
    .unwrap();
}

#[test]
fn lan_security_row_submits_the_inverted_policy_and_renders_the_owner_readback() {
    let allowed = vec!["192.168.0.0/16".to_owned(), "10.0.0.0/8".to_owned()];
    let disallowed = vec!["203.0.113.0/24".to_owned()];
    let skip = vec!["127.0.0.0/8".to_owned(), "::1/128".to_owned()];
    let mut snapshot = core_snapshot();
    snapshot.pages.settings = PageData::ready(settings_page(Some(LanSecuritySnapshot {
        allowed_ips: allowed.clone(),
        disallowed_ips: disallowed.clone(),
        skip_auth_prefixes: skip.clone(),
        authentication_enabled: false,
        authentication_user_count: 1,
        authentication_username: Some("operator".to_owned()),
        revision: 5,
    })));
    let expected_scope = snapshot.core.scope().unwrap();
    let owner = owner(snapshot, Reply::Accept);
    let mut app = start(owner.clone());
    open_settings(&mut app, LAN_ROW);
    reveal_in_scroll(&mut app, LAN_ROW);
    see_at(&mut app, LAN_ROW, "已关闭");
    app.press(LAN_ROW).unwrap();
    app.wait_until("the owner received the LAN security toggle", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    let (scope, intent) = owner.submitted.lock().unwrap()[0].clone();
    assert_eq!(scope, Some(expected_scope));
    assert_eq!(
        intent,
        CommandIntent::SetLanSecurity {
            allowed_ips: allowed,
            disallowed_ips: disallowed,
            skip_auth_prefixes: skip,
            authentication_enabled: true,
            credentials: None,
        }
    );
    see_at(&mut app, LAN_ROW, "已开启");
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}

#[test]
fn lan_security_refusal_reaches_the_notice_and_keeps_the_published_policy() {
    let mut snapshot = core_snapshot();
    snapshot.pages.settings = PageData::ready(settings_page(Some(LanSecuritySnapshot {
        allowed_ips: vec!["192.168.0.0/16".to_owned()],
        disallowed_ips: Vec::new(),
        skip_auth_prefixes: vec!["127.0.0.0/8".to_owned()],
        authentication_enabled: false,
        authentication_user_count: 0,
        authentication_username: None,
        revision: 9,
    })));
    let expected_scope = snapshot.core.scope().unwrap();
    let owner = owner(
        snapshot,
        Reply::Reject(Failure::new(
            ErrorCode::Permission,
            "LAN security write refused",
            false,
        )),
    );
    let mut app = start(owner.clone());
    open_settings(&mut app, LAN_ROW);
    reveal_in_scroll(&mut app, LAN_ROW);
    see_at(&mut app, LAN_ROW, "已关闭");
    app.press(LAN_ROW).unwrap();
    app.wait_until("the owner refused the LAN security toggle", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    let (scope, intent) = owner.submitted.lock().unwrap()[0].clone();
    assert_eq!(scope, Some(expected_scope));
    assert!(matches!(
        intent,
        CommandIntent::SetLanSecurity {
            authentication_enabled: true,
            ..
        }
    ));
    app.wait_for("text:/LAN security write refused/").unwrap();
    see_at(&mut app, LAN_ROW, "已关闭");
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}

#[test]
fn port_conflict_repair_submits_the_shared_intent_and_renders_the_owner_readback() {
    let mut snapshot = core_snapshot();
    snapshot.port_conflicts = port_conflict(false);
    let expected_scope = snapshot.core.scope().unwrap();
    let owner = owner(snapshot, Reply::Accept);
    let mut app = start(owner.clone());
    open_settings(&mut app, PORT_REPAIR);
    reveal_in_scroll(&mut app, PORT_REPAIR);
    app.wait_for("mixed-port 7890 (占用, mihomo pid=4242)")
        .unwrap();
    app.press(PORT_REPAIR).unwrap();
    app.wait_until("the owner received the port conflict repair", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    let (scope, intent) = owner.submitted.lock().unwrap()[0].clone();
    assert_eq!(scope, Some(expected_scope));
    assert_eq!(intent, CommandIntent::RepairPortConflicts);
    app.wait_for("mixed-port 7890 (可用, mihomo pid=4242)")
        .unwrap();
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}

#[test]
fn port_conflict_repair_refusal_reaches_the_notice_and_keeps_the_observed_conflict() {
    let mut snapshot = core_snapshot();
    snapshot.port_conflicts = port_conflict(false);
    let expected_scope = snapshot.core.scope().unwrap();
    let owner = owner(
        snapshot,
        Reply::Reject(Failure::new(
            ErrorCode::Permission,
            "port repair refused",
            false,
        )),
    );
    let mut app = start(owner.clone());
    open_settings(&mut app, PORT_REPAIR);
    reveal_in_scroll(&mut app, PORT_REPAIR);
    app.wait_for("mixed-port 7890 (占用, mihomo pid=4242)")
        .unwrap();
    app.press(PORT_REPAIR).unwrap();
    app.wait_until("the owner refused the port conflict repair", WAIT, |_| {
        owner.submitted.lock().unwrap().len() == 1
    })
    .unwrap();
    let (scope, intent) = owner.submitted.lock().unwrap()[0].clone();
    assert_eq!(scope, Some(expected_scope));
    assert_eq!(intent, CommandIntent::RepairPortConflicts);
    app.wait_for("text:/port repair refused/").unwrap();
    app.wait_for("mixed-port 7890 (占用, mihomo pid=4242)")
        .unwrap();
    assert!(
        !app.screen()
            .matches("mixed-port 7890 (可用, mihomo pid=4242)")
            .unwrap()
    );
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}
