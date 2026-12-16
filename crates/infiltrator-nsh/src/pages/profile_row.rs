//! Retained catalog rows rebind actions to the live owner facts. Editing
//! a row, deleting it, and restoring its backup are exclusive operations.
use super::activation::Activation;
use super::{
    Row, RowAction, action, delete_intent, dispatch_intent, filter, move_intent, refresh,
    rename_intent, settings, toggled_editing,
};
use crate::nav;
use crate::route::Route;
use crate::store;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::subscription_filter_form::FilterObservation;
use lurker_ui_presentation::copy::interpolate;
use nsh_base::{button, input, theme};
use nsh_core::prelude::*;

pub(super) fn profile_row(
    row: ReadSignal<Row>,
    selection: Signal<RowAction>,
    rename_draft: Signal<String>,
    activation: Activation,
    refresh: refresh::Refresh,
) -> impl IntoElement {
    // Retained NSH rows follow their signals; only the key (owner id)
    // stays constant through rename, reorder and active-profile updates.
    let id = move || row.with(|r| r.profile_id.clone());
    let card = button()
        .test_id(&format!("profile-activate-{}", id()))
        .selected(move || row.with(|r| r.is_active))
        .disabled(move || {
            row.with(|r| !r.is_active && (r.scope.is_none() || activation.blocked(&r.profile_id)))
        })
        .on_press(move || {
            let (profile, scope) = row.with(|r| (r.profile_id.clone(), r.scope.clone()));
            activation.request(&profile, scope.as_ref());
        })
        .px_3()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || {
            if row.get().is_active {
                theme().primary
            } else {
                theme().sidebar_accent
            }
        })
        .child(
            view()
                .flex_col()
                .gap_1()
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(text(move || row.get().label).text_color(move || {
                            if row.get().is_active {
                                theme().primary_foreground
                            } else {
                                theme().foreground
                            }
                        }))
                        .child(
                            when(
                                move || row.with(|r| r.is_active || r.scope.is_some()),
                                move || {
                                    text(move || {
                                        store::tr(if row.with(|r| r.is_active) {
                                            "profiles_catalog_current"
                                        } else {
                                            "profiles_catalog_activate"
                                        })
                                    })
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(move || {
                                        if row.with(|r| r.is_active) {
                                            theme().primary_foreground
                                        } else {
                                            theme().foreground
                                        }
                                    })
                                },
                            )
                            .otherwise(view),
                        ),
                )
                .child(text(move || row.get().detail).text_color(move || {
                    if row.get().is_active {
                        theme().primary_foreground
                    } else {
                        theme().muted_foreground
                    }
                })),
        );
    let line = view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(action("edit", move || {
            let intent = CommandIntent::LoadProfileDocument {
                profile: Some(id()),
            };
            spawn(async move {
                if store::dispatch(intent).await.is_ok()
                    && nav::open_routes().last() == Some(&Route::Profiles)
                {
                    nav::push(Route::Editor);
                }
            });
        }))
        .child(action("profiles_rename_action", move || {
            let next = toggled_editing(selection.get().renaming(), &id());
            if next.is_some() {
                rename_draft.set(row.get().profile_name);
            }
            selection.set(next.map_or(RowAction::Closed, RowAction::Rename));
        }))
        .child(action("profiles_subscription_settings_title", move || {
            selection.set(RowAction::Settings(id()))
        }))
        .child(action("editor_pane_filter", move || {
            selection.set(RowAction::Filter(id()))
        }))
        .child(
            when(
                move || row.get().has_backup,
                move || {
                    action("profiles_restore_backup", move || {
                        selection.set(RowAction::RestoreBackup(id()))
                    })
                },
            )
            .otherwise(view),
        )
        .child(action("delete", move || {
            selection.set(RowAction::Delete(id()))
        }))
        .child(
            when(
                move || row.get().can_move_up,
                move || move_button(id(), true),
            )
            .otherwise(view),
        )
        .child(
            when(
                move || row.get().can_move_down,
                move || move_button(id(), false),
            )
            .otherwise(view),
        );
    let close = move || action("btn_cancel", move || selection.set(RowAction::Closed));
    view()
        .flex_col()
        .gap_2()
        .border_b_1()
        .border_b_color(move || theme().border)
        .py_2()
        .child(card)
        .child(line)
        .child(refresh.row(row))
        .child(
            when(
                move || row.get().is_editing,
                move || {
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            input()
                                .flex_1()
                                .value(move || rename_draft.get())
                                .on_change(move |name: &str| rename_draft.set(name.to_owned()))
                                .placeholder(move || store::tr("profiles_rename_action"))
                                .px_3()
                                .py_2(),
                        )
                        .child(action("btn_save", move || {
                            let Some(intent) = store::read(|s| {
                                s.and_then(|s| rename_intent(s, &id(), &rename_draft.get()))
                            }) else {
                                return;
                            };
                            submit_row(selection, intent);
                        }))
                        .child(close())
                },
            )
            .otherwise(view),
        )
        .child(
            when(
                move || selection.get() == RowAction::Settings(id()),
                move || {
                    view()
                        .flex_col()
                        .gap_2()
                        .child(settings::panel(id()))
                        .child(close())
                },
            )
            .otherwise(view),
        )
        .child(
            when(
                move || selection.get() == RowAction::Filter(id()),
                move || {
                    let profile_id = id();
                    let source = computed(move || {
                        store::read(|snapshot| {
                            let p = snapshot?
                                .pages
                                .profiles
                                .data
                                .as_ref()?
                                .profiles
                                .iter()
                                .find(|p| p.id == profile_id)?;
                            Some((
                                profile_id.clone(),
                                p.filter_source.clone().map(|workspace_identity| {
                                    FilterObservation {
                                        workspace_identity,
                                        filter: p.filter.clone(),
                                    }
                                }),
                            ))
                        })
                    });
                    view()
                        .flex_col()
                        .gap_2()
                        .child(filter::panel(source))
                        .child(close())
                },
            )
            .otherwise(view),
        )
        .child(
            when(
                move || selection.get() == RowAction::Delete(id()),
                move || {
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            text(move || {
                                interpolate(
                                    &store::tr("modal_confirm_del_profile_desc"),
                                    &[("name", &row.get().profile_name)],
                                )
                            })
                            .text_color(move || theme().destructive),
                        )
                        .child(action("profiles_delete_action", move || {
                            submit_row(selection, delete_intent(&id()))
                        }))
                        .child(close())
                },
            )
            .otherwise(view),
        )
        .child(
            when(
                move || selection.get() == RowAction::RestoreBackup(id()) && row.get().has_backup,
                move || {
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(action("editor_restore_confirm", move || {
                            if row.get().has_backup {
                                submit_row(
                                    selection,
                                    CommandIntent::RestoreSubscriptionBackup { profile_id: id() },
                                );
                            }
                        }))
                        .child(close())
                },
            )
            .otherwise(view),
        )
}

fn submit_row(selection: Signal<RowAction>, intent: CommandIntent) {
    let action = selection.get();
    spawn(async move {
        if matches!(
            store::dispatch(intent).await,
            Ok(CommandResult::Completed { .. } | CommandResult::Produced { .. })
        ) && selection.try_get().as_ref() == Some(&action)
        {
            selection.set(RowAction::Closed);
        }
    });
}

/// One catalog row's one-step move button in the given direction.
fn move_button(profile_id: String, up: bool) -> impl IntoElement {
    let glyph = if up { "↑" } else { "↓" };
    button()
        .on_press(move || {
            let Some(intent) =
                store::read(|s| s.and_then(|snapshot| move_intent(snapshot, &profile_id, up)))
            else {
                return;
            };
            dispatch_intent(intent);
        })
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .child(text(glyph).text_color(move || theme().foreground))
}
