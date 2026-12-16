//! The mounted NSH catalog: only the fake owner writes active-profile
//! readbacks. Tests press and type through the controls, never through
//! private setters.
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{
    ProfileSnapshot, ProfilesPageSnapshot, SurfaceSnapshot,
};
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::profile_protection::ProfileWriteProtection;
use lurker_core_ports::error::PortError;
use nsh_core::Command;
use nsh_core::platform::ColorScheme;
use nsh_core::prelude::{Size, px};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::oneshot;

const WAIT: Duration = Duration::from_secs(4);
const FIRST: &str = "opaque-north";
const SECOND: &str = "opaque-south";
const THIRD: &str = "opaque-night";
const NORTH: &str = "id:profile-activate-opaque-north";
const SOUTH: &str = "id:profile-activate-opaque-south";
const NIGHT: &str = "id:profile-activate-opaque-night";
const SEARCH: &str = "id:profiles-search";
const CLEAR: &str = "id:profiles-search-clear";
const SUMMARY: &str = "profiles-catalog-summary";
const RESULTS: &str = "profiles-catalog-results";
const SWITCH: &str = "profiles-switch-status";

static BOOT: Mutex<()> = Mutex::new(());

struct Request {
    scope: CoreScope,
    intent: CommandIntent,
    reply: oneshot::Sender<CommandResult>,
}

impl Request {
    fn completed(self) {
        self.reply
            .send(CommandResult::Completed {
                request_id: RequestId(1),
            })
            .unwrap();
    }

    fn refuse(self) {
        self.reply
            .send(CommandResult::Rejected {
                request_id: RequestId(1),
                failure: Failure::new(
                    ErrorCode::Configuration,
                    "The owner rejected this workspace",
                    true,
                ),
            })
            .unwrap();
    }
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    calls: Sender<Request>,
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("catalog writes must carry their rendered scope")
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        assert_eq!(scope, self.snapshot.lock().unwrap().core.scope());
        let (reply, result) = oneshot::channel();
        self.calls
            .send(Request {
                scope: scope.expect("a scoped write"),
                intent,
                reply,
            })
            .unwrap();
        result
            .await
            .map_err(|_| PortError::Failed("test did not settle the owner request".into()))
    }
}

impl Owner {
    fn publish_active(&self, id: &str, generation: u64, instance: &str) {
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.core.generation = generation;
        snapshot.core.identity = Some(identity(instance));
        for profile in &mut snapshot.pages.profiles.data.as_mut().unwrap().profiles {
            profile.is_active = profile.id == id;
        }
        snapshot.revision += 1;
    }
}

fn identity(instance: &str) -> CoreIdentity {
    CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new(instance).unwrap(),
        None,
    )
}

fn profile(id: &str, name: &str, remote: bool, current: bool) -> ProfileSnapshot {
    ProfileSnapshot {
        id: id.into(),
        name: name.into(),
        url: if remote {
            "https://profiles.example.test/sub?token=ignored-catalog-search".into()
        } else {
            String::new()
        },
        updated_at: String::new(),
        upload_bytes: None,
        download_bytes: None,
        total_bytes: None,
        is_active: current,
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
        filter_source: Err(Failure::unsupported("not part of this scenario")),
        write_protection: ProfileWriteProtection::Editable,
    }
}

fn page(profiles: Vec<ProfileSnapshot>) -> ProfilesPageSnapshot {
    ProfilesPageSnapshot {
        profiles,
        auto_update_interval_hours: 0,
        updating: false,
        aggregation: None,
        aggregation_templates: Vec::new(),
        aggregation_templates_available: false,
        snapshot_history: None,
        apply_transaction: None,
        named_overrides: Default::default(),
    }
}

fn start(
    profiles: PageData<ProfilesPageSnapshot>,
) -> (
    MutexGuard<'static, ()>,
    Headless,
    Arc<Owner>,
    Receiver<Request>,
) {
    let lock = BOOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (calls, requests) = channel();
    let mut snapshot =
        SurfaceSnapshot::unavailable(SURFACE, HostKind::Desktop, Failure::unsupported("test"));
    snapshot.core.identity = Some(identity("profiles-catalog-owner"));
    snapshot.core.generation = 17;
    snapshot.core.lifecycle = CoreLifecycle::Stopped;
    snapshot.core.failure = None;
    snapshot.pages.profiles = profiles;
    let owner = Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        calls,
    });
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.color_scheme = ColorScheme::Dark;
    let mut app = Headless::start(config).unwrap();
    app.wait_for("核心概览").unwrap();
    app.press("配置订阅").unwrap();
    (lock, app, owner, requests)
}

fn ready() -> PageData<ProfilesPageSnapshot> {
    PageData::ready(page(vec![
        profile(FIRST, "North Relay", true, true),
        profile(SECOND, "South Lab", false, false),
        profile(THIRD, "Night Relay", true, false),
    ]))
}

fn panel(app: &mut Headless, id: &str, expected: &str) {
    app.wait_until(expected, WAIT, |screen| {
        screen.layout_nodes().iter().any(|node| {
            node.test_id.as_deref() == Some(id)
                && !node.hidden
                && node
                    .text
                    .as_ref()
                    .is_some_and(|t| t.text.visible_text().contains(expected))
        })
    })
    .unwrap();
}

fn clear_query(app: &mut Headless) {
    let input = app.screen().id(SEARCH).unwrap();
    let seen = app.screen().commands().len();
    app.press(CLEAR).unwrap();
    app.wait_for_gone(CLEAR, WAIT).unwrap();
    assert_eq!(app.screen().input_field_text(SEARCH).unwrap(), Some(""));
    assert!(
        app.screen().commands()[seen..]
            .iter()
            .any(|(node, command)| *node == input && matches!(command, Command::Focus)),
        "clearing should restore typing focus"
    );
}

fn next_switch(calls: &Receiver<Request>, id: &str) -> Request {
    let request = calls.recv_timeout(WAIT).unwrap();
    assert_eq!(
        request.intent,
        CommandIntent::SwitchProfile {
            profile_id: id.into()
        }
    );
    request
}

#[test]
fn catalog_search_matches_names_and_kinds_and_clears_without_changing_current() {
    let (_boot, mut app, _, calls) = start(ready());
    app.set_viewport(Size {
        width: px(390.0),
        height: px(740.0),
    })
    .unwrap();
    app.wait_for(SEARCH).unwrap();
    assert!(app.screen().matches("label:按配置名称或类型搜索").unwrap());
    app.wait_for(NORTH).unwrap();
    assert!(app.screen().selected(NORTH).unwrap());
    assert!(!app.screen().matches(CLEAR).unwrap());

    app.type_text(SEARCH, "  sOuTH  ").unwrap();
    panel(&mut app, RESULTS, "找到 1 个匹配项，共 3 个配置");
    app.wait_for(SOUTH).unwrap();
    app.wait_for_gone(NORTH, WAIT).unwrap();
    app.wait_for_gone(NIGHT, WAIT).unwrap();
    panel(&mut app, SUMMARY, "当前选用：North Relay");
    clear_query(&mut app);

    app.type_text(SEARCH, "订阅").unwrap();
    panel(&mut app, RESULTS, "找到 2 个匹配项");
    app.wait_for(NORTH).unwrap();
    app.wait_for(NIGHT).unwrap();
    app.wait_for_gone(SOUTH, WAIT).unwrap();
    clear_query(&mut app);

    app.type_text(SEARCH, "ignored-catalog-search").unwrap();
    panel(&mut app, RESULTS, "没有匹配的配置");
    app.wait_for_gone(NORTH, WAIT).unwrap();
    app.wait_for_gone(SOUTH, WAIT).unwrap();
    app.wait_for_gone(NIGHT, WAIT).unwrap();
    panel(&mut app, SUMMARY, "当前选用：North Relay");
    clear_query(&mut app);
    app.wait_for(NORTH).unwrap();
    assert!(app.screen().selected(NORTH).unwrap());
    assert!(
        calls.try_recv().is_err(),
        "filtering must not write to the owner"
    );
}

#[test]
fn catalog_loading_empty_and_read_failure_do_not_look_like_a_filter_miss() {
    let (_boot, mut app, owner, calls) = start(PageData::loading());
    panel(&mut app, SUMMARY, "正在加载…");
    assert!(!app.screen().matches(SEARCH).unwrap());
    assert!(!app.shows("没有匹配的配置"));

    owner.snapshot.lock().unwrap().pages.profiles = PageData::empty(page(vec![]));
    panel(&mut app, RESULTS, "暂无配置");
    assert!(!app.screen().matches(SEARCH).unwrap());

    owner.snapshot.lock().unwrap().pages.profiles = PageData::failed(Failure::new(
        ErrorCode::Network,
        "Catalog read refused",
        true,
    ));
    panel(&mut app, SUMMARY, "读取失败 · Catalog read refused");
    app.wait_for_gone("id:profiles-catalog-results", WAIT)
        .unwrap();
    assert!(!app.shows("没有匹配的配置"));
    assert!(!app.screen().matches(SEARCH).unwrap());
    assert!(calls.try_recv().is_err());
}

#[test]
fn catalog_switch_stays_single_flight_across_search_and_waits_for_current_readback() {
    let (_boot, mut app, owner, calls) = start(ready());
    app.wait_for(SEARCH).unwrap();
    app.type_text(SEARCH, "South").unwrap();
    app.wait_for(SOUTH).unwrap();
    app.press(SOUTH).unwrap();
    let request = next_switch(&calls, SECOND);
    assert_eq!(request.scope.generation.value(), 17);
    panel(&mut app, SWITCH, "正在切换到 South Lab");
    assert!(!app.screen().enabled(SOUTH).unwrap());
    assert!(!app.screen().selected(SOUTH).unwrap());

    clear_query(&mut app);
    app.type_text(SEARCH, "Night").unwrap();
    app.wait_for(NIGHT).unwrap();
    app.wait_for_gone(SOUTH, WAIT).unwrap();
    assert!(app.press(NIGHT).is_err());
    panel(&mut app, SWITCH, "正在切换到 South Lab");
    panel(&mut app, SUMMARY, "当前选用：North Relay");
    assert!(calls.try_recv().is_err());

    // A terminal with no new owner observation is not a selected badge.
    request.completed();
    panel(&mut app, SWITCH, "还未确认当前配置已变更");
    panel(&mut app, SUMMARY, "当前选用：North Relay");
    assert!(!app.screen().selected(NIGHT).unwrap());

    // Profile activation can advance the owning instance by reloading.
    owner.publish_active(SECOND, 18, "profiles-catalog-owner");
    panel(&mut app, SUMMARY, "当前选用：South Lab");
    app.wait_for_gone("id:profiles-switch-status", WAIT)
        .unwrap();
    clear_query(&mut app);
    app.wait_for(SOUTH).unwrap();
    assert!(app.screen().selected(SOUTH).unwrap());
    assert!(!app.screen().selected(NORTH).unwrap());
    app.press(SOUTH).unwrap();
    assert!(
        calls.try_recv().is_err(),
        "pressing the current profile is a no-op"
    );
}

#[test]
fn catalog_switch_displays_refusal_then_retries_the_exact_profile() {
    let (_boot, mut app, owner, calls) = start(ready());
    app.wait_for(SOUTH).unwrap();
    app.press(SOUTH).unwrap();
    next_switch(&calls, SECOND).refuse();
    panel(
        &mut app,
        SWITCH,
        "无法切换到 South Lab：The owner rejected this workspace",
    );
    panel(&mut app, SUMMARY, "当前选用：North Relay");
    assert!(!app.screen().selected(SOUTH).unwrap());
    app.wait_for("id:profiles-switch-retry").unwrap();
    app.press("id:profiles-switch-retry").unwrap();
    let retry = next_switch(&calls, SECOND);
    assert_eq!(retry.scope.generation.value(), 17);
    owner.publish_active(SECOND, 18, "profiles-catalog-owner");
    retry.completed();
    panel(&mut app, SUMMARY, "当前选用：South Lab");
    app.wait_for_gone("id:profiles-switch-status", WAIT)
        .unwrap();
    assert!(app.screen().selected(SOUTH).unwrap());
}

#[test]
fn catalog_switch_never_rebinds_a_late_success_to_a_different_core() {
    let (_boot, mut app, owner, calls) = start(ready());
    app.wait_for(SOUTH).unwrap();
    app.press(SOUTH).unwrap();
    let old = next_switch(&calls, SECOND);
    owner.publish_active(THIRD, 18, "replacement-core");
    panel(&mut app, SUMMARY, "当前选用：Night Relay");
    panel(&mut app, SWITCH, "内核已切换");
    old.completed();
    app.wait_for(NIGHT).unwrap();
    assert!(!app.screen().selected(SOUTH).unwrap());
    assert!(app.screen().selected(NIGHT).unwrap());

    // A fresh user gesture for this catalog starts against its own scope.
    app.press(SOUTH).unwrap();
    let current = next_switch(&calls, SECOND);
    assert_eq!(current.scope.identity, identity("replacement-core"));
    owner.publish_active(SECOND, 19, "replacement-core");
    current.completed();
    panel(&mut app, SUMMARY, "当前选用：South Lab");
    assert!(calls.try_recv().is_err());
}
