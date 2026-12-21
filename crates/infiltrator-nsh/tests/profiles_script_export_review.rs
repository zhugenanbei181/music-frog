//! test-intent: behavior
//! Drive the mounted NSH Editor script export review against a synthetic
//! owner: prepare/save/cancel, pending, failure retry, typed unsupported
//! refusal and locale state all flow through the typed export commands.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::profile_document::ProfileDocumentSnapshot;
use infiltrator_contract::profile_editor_read::{
    ProfileEditorReadSnapshot, ProfileEditorSnapshot, ProfileReadStatus,
};
use infiltrator_contract::script_export::{
    DIRECTIVE_DSL_JS_HEADER, ScriptExportKind, ScriptExportOutcome, ScriptExportSnapshot,
};
use infiltrator_contract::script_export_review::{
    ScriptExportDraft, ScriptExportIdentity, ScriptExportReview, ScriptExportSaved,
    ScriptExportValidationScope,
};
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
const PROFILE: &str = "script-export-fixture";
const PROFILE_NAV: &str = "id:shell-side-profiles";
const PROFILE_ROW: &str = "id:profile-activate-script-export-fixture";
const EDIT: &str = "text:Edit";
const SCRIPT_TAB: &str = "text:Script Directive DSL Console";
const PRESET_ID: &str = "streaming-groups";
const PRESET_NAME: &str = "Streaming Services Dedicated Groups (流媒体独立分流分组)";
const FILE_NAME: &str = "streaming-groups.js";
const SAVED_PATH: &str = "/fixture-exports/streaming-groups.js";
const UNOBSERVED_EN: &str = "No sandbox result has been observed.";
const REVIEW_EN: &str = "text:Review export";
const SAVE_EN: &str = "text:Save";
const SAVE_ZH: &str = "text:保存";
const CLOSE_EN: &str = "text:Close";
const CLOSE_ZH: &str = "text:关闭";
const RETRY_EN: &str = "text:Retry sandbox operation";
const BUSY_EN: &str = "Exporting…";
const REVIEW_INSTRUCTIONS_EN: &str = "Review the content before confirming. Confirmation writes the file; cancellation writes nothing.";
const REVIEW_INSTRUCTIONS_ZH: &str = "请审阅即将导出的内容。确认后才写入文件；取消不会写入。";
const SAVED_EN: &str = "Exported";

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
        panic!("the script export review must submit the rendered Core scope");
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
                ProfileSourceId::new("synthetic-export-source").unwrap(),
            ),
            ProfileDocumentRevision::new("synthetic-export-revision").unwrap(),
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
        CoreInstanceId::new("synthetic-script-export-instance").unwrap(),
        None,
    ));
    snapshot.core.generation = 7;
    snapshot.core.session_token = Some(SessionToken::new(11));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.failure = None;
    snapshot.pages.profiles = PageData::ready(ProfilesPageSnapshot {
        profiles: vec![ProfileSnapshot {
            id: PROFILE.into(),
            name: "Script export fixture".into(),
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
        let call = self.calls.recv_timeout(WAIT).expect("owner export command");
        assert_eq!(
            call.scope,
            self.owner.snapshot.lock().unwrap().core.scope(),
            "the export command must carry the rendered Core scope"
        );
        call
    }

    fn press_review(&mut self) -> Call {
        self.app.wait_for(REVIEW_EN).unwrap();
        self.app.press(REVIEW_EN).unwrap();
        self.expect_call()
    }

    fn expect_no_call(&self) {
        if let Ok(call) = self.calls.try_recv() {
            panic!("sent an unintended owner export command: {:?}", call.intent);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ScriptEditor {
    selector: String,
    value: String,
}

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

fn prepared_review(draft: &ScriptExportDraft) -> ScriptExportReview {
    ScriptExportReview {
        identity: ScriptExportIdentity {
            owner: 1,
            sequence: 1,
            sha256: "a".repeat(64),
        },
        draft: draft.clone(),
        snapshot: ScriptExportSnapshot {
            kind: draft.kind,
            profile: draft.profile.clone(),
            file_name: FILE_NAME.into(),
            media_type: draft.kind.media_type().into(),
            content: format!("{DIRECTIVE_DSL_JS_HEADER}\nfixture directive dsl export content"),
            checksum: None,
            honest_note: "directive dsl export note".into(),
            outcome: ScriptExportOutcome::Prepared,
        },
    }
}

fn saved_snapshot(review: &ScriptExportReview) -> ScriptExportSnapshot {
    let mut snapshot = review.snapshot.clone();
    snapshot.outcome = ScriptExportOutcome::Saved {
        path: SAVED_PATH.into(),
        bytes_written: snapshot.content.len(),
    };
    snapshot
}

#[test]
fn mounted_script_export_review_prepares_confirms_and_saves() {
    let preset = ScriptEngine::find_preset(PRESET_ID).expect("built-in preset");
    let mut mounted = Mounted::new();
    select_preset(&mut mounted.app, preset.script_code);
    let (_, yaml_editor) = mounted_editors(&mut mounted.app);
    mounted
        .app
        .type_text(&yaml_editor.selector, "proxies: []")
        .unwrap();
    let call = mounted.press_review();
    let CommandIntent::PrepareScriptExport { draft } = call.intent.clone() else {
        panic!("expected PrepareScriptExport, got {:?}", call.intent);
    };
    assert_eq!(draft.kind, ScriptExportKind::DirectiveDslScript);
    assert_eq!(
        draft.validation_scope,
        ScriptExportValidationScope::Unscoped
    );
    assert_eq!(draft.profile, None);
    assert_eq!(draft.base_yaml, "");
    assert_eq!(draft.mixin_yaml, "");
    assert_eq!(draft.script_code, preset.script_code);
    assert_eq!(draft.preset.as_deref(), Some(PRESET_ID));

    wait_text(
        &mut mounted.app,
        "the owner preparation renders its busy copy",
        BUSY_EN,
    );
    assert!(!mounted.app.screen().matches(REVIEW_EN).unwrap());
    assert!(!mounted.app.screen().matches(SAVE_EN).unwrap());
    assert!(!mounted.app.screen().matches(CLOSE_EN).unwrap());

    let review = prepared_review(&draft);
    let review_identity = review.identity.clone();
    let sha256 = review.identity.sha256.clone();
    call.produced(CommandOutput::ScriptExportPrepared(Box::new(
        review.clone(),
    )));
    wait_text(
        &mut mounted.app,
        "the prepared review renders its instructions",
        REVIEW_INSTRUCTIONS_EN,
    );
    assert!(shows(&mounted.app, FILE_NAME));
    assert!(shows(&mounted.app, &sha256));
    assert!(mounted.app.screen().matches(SAVE_EN).unwrap());
    assert!(mounted.app.screen().matches(CLOSE_EN).unwrap());
    assert!(
        !mounted.app.screen().matches(REVIEW_EN).unwrap(),
        "an open export review refuses a second prepare"
    );

    mounted.app.press(SAVE_EN).unwrap();
    let call = mounted.expect_call();
    let CommandIntent::SaveScriptExport { identity } = call.intent.clone() else {
        panic!("expected SaveScriptExport");
    };
    assert_eq!(identity, review_identity);
    let saved = ScriptExportSaved {
        identity,
        snapshot: saved_snapshot(&review),
    };
    call.produced(CommandOutput::ScriptExportSaved(Box::new(saved)));
    wait_text(
        &mut mounted.app,
        "the saved export renders its outcome and path",
        SAVED_EN,
    );
    assert!(shows(&mounted.app, SAVED_PATH));
    assert!(mounted.app.screen().matches(CLOSE_EN).unwrap());
    assert!(!mounted.app.screen().matches(SAVE_EN).unwrap());
    mounted.expect_no_call();
}

#[test]
fn mounted_script_export_review_cancel_closes_the_review_without_writing() {
    let preset = ScriptEngine::find_preset(PRESET_ID).expect("built-in preset");
    let mut mounted = Mounted::new();
    select_preset(&mut mounted.app, preset.script_code);
    let first = mounted.press_review();
    let CommandIntent::PrepareScriptExport { draft } = first.intent.clone() else {
        panic!("expected PrepareScriptExport");
    };
    let review = prepared_review(&draft);
    let review_identity = review.identity.clone();
    first.produced(CommandOutput::ScriptExportPrepared(Box::new(review)));
    wait_text(
        &mut mounted.app,
        "the prepared review is available to cancel",
        REVIEW_INSTRUCTIONS_EN,
    );

    mounted.app.press(CLOSE_EN).unwrap();
    let call = mounted.expect_call();
    let CommandIntent::CancelScriptExport { identity } = call.intent.clone() else {
        panic!("expected CancelScriptExport");
    };
    assert_eq!(identity, review_identity);
    call.produced(CommandOutput::Unit);
    wait_text(
        &mut mounted.app,
        "the cancelled review returns to the unobserved report",
        UNOBSERVED_EN,
    );
    assert!(!shows(&mounted.app, FILE_NAME));
    assert!(!shows(&mounted.app, SAVED_EN));
    assert!(mounted.app.screen().matches(REVIEW_EN).unwrap());
    mounted.expect_no_call();
}

#[test]
fn mounted_script_export_review_preparation_refusal_offers_retry_of_the_same_prepare() {
    let preset = ScriptEngine::find_preset(PRESET_ID).expect("built-in preset");
    let mut mounted = Mounted::new();
    select_preset(&mut mounted.app, preset.script_code);
    let first = mounted.press_review();
    let expected = first.intent.clone();
    let CommandIntent::PrepareScriptExport { draft } = first.intent.clone() else {
        panic!("expected PrepareScriptExport");
    };
    first.rejected(Failure::new(
        ErrorCode::Network,
        "fixture export composer unavailable",
        true,
    ));
    wait_text(
        &mut mounted.app,
        "the refused preparation renders its failure",
        "fixture export composer unavailable",
    );
    mounted.app.wait_for(RETRY_EN).unwrap();
    assert!(!mounted.app.screen().matches(SAVE_EN).unwrap());
    mounted.app.press(RETRY_EN).unwrap();

    let retry = mounted.expect_call();
    assert_eq!(
        retry.intent, expected,
        "retry repeats the same typed export preparation"
    );
    let review = prepared_review(&draft);
    retry.produced(CommandOutput::ScriptExportPrepared(Box::new(review)));
    wait_text(
        &mut mounted.app,
        "the retried preparation opens the review",
        REVIEW_INSTRUCTIONS_EN,
    );
    assert!(mounted.app.screen().matches(SAVE_EN).unwrap());
    assert!(!mounted.app.screen().matches(RETRY_EN).unwrap());
    mounted.expect_no_call();
}

#[test]
fn mounted_script_export_review_unsupported_preparation_shows_reason_without_retry() {
    let preset = ScriptEngine::find_preset(PRESET_ID).expect("built-in preset");
    let mut mounted = Mounted::new();
    select_preset(&mut mounted.app, preset.script_code);
    let call = mounted.press_review();
    call.rejected(Failure::unsupported("this host has no save port"));
    wait_text(
        &mut mounted.app,
        "the unsupported preparation renders its typed reason",
        "this host has no save port",
    );
    mounted.app.wait_for(CLOSE_EN).unwrap();
    assert!(
        !mounted.app.screen().matches(RETRY_EN).unwrap(),
        "an unsupported refusal must not offer a retry"
    );
    assert!(!mounted.app.screen().matches(SAVE_EN).unwrap());
    mounted.expect_no_call();
}

#[test]
fn mounted_script_export_review_keeps_its_state_across_locale_changes() {
    let preset = ScriptEngine::find_preset(PRESET_ID).expect("built-in preset");
    let mut mounted = Mounted::new();
    select_preset(&mut mounted.app, preset.script_code);
    let call = mounted.press_review();
    let CommandIntent::PrepareScriptExport { draft } = call.intent.clone() else {
        panic!("expected PrepareScriptExport");
    };
    let review = prepared_review(&draft);
    call.produced(CommandOutput::ScriptExportPrepared(Box::new(review)));
    wait_text(
        &mut mounted.app,
        "the English review opens with its instructions",
        REVIEW_INSTRUCTIONS_EN,
    );
    assert!(mounted.app.screen().matches(SAVE_EN).unwrap());
    assert!(mounted.app.screen().matches(CLOSE_EN).unwrap());
    let english = mounted
        .app
        .screen()
        .texts()
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();

    mounted.owner.update(|snapshot| {
        snapshot.language_settings.preference = Some(LanguagePreference::SimplifiedChinese);
    });
    mounted.app.run_for(Duration::from_millis(1200)).unwrap();
    wait_text(
        &mut mounted.app,
        "the review translates to the published Chinese locale",
        REVIEW_INSTRUCTIONS_ZH,
    );
    assert!(shows(&mounted.app, FILE_NAME));
    assert!(!shows(&mounted.app, REVIEW_INSTRUCTIONS_EN));
    assert!(mounted.app.screen().matches(SAVE_ZH).unwrap());
    assert!(mounted.app.screen().matches(CLOSE_ZH).unwrap());
    assert!(!mounted.app.screen().matches(SAVE_EN).unwrap());
    assert!(!mounted.app.screen().matches(CLOSE_EN).unwrap());
    let chinese = mounted
        .app
        .screen()
        .texts()
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    assert_ne!(english, chinese, "the review copy follows the locale");
    mounted.expect_no_call();
}
