//! Named YAML overrides from the owner's catalog.
//!
//! The rows, bindings and order rendered here are the snapshot's facts. A
//! gesture submits one typed intent; the list only changes when the owner
//! republishes the catalog.

use crate::components::field::styled_input;
use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::named_override::{NamedOverride, NamedOverrideCatalog};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

fn catalog(snapshot: Option<&SurfaceSnapshot>) -> Option<NamedOverrideCatalog> {
    snapshot
        .and_then(|snapshot| snapshot.pages.profiles.data.as_ref())
        .map(|page| page.named_overrides.clone())
}

fn active_profile_id(snapshot: Option<&SurfaceSnapshot>) -> Option<String> {
    snapshot
        .and_then(|snapshot| snapshot.pages.profiles.data.as_ref())
        .and_then(|page| page.profiles.iter().find(|profile| profile.is_active))
        .map(|profile| profile.id.clone())
}

/// Ordered `(override_id, enabled)` bindings for the active profile.
fn bindings(snapshot: Option<&SurfaceSnapshot>) -> Vec<(String, bool)> {
    let Some(catalog) = catalog(snapshot) else {
        return Vec::new();
    };
    let Some(active) = active_profile_id(snapshot) else {
        return Vec::new();
    };
    catalog
        .bindings_for_profile(&active)
        .into_iter()
        .map(|binding| (binding.override_id.as_str().to_owned(), binding.enabled))
        .collect()
}

fn dispatch(intent: CommandIntent) {
    spawn(async move {
        let _ = store::dispatch(intent).await;
    });
}

pub(super) fn section() -> impl IntoElement {
    let create_name = signal(String::new());
    let create_content = signal(String::new());
    let edit_id = signal(None::<String>);
    let edit_content = signal(String::new());
    let overrides = computed(|| {
        store::read(|snapshot| {
            catalog(snapshot)
                .map(|catalog| catalog.overrides)
                .unwrap_or_default()
        })
    });
    let active = computed(|| store::read(active_profile_id));
    let active_bindings = computed(|| store::read(bindings));
    view()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .child(
            text(|| store::tr("profiles_named_overrides_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    styled_input()
                        .test_id("profile-override-name")
                        .value(move || create_name.get())
                        .placeholder(move || store::tr("profiles_named_override_name_ph"))
                        .on_change(move |value: &str| create_name.set(value.to_owned()))
                        .px_3()
                        .py_2(),
                )
                .child(
                    styled_input()
                        .test_id("profile-override-content")
                        .value(move || create_content.get())
                        .placeholder(move || store::tr("profiles_named_override_content_ph"))
                        .on_change(move |value: &str| create_content.set(value.to_owned()))
                        .px_3()
                        .py_2(),
                )
                .child(
                    button()
                        .test_id("profile-override-create")
                        .disabled(move || {
                            create_name.with(|name| name.trim().is_empty())
                                || create_content.with(|content| content.trim().is_empty())
                        })
                        .on_press(move || {
                            let name = create_name.get_untracked();
                            let content = create_content.get_untracked();
                            if !name.trim().is_empty() && !content.trim().is_empty() {
                                dispatch(CommandIntent::CreateNamedOverride { name, content });
                                create_name.set(String::new());
                                create_content.set(String::new());
                            }
                        })
                        .px_3()
                        .py_2()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(|| store::tr("profiles_named_override_create"))
                                .text_color(move || theme().foreground),
                        ),
                ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(
                    styled_input()
                        .test_id("profile-override-edit-content")
                        .value(move || edit_content.get())
                        .placeholder(move || store::tr("profiles_named_override_content_ph"))
                        .on_change(move |value: &str| edit_content.set(value.to_owned()))
                        .px_3()
                        .py_2(),
                )
                .child(
                    button()
                        .test_id("profile-override-save")
                        .disabled(move || {
                            edit_id.get().is_none()
                                || edit_content.with(|content| content.trim().is_empty())
                        })
                        .on_press(move || {
                            if let Some(id) = edit_id.get_untracked() {
                                dispatch(CommandIntent::UpdateNamedOverride {
                                    id,
                                    name: None,
                                    content: Some(edit_content.get_untracked()),
                                });
                            }
                        })
                        .px_3()
                        .py_2()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(|| store::tr("profiles_named_override_save"))
                                .text_color(move || theme().foreground),
                        ),
                ),
        )
        .child(each(
            move || overrides.get(),
            |row: &NamedOverride| row.id.as_str().to_owned(),
            move |row, _| {
                // The key is the override id; the row body reads every fact
                // through `dynamic`, so a rename, update or rebind under the
                // same id re-renders instead of keeping the first snapshot.
                dynamic(move || {
                    let item = row.get();
                    let id = item.id.as_str().to_owned();
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(text(item.name.clone()).text_color(move || theme().foreground))
                        .child(
                            text(item.updated_at.clone())
                                .text_color(move || theme().muted_foreground),
                        )
                        .child(
                            button()
                                .test_id(&format!("profile-override-edit-{id}"))
                                .on_press({
                                    let id = id.clone();
                                    let content = item.content.clone();
                                    move || {
                                        edit_id.set(Some(id.clone()));
                                        edit_content.set(content.clone());
                                    }
                                })
                                .px_2()
                                .py_1()
                                .rounded(move || theme().radius)
                                .bg(move || theme().sidebar_accent)
                                .child(
                                    text(|| store::tr("profiles_named_override_edit"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            button()
                                .test_id(&format!("profile-override-bind-{id}"))
                                .disabled(move || active.get().is_none())
                                .on_press({
                                    let id = id.clone();
                                    move || toggle_binding(&id)
                                })
                                .px_2()
                                .py_1()
                                .rounded(move || theme().radius)
                                .bg(move || theme().sidebar_accent)
                                .child(
                                    text({
                                        let value = id.clone();
                                        move || {
                                            let bound = active_bindings.with(|bindings| {
                                                bindings.iter().any(|(bound_id, enabled)| {
                                                    bound_id == &value && *enabled
                                                })
                                            });
                                            format!(
                                                "{} {}",
                                                if bound { "✓" } else { "○" },
                                                store::tr("profiles_named_override_bind")
                                            )
                                        }
                                    })
                                    .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            button()
                                .test_id(&format!("profile-override-up-{id}"))
                                .disabled({
                                    let value = id.clone();
                                    move || {
                                        !can_move(&active_bindings.get_untracked(), &value, true)
                                    }
                                })
                                .on_press({
                                    let id = id.clone();
                                    move || move_binding(&id, true)
                                })
                                .px_2()
                                .py_1()
                                .rounded(move || theme().radius)
                                .bg(move || theme().sidebar_accent)
                                .child(text("↑").text_color(move || theme().foreground)),
                        )
                        .child(
                            button()
                                .test_id(&format!("profile-override-down-{id}"))
                                .disabled({
                                    let value = id.clone();
                                    move || {
                                        !can_move(&active_bindings.get_untracked(), &value, false)
                                    }
                                })
                                .on_press({
                                    let id = id.clone();
                                    move || move_binding(&id, false)
                                })
                                .px_2()
                                .py_1()
                                .rounded(move || theme().radius)
                                .bg(move || theme().sidebar_accent)
                                .child(text("↓").text_color(move || theme().foreground)),
                        )
                        .child(
                            button()
                                .test_id(&format!("profile-override-delete-{id}"))
                                .on_press({
                                    let id = id.clone();
                                    move || {
                                        dispatch(CommandIntent::DeleteNamedOverride {
                                            id: id.clone(),
                                        });
                                    }
                                })
                                .px_2()
                                .py_1()
                                .rounded(move || theme().radius)
                                .bg(move || theme().sidebar_accent)
                                .child(
                                    text(|| store::tr("delete"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                })
            },
        ))
}

fn toggle_binding(override_id: &str) {
    let snapshot = store::snapshot();
    let Some(active) = active_profile_id(snapshot.as_ref()) else {
        return;
    };
    let enabled = !bindings(snapshot.as_ref())
        .iter()
        .any(|(id, enabled)| id == override_id && *enabled);
    dispatch(CommandIntent::SetProfileOverrideBinding {
        profile_id: active,
        override_id: override_id.to_owned(),
        enabled,
    });
}

fn can_move(bindings: &[(String, bool)], override_id: &str, up: bool) -> bool {
    let Some(index) = bindings.iter().position(|(id, _)| id == override_id) else {
        return false;
    };
    if up {
        index > 0
    } else {
        index + 1 < bindings.len()
    }
}

fn move_binding(override_id: &str, up: bool) {
    let snapshot = store::snapshot();
    let Some(active) = active_profile_id(snapshot.as_ref()) else {
        return;
    };
    let mut order: Vec<String> = bindings(snapshot.as_ref())
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let Some(index) = order.iter().position(|id| id == override_id) else {
        return;
    };
    if up {
        if index == 0 {
            return;
        }
        order.swap(index - 1, index);
    } else {
        if index + 1 >= order.len() {
            return;
        }
        order.swap(index, index + 1);
    }
    dispatch(CommandIntent::ReorderProfileOverrides {
        profile_id: active,
        order,
    });
}
