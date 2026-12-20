//! Retained catalog rows rebind actions to the live owner facts. Editing
//! a row, deleting it, and restoring its backup are exclusive operations.
use super::activation::Activation;
use super::catalog::observed;
use super::delete::Delete;
use super::rename::Rename;
use super::restore::Restore;
use super::{Row, RowAction, action, dispatch_intent, filter, move_intent, refresh, settings};
use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::nav;
use crate::route::Route;
use crate::store::{self, NshHost};
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::TextRole;
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::identity::CoreScope;
use nsh_base::{button, theme};
use nsh_core::prelude::*;
use std::sync::Weak;

pub(super) fn profile_row(
    row: ReadSignal<Row>,
    selection: Signal<RowAction>,
    rename: Rename,
    delete: Delete,
    restore: Restore,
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
                        .child(
                            text(move || row.get().label)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || theme().foreground),
                        )
                        .child(
                            when(
                                move || row.with(|r| r.is_active || r.scope.is_some()),
                                move || {
                                    ui::reactive_badge(
                                        move || {
                                            store::tr(if row.with(|r| r.is_active) {
                                                "profiles_catalog_current"
                                            } else {
                                                "profiles_catalog_activate"
                                            })
                                        },
                                        move || {
                                            if row.with(|r| r.is_active) {
                                                Tone::Success
                                            } else {
                                                Tone::Neutral
                                            }
                                        },
                                    )
                                },
                            )
                            .otherwise(view),
                        ),
                )
                .child(
                    text(move || row.get().detail)
                        .text_size(ui::role_size(TextRole::Caption))
                        .text_color(move || theme().muted_foreground),
                ),
        );
    let edit = edit_button(row);
    let line = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_1()
        .px_1()
        .child(refresh.row(row))
        .child(edit)
        .child(action("profiles_rename_action", move || {
            let (profile, scope) = row.with(|r| (r.profile_id.clone(), r.scope.clone()));
            rename.toggle(&profile, scope.as_ref());
        }))
        .child(action("profiles_subscription_settings_title", move || {
            selection.set(RowAction::Settings(id()))
        }))
        .child(filter::trigger(row, selection))
        .child(restore.trigger(row))
        .child(delete.trigger(row))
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
        )
        .child(
            when(
                move || row.get().is_active,
                move || clear_active_button(id()),
            )
            .otherwise(view),
        );
    let close = move || action("btn_cancel", move || selection.set(RowAction::Closed));
    let usage_fraction = move || row.with(|r| r.usage_pct.map(|pct| f32::from(pct) / 100.0));
    view()
        .flex_1()
        .min_w(px(330.0))
        .flex_col()
        .gap_2()
        .p_4()
        .rounded(move || theme().radius)
        .bg(move || {
            if row.get().is_active {
                ui::active_nav_bg()
            } else {
                theme().card
            }
        })
        .border_1()
        .border_color(move || {
            if row.get().is_active {
                ui::tone_border(Tone::Accent)
            } else {
                theme().border
            }
        })
        .child(card)
        .child(
            when(
                move || usage_fraction().is_some(),
                move || {
                    ui_widgets::progress_bar(
                        move || usage_fraction().unwrap_or(0.0),
                        Tone::Accent,
                        5.0,
                    )
                },
            )
            .otherwise(view),
        )
        .child(ui_widgets::hairline())
        .child(line)
        .child(
            when(
                move || row.get().is_editing,
                move || rename.form(id(), row.get().scope),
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
        .child(filter::inline_panel(id(), selection))
        .child(delete.panel(id()))
        .child(restore.panel(id()))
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

/// The typed intent that clears the active profile selection.
///
/// The owner decides whether the selection can be cleared; the row only
/// names the intent, and the owner's readback moves the badge.
fn clear_active_button(profile_id: String) -> impl IntoElement {
    button()
        .test_id(&format!("profile-clear-active-{profile_id}"))
        .on_press(move || {
            dispatch_intent(CommandIntent::ClearActiveProfile);
        })
        .px_2()
        .py(px(4.0))
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(
            text(move || Lang(&store::locale()).tr("取消当前配置").into_owned())
                .text_size(ui::role_size(TextRole::Caption))
                .text_color(move || theme().foreground),
        )
}

/// A retained catalog row can present another Core's profile with the same
/// ID. The Back focus anchor is the *opening control*, not that catalog ID.
#[derive(Clone)]
struct EditOrigin {
    host: Weak<dyn NshHost>,
    scope: Option<CoreScope>,
    profile: String,
}

impl PartialEq for EditOrigin {
    fn eq(&self, other: &Self) -> bool {
        self.host.ptr_eq(&other.host) && self.scope == other.scope && self.profile == other.profile
    }
}

impl EditOrigin {
    fn rendered(row: &Row) -> Option<Self> {
        let (host, scope) = store::observed_host_scope()?;
        (row.scope == scope).then(|| Self {
            host,
            scope,
            profile: row.profile_id.clone(),
        })
    }

    fn is_current(&self) -> bool {
        store::observed_host_scope()
            .is_some_and(|(host, scope)| self.host.ptr_eq(&host) && self.scope == scope)
            && store::read(|snapshot| {
                snapshot.and_then(observed).is_some_and(|catalog| {
                    catalog
                        .profiles
                        .iter()
                        .any(|profile| profile.id == self.profile)
                })
            })
    }
}

fn edit_button(row: ReadSignal<Row>) -> impl IntoElement {
    let origin = computed(move || row.with(EditOrigin::rendered));
    dynamic(move || {
        // Only the host/scope/profile triple replaces this node. A renamed
        // or refreshed row on the same owner keeps its keyboard return path.
        let captured = origin.get();
        let opener = element_ref();
        // Keep the focused opener mounted while its read is pending. A
        // replacement owner gets a new control and an independent latch.
        let loading = signal(false);
        button()
            .element_ref(&opener)
            .disabled(captured.is_none())
            .busy(move || loading.get())
            .on_press(move || {
                if loading.get_untracked() {
                    return;
                }
                let Some(from) = captured.as_ref().filter(|from| from.is_current()).cloned() else {
                    return;
                };
                loading.set(true);
                // dispatch captures the rendered owner before this task can yield.
                let load = store::dispatch(CommandIntent::LoadProfileDocument {
                    profile: Some(from.profile.clone()),
                });
                spawn(async move {
                    let completed = load.await.is_ok();
                    // A departed row has no latch to release. A live row
                    // becomes retryable on either success or refusal.
                    loading.try_set(false);
                    if completed
                        && opener.node().is_some()
                        && from.is_current()
                        && nav::open_routes().last() == Some(&Route::Profiles)
                    {
                        nav::push_from(Route::Editor, opener);
                    }
                });
            })
            .px_2()
            .py(px(4.0))
            .rounded(move || theme().radius)
            .bg(move || theme().sidebar_accent)
            .child(
                text(move || store::tr("edit"))
                    .text_size(ui::role_size(TextRole::Caption))
                    .text_color(move || theme().foreground),
            )
    })
}
