//! A native YAML buffer and the shared save reducer. Page-level signals
//! outlive individual tabs. A verified, unsent YAML draft can also outlive
//! navigation, in this app's memory only.
use super::super::profiles::action;
use super::inspection;
use super::snippets::{self, SnippetPhase};
use crate::components::ui;
use crate::store::{self, OutputFailure};
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::profile_editor_read::{
    ProfileEditStatusFact, ProfileEditorSnapshot, ProfileReadStatus,
};
use infiltrator_contract::yaml_snippets::utf16_offset_of_column;
use infiltrator_domain::profile_source::hash_document_bytes;
use infiltrator_presentation::{
    profile_edit_session::{
        ProfileEditFinish, ProfileEditObservation, ProfileEditPending, ProfileEditReadTarget,
        ProfileEditSession,
    },
    profile_edit_status_projection,
    profile_editor_projection::{protection_action, protection_hint, protection_label, title},
};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::profile_document_identity::{
    ProfileDocumentIdentity, ProfileWorkspaceIdentity,
};
use lurker_core_contract::profile_protection::ProfileWriteAuthorization;
use nsh_base::{Editor, EditorApi, EditorPosition, EditorSelection, button, theme};
use nsh_core::prelude::*;

#[path = "editor_draft_cache.rs"]
mod draft_cache;

fn source(
    editor: &ProfileEditorSnapshot,
    target: ProfileEditReadTarget,
) -> Option<(&ProfileWorkspaceIdentity, &str)> {
    match target {
        ProfileEditReadTarget::Document => editor
            .document
            .as_ref()
            .map(|doc| (&doc.workspace_identity, doc.content.as_str())),
        ProfileEditReadTarget::Options => editor
            .options
            .as_ref()
            .map(|opt| (&opt.workspace_identity, opt.mixin_yaml.as_str())),
    }
}

fn read_status(
    editor: &ProfileEditorSnapshot,
    target: ProfileEditReadTarget,
) -> &ProfileReadStatus {
    match target {
        ProfileEditReadTarget::Document => &editor.read.document,
        ProfileEditReadTarget::Options => &editor.read.options,
    }
}

/// Cached content may be viewed after a failed refresh, never written.
/// In particular the options read must match *both* the selected profile
/// and the exact document+sidecar revision verified by the owner.
pub(super) fn current(editor: &ProfileEditorSnapshot, target: ProfileEditReadTarget) -> bool {
    let Some((identity, _)) = source(editor, target) else {
        return false;
    };
    editor.read.source_current()
        && editor.read.profile.as_deref() == Some(identity.document.profile_id.as_str())
        && editor.read.verified_workspace_identity.as_ref() == Some(identity)
        && *read_status(editor, target) == ProfileReadStatus::Ready
}

fn writable(
    editor: &ProfileEditorSnapshot,
    target: ProfileEditReadTarget,
    session: &ProfileEditSession,
    unlocked: Option<&ProfileWorkspaceIdentity>,
) -> bool {
    if !current(editor, target)
        || session.source() != editor.read.verified_workspace_identity.as_ref()
        || !session.can_save()
    {
        return false;
    }
    match target {
        ProfileEditReadTarget::Document => editor.document.as_ref().is_some_and(|doc| {
            !doc.write_protection.is_protected() || unlocked == Some(&doc.workspace_identity)
        }),
        ProfileEditReadTarget::Options => true,
    }
}

pub(super) fn begin(
    editor: &ProfileEditorSnapshot,
    target: ProfileEditReadTarget,
    session: &mut ProfileEditSession,
    draft: String,
    unlocked: Option<&ProfileWorkspaceIdentity>,
) -> Option<ProfileEditPending> {
    if !session.dirty(&draft) || !writable(editor, target, session, unlocked) {
        return None;
    }
    let started = match target {
        ProfileEditReadTarget::Document => {
            let authorization = if unlocked == session.source() {
                ProfileWriteAuthorization::ExplicitUnlock
            } else {
                ProfileWriteAuthorization::RequireUnlock
            };
            session.begin_document(draft, authorization)
        }
        ProfileEditReadTarget::Options => session.begin_mixin(draft),
    };
    match started {
        Ok(pending) => Some(pending),
        Err(error) => {
            session.reject(error);
            None
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
enum DraftAuthor {
    #[default]
    Clean,
    Unscoped,
    Scoped(Box<draft_cache::Key>),
}

struct RejectedDraftOrigin {
    key: draft_cache::Key,
    revision: u64,
    baseline_hash: String,
}

impl RejectedDraftOrigin {
    fn matches(&self, editor: &ProfileEditorSnapshot) -> bool {
        let target = ProfileEditReadTarget::Document;
        current(editor, target)
            && source(editor, target).is_some_and(|(identity, content)| {
                *identity == self.key.workspace
                    && hash_document_bytes(content) == self.baseline_hash
            })
    }
}

fn is_definite_rejection(failure: &Failure) -> bool {
    // The document owner rejects these permissions and validation errors
    // without admitting the write. Core-apply/recovery state is not proof.
    !failure.retryable
        && failure.reason.is_none()
        && matches!(
            failure.code,
            ErrorCode::Permission | ErrorCode::Configuration
        )
}

/// The buffer status as independent facts: the owner's status word and
/// whether the unsent draft cannot be retained after leaving the editor.
/// Each fact renders as its own field, never as one glued line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct StatusFacts {
    status: String,
    retention_unavailable: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Buffer {
    owner: Owner,
    editor: Memo<ProfileEditorSnapshot>,
    target: ProfileEditReadTarget,
    draft: Signal<String>,
    session: Signal<ProfileEditSession>,
    unlocked: Signal<Option<ProfileWorkspaceIdentity>>,
    retained: Signal<Option<draft_cache::Key>>,
    author: Signal<DraftAuthor>,
    editor_handle: ComponentRef<Editor>,
    snippet_phase: Signal<SnippetPhase>,
}

impl Buffer {
    pub(super) fn new(editor: Memo<ProfileEditorSnapshot>, target: ProfileEditReadTarget) -> Self {
        let buffer = Self {
            owner: Owner::current(),
            editor,
            target,
            draft: signal(String::new()),
            session: signal(ProfileEditSession::default()),
            unlocked: signal(None),
            retained: signal(None),
            author: signal(DraftAuthor::Clean),
            editor_handle: component_ref(),
            snippet_phase: signal(SnippetPhase::Idle),
        };
        effect(move || {
            let snapshot = editor.get();
            let mut session = buffer.session.get_untracked();
            if let Some((identity, content)) = source(&snapshot, target)
                && session.observe(identity, content, &buffer.draft.get_untracked())
                    == ProfileEditObservation::Updated
            {
                buffer.draft.set(content.to_owned());
                buffer.snippet_phase.set(SnippetPhase::Idle);
            }
            session.observe_read_status(&snapshot.read, target);
            // Load a draft only after a matching Ready observation has
            // established the baseline, never by a displayed name or ID.
            if session.can_edit()
                && !session.dirty(&buffer.draft.get_untracked())
                && let Some(key) = buffer.draft_key(session.source())
                && let Some(text) = draft_cache::restore(&key)
            {
                buffer
                    .author
                    .set(DraftAuthor::Scoped(Box::new(key.clone())));
                buffer.draft.set(text);
                buffer.retained.set(Some(key));
            }
            if !current(&snapshot, target)
                || buffer.unlocked.get_untracked().as_ref() != session.source()
            {
                buffer.unlocked.set(None);
            }
            buffer.session.set(session);
        });
        buffer
    }

    fn draft_key(self, source: Option<&ProfileWorkspaceIdentity>) -> Option<draft_cache::Key> {
        if self.target != ProfileEditReadTarget::Document {
            return None;
        }
        let source = source?;
        let (host, scope, workspace) = store::editor_draft_origin(|snapshot| {
            let editor = &snapshot.profile_editor;
            (current(editor, self.target)
                && editor.read.verified_workspace_identity.as_ref() == Some(source))
            .then(|| source.clone())
        })?;
        Some(draft_cache::Key {
            host,
            scope,
            workspace,
        })
    }

    fn edit(self, text: String) {
        if self.target == ProfileEditReadTarget::Document {
            let (was_dirty, dirty, key) = self.session.with(|session| {
                (
                    session.dirty(&self.draft.get_untracked()),
                    session.dirty(&text),
                    self.draft_key(session.source()),
                )
            });
            if dirty {
                if !was_dirty {
                    self.author
                        .set(key.clone().map_or(DraftAuthor::Unscoped, |key| {
                            DraftAuthor::Scoped(Box::new(key))
                        }));
                }
                // A refresh can leave the same document identity but replace
                // the Core. Never adopt any part of another activation's
                // dirty buffer into the new activation's cache.
                let owned = key.filter(|key| self.draft_belongs_to(key));
                self.retained
                    .set(owned.filter(|key| draft_cache::retain(key, &text)));
            } else {
                self.forget_unsent();
                self.author.set(DraftAuthor::Clean);
            }
        }
        self.draft.set(text);
    }

    fn draft_belongs_to(self, key: &draft_cache::Key) -> bool {
        self.author.with(
            |author| matches!(author, DraftAuthor::Scoped(origin) if origin.same_document(key)),
        )
    }

    fn forget_unsent(self) {
        if let Some(key) = self.retained.get_untracked() {
            draft_cache::forget(&key);
        }
        self.retained.set(None);
    }

    pub(super) fn snippet_phase(self) -> Signal<SnippetPhase> {
        self.snippet_phase
    }

    pub(super) fn snippet_target(self) -> Option<(ProfileDocumentIdentity, String)> {
        if self.target != ProfileEditReadTarget::Document {
            return None;
        }
        let snapshot = self.editor.get_untracked();
        snapshot.document.as_ref().map(|document| {
            (
                document.workspace_identity.document.clone(),
                self.draft.get_untracked(),
            )
        })
    }

    pub(super) fn can_insert_snippet(self) -> bool {
        self.target == ProfileEditReadTarget::Document && self.writable()
    }

    pub(super) fn editor_handle(self) -> ComponentRef<Editor> {
        self.editor_handle
    }

    pub(super) fn apply_snippet_insertion(
        self,
        content: String,
        cursor_line: usize,
        cursor_column: usize,
    ) {
        let line_index = cursor_line.saturating_sub(1);
        let utf16_column = content
            .split('\n')
            .nth(line_index)
            .map(|line| utf16_offset_of_column(line, cursor_column))
            .unwrap_or(0);
        let line = u32::try_from(line_index).unwrap_or(0);
        let column = u32::try_from(utf16_column).unwrap_or(0);
        self.edit(content);
        if let Some(api) = self.editor_handle.api::<EditorApi>() {
            api.set_selections(vec![EditorSelection::caret(EditorPosition::new(
                line, column,
            ))]);
            api.focus();
        }
    }

    pub(super) fn busy(self) -> bool {
        self.session
            .with(|s| s.dirty(&self.draft.get()) || (s.source().is_some() && !s.can_edit()))
    }

    fn writable(self) -> bool {
        self.editor.with(|snapshot| {
            self.session.with(|session| {
                let same_author = !session.dirty(&self.draft.get())
                    || self.author.with(|author| match author {
                        DraftAuthor::Clean | DraftAuthor::Unscoped => true,
                        DraftAuthor::Scoped(origin) => self
                            .draft_key(session.source())
                            .is_some_and(|key| origin.same_document(&key)),
                    });
                same_author
                    && writable(snapshot, self.target, session, self.unlocked.get().as_ref())
            })
        })
    }

    fn capture_rejected_draft_origin(self, intent: &CommandIntent) -> Option<RejectedDraftOrigin> {
        let CommandIntent::SaveProfileDocument {
            workspace_identity,
            content: draft,
            ..
        } = intent
        else {
            return None;
        };
        let (host, scope, (revision, baseline_hash)) = store::editor_draft_origin(|snapshot| {
            let editor = &snapshot.profile_editor;
            let (identity, baseline) = source(editor, self.target)?;
            (current(editor, self.target)
                && identity == workspace_identity
                && baseline != draft.as_str())
            .then(|| (snapshot.revision, hash_document_bytes(baseline)))
        })?;
        let key = draft_cache::Key {
            host,
            scope,
            workspace: workspace_identity.clone(),
        };
        self.draft_belongs_to(&key).then_some(RejectedDraftOrigin {
            key,
            revision,
            baseline_hash,
        })
    }

    fn save(self) {
        if !self.writable() {
            return;
        }
        let mut session = self.session.get();
        let pending = self.editor.with(|snapshot| {
            begin(
                snapshot,
                self.target,
                &mut session,
                self.draft.get(),
                self.unlocked.get().as_ref(),
            )
        });
        // Capture host/scope at the guarded press, before scheduling can
        // hand execution to a different Core with the same workspace.
        let submission = pending.map(|pending| {
            let origin = self.capture_rejected_draft_origin(&pending.intent);
            let command = store::dispatch_output_terminal(pending.intent.clone());
            (pending, command, origin)
        });
        self.session.set(session);
        if let Some((pending, command, origin)) = submission {
            // A submitted edit is not unsent. Only a verified refusal of
            // this exact operation is allowed to put it back in the cache.
            self.forget_unsent();
            self.owner.run(|| {
                spawn(async move {
                    let terminal = command.await;
                    let confirmed = if let Some(origin) = origin
                        && matches!(&terminal, Err(OutputFailure::Rejected(failure))
                            if is_definite_rejection(failure))
                        && store::confirm_editor_draft_readback(
                            &origin.key.host,
                            &origin.key.scope,
                            origin.revision,
                            |snapshot| origin.matches(&snapshot.profile_editor),
                        )
                        .await
                    {
                        Some(origin.key)
                    } else {
                        None
                    };

                    let Some(mut session) = self.session.try_get() else {
                        return;
                    };
                    let result = terminal.map_err(OutputFailure::into_failure);
                    if session.finish(pending.operation, &pending.intent, result)
                        != ProfileEditFinish::Applied
                    {
                        return;
                    }
                    self.unlocked.set(None);
                    if let Some(key) = confirmed
                        && let CommandIntent::SaveProfileDocument { content, .. } = &pending.intent
                        && self.draft.try_get().as_ref() == Some(content)
                        && session.dirty(content)
                        && self.draft_belongs_to(&key)
                        && self.draft_key(session.source()).as_ref() == Some(&key)
                    {
                        self.retained
                            .set(draft_cache::retain(&key, content).then_some(key));
                    }
                    self.session.set(session);
                })
            });
        }
    }

    fn discard(self) {
        let mut session = self.session.get();
        if let Some(content) = session.discard() {
            self.forget_unsent();
            self.author.set(DraftAuthor::Clean);
            self.draft.set(content);
            self.editor
                .with(|snapshot| session.observe_read_status(&snapshot.read, self.target));
            self.unlocked.set(None);
            self.session.set(session);
        }
    }

    fn status(self) -> StatusFacts {
        let fact = self.session.with(|s| s.status_fact(&self.draft.get()));
        let fact = match fact {
            ProfileEditStatusFact::SourceUnobserved => {
                self.editor
                    .with(|snapshot| match read_status(snapshot, self.target) {
                        ProfileReadStatus::Failed(failure) => {
                            ProfileEditStatusFact::ReadFailed(failure.clone())
                        }
                        ProfileReadStatus::Loading => ProfileEditStatusFact::ReadLoading,
                        _ => ProfileEditStatusFact::SourceUnobserved,
                    })
            }
            other => other,
        };
        StatusFacts {
            status: profile_edit_status_projection::status(&fact, &Lang(&store::locale())),
            retention_unavailable: self.target == ProfileEditReadTarget::Document
                && self.retained.with(Option::is_none)
                && self
                    .session
                    .with(|s| s.can_edit() && s.dirty(&self.draft.get())),
        }
    }

    fn protection(self) -> impl IntoElement {
        let can_toggle = move || {
            self.editor.with(|snapshot| {
                current(snapshot, ProfileEditReadTarget::Document)
                    && snapshot
                        .document
                        .as_ref()
                        .is_some_and(|doc| doc.write_protection.is_protected())
                    && self.session.with(|s| {
                        s.can_save()
                            && s.source() == snapshot.read.verified_workspace_identity.as_ref()
                    })
            })
        };
        view()
            .flex_col()
            .gap_1()
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        text(move || {
                            self.editor.with(|snapshot| {
                                snapshot
                                    .document
                                    .as_ref()
                                    .map(|doc| title(doc.line_count, &Lang(&store::locale())))
                                    .unwrap_or_default()
                            })
                        })
                        .text_size(ui::role_size(TextRole::Micro))
                        .text_color(move || theme().muted_foreground),
                    )
                    .child(ui::reactive_badge(
                        move || {
                            self.editor.with(|snapshot| {
                                snapshot
                                    .document
                                    .as_ref()
                                    .map(|doc| {
                                        protection_label(
                                            doc.write_protection,
                                            &Lang(&store::locale()),
                                        )
                                    })
                                    .unwrap_or_default()
                            })
                        },
                        move || {
                            self.editor.with(|snapshot| {
                                snapshot.document.as_ref().map_or(ui::Tone::Neutral, |doc| {
                                    if doc.write_protection.is_protected() {
                                        ui::Tone::Warning
                                    } else {
                                        ui::Tone::Success
                                    }
                                })
                            })
                        },
                    )),
            )
            .child(
                text(move || {
                    self.editor.with(|snapshot| {
                        snapshot
                            .document
                            .as_ref()
                            .map(|doc| {
                                protection_hint(doc.write_protection, &Lang(&store::locale()))
                            })
                            .unwrap_or_default()
                    })
                })
                .text_size(ui::role_size(TextRole::Micro))
                .text_color(move || theme().muted_foreground),
            )
            .child(
                when(can_toggle, move || {
                    button()
                        .on_press(move || {
                            if can_toggle() {
                                self.unlocked.set(if self.unlocked.get().is_some() {
                                    None
                                } else {
                                    self.session.with(|s| s.source().cloned())
                                });
                            }
                        })
                        .px_3()
                        .py_2()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(move || {
                                self.editor.with(|snapshot| {
                                    snapshot
                                        .document
                                        .as_ref()
                                        .map(|doc| {
                                            protection_action(
                                                doc.write_protection,
                                                self.unlocked.get().is_some(),
                                                &Lang(&store::locale()),
                                            )
                                        })
                                        .unwrap_or_default()
                                })
                            })
                            .text_color(move || theme().foreground),
                        )
                })
                .otherwise(view),
            )
    }

    pub(super) fn panel(self) -> impl IntoElement {
        let mut body = ui::surface_card()
            .test_id("editor-buffer-panel")
            .gap_2()
            .p_4();
        let save_label = match self.target {
            ProfileEditReadTarget::Document => {
                body = body
                    .child(self.protection())
                    .child(snippets::panel(self))
                    .child(inspection::panel(self.editor, self.editor_handle));
                "btn_save"
            }
            ProfileEditReadTarget::Options => {
                body = body.child(
                    text(move || store::tr("editor_mixin_hint"))
                        .text_color(move || theme().muted_foreground),
                );
                "editor_apply_mixin"
            }
        };
        body.child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(text(move || self.status().status).text_color(move || theme().foreground))
                .child(
                    when(
                        move || self.status().retention_unavailable,
                        move || {
                            ui::reactive_badge(
                                || store::tr("editor_draft_retention_unavailable"),
                                || ui::Tone::Warning,
                            )
                        },
                    )
                    .otherwise(view),
                ),
        )
        .child(
            view()
                .w_full()
                .h(px(300.0))
                .rounded(|| theme().radius)
                .border_1()
                .border_color(|| theme().border)
                .bg(|| theme().card)
                .overflow_hidden()
                .child(
                    nsh_base::editor()
                        .component_ref(&self.editor_handle)
                        .value(move || SharedString::from(self.draft.get()))
                        .read_only(move || !self.writable())
                        .on_change(move |edited: &SharedString| {
                            if self.writable() {
                                self.edit(edited.to_string());
                            }
                        })
                        .diagnostics(move || {
                            if self.target == ProfileEditReadTarget::Document {
                                inspection::markers(self.editor)
                            } else {
                                Vec::new()
                            }
                        })
                        .language("yaml")
                        .size_full(),
                ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    when(
                        move || self.writable() && self.busy(),
                        move || action(IconSemantic::Check, save_label, move || self.save()),
                    )
                    .otherwise(view),
                )
                .child(
                    when(
                        move || {
                            self.session
                                .with(|s| s.can_edit() && (s.stale() || s.dirty(&self.draft.get())))
                        },
                        move || {
                            action(IconSemantic::Close, "editor_discard_draft", move || {
                                self.discard()
                            })
                        },
                    )
                    .otherwise(view),
                ),
        )
    }
}
