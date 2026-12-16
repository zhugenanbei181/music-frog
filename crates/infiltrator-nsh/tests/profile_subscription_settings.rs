//! Only the real NSH form is mounted. This owner accepts synthetic values
//! in memory; it never reads from disk or contacts a subscription server.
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
use lurker_core_contract::page::{PageData, PageStatus};
use lurker_core_contract::profile_protection::ProfileWriteProtection;
use lurker_core_ports::error::PortError;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(4);
const ID: &str = "fixture-settings-id";
const FIRST: &str = "Juniper settings fixture · 订阅";
const SECOND: &str = "Replacement settings fixture · 订阅";
const FIXTURE_ORIGIN: &str = "https://fixture-origin.example.test/…";
const FIXTURE_URL: &str = "https://fixture-user:fixture-password@fixture-origin.example.test/fixture-path?custom=fixture-query#fixture-fragment";
const NEW_URL: &str = "https://new-origin.example.test/replacement-path?custom=replacement-query";
const NEW_ORIGIN: &str = "https://new-origin.example.test/…";
const REPLACE: &str = "id:profiles_settings_replace_url";
const HOURS: &str = "id:profiles_update_interval";
const FETCH_AGENT: &str = "id:profiles_user_agent_placeholder";
const SAVE_POLICY: &str = "保存更新策略";
const SAVE_REQUEST: &str = "保存请求设置";
const INITIAL_AGENT: &str = "SyntheticAgent/1";
const REFUSED: &str = "未能确认保存结果。请核对设置后重试。";
static BOOT: Mutex<()> = Mutex::new(());

struct Request {
    scope: CoreScope,
    intent: CommandIntent,
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    calls: Sender<Request>,
    refuse_once: AtomicBool,
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("a settings write must carry its rendered Core scope")
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let mut snapshot = self.snapshot.lock().unwrap();
        assert_eq!(scope, snapshot.core.scope());
        assert!(matches!(snapshot.pages.profiles.status, PageStatus::Ready));
        self.calls
            .send(Request {
                scope: scope.unwrap(),
                intent: intent.clone(),
            })
            .unwrap();

        let request_id = RequestId(1);
        if self.refuse_once.swap(false, Ordering::SeqCst) {
            return Ok(CommandResult::Rejected {
                request_id,
                // A provider/owner error isn't safe display copy. Include
                // both fake full URLs to exercise that boundary.
                failure: Failure::new(
                    ErrorCode::InvalidInput,
                    format!("Cannot update {FIXTURE_URL} to {NEW_URL}"),
                    true,
                ),
            });
        }

        let record = &mut snapshot.pages.profiles.data.as_mut().unwrap().profiles[0];
        match intent {
            CommandIntent::UpdateSubscriptionSchedule { profile_id, draft } => {
                assert_eq!(profile_id, ID);
                record.url = draft.url;
                record.auto_update_enabled = draft.auto_update_enabled;
                record.update_interval_hours = draft.update_interval_hours.parse().ok();
                record.cron_expression = draft.cron_expression;
            }
            CommandIntent::UpdateSubscriptionFetchSettings {
                profile_id,
                user_agent,
                insecure_skip_verify,
            } => {
                assert_eq!(profile_id, ID);
                record.user_agent = user_agent.unwrap_or_default();
                record.insecure_skip_verify = insecure_skip_verify;
            }
            _ => panic!("unexpected subscription settings operation"),
        }
        snapshot.revision += 1;
        Ok(CommandResult::Completed { request_id })
    }
}

impl Owner {
    fn current(&self) -> ProfileSnapshot {
        self.snapshot
            .lock()
            .unwrap()
            .pages
            .profiles
            .data
            .as_ref()
            .unwrap()
            .profiles[0]
            .clone()
    }

    fn replace(&self) {
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.core.identity = Some(identity("replaced-settings-owner"));
        snapshot.pages.profiles.data.as_mut().unwrap().profiles[0].name =
            "Replacement settings fixture".into();
        snapshot.revision += 1;
    }

    fn page_status(&self, status: PageStatus) {
        let mut snapshot = self.snapshot.lock().unwrap();
        // The same underlying data deliberately remains attached even
        // when this read is no longer authoritative for writing.
        snapshot.pages.profiles.status = status;
        snapshot.revision += 1;
    }
}

fn identity(id: &str) -> CoreIdentity {
    CoreIdentity::new(EngineId::mihomo(), CoreInstanceId::new(id).unwrap(), None)
}

fn start() -> (
    MutexGuard<'static, ()>,
    Headless,
    Arc<Owner>,
    Receiver<Request>,
) {
    let boot = BOOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut snapshot =
        SurfaceSnapshot::unavailable(SURFACE, HostKind::Desktop, Failure::unsupported("fixture"));
    snapshot.core.identity = Some(identity("first-settings-owner"));
    snapshot.core.generation = 17;
    snapshot.core.lifecycle = CoreLifecycle::Stopped;
    snapshot.core.failure = None;
    snapshot.pages.profiles = PageData::ready(ProfilesPageSnapshot {
        profiles: vec![ProfileSnapshot {
            id: ID.into(),
            name: "Juniper settings fixture".into(),
            url: FIXTURE_URL.into(),
            updated_at: String::new(),
            upload_bytes: None,
            download_bytes: None,
            total_bytes: None,
            is_active: true,
            user_agent: INITIAL_AGENT.into(),
            insecure_skip_verify: false,
            // Provider-controlled metadata must not reintroduce a hidden URL.
            etag: Some(FIXTURE_URL.into()),
            last_modified: None,
            has_backup: false,
            cron_expression: None,
            auto_update_enabled: true,
            update_interval_hours: Some(12),
            next_update: None,
            auto_reload_core: false,
            filter: Default::default(),
            filter_source: Err(Failure::unsupported("unused here")),
            write_protection: ProfileWriteProtection::RemoteSubscription,
        }],
        auto_update_interval_hours: 24,
        updating: false,
        aggregation: None,
        aggregation_templates: Vec::new(),
        aggregation_templates_available: false,
        snapshot_history: None,
        apply_transaction: None,
        named_overrides: Default::default(),
    });
    let (calls, received) = channel();
    let owner = Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        calls,
        refuse_once: AtomicBool::new(false),
    });
    queue_host(owner.clone());
    let mut app = Headless::start(EngineConfig::new(Root::of::<App>())).unwrap();
    app.wait_for("核心概览").unwrap();
    app.press("配置订阅").unwrap();
    app.wait_for(FIRST).unwrap();
    open(&mut app);
    (boot, app, owner, received)
}

fn open(app: &mut Headless) {
    app.press("订阅设置").unwrap();
    app.wait_for(SAVE_POLICY).unwrap();
}

fn no_write(app: &mut Headless, calls: &Receiver<Request>) {
    app.wait(Duration::from_millis(80)).unwrap();
    assert!(matches!(calls.try_recv(), Err(TryRecvError::Empty)));
}

fn no_secret_caption(app: &Headless) {
    let private_fragments = [
        "fixture-user",
        "fixture-password",
        "fixture-path",
        "fixture-query",
        "fixture-fragment",
        "replacement-path",
        "replacement-query",
    ];
    assert!(
        app.screen()
            .layout_nodes()
            .iter()
            .filter_map(|view| view.text.as_ref())
            .all(|node| {
                let text = node.text.visible_text();
                private_fragments.iter().all(|value| !text.contains(value))
            }),
        "rendered subscription copy disclosed a private URL component"
    );
}

#[test]
fn settings_show_only_safe_origin_and_cancel_does_not_keep_the_replacement() {
    let (_boot, mut app, owner, calls) = start();
    // The old real input held the saved value; no test id is required to
    // demonstrate that the sensitive field was populated in the baseline.
    let saved_text = format!("text:{FIXTURE_URL}");
    assert!(
        app.screen()
            .input_field_text(&saved_text)
            .unwrap()
            .is_none(),
        "the already saved subscription URL must not prefill a native input"
    );
    no_secret_caption(&app);
    app.wait_for(&format!("text:{FIXTURE_ORIGIN}")).unwrap();
    assert_eq!(app.screen().input_field_text(REPLACE).unwrap(), Some(""));
    assert!(!app.screen().enabled(SAVE_POLICY).unwrap());

    app.type_text(REPLACE, NEW_URL).unwrap();
    assert!(app.screen().enabled(SAVE_POLICY).unwrap());
    no_secret_caption(&app);
    app.press("取消").unwrap();
    app.wait_for_gone(SAVE_POLICY, WAIT).unwrap();
    assert!(owner.current().url == FIXTURE_URL);
    no_write(&mut app, &calls);

    open(&mut app);
    assert_eq!(app.screen().input_field_text(REPLACE).unwrap(), Some(""));
    assert!(!app.screen().enabled(SAVE_POLICY).unwrap());
    no_write(&mut app, &calls);
}

#[test]
fn a_blank_replacement_preserves_the_ready_source_when_changing_only_cadence() {
    let (_boot, mut app, owner, calls) = start();
    app.clear(HOURS).unwrap();
    app.type_text(HOURS, "24").unwrap();
    assert_eq!(app.screen().input_field_text(REPLACE).unwrap(), Some(""));
    app.press(SAVE_POLICY).unwrap();
    let request = calls.recv_timeout(WAIT).unwrap();
    let CommandIntent::UpdateSubscriptionSchedule { profile_id, draft } = request.intent else {
        panic!("expected a typed schedule command");
    };
    assert_eq!(profile_id, ID);
    assert_eq!(request.scope.identity, identity("first-settings-owner"));
    assert_eq!(draft.update_interval_hours, "24");
    assert!(
        draft.url == FIXTURE_URL,
        "retained source is not a blank or replacement"
    );
    assert!(owner.current().url == FIXTURE_URL);
    app.wait_until("confirmed cadence 24", WAIT, |screen| {
        screen
            .texts()
            .iter()
            .any(|line| line.contains("24") && line.contains("小时"))
    })
    .unwrap();
    no_secret_caption(&app);
    no_write(&mut app, &calls);

    app.clear(HOURS).unwrap();
    app.type_text(HOURS, "36").unwrap();
    owner.page_status(PageStatus::Empty);
    app.wait_for("id:profiles-settings-source-unavailable")
        .unwrap();
    assert!(app.press(SAVE_POLICY).is_err());
    no_write(&mut app, &calls);
    assert_eq!(owner.current().update_interval_hours, Some(24));

    owner.page_status(PageStatus::Ready);
    app.wait_for(SAVE_POLICY).unwrap();
    assert_eq!(app.screen().input_field_text(HOURS).unwrap(), Some("24"));
    app.type_text(HOURS, "0").unwrap();
    owner.page_status(PageStatus::Failed {
        failure: Failure::new(ErrorCode::Internal, "Synthetic catalog read denied", true),
    });
    app.wait_for_gone(SAVE_POLICY, WAIT).unwrap();
    assert!(app.press(SAVE_POLICY).is_err());
    no_write(&mut app, &calls);
    assert_eq!(owner.current().update_interval_hours, Some(24));
}

#[test]
fn a_same_id_owner_switch_retires_the_open_form_and_does_not_inherit_a_draft() {
    let (_boot, mut app, owner, calls) = start();
    let agent = if app.screen().matches(FETCH_AGENT).unwrap() {
        FETCH_AGENT
    } else {
        "text:SyntheticAgent/1"
    };
    app.type_text(agent, "-draft").unwrap();
    assert!(app.screen().enabled(SAVE_REQUEST).unwrap());
    owner.replace();
    app.wait_for(SECOND).unwrap();

    assert!(
        app.press(SAVE_REQUEST).is_err(),
        "a draft from the retired owner must not be submitted with the replacement scope"
    );
    app.wait_for("id:profiles-settings-owner-changed").unwrap();
    no_write(&mut app, &calls);
    app.press("取消").unwrap();
    app.wait_for_gone("id:profiles-settings-owner-changed", WAIT)
        .unwrap();
    open(&mut app);
    assert_eq!(
        app.screen().input_field_text(FETCH_AGENT).unwrap(),
        Some(INITIAL_AGENT)
    );
    assert_eq!(app.screen().input_field_text(REPLACE).unwrap(), Some(""));
    assert!(!app.screen().enabled(SAVE_REQUEST).unwrap());

    app.type_text(FETCH_AGENT, "-new-owner").unwrap();
    app.press(SAVE_REQUEST).unwrap();
    let request = calls.recv_timeout(WAIT).unwrap();
    assert_eq!(request.scope.identity, identity("replaced-settings-owner"));
    assert_eq!(
        request.intent,
        CommandIntent::UpdateSubscriptionFetchSettings {
            profile_id: ID.into(),
            user_agent: Some(format!("{INITIAL_AGENT}-new-owner")),
            insecure_skip_verify: false,
        }
    );
    assert!(owner.current().url == FIXTURE_URL);
    no_write(&mut app, &calls);
}

#[test]
fn a_refused_replacement_does_not_echo_credentials_and_is_cleared_after_readback() {
    let (_boot, mut app, owner, calls) = start();
    owner.refuse_once.store(true, Ordering::SeqCst);
    app.type_text(REPLACE, NEW_URL).unwrap();
    app.press(SAVE_POLICY).unwrap();
    app.wait_for(REFUSED).unwrap();
    let failed = calls.recv_timeout(WAIT).unwrap();
    no_secret_caption(&app);
    assert!(owner.current().url == FIXTURE_URL);
    assert!(app.screen().enabled(SAVE_POLICY).unwrap());

    app.press(SAVE_POLICY).unwrap();
    let retry = calls.recv_timeout(WAIT).unwrap();
    assert_eq!(failed.scope, retry.scope);
    // No formatting of the sensitive command body, even on failure.
    assert!(
        failed.intent == retry.intent,
        "retry differs from the user's draft"
    );
    let CommandIntent::UpdateSubscriptionSchedule { draft, .. } = retry.intent else {
        panic!("expected a typed schedule command");
    };
    assert!(
        draft.url == NEW_URL,
        "this action must contain the explicit replacement"
    );
    app.wait_for(&format!("text:{NEW_ORIGIN}")).unwrap();
    assert_eq!(app.screen().input_field_text(REPLACE).unwrap(), Some(""));
    no_secret_caption(&app);
    assert!(!app.shows(REFUSED));
    no_write(&mut app, &calls);
}
