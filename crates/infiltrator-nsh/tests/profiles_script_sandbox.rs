//! test-intent: behavior
//! Drive the mounted NSH Editor script console against a synthetic owner:
//! presets, pending/success/clear, failure retry and locale copy all flow
//! through the typed script commands and the shared workbench model.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::profile_document::ProfileDocumentSnapshot;
use infiltrator_contract::profile_editor_read::{
    ProfileEditorReadSnapshot, ProfileEditorSnapshot, ProfileReadStatus,
};
use infiltrator_contract::script_run::{
    ScriptClearReceipt, ScriptOperationId, ScriptRunRequest, ScriptRunResult,
};
use infiltrator_contract::script_sandbox::ScriptSandboxSnapshot;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{
    ProfileSnapshot, ProfilesPageSnapshot, SurfaceSnapshot,
};
use infiltrator_domain::script_engine::ScriptEngine;
use infiltrator_nsh::store::{NshHost, queue_host};
use infiltrator_nsh::{App, SURFACE};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::profile_document_identity::{
    ProfileDocumentIdentity, ProfileDocumentRevision, ProfileDocumentSourceIdentity,
    ProfileDocumentSourceKind, ProfileFormatId, ProfileId, ProfileSchemaVersion,
    ProfileSidecarRevision, ProfileSourceId, ProfileWorkspaceIdentity,
};
use lurker_core_contract::profile_protection::ProfileWriteProtection;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::ViewKind;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_core::time::Clock;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::cmp::Ordering;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tokio::sync::oneshot;

const WAIT: Duration = Duration::from_secs(5);
const PROFILE: &str = "script-sandbox-fixture";
const PROFILE_NAV: &str = "id:shell-side-profiles";
const PROFILE_ROW: &str = "id:profile-activate-script-sandbox-fixture";
const EDIT: &str = "text:Edit";
const SCRIPT_TAB: &str = "text:Script Directive DSL Console";
const PRESET_ID: &str = "streaming-groups";
const PRESET_NAME: &str = "Streaming Services Dedicated Groups (流媒体独立分流分组)";
const UNOBSERVED_EN: &str = "No sandbox result has been observed.";
const UNOBSERVED_ZH: &str = "尚未观测到沙盒结果。";
const RUNNING_EN: &str = "Running sandbox…";
const RUN_EN: &str = "text:Run Script";
const RUN_ZH: &str = "text:执行脚本";
const CLEAR_EN: &str = "text:Clear";
const CLEAR_ZH: &str = "text:清空";
const RETRY_EN: &str = "text:Retry sandbox operation";
const LOGS_EN: &str = "Console Logs (console.log)";
const LOGS_ZH: &str = "控制台输出";
const OUTPUT_EN: &str = "Transformed YAML Preview";
const OUTPUT_ZH: &str = "变换后 YAML 预览";

struct Call {
    scope: Option<CoreScope>,
    intent: CommandIntent,
    terminal: oneshot::Sender<CommandResult>,
}

impl Call {
    fn produced(self, output: CommandOutput) {
        self.terminal
            .send(CommandResult::Produced {
                request_id: RequestId(1),
                output: Box::new(output),
            })
            .unwrap();
    }

    fn rejected(self, failure: Failure) {
        self.terminal
            .send(CommandResult::Rejected {
                request_id: RequestId(1),
                failure,
            })
            .unwrap();
    }
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    calls: Sender<Call>,
}

impl Owner {
    fn update(&self, edit: impl FnOnce(&mut SurfaceSnapshot)) {
        let mut snapshot = self.snapshot.lock().unwrap();
        edit(&mut snapshot);
        snapshot.revision += 1;
    }
}

#[async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("the script console must submit the rendered Core scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        if matches!(intent, CommandIntent::LoadProfileDocument { .. }) {
            return Ok(CommandResult::Completed {
                request_id: RequestId(1),
            });
        }
        let (terminal, reply) = oneshot::channel();
        self.calls
            .send(Call {
                scope,
                intent,
                terminal,
            })
            .map_err(|error| PortError::Failed(error.to_string()))?;
        reply
            .await
            .map_err(|error| PortError::Failed(error.to_string()))
    }
}

fn identity() -> ProfileWorkspaceIdentity {
    ProfileWorkspaceIdentity::new(
        ProfileDocumentIdentity::new(
            ProfileId::new(PROFILE).unwrap(),
            EngineId::mihomo(),
            ProfileDocumentSourceIdentity::new(
                ProfileDocumentSourceKind::Local,
                ProfileSourceId::new("synthetic-script-source").unwrap(),
            ),
            ProfileDocumentRevision::new("synthetic-script-revision").unwrap(),
            ProfileFormatId::new("mihomo-yaml").unwrap(),
            ProfileSchemaVersion::new(1).unwrap(),
        ),
        ProfileSidecarRevision::Absent,
    )
}

fn editor_snapshot() -> ProfileEditorSnapshot {
    let workspace = identity();
    ProfileEditorSnapshot {
        document: Some(ProfileDocumentSnapshot::new(
            workspace.clone(),
            "mixed-port: 7890",
            ProfileWriteProtection::Editable,
        )),
        read: ProfileEditorReadSnapshot {
            profile: Some(PROFILE.into()),
            observed_workspace_identity: Some(workspace.clone()),
            verified_workspace_identity: Some(workspace),
            document: ProfileReadStatus::Ready,
            ..Default::default()
        },
        options: None,
        snapshot_history: None,
    }
}

fn owner(calls: Sender<Call>) -> Arc<Owner> {
    let mut snapshot =
        SurfaceSnapshot::unavailable(SURFACE, HostKind::Desktop, Failure::unsupported("fixture"));
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("synthetic-script-sandbox-instance").unwrap(),
        None,
    ));
    snapshot.core.generation = 7;
    snapshot.core.session_token = Some(SessionToken::new(11));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.failure = None;
    snapshot.pages.profiles = PageData::ready(ProfilesPageSnapshot {
        profiles: vec![ProfileSnapshot {
            id: PROFILE.into(),
            name: "Script sandbox fixture".into(),
            url: String::new(),
            updated_at: String::new(),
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
            auto_reload_core: false,
            filter: Default::default(),
            filter_source: Err(Failure::unsupported("one synthetic YAML document")),
            write_protection: ProfileWriteProtection::Editable,
        }],
        auto_update_interval_hours: 0,
        updating: false,
        aggregation: None,
        aggregation_templates: Vec::new(),
        aggregation_templates_available: false,
        snapshot_history: None,
        apply_transaction: None,
        named_overrides: Default::default(),
    });
    snapshot.profile_editor = editor_snapshot();
    Arc::new(Owner {
        snapshot: Mutex::new(snapshot),
        calls,
    })
}

struct Mounted {
    app: Headless,
    owner: Arc<Owner>,
    calls: Receiver<Call>,
}

impl Mounted {
    fn new() -> Self {
        let (calls, received) = channel();
        let owner = owner(calls);
        queue_host(owner.clone());
        let mut config = EngineConfig::new(Root::of::<App>());
        config.environment.os = Os::Linux;
        config.environment.idiom = Idiom::Desktop;
        config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
        let mut app = Headless::start(config).unwrap();
        app.wait_for("id:shell-workspace").unwrap();
        app.set_viewport(Size {
            width: px(1180.0),
            height: px(1000.0),
        })
        .unwrap();
        app.wait_for(PROFILE_NAV).unwrap();
        app.press(PROFILE_NAV).unwrap();
        app.wait_for(PROFILE_ROW).unwrap();
        app.wait_for(EDIT).unwrap();
        app.press(EDIT).unwrap();
        app.wait_for(SCRIPT_TAB).unwrap();
        app.press(SCRIPT_TAB).unwrap();
        Self {
            app,
            owner,
            calls: received,
        }
    }

    fn expect_call(&self) -> Call {
        let call = self.calls.recv_timeout(WAIT).expect("owner script command");
        assert_eq!(
            call.scope,
            self.owner.snapshot.lock().unwrap().core.scope(),
            "the script command must carry the rendered Core scope"
        );
        call
    }

    fn expect_no_call(&self) {
        if let Ok(call) = self.calls.try_recv() {
            panic!("sent an unintended owner script command: {:?}", call.intent);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ScriptEditor {
    selector: String,
    value: String,
}

/// The two mounted script editors, ordered top to bottom: script code then
/// input YAML.
fn script_editors(screen: &Screen) -> Vec<ScriptEditor> {
    let mut found: Vec<(f32, ScriptEditor)> = screen
        .layout_nodes()
        .into_iter()
        .filter(|node| node.kind == ViewKind::Input && !node.hidden)
        .filter_map(|node| {
            let selector = format!("view:{}", node.id);
            let value = screen.input_text(&selector).ok().flatten()?.to_owned();
            Some((node.bounds.origin.y.0, ScriptEditor { selector, value }))
        })
        .collect();
    found.sort_by(|left, right| left.0.partial_cmp(&right.0).unwrap_or(Ordering::Equal));
    found.into_iter().map(|(_, editor)| editor).collect()
}

fn mounted_editors(app: &mut Headless) -> (ScriptEditor, ScriptEditor) {
    app.wait_until(
        "the script tab mounts its two source editors",
        WAIT,
        |screen| script_editors(screen).len() == 2,
    )
    .unwrap();
    let editors = script_editors(app.screen());
    assert_eq!(editors.len(), 2, "unexpected script editors: {editors:?}");
    let mut editors = editors.into_iter();
    (editors.next().unwrap(), editors.next().unwrap())
}

fn shows(app: &Headless, needle: &str) -> bool {
    app.screen()
        .texts()
        .iter()
        .any(|text| text.contains(needle))
}

fn wait_text(app: &mut Headless, description: &str, needle: &str) {
    app.wait_until(description, WAIT, |screen| {
        screen.texts().iter().any(|text| text.contains(needle))
    })
    .unwrap();
}

fn select_preset(app: &mut Headless, preset_code: &str) {
    app.wait_for(&format!("text:{PRESET_NAME}")).unwrap();
    app.press(&format!("text:{PRESET_NAME}")).unwrap();
    app.wait_until("the preset fills the script code editor", WAIT, |screen| {
        script_editors(screen)
            .first()
            .is_some_and(|editor| editor.value == preset_code)
    })
    .unwrap();
}

fn success_snapshot(request: &ScriptRunRequest) -> ScriptRunResult {
    let mut snapshot = ScriptSandboxSnapshot::demo_fixture();
    snapshot.selected_preset = request.preset.clone();
    snapshot.script_code = request.script_code.clone();
    snapshot.input_yaml = request.input_yaml.clone();
    ScriptRunResult {
        operation: request.operation,
        revision: 1,
        snapshot,
    }
}

#[test]
fn mounted_script_sandbox_runs_preset_clears_and_keeps_draft_across_locale() {
    let preset = ScriptEngine::find_preset(PRESET_ID).expect("built-in preset");
    let mut mounted = Mounted::new();
    wait_text(
        &mut mounted.app,
        "the initial script report is explicitly unobserved",
        UNOBSERVED_EN,
    );

    select_preset(&mut mounted.app, &preset.script_code);
    let (code_editor, yaml_editor) = mounted_editors(&mut mounted.app);
    assert_eq!(code_editor.value, preset.script_code);
    assert_eq!(yaml_editor.value, "");
    mounted
        .app
        .type_text(&yaml_editor.selector, "proxies: []")
        .unwrap();
    mounted
        .app
        .wait_until(
            "the input YAML editor holds the typed YAML",
            WAIT,
            |screen| {
                screen
                    .input_text(&yaml_editor.selector)
                    .ok()
                    .flatten()
                    .is_some_and(|value| value == "proxies: []")
            },
        )
        .unwrap();

    mounted.app.wait_for(RUN_EN).unwrap();
    mounted.app.press(RUN_EN).unwrap();
    let call = mounted.expect_call();
    let CommandIntent::RunScriptSandbox { request } = call.intent.clone() else {
        panic!("expected RunScriptSandbox, got {:?}", call.intent);
    };
    assert_eq!(request.operation, ScriptOperationId(1));
    assert_eq!(request.script_code, preset.script_code);
    assert_eq!(request.input_yaml, "proxies: []");
    assert_eq!(request.preset.as_deref(), Some(PRESET_ID));

    wait_text(
        &mut mounted.app,
        "the pending owner run renders its busy copy",
        RUNNING_EN,
    );
    assert!(!mounted.app.screen().matches(RUN_EN).unwrap());
    assert!(!mounted.app.screen().matches(CLEAR_EN).unwrap());

    call.produced(CommandOutput::ScriptSandboxRun(Box::new(success_snapshot(
        &request,
    ))));
    wait_text(
        &mut mounted.app,
        "the success report renders the owner result",
        LOGS_EN,
    );
    wait_text(
        &mut mounted.app,
        "the report renders the matched directive",
        "auto_country_groups",
    );
    assert!(shows(&mounted.app, OUTPUT_EN));
    assert!(!shows(&mounted.app, RUNNING_EN));
    assert!(mounted.app.screen().matches(CLEAR_EN).unwrap());

    mounted.owner.update(|snapshot| {
        snapshot.language_settings.preference = Some(LanguagePreference::SimplifiedChinese);
    });
    mounted.app.run_for(Duration::from_millis(1200)).unwrap();
    wait_text(
        &mut mounted.app,
        "the report translates to the published Chinese locale",
        LOGS_ZH,
    );
    assert!(shows(&mounted.app, OUTPUT_ZH));
    assert!(!shows(&mounted.app, LOGS_EN));
    assert!(mounted.app.screen().matches(RUN_ZH).unwrap());
    assert!(mounted.app.screen().matches(CLEAR_ZH).unwrap());
    let (code_editor, yaml_editor) = mounted_editors(&mut mounted.app);
    assert_eq!(
        code_editor.value, preset.script_code,
        "the language switch keeps the script draft"
    );
    assert_eq!(
        yaml_editor.value, "proxies: []",
        "the language switch keeps the input YAML draft"
    );

    mounted.app.press(CLEAR_ZH).unwrap();
    let call = mounted.expect_call();
    let CommandIntent::ClearScriptSandbox { operation } = call.intent else {
        panic!("expected ClearScriptSandbox");
    };
    assert_eq!(operation, ScriptOperationId(2));
    call.produced(CommandOutput::ScriptSandboxCleared(ScriptClearReceipt {
        operation,
        revision: 2,
    }));
    wait_text(
        &mut mounted.app,
        "the cleared sandbox returns to the unobserved report",
        UNOBSERVED_ZH,
    );
    assert!(!shows(&mounted.app, "auto_country_groups"));
    assert!(!shows(&mounted.app, LOGS_ZH));
    assert!(mounted.app.screen().matches(RUN_ZH).unwrap());
    assert!(mounted.app.screen().matches(CLEAR_ZH).unwrap());
    mounted.expect_no_call();
}

#[test]
fn mounted_script_sandbox_failure_offers_retry_of_the_same_run() {
    let preset = ScriptEngine::find_preset(PRESET_ID).expect("built-in preset");
    let mut mounted = Mounted::new();
    select_preset(&mut mounted.app, &preset.script_code);
    let (_, yaml_editor) = mounted_editors(&mut mounted.app);
    mounted
        .app
        .type_text(&yaml_editor.selector, "proxies: []")
        .unwrap();
    mounted.app.wait_for(RUN_EN).unwrap();
    mounted.app.press(RUN_EN).unwrap();

    let first = mounted.expect_call();
    let expected = first.intent.clone();
    let CommandIntent::RunScriptSandbox { request } = first.intent.clone() else {
        panic!("expected RunScriptSandbox");
    };
    assert_eq!(request.operation, ScriptOperationId(1));
    first.rejected(Failure::new(
        ErrorCode::Network,
        "fixture sandbox transport unavailable",
        true,
    ));
    wait_text(
        &mut mounted.app,
        "the refused sandbox run renders its failure",
        "fixture sandbox transport unavailable",
    );
    mounted.app.wait_for(RETRY_EN).unwrap();
    mounted.app.press(RETRY_EN).unwrap();

    let retry = mounted.expect_call();
    assert_eq!(
        retry.intent, expected,
        "retry repeats the same typed sandbox run request"
    );
    let CommandIntent::RunScriptSandbox { request } = retry.intent.clone() else {
        panic!("expected RunScriptSandbox retry");
    };
    retry.produced(CommandOutput::ScriptSandboxRun(Box::new(success_snapshot(
        &request,
    ))));
    wait_text(
        &mut mounted.app,
        "the retried run renders the success report",
        LOGS_EN,
    );
    assert!(!mounted.app.screen().matches(RETRY_EN).unwrap());
    mounted.expect_no_call();
}
