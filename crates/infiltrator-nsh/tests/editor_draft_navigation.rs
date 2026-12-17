//! test-intent: behavior
//! Real profile navigation and YAML editing over a synthetic read-only host.

use async_trait::async_trait;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::profile_document::ProfileDocumentSnapshot;
use infiltrator_contract::profile_editor_read::{
    ProfileEditorReadSnapshot, ProfileEditorSnapshot, ProfileReadStatus,
};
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
use lurker_core_contract::profile_document_identity::{
    ProfileDocumentIdentity, ProfileDocumentRevision, ProfileDocumentSourceIdentity,
    ProfileDocumentSourceKind, ProfileFormatId, ProfileId, ProfileSchemaVersion,
    ProfileSidecarRevision, ProfileSourceId, ProfileWorkspaceIdentity,
};
use lurker_core_contract::profile_protection::{ProfileWriteAuthorization, ProfileWriteProtection};
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::ViewKind;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, Screen};
use std::slice::from_ref;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(3);
const PROFILE: &str = "editor-draft-fixture";
const PROFILE_NAV: &str = "id:shell-side-profiles";
const PROFILE_ROW: &str = "id:profile-activate-editor-draft-fixture";
const CATALOG: &str = "id:profiles-catalog-summary";
const EDIT: &str = "text:Edit";
const BACK: &str = "id:shell-back";
const DISCARD: &str = "text:Discard draft";
const UNSAVED: &str = "text:Unsaved changes";
const REPLACEMENT: &str = "Replacement owner fixture";
const ORIGINAL: &str = "mixed-port: 7890";
const EDITED: &str = "mixed-port: 7890 # keep this draft";
const FENCED: &str = "mixed-port: 7890 # only the first Core session may see this";

#[derive(Clone, Copy)]
enum SaveReply {
    NoSave,
    ExplicitRefusal,
    AcknowledgedOnly,
}

struct ReadOnlyOwner {
    save_reply: SaveReply,
    source: Mutex<SurfaceSnapshot>,
    editor: ProfileEditorSnapshot,
    ledger: Mutex<Vec<(Option<CoreScope>, CommandIntent)>>,
    last_catalog: Mutex<Option<(CoreScope, Vec<String>)>>,
}

fn load() -> CommandIntent {
    CommandIntent::LoadProfileDocument {
        profile: Some(PROFILE.into()),
    }
}

impl ReadOnlyOwner {
    fn scope(&self) -> CoreScope {
        self.source.lock().unwrap().core.scope().unwrap()
    }

    fn advance_core_owner(&self) -> CoreScope {
        let mut source = self.source.lock().unwrap();
        let previous = source.core.scope().unwrap();
        // Reuse every document/workspace fact and the Core instance ID. The
        // same read-only host now publishes a different Core activation.
        source.core.generation += 1;
        source.core.session_token = Some(SessionToken::new(12));
        source.revision += 1;
        source.pages.profiles.data.as_mut().unwrap().profiles[0].name = REPLACEMENT.into();
        let next = source.core.scope().unwrap();
        assert_ne!(previous, next);
        next
    }

    fn assert_loads(&self, scopes: &[CoreScope]) {
        let expected: Vec<_> = scopes
            .iter()
            .cloned()
            .map(|scope| (Some(scope), load()))
            .collect();
        assert_eq!(
            *self.ledger.lock().unwrap(),
            expected,
            "every request must be a read for the same profile at the rendered Core scope"
        );
    }

    fn record(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let allowed = intent == load();
        let document_write = matches!(intent, CommandIntent::SaveProfileDocument { .. });
        let mut ledger = self.ledger.lock().unwrap();
        ledger.push((scope, intent));
        let request_id = RequestId::new(ledger.len() as u64);
        match (allowed, document_write, self.save_reply) {
            (true, _, _) | (false, true, SaveReply::AcknowledgedOnly) => {
                Ok(CommandResult::Completed { request_id })
            }
            (false, true, SaveReply::ExplicitRefusal) => Ok(CommandResult::Rejected {
                request_id,
                failure: Failure::new(
                    ErrorCode::Permission,
                    "synthetic owner refused before writing",
                    false,
                ),
            }),
            _ => Err(PortError::PermissionDenied(
                "only the synthetic document read is permitted".into(),
            )),
        }
    }
}

#[async_trait]
impl NshHost for ReadOnlyOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        let mut source = self.source.lock().unwrap().clone();
        *self.last_catalog.lock().unwrap() = source.core.scope().zip(
            source
                .pages
                .profiles
                .data
                .as_ref()
                .map(|page| page.profiles.iter().map(|p| p.id.clone()).collect()),
        );
        let ledger = self.ledger.lock().unwrap();
        source.revision += ledger.len() as u64;
        if ledger.iter().any(|(_, intent)| *intent == load()) {
            source.profile_editor = self.editor.clone();
        }
        Ok(source)
    }

    async fn submit(&self, intent: CommandIntent) -> Result<CommandResult, PortError> {
        self.record(None, intent)
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        self.record(scope, intent)
    }
}

fn fixture() -> ReadOnlyOwner {
    let mut source =
        SurfaceSnapshot::unavailable(SURFACE, HostKind::Desktop, Failure::unsupported("fixture"));
    source.language_settings.preference = Some(LanguagePreference::English);
    source.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("synthetic-editor-instance").unwrap(),
        None,
    ));
    source.core.generation = 7;
    source.core.session_token = Some(SessionToken::new(11));
    source.core.lifecycle = CoreLifecycle::Running;
    source.core.failure = None;
    source.pages.profiles = PageData::ready(ProfilesPageSnapshot {
        profiles: vec![ProfileSnapshot {
            id: PROFILE.into(),
            name: "Draft fixture".into(),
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
    let identity = ProfileWorkspaceIdentity::new(
        ProfileDocumentIdentity::new(
            ProfileId::new(PROFILE).unwrap(),
            EngineId::mihomo(),
            ProfileDocumentSourceIdentity::new(
                ProfileDocumentSourceKind::Local,
                ProfileSourceId::new("synthetic-draft-source").unwrap(),
            ),
            ProfileDocumentRevision::new("synthetic-draft-revision").unwrap(),
            ProfileFormatId::new("mihomo-yaml").unwrap(),
            ProfileSchemaVersion::new(1).unwrap(),
        ),
        ProfileSidecarRevision::Absent,
    );
    let editor = ProfileEditorSnapshot {
        document: Some(ProfileDocumentSnapshot::new(
            identity.clone(),
            ORIGINAL,
            ProfileWriteProtection::Editable,
        )),
        read: ProfileEditorReadSnapshot {
            profile: Some(PROFILE.into()),
            observed_workspace_identity: Some(identity.clone()),
            verified_workspace_identity: Some(identity),
            document: ProfileReadStatus::Ready,
            ..Default::default()
        },
        options: None,
        snapshot_history: None,
    };
    ReadOnlyOwner {
        save_reply: SaveReply::NoSave,
        source: Mutex::new(source),
        editor,
        ledger: Mutex::new(Vec::new()),
        last_catalog: Mutex::new(None),
    }
}

/// The composite YAML editor publishes the complete document as the semantic
/// value of its actual input, rather than as the caret sink's native string.
fn document(screen: &Screen) -> Option<(String, String)> {
    let mut documents = screen
        .layout_nodes()
        .into_iter()
        .filter(|node| node.kind == ViewKind::Input && !node.hidden)
        .filter_map(|node| {
            let selector = format!("view:{}", node.id);
            let value = screen.input_text(&selector).unwrap()?;
            value
                .starts_with(ORIGINAL)
                .then(|| (selector, value.to_owned()))
        });
    let actual = documents.next()?;
    assert!(documents.next().is_none(), "ambiguous document input");
    Some(actual)
}

fn mounted_document(app: &mut Headless) -> (String, String) {
    app.wait_until(
        "the actual YAML input contains the loaded document",
        WAIT,
        |screen| document(screen).is_some(),
    )
    .unwrap();
    document(app.screen()).unwrap()
}

fn press_edit(app: &mut Headless) {
    app.wait_for(CATALOG).unwrap();
    app.wait_for(PROFILE_ROW).unwrap();
    app.wait_for(EDIT).unwrap();
    app.press(EDIT).unwrap();
}

fn edit_document(app: &mut Headless, yaml: &str, expected: &str) {
    let suffix = expected.strip_prefix(ORIGINAL).unwrap();
    app.type_text(yaml, "").unwrap();
    app.press_key("End").unwrap();
    app.type_text(yaml, suffix).unwrap();
    app.wait_until(
        "the full local edit reached the same editor input",
        WAIT,
        |screen| screen.input_text(yaml).unwrap() == Some(expected),
    )
    .unwrap();
    app.wait_for(UNSAVED).unwrap();
}

fn back_to_catalog(app: &mut Headless, yaml: &str) {
    app.wait_for(BACK).unwrap();
    app.press(BACK).unwrap();
    app.wait_for(CATALOG).unwrap();
    app.wait_for_gone(yaml, WAIT).unwrap();
    app.wait_for(PROFILE_ROW).unwrap();
}

#[test]
fn toolbar_back_does_not_silently_discard_the_editors_unsaved_yaml() {
    let owner = Arc::new(fixture());
    let first = owner.scope();
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:shell-workspace").unwrap();
    assert!(app.window_state("main").unwrap().unwrap().visible);
    app.set_viewport(Size {
        width: px(1180.0),
        height: px(900.0),
    })
    .unwrap();
    app.wait_for(PROFILE_NAV).unwrap();
    app.press(PROFILE_NAV).unwrap();
    press_edit(&mut app);
    let (yaml, original) = mounted_document(&mut app);
    assert_eq!(original, ORIGINAL);
    owner.assert_loads(from_ref(&first));

    edit_document(&mut app, &yaml, EDITED);
    back_to_catalog(&mut app, &yaml);
    owner.assert_loads(from_ref(&first));
    press_edit(&mut app);
    let (yaml, readback) = mounted_document(&mut app);
    owner.assert_loads(&[first.clone(), first.clone()]);
    assert_eq!(
        readback, EDITED,
        "real Back and reopening the same Ready workspace lost the uncommitted draft"
    );
    app.wait_for(UNSAVED).unwrap();

    app.wait_for(DISCARD).unwrap();
    app.press(DISCARD).unwrap();
    app.wait_until(
        "explicit Discard restores the loaded YAML",
        WAIT,
        |screen| screen.input_text(&yaml).unwrap() == Some(ORIGINAL),
    )
    .unwrap();
    app.wait_for_gone(UNSAVED, WAIT).unwrap();
    back_to_catalog(&mut app, &yaml);
    press_edit(&mut app);
    let (yaml, readback) = mounted_document(&mut app);
    assert_eq!(
        readback, ORIGINAL,
        "a discarded draft must not be recovered"
    );
    owner.assert_loads(&[first.clone(), first.clone(), first.clone()]);

    // First prove the next draft entered the actual retained buffer at the
    // old scope. Then keep all document facts unchanged across the owner
    // transition, so matching workspace identity alone cannot pass.
    edit_document(&mut app, &yaml, FENCED);
    back_to_catalog(&mut app, &yaml);
    press_edit(&mut app);
    let (yaml, readback) = mounted_document(&mut app);
    assert_eq!(readback, FENCED);
    back_to_catalog(&mut app, &yaml);
    let replacement = owner.advance_core_owner();
    app.wait_until(
        "the replacement Core owner's catalog arrived",
        WAIT,
        |screen| {
            screen
                .accessibility(Some(PROFILE_ROW))
                .unwrap()
                .is_some_and(|row| row.name.contains(REPLACEMENT))
        },
    )
    .unwrap();
    press_edit(&mut app);
    let (_, readback) = mounted_document(&mut app);
    owner.assert_loads(&[
        first.clone(),
        first.clone(),
        first.clone(),
        first,
        replacement,
    ]);
    assert_eq!(
        readback, ORIGINAL,
        "the replacement Core owner received a draft from the retired scope"
    );
    assert!(!app.screen().matches(UNSAVED).unwrap());
}

#[test]
fn an_open_yaml_draft_is_not_saveable_by_a_replacement_core() {
    let owner = Arc::new(fixture());
    let first = owner.scope();
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:shell-workspace").unwrap();
    assert!(app.window_state("main").unwrap().unwrap().visible);
    app.set_viewport(Size {
        width: px(1180.0),
        height: px(900.0),
    })
    .unwrap();
    app.wait_for(PROFILE_NAV).unwrap();
    app.press(PROFILE_NAV).unwrap();
    press_edit(&mut app);
    let (yaml, original) = mounted_document(&mut app);
    assert_eq!(original, ORIGINAL);
    edit_document(&mut app, &yaml, EDITED);

    // The owner will not see a Save press at either scope. Inspect the real
    // rendered affordance rather than invoking a command or synthetic Save.
    let save = "text:Save";
    app.wait_for(save).unwrap();
    assert!(app.screen().press_target(save).unwrap().is_some());
    owner.assert_loads(from_ref(&first));

    owner.advance_core_owner();
    // This is the selected profile picker inside the still-mounted editor,
    // not the catalog and not just the fake's in-memory scope change.
    app.wait_for(&format!("text:{REPLACEMENT}")).unwrap();
    let _ = app.settle();
    assert!(!app.screen().matches(CATALOG).unwrap());
    let shown = app.screen().input_text(&yaml).unwrap().unwrap().to_owned();
    owner.assert_loads(from_ref(&first));
    assert!(
        app.screen().press_target(save).unwrap().is_none(),
        "the replacement Core can still Save the previous activation's draft"
    );

    // If the draft is still visible, it is an old read-only local edit,
    // not the replacement owner's authoritative YAML. A composite editor
    // may keep a keyboard sink to select and copy even when it rejects
    // edits, so check the semantic YAML, not the sink's editability.
    if shown == EDITED {
        if let Err(error) = app.type_text(&yaml, "!") {
            assert!(error.contains("not editable"), "{error}");
        }
        assert_eq!(
            app.screen().input_text(&yaml).unwrap(),
            Some(EDITED),
            "typing after the switch must not edit the retired draft"
        );
    } else {
        assert_eq!(shown, ORIGINAL, "no other value was published by the owner");
    }
    owner.assert_loads(from_ref(&first));
}

fn check_save_terminal_then_reopen(reply: SaveReply, replace_scope: bool, expected: &str) {
    let mut fixture = fixture();
    fixture.save_reply = reply;
    let owner = Arc::new(fixture);
    let first = owner.scope();
    let observed = owner
        .editor
        .read
        .verified_workspace_identity
        .clone()
        .unwrap();
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    app.wait_for("id:shell-workspace").unwrap();
    assert!(app.window_state("main").unwrap().unwrap().visible);
    app.set_viewport(Size {
        width: px(1180.0),
        height: px(900.0),
    })
    .unwrap();
    app.wait_for(PROFILE_NAV).unwrap();
    app.press(PROFILE_NAV).unwrap();
    press_edit(&mut app);
    let (yaml, plain) = mounted_document(&mut app);
    assert_eq!(plain, ORIGINAL);
    edit_document(&mut app, &yaml, EDITED);
    let save = "text:Save";
    app.wait_for(save).unwrap();
    assert!(app.screen().press_target(save).unwrap().is_some());
    app.press(save).unwrap();

    app.wait_until(
        "the mounted editor received its save terminal",
        WAIT,
        |screen| {
            screen.layout_nodes().into_iter().any(|node| {
                !node.hidden
                    && node
                        .text
                        .is_some_and(|view| view.text.text.starts_with("Save failed:"))
            })
        },
    )
    .unwrap();
    assert_eq!(app.screen().input_text(&yaml).unwrap(), Some(EDITED));
    let staged = CommandIntent::SaveProfileDocument {
        workspace_identity: observed,
        content: EDITED.into(),
        authorization: ProfileWriteAuthorization::RequireUnlock,
    };
    assert_eq!(
        *owner.ledger.lock().unwrap(),
        [
            (Some(first.clone()), load()),
            (Some(first.clone()), staged.clone())
        ]
    );

    back_to_catalog(&mut app, &yaml);
    let next = if replace_scope {
        let replacement = owner.advance_core_owner();
        app.wait_until(
            "the replacement owner arrived in the catalog",
            WAIT,
            |screen| {
                screen
                    .accessibility(Some(PROFILE_ROW))
                    .unwrap()
                    .is_some_and(|row| row.name.contains(REPLACEMENT))
            },
        )
        .unwrap();
        replacement
    } else {
        first.clone()
    };
    press_edit(&mut app);
    let (_, readback) = mounted_document(&mut app);
    assert_eq!(
        *owner.ledger.lock().unwrap(),
        [
            (Some(first.clone()), load()),
            (Some(first), staged),
            (Some(next), load()),
        ],
        "reopening must only read the fake owner's original document"
    );
    assert_eq!(
        readback, expected,
        "same Ready workspace lost its local draft after a definitive no-write terminal, or an unverified draft was revived"
    );
    if expected == EDITED {
        app.wait_for(UNSAVED).unwrap();
    } else {
        assert!(!app.screen().matches(UNSAVED).unwrap());
    }
}

#[test]
fn a_definitely_refused_save_keeps_the_draft_when_the_same_ready_workspace_is_reopened() {
    check_save_terminal_then_reopen(SaveReply::ExplicitRefusal, false, EDITED);
}

#[test]
fn an_acknowledgement_without_a_write_receipt_does_not_revive_the_draft() {
    check_save_terminal_then_reopen(SaveReply::AcknowledgedOnly, false, ORIGINAL);
}

#[test]
fn a_refused_save_does_not_restore_its_draft_to_a_new_core_scope() {
    check_save_terminal_then_reopen(SaveReply::ExplicitRefusal, true, ORIGINAL);
}

#[path = "editor_draft_navigation/refusal_readback.rs"]
mod refusal_readback;

#[path = "editor_draft_navigation/profile_focus.rs"]
mod profile_focus;

#[path = "editor_draft_navigation/pending_open.rs"]
mod pending_open;
