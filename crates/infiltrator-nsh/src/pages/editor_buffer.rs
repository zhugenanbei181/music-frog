//! A native YAML buffer and the shared save reducer. Page-level signals
//! outlive individual tabs; only an explicit discard loses an edited draft.
use super::super::profiles::action;
use crate::store;
use infiltrator_contract::profile_editor_read::{
    ProfileEditStatusFact, ProfileEditorSnapshot, ProfileReadStatus,
};
use infiltrator_presentation::{
    profile_edit_session::{
        ProfileEditObservation, ProfileEditPending, ProfileEditReadTarget, ProfileEditSession,
    },
    profile_edit_status_projection,
    profile_editor_projection::{protection_action, protection_banner, title},
};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::profile_document_identity::ProfileWorkspaceIdentity;
use lurker_core_contract::profile_protection::ProfileWriteAuthorization;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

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

#[derive(Clone, Copy)]
pub(super) struct Buffer {
    owner: Owner,
    editor: Memo<ProfileEditorSnapshot>,
    target: ProfileEditReadTarget,
    draft: Signal<String>,
    session: Signal<ProfileEditSession>,
    unlocked: Signal<Option<ProfileWorkspaceIdentity>>,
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
        };
        effect(move || {
            let snapshot = editor.get();
            let mut session = buffer.session.get_untracked();
            if let Some((identity, content)) = source(&snapshot, target) {
                if session.observe(identity, content, &buffer.draft.get_untracked())
                    == ProfileEditObservation::Updated
                {
                    buffer.draft.set(content.to_owned());
                }
            }
            session.observe_read_status(&snapshot.read, target);
            if !current(&snapshot, target)
                || buffer.unlocked.get_untracked().as_ref() != session.source()
            {
                buffer.unlocked.set(None);
            }
            buffer.session.set(session);
        });
        buffer
    }

    pub(super) fn busy(self) -> bool {
        self.session
            .with(|s| s.dirty(&self.draft.get()) || (s.source().is_some() && !s.can_edit()))
    }

    fn writable(self) -> bool {
        self.editor.with(|snapshot| {
            self.session.with(|session| {
                writable(snapshot, self.target, session, self.unlocked.get().as_ref())
            })
        })
    }

    fn save(self) {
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
        self.session.set(session);
        if let Some(pending) = pending {
            self.owner.run(|| {
                spawn(async move {
                    let result = store::dispatch_output(pending.intent.clone()).await;
                    if self.session.try_get().is_some() {
                        self.session.update(|session| {
                            session.finish(pending.operation, &pending.intent, result);
                        });
                        self.unlocked.set(None);
                    }
                })
            });
        }
    }

    fn discard(self) {
        let mut session = self.session.get();
        if let Some(content) = session.discard() {
            self.draft.set(content);
            self.editor
                .with(|snapshot| session.observe_read_status(&snapshot.read, self.target));
            self.unlocked.set(None);
            self.session.set(session);
        }
    }

    fn status(self) -> String {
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
        profile_edit_status_projection::status(&fact, &Lang(&store::locale()))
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
                text(move || {
                    self.editor.with(|snapshot| {
                        snapshot
                            .document
                            .as_ref()
                            .map(|doc| {
                                let lang = store::locale();
                                let lang = Lang(&lang);
                                format!(
                                    "{} · {}",
                                    title(doc.line_count, &lang),
                                    protection_banner(doc.write_protection, None, &lang)
                                )
                            })
                            .unwrap_or_default()
                    })
                })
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
        let mut body = view().flex_col().gap_2();
        let save_label = match self.target {
            ProfileEditReadTarget::Document => {
                body = body.child(self.protection());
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
        body.child(text(move || self.status()).text_color(move || theme().foreground))
            .child(
                view().w_full().h(px(300.0)).child(
                    nsh_base::editor()
                        .value(move || SharedString::from(self.draft.get()))
                        .read_only(move || !self.writable())
                        .on_change(move |edited: &SharedString| {
                            if self.writable() {
                                self.draft.set(edited.to_string());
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
                            move || action(save_label, move || self.save()),
                        )
                        .otherwise(view),
                    )
                    .child(
                        when(
                            move || {
                                self.session.with(|s| {
                                    s.can_edit() && (s.stale() || s.dirty(&self.draft.get()))
                                })
                            },
                            move || action("editor_discard_draft", move || self.discard()),
                        )
                        .otherwise(view),
                    ),
            )
    }
}
