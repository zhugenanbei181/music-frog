//! A row rename belongs to the rendered profile and Core, not its caption.
//! Completion acknowledges the command; the catalog confirms the saved name.

use super::{RowAction, operation_failure, rename_intent, toggled_editing};
use crate::components::field::styled_input;
use crate::store;
use crate::store::local;
use infiltrator_contract::command::CommandResult;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::interpolate;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    Editing,
    Sending,
    AwaitingReadback,
    Refused(Failure),
}

impl Phase {
    fn pending(&self) -> bool {
        matches!(self, Self::Sending | Self::AwaitingReadback)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Draft {
    ticket: u64,
    id: String,
    scope: CoreScope,
    original: String,
    value: String,
    phase: Phase,
}

enum Readback<'a> {
    Retired,
    Unavailable,
    Name(&'a str),
}

impl Draft {
    fn readback<'a>(&self, snapshot: Option<&'a SurfaceSnapshot>) -> Readback<'a> {
        let Some(snapshot) = snapshot else {
            return Readback::Retired;
        };
        if snapshot.core.scope().as_ref() != Some(&self.scope) {
            return Readback::Retired;
        }
        match snapshot.pages.profiles.status {
            PageStatus::Ready => {
                ready_name(snapshot, &self.id).map_or(Readback::Retired, Readback::Name)
            }
            PageStatus::Empty => Readback::Retired,
            _ => Readback::Unavailable,
        }
    }

    fn can_submit(&self, readback: Readback<'_>) -> bool {
        let name = self.value.trim();
        let allowed = match &self.phase {
            Phase::Editing => true,
            Phase::Refused(failure) => failure.retryable,
            _ => false,
        };
        allowed
            && !name.is_empty()
            && name != self.original
            && matches!(readback, Readback::Name(name) if name == self.original)
    }
}

fn ready_name<'a>(snapshot: &'a SurfaceSnapshot, id: &str) -> Option<&'a str> {
    let page = &snapshot.pages.profiles;
    if page.status != PageStatus::Ready {
        return None;
    }
    page.data
        .as_ref()?
        .profiles
        .iter()
        .find(|p| p.id == id)
        .map(|p| p.name.as_str())
}

#[derive(Clone, Copy)]
pub(super) struct Rename {
    owner: Owner,
    selection: Signal<RowAction>,
    draft: Signal<Option<Draft>>,
    ticket: Signal<u64>,
}

impl Rename {
    pub(super) fn new(selection: Signal<RowAction>) -> Self {
        let rename = Self {
            owner: Owner::current(),
            selection,
            draft: signal(None),
            ticket: signal(0),
        };
        effect(move || {
            let Some(draft) = rename.draft.get() else {
                return;
            };
            let settled = store::read(|snapshot| match draft.readback(snapshot) {
                Readback::Retired => true,
                Readback::Name(name) => {
                    draft.phase == Phase::AwaitingReadback && name == draft.value.trim()
                }
                Readback::Unavailable => false,
            });
            let shown = rename.selection.with(|s| s.renaming() == Some(&draft.id));
            if settled || (!shown && !draft.phase.pending()) {
                rename.draft.set(None);
                if shown {
                    rename.selection.set(RowAction::Closed);
                }
            }
        });
        rename
    }

    pub(super) fn toggle(self, id: &str, rendered: Option<&CoreScope>) {
        let next = toggled_editing(self.selection.get_untracked().renaming(), id);
        if let Some(previous) = self.draft.get_untracked()
            && previous.phase.pending()
        {
            if previous.id == id
                && rendered == Some(&previous.scope)
                && !store::read(|snapshot| matches!(previous.readback(snapshot), Readback::Retired))
            {
                self.selection
                    .set(next.map_or(RowAction::Closed, RowAction::Rename));
            }
            return;
        }
        if next.is_none() {
            self.close(id);
            return;
        }
        let draft = store::read(|snapshot| {
            let snapshot = snapshot?;
            let scope = snapshot.core.scope()?;
            if rendered != Some(&scope) {
                return None;
            }
            let original = ready_name(snapshot, id)?.to_owned();
            Some(Draft {
                ticket: self.ticket.get_untracked(),
                id: id.to_owned(),
                scope,
                value: original.clone(),
                original,
                phase: Phase::Editing,
            })
        });
        if let Some(draft) = draft {
            self.selection.set(RowAction::Rename(draft.id.clone()));
            self.draft.set(Some(draft));
        }
    }

    fn close(self, id: &str) {
        if self.selection.get_untracked().renaming() == Some(id) {
            self.selection.set(RowAction::Closed);
        }
    }

    fn on_row<T>(self, id: &str, f: impl FnOnce(&Draft) -> T) -> Option<T> {
        self.draft.with(|draft| {
            let draft = draft.as_ref().filter(|draft| draft.id == id)?;
            Some(f(draft))
        })
    }

    fn can_submit(self, id: &str) -> bool {
        self.on_row(id, |draft| {
            store::read(|snapshot| draft.can_submit(draft.readback(snapshot)))
        })
        .unwrap_or(false)
    }

    fn submit(self, id: &str, rendered: Option<&CoreScope>) {
        if self.selection.get_untracked().renaming() != Some(id) {
            return;
        }
        let Some(mut draft) = self.draft.get_untracked().filter(|draft| draft.id == id) else {
            return;
        };
        if rendered != Some(&draft.scope) {
            return;
        }
        let intent = store::read(|snapshot| {
            draft.can_submit(draft.readback(snapshot)).then_some(())?;
            rename_intent(snapshot?, &draft.id, &draft.value)
        });
        let Some(intent) = intent else {
            return;
        };
        let ticket = self.ticket.get_untracked().wrapping_add(1);
        self.ticket.set(ticket);
        draft.ticket = ticket;
        draft.phase = Phase::Sending;
        self.draft.set(Some(draft.clone()));
        let command = local::dispatch_local(draft.scope.clone(), intent);
        self.owner.run(|| {
            spawn(async move {
                let result = command.await;
                let Some(mut live) = self
                    .draft
                    .try_get()
                    .flatten()
                    .filter(|d| d.ticket == ticket && d.phase == Phase::Sending)
                else {
                    return;
                };
                live.phase = match result {
                    Ok(CommandResult::Completed { .. } | CommandResult::Accepted { .. }) => {
                        Phase::AwaitingReadback
                    }
                    Ok(CommandResult::Rejected { failure, .. }) | Err(failure) => {
                        Phase::Refused(failure)
                    }
                    Ok(CommandResult::Produced { .. }) => Phase::Refused(Failure::new(
                        ErrorCode::InvalidState,
                        "the rename returned an unrelated owner receipt",
                        false,
                    )),
                };
                self.draft.set(Some(live));
                let _ = store::refresh().await;
            })
        });
    }

    fn caption(self, id: &str) -> String {
        self.on_row(id, |draft| match &draft.phase {
            Phase::Sending => store::tr("profiles_rename_saving"),
            Phase::AwaitingReadback => store::tr("profiles_rename_awaiting"),
            _ => match store::read(|snapshot| match draft.readback(snapshot) {
                Readback::Name(name) if name == draft.original => None,
                Readback::Name(_) => Some("profiles_rename_source_changed"),
                _ => Some("profiles_rename_read_unavailable"),
            }) {
                Some(key) => store::tr(key),
                None => match &draft.phase {
                    Phase::Refused(failure) => interpolate(
                        &store::tr("profiles_rename_refused"),
                        &[("reason", &operation_failure(failure))],
                    ),
                    _ => String::new(),
                },
            },
        })
        .unwrap_or_default()
    }

    pub(super) fn form(self, id: String, rendered: Option<CoreScope>) -> impl IntoElement {
        let change_scope = rendered.clone();
        let close_scope = rendered.clone();
        let input_id = id.clone();
        let change_id = id.clone();
        let disabled_id = id.clone();
        let save_id = id.clone();
        let authority_id = id.clone();
        let retry_id = id.clone();
        let observe_id = id.clone();
        let check_id = id.clone();
        let close_id = id.clone();
        let caption_id = id.clone();
        view()
            .flex_col()
            .gap_2()
            .child(
                text(move || self.caption(&caption_id))
                    .test_id(&format!("profiles-rename-feedback-{id}"))
                    .text_color(|| theme().foreground),
            )
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        styled_input()
                            .test_id(&format!("profiles-rename-input-{id}"))
                            .label(move || store::tr("profiles_rename_name"))
                            .flex_1()
                            .value(move || {
                                self.on_row(&input_id, |draft| draft.value.clone())
                                    .unwrap_or_default()
                            })
                            .disabled(move || {
                                self.on_row(&disabled_id, |draft| draft.phase.pending())
                                    .unwrap_or(true)
                            })
                            .on_change(move |value: &str| {
                                self.draft.update(|draft| {
                                    if let Some(draft) = draft.as_mut().filter(|draft| {
                                        draft.id == change_id
                                            && change_scope.as_ref() == Some(&draft.scope)
                                            && !draft.phase.pending()
                                    }) {
                                        draft.value = value.to_owned();
                                        draft.phase = Phase::Editing;
                                    }
                                });
                            })
                            .placeholder(move || store::tr("profiles_rename_action"))
                            .style_with(|style| style.placeholder_color(|| theme().card_foreground))
                            .bg(|| theme().card)
                            .text_color(|| theme().card_foreground)
                            .border_1()
                            .border_color(|| theme().border)
                            .rounded(|| theme().radius)
                            .px_3()
                            .py_2(),
                    )
                    .child(rename_button(
                        format!("profiles-rename-save-{id}"),
                        move || {
                            if self.on_row(
                                &retry_id,
                                |draft| matches!(&draft.phase, Phase::Refused(f) if f.retryable),
                            ) == Some(true)
                            {
                                store::tr("common_retry")
                            } else {
                                store::tr("btn_save")
                            }
                        },
                        move || !self.can_submit(&authority_id),
                        move || self.submit(&save_id, rendered.as_ref()),
                    ))
                    .child(rename_button(
                        format!("profiles-rename-close-{id}"),
                        || store::tr("btn_cancel"),
                        || false,
                        move || {
                            if self.on_row(&close_id, |d| close_scope.as_ref() == Some(&d.scope))
                                == Some(true)
                            {
                                self.close(&close_id);
                            }
                        },
                    ))
                    .child(
                        when(
                            move || {
                                self.on_row(&observe_id, |draft| {
                                    draft.phase == Phase::AwaitingReadback
                                }) == Some(true)
                            },
                            move || {
                                rename_button(
                                    format!("profiles-rename-readback-{check_id}"),
                                    || store::tr("profiles_rename_check_readback"),
                                    || false,
                                    || {
                                        spawn(async {
                                            let _ = store::refresh().await;
                                        });
                                    },
                                )
                            },
                        )
                        .otherwise(view),
                    ),
            )
    }
}

fn rename_button(
    id: String,
    label: impl Fn() -> String + 'static,
    disabled: impl Fn() -> bool + 'static,
    pressed: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(&id)
        .disabled(disabled)
        .on_press(pressed)
        .px_3()
        .py_2()
        .rounded(|| theme().radius)
        .bg(|| theme().sidebar_accent)
        .child(text(label).text_color(|| theme().foreground))
}
