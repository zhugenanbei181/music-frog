//! Both entry points bind to a real source revision through the shared
//! filter editor. It owns validation, staleness and correlated receipts.
use super::{Row, RowAction, action};
use crate::components::field::styled_input;
use crate::components::ui_widgets;
use crate::pages::workspace_status::ready;
use crate::store::{self, NshHost};
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::subscription_filter_form::{FilterField, FilterObservation};
use infiltrator_contract::subscription_filter_result::SubscriptionFilterApplied;
use infiltrator_contract::subscription_import::SubscriptionFilterDedup;
use infiltrator_contract::surface_snapshot::{ProfileSnapshot, SurfaceSnapshot};
use infiltrator_presentation::subscription_filter_copy::status;
use infiltrator_presentation::subscription_filter_editor::{
    PendingFilterChange, SubscriptionFilterEditor,
};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::CoreScope;
use nsh_base::{button, theme};
use nsh_core::prelude::*;
use std::sync::{Arc, Weak};

type Source = Option<(String, Result<FilterObservation, Failure>)>;

/// One explicit catalog opening. A byte-identical workspace in a
/// replacement activation must not inherit this form or its receipt.
#[derive(Clone, Debug)]
pub(super) struct Opening {
    ticket: Arc<()>,
    profile: String,
    host: Weak<dyn NshHost>,
    scope: CoreScope,
}

impl PartialEq for Opening {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.ticket, &other.ticket)
    }
}

impl Eq for Opening {}

impl Opening {
    fn is_current(&self) -> bool {
        store::observed_host_scope().is_some_and(|(host, scope)| {
            Weak::ptr_eq(&host, &self.host) && scope.as_ref() == Some(&self.scope)
        })
    }

    fn is_active(&self, selection: Signal<RowAction>) -> bool {
        self.is_current()
            && matches!(selection.try_get(), Some(RowAction::Filter(opening)) if opening == *self)
    }

    fn source(&self) -> Source {
        if !self.is_current() {
            return None;
        }
        store::read(|snapshot| {
            let profile = ready_profile(snapshot, &self.profile)?;
            Some((
                self.profile.clone(),
                profile
                    .filter_source
                    .clone()
                    .map(|workspace_identity| FilterObservation {
                        workspace_identity,
                        filter: profile.filter.clone(),
                    }),
            ))
        })
    }
}

fn ready_profile<'a>(
    snapshot: Option<&'a SurfaceSnapshot>,
    profile: &str,
) -> Option<&'a ProfileSnapshot> {
    ready(&snapshot?.pages.profiles)?
        .profiles
        .iter()
        .find(|row| row.id == profile)
}

fn current_row_origin(row: &Row) -> Option<(Weak<dyn NshHost>, CoreScope)> {
    let (host, scope) = store::observed_host_scope()?;
    let scope = scope?;
    (row.scope.as_ref() == Some(&scope)
        && store::read(|snapshot| ready_profile(snapshot, &row.profile_id).is_some()))
    .then_some((host, scope))
}

pub(super) fn retire_inline_on_owner_change(selection: Signal<RowAction>) {
    effect(move || {
        if selection
            .with(|action| matches!(action, RowAction::Filter(opening) if !opening.is_current()))
        {
            selection.set(RowAction::Closed);
        }
    });
}

pub(super) fn trigger(row: ReadSignal<Row>, selection: Signal<RowAction>) -> impl IntoElement {
    let profile_id = row.with(|row| row.profile_id.clone());
    button()
        .test_id(&format!("profile-filter-open-{profile_id}"))
        .disabled(move || row.with(|row| current_row_origin(row).is_none()))
        .on_press(move || {
            let row = row.get();
            let Some((host, scope)) = current_row_origin(&row) else {
                return;
            };
            if selection.with(|action| {
                matches!(action, RowAction::Filter(current)
                    if current.profile == row.profile_id && current.is_current())
            }) {
                return;
            }
            selection.set(RowAction::Filter(Opening {
                ticket: Arc::new(()),
                profile: row.profile_id,
                host,
                scope,
            }));
        })
        .px_2()
        .py(px(3.0))
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(ui_widgets::action_label(
            IconSemantic::ListChecks,
            TextRole::Micro,
            || theme().foreground,
            move || store::tr("editor_pane_filter"),
        ))
}

pub(super) fn inline_panel(profile: String, selection: Signal<RowAction>) -> impl IntoElement {
    let selected = computed(move || {
        selection.with(|action| match action {
            RowAction::Filter(opening) if opening.profile == profile && opening.is_current() => {
                Some(opening.clone())
            }
            _ => None,
        })
    });
    dynamic(move || {
        let opening = selected.get()?;
        let source = opening.clone();
        let editor = model(computed(move || source.source()));
        let submit = opening.clone();
        Some(
            view()
                .test_id("profile-filter-editor")
                .flex_col()
                .gap_2()
                .child(controls_with(editor, move || {
                    apply_inline(editor, selection, submit.clone());
                }))
                .child(action(IconSemantic::Close, "btn_cancel", move || {
                    if opening.is_active(selection) {
                        selection.set(RowAction::Closed);
                    }
                })),
        )
    })
}

fn observe(editor: &mut SubscriptionFilterEditor, source: Source) {
    if let Some((id, observation)) = source {
        editor.bind_profile(Some(&id));
        editor.observe_profile(&id, observation);
    } else {
        editor.observe(Ok(None));
    }
}

fn intent(pending: PendingFilterChange) -> CommandIntent {
    CommandIntent::SaveSubscriptionFilter {
        workspace_identity: pending.source.workspace_identity,
        filter: pending.draft,
    }
}

fn begin(
    state: Signal<SubscriptionFilterEditor>,
    mut editor: SubscriptionFilterEditor,
) -> Option<PendingFilterChange> {
    let change = if editor.dirty() && editor.can_edit() {
        editor.begin().ok()
    } else {
        None
    };
    state.set(editor);
    change
}

fn finish(
    state: Signal<SubscriptionFilterEditor>,
    token: u64,
    result: Result<SubscriptionFilterApplied, Failure>,
) {
    if state.try_get().is_some() {
        state.update(|editor| {
            editor.finish(token, result);
        });
    }
}

fn apply(state: Signal<SubscriptionFilterEditor>) {
    let Some(change) = begin(state, state.get()) else {
        return;
    };
    let token = change.token;
    Owner::detached().run(|| {
        spawn(async move {
            let result = store::dispatch_output(intent(change))
                .await
                .and_then(|out| out.into_subscription_filter());
            finish(state, token, result);
        })
    });
}

fn apply_inline(
    state: Signal<SubscriptionFilterEditor>,
    selection: Signal<RowAction>,
    opening: Opening,
) {
    if !opening.is_active(selection) {
        return;
    }
    let Some(mut editor) = state.try_get() else {
        return;
    };
    // Recheck the current Ready workspace before the gesture can yield. The
    // shared workbench still supplies the exact CAS identity for the write.
    observe(&mut editor, opening.source());
    let Some(change) = begin(state, editor) else {
        return;
    };
    let token = change.token;
    let command = store::dispatch_local_output(opening.scope.clone(), intent(change));
    Owner::detached().run(|| {
        spawn(async move {
            if !opening.is_active(selection) {
                return;
            }
            let result = command.await.and_then(|out| out.into_subscription_filter());
            if opening.is_active(selection) {
                let _ = store::refresh().await;
            }
            if opening.is_active(selection) {
                finish(state, token, result);
            }
        })
    });
}

fn field_key(field: FilterField) -> &'static str {
    match field {
        FilterField::Include => "filter_include_ph",
        FilterField::Exclude => "filter_exclude_ph",
        FilterField::Protocols => "filter_types_ph",
        FilterField::Renames => "filter_renames_ph",
        FilterField::Advanced => "filter_advanced_ph",
    }
}

fn field_test_id(field: FilterField) -> &'static str {
    match field {
        FilterField::Include => "profile-filter-include",
        FilterField::Exclude => "profile-filter-exclude",
        FilterField::Protocols => "profile-filter-protocols",
        FilterField::Renames => "profile-filter-renames",
        FilterField::Advanced => "profile-filter-advanced",
    }
}

pub(in crate::pages) fn model(source: Memo<Source>) -> Signal<SubscriptionFilterEditor> {
    let editor = signal(SubscriptionFilterEditor::default());
    effect(move || {
        let mut model = editor.get_untracked();
        observe(&mut model, source.get());
        editor.set(model);
    });
    editor
}

/// The editor keeps this state across tab changes; mounting the controls
/// must not reset a dirty form or lose a pending operation token.
pub(in crate::pages) fn controls(editor: Signal<SubscriptionFilterEditor>) -> impl IntoElement {
    controls_with(editor, move || apply(editor))
}

fn controls_with(
    editor: Signal<SubscriptionFilterEditor>,
    apply: impl Fn() + Clone + 'static,
) -> impl IntoElement {
    let mut form = view()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .child(
            text(move || store::tr("editor_filter_hint"))
                .text_color(move || theme().muted_foreground),
        )
        .child(
            text(move || editor.with(|e| status(e, &Lang(&store::locale()))))
                .text_color(move || theme().foreground),
        );
    for field in FilterField::ALL {
        form = form.child(
            styled_input()
                .test_id(field_test_id(field))
                .value(move || editor.with(|e| field.value(&e.draft).to_owned()))
                .disabled(move || !editor.with(SubscriptionFilterEditor::can_edit))
                .placeholder(move || store::tr(field_key(field)))
                .on_change(move |value: &str| {
                    editor.update(|e| {
                        e.edit(field, value.to_owned());
                    })
                })
                .px_3()
                .py_2(),
        );
    }
    let mut modes = view().flex_row().flex_wrap().gap_2();
    for mode in SubscriptionFilterDedup::ALL {
        let active = move || editor.with(SubscriptionFilterEditor::selected) == Some(mode);
        modes = modes.child(
            button()
                .selected(active)
                .disabled(move || !editor.with(SubscriptionFilterEditor::can_edit))
                .on_press(move || {
                    editor.update(|e| {
                        e.pick(mode);
                    })
                })
                .px_3()
                .py_2()
                .rounded(move || theme().radius)
                .bg(move || {
                    if active() {
                        theme().primary
                    } else {
                        theme().sidebar_accent
                    }
                })
                .child(
                    text(move || store::tr(mode.label_key())).text_color(move || {
                        if active() {
                            theme().primary_foreground
                        } else {
                            theme().foreground
                        }
                    }),
                ),
        );
    }
    form.child(
        text(move || store::tr("filter_advanced_help"))
            .text_color(move || theme().muted_foreground),
    )
    .child(modes)
    .child(
        view()
            .flex_row()
            .flex_wrap()
            .gap_2()
            .child(
                when(
                    move || editor.with(|e| e.can_edit() && e.dirty()),
                    move || action(IconSemantic::Check, "editor_apply_filter", apply.clone()),
                )
                .otherwise(view),
            )
            .child(
                when(
                    move || editor.with(|e| e.pending().is_none() && (e.dirty() || e.stale())),
                    move || {
                        action(IconSemantic::Close, "filter_form_discard", move || {
                            editor.update(|e| {
                                e.cancel();
                            })
                        })
                    },
                )
                .otherwise(view),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use lurker_core_contract::identity::EngineId;
    use lurker_core_contract::profile_document_identity::{
        ProfileDocumentIdentity, ProfileDocumentRevision, ProfileDocumentSourceIdentity,
        ProfileDocumentSourceKind, ProfileFormatId, ProfileId, ProfileSchemaVersion,
        ProfileSidecarRevision, ProfileSourceId, ProfileWorkspaceIdentity,
    };

    fn observation(rev: &str) -> FilterObservation {
        let document = ProfileDocumentIdentity::new(
            ProfileId::new("id-a").unwrap(),
            EngineId::new("mihomo").unwrap(),
            ProfileDocumentSourceIdentity::new(
                ProfileDocumentSourceKind::Local,
                ProfileSourceId::new("src").unwrap(),
            ),
            ProfileDocumentRevision::new(rev).unwrap(),
            ProfileFormatId::new("mihomo-yaml").unwrap(),
            ProfileSchemaVersion::new(1).unwrap(),
        );
        FilterObservation {
            workspace_identity: ProfileWorkspaceIdentity::new(
                document,
                ProfileSidecarRevision::Absent,
            ),
            filter: Default::default(),
        }
    }

    #[test]
    fn filters_use_exact_identity_and_require_discard_after_replacement() {
        let mut editor = SubscriptionFilterEditor::default();
        observe(&mut editor, Some(("other".into(), Ok(observation("r1")))));
        assert!(!editor.can_edit());
        observe(&mut editor, Some(("id-a".into(), Ok(observation("r1")))));
        assert!(editor.edit(FilterField::Include, "example".into()));
        assert!(editor.pick(SubscriptionFilterDedup::KeepFirst));
        let pending = editor.begin().unwrap();
        let token = pending.token;
        assert_eq!(
            intent(pending),
            CommandIntent::SaveSubscriptionFilter {
                workspace_identity: observation("r1").workspace_identity,
                filter: editor.draft.clone()
            }
        );
        assert!(!editor.can_edit());
        editor.finish(token, Err(Failure::unsupported("unavailable")));
        assert!(editor.dirty());
        observe(&mut editor, Some(("id-a".into(), Ok(observation("r2")))));
        assert!(editor.stale());
        assert!(editor.cancel());
        assert!(editor.can_edit() && !editor.dirty());
    }
}
