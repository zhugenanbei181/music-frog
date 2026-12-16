//! Both entry points bind to a real source revision through the shared
//! filter editor. It owns validation, staleness and correlated receipts.
use super::action;
use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::subscription_filter_form::{FilterField, FilterObservation};
use infiltrator_contract::subscription_import::SubscriptionFilterDedup;
use infiltrator_presentation::subscription_filter_copy::status;
use infiltrator_presentation::subscription_filter_editor::{
    PendingFilterChange, SubscriptionFilterEditor,
};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::Failure;
use nsh_base::{button, input, theme};
use nsh_core::prelude::*;

type Source = Option<(String, Result<FilterObservation, Failure>)>;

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

fn apply(state: Signal<SubscriptionFilterEditor>) {
    let mut editor = state.get();
    if !editor.dirty() || !editor.can_edit() {
        return;
    }
    let result = editor.begin();
    state.set(editor);
    if let Ok(change) = result {
        let token = change.token;
        // The transient Apply button disappears once begin() makes the draft pending.
        Owner::detached().run(|| {
            spawn(async move {
                let result = store::dispatch_output(intent(change))
                    .await
                    .and_then(|out| out.into_subscription_filter());
                if state.try_get().is_some() {
                    state.update(|e| {
                        e.finish(token, result);
                    });
                }
            })
        });
    }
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

pub(in crate::pages) fn panel(source: Memo<Source>) -> impl IntoElement {
    controls(model(source))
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
            input()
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
                    move || action("editor_apply_filter", move || apply(editor)),
                )
                .otherwise(view),
            )
            .child(
                when(
                    move || editor.with(|e| e.pending().is_none() && (e.dirty() || e.stale())),
                    move || {
                        action("filter_form_discard", move || {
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
