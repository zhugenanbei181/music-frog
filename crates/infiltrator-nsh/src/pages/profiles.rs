//! The Profiles page: the subscription catalog from the host's profiles
//! snapshot. Activating a profile is the typed `SwitchProfile` intent
//! carrying the snapshot's own profile id; traffic and schedule lines
//! come from the shared metadata projection every surface renders.
//! Each row also carries delete and one-step move actions as typed
//! intents over the snapshot's own catalog order. Import and rename
//! forms are not wired yet and are deliberately absent rather than
//! dead controls.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::surface_snapshot::{ProfileSnapshot, SurfaceSnapshot};
use infiltrator_presentation::profile_metadata_projection::{
    summary, traffic, traffic_caption, updated,
};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::nav;
use crate::route::Route;
use crate::store;

pub(crate) fn profiles() -> NavPage {
    let heading = store::tr("nav_profiles");
    let rows = computed(move || {
        let snapshot = store::snapshot();
        rows_for(&store::locale(), snapshot.as_ref())
    });
    nav_page()
        .title(heading.clone())
        .header(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .p_3()
                .border_b_1()
                .border_b_color(move || theme().border)
                .child(
                    text(move || store::tr("nav_profiles"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                ),
        )
        .child(
            view()
                .flex_1()
                .gap_2()
                .p_4()
                .child(
                    text(move || {
                        let snapshot = store::snapshot();
                        summary_line(&store::locale(), snapshot.as_ref())
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(each(
                    move || rows.get(),
                    |row: &Row| row.key(),
                    |row, _depth| {
                        let Row {
                            profile_id,
                            profile_name,
                            label,
                            detail,
                            is_active,
                            can_move_up,
                            can_move_down,
                        } = row.get_untracked();
                        profile_row(ProfileRowProps {
                            profile_id,
                            profile_name,
                            label,
                            detail,
                            is_active,
                            can_move_up,
                            can_move_down,
                        })
                    },
                )),
        )
}

/// One catalog row: the profile's own name, its observed traffic and
/// update facts, and whether it is the active one. No second truth:
/// `is_active` is the snapshot's field, forwarded untouched.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    profile_id: String,
    profile_name: String,
    label: String,
    detail: String,
    is_active: bool,
    can_move_up: bool,
    can_move_down: bool,
}

impl Row {
    fn key(&self) -> String {
        format!("profile:{}", self.profile_id)
    }
}

struct ProfileRowProps {
    profile_id: String,
    profile_name: String,
    label: String,
    detail: String,
    is_active: bool,
    can_move_up: bool,
    can_move_down: bool,
}

fn profile_row(props: ProfileRowProps) -> impl IntoElement {
    let ProfileRowProps {
        profile_id,
        profile_name,
        label,
        detail,
        is_active,
        can_move_up,
        can_move_down,
    } = props;
    let delete_id = profile_id.clone();
    let move_id = profile_id.clone();
    let up_id = move_id.clone();
    let mut row = button()
        .selected(is_active)
        .px_3()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(
            view()
                .flex_col()
                .gap_1()
                .child(text(label).text_color(move || theme().foreground))
                .child(text(detail).text_color(move || theme().muted_foreground)),
        );
    if !is_active {
        row = row.on_press(move || {
            let intent = CommandIntent::SwitchProfile {
                profile_id: profile_id.clone(),
            };
            spawn(async move {
                if let Err(error) = store::dispatch(intent).await {
                    log::warn!("nsh profiles: dispatch failed: {error}");
                }
            });
        });
    }
    let edit = button()
        .on_press(move || {
            let intent = CommandIntent::LoadProfileDocument {
                profile: Some(profile_name.clone()),
            };
            spawn(async move {
                if let Err(error) = store::dispatch(intent).await {
                    log::warn!("nsh profiles: load dispatch failed: {error}");
                }
            });
            nav::push(Route::Editor);
        })
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .child(text(store::tr("edit")).text_color(move || theme().foreground));
    view()
        .flex_row()
        .gap_2()
        .child(row)
        .child(edit)
        .child(delete_button(delete_id))
        .child(
            when(
                move || can_move_up,
                move || move_button(up_id.clone(), true),
            )
            .otherwise(view),
        )
        .child(
            when(
                move || can_move_down,
                move || move_button(move_id.clone(), false),
            )
            .otherwise(view),
        )
}

/// The typed intent that deletes exactly this catalog row.
fn delete_intent(profile_id: &str) -> CommandIntent {
    CommandIntent::DeleteProfile {
        profile_id: profile_id.to_owned(),
    }
}

/// The catalog order after moving one profile one step, or `None`
/// at either boundary (there is nowhere to move to).
fn moved_order(ids: &[String], index: usize, up: bool) -> Option<Vec<String>> {
    let mut order = ids.to_vec();
    let target = if up {
        index.checked_sub(1)?
    } else {
        let next = index + 1;
        if next >= order.len() {
            return None;
        }
        next
    };
    order.swap(index, target);
    Some(order)
}

/// The typed reorder intent for moving one profile one step in the
/// snapshot's current catalog order.
fn move_intent(snapshot: &SurfaceSnapshot, profile_id: &str, up: bool) -> Option<CommandIntent> {
    let data = snapshot.pages.profiles.data.as_ref()?;
    let ids: Vec<String> = data
        .profiles
        .iter()
        .map(|profile| profile.id.clone())
        .collect();
    let index = ids.iter().position(|id| id == profile_id)?;
    moved_order(&ids, index, up).map(|order| CommandIntent::ReorderProfiles { order })
}

fn dispatch_intent(intent: CommandIntent) {
    spawn(async move {
        if let Err(error) = store::dispatch(intent).await {
            log::warn!("nsh profiles: dispatch failed: {error}");
        }
    });
}

/// One catalog row's delete button, carrying its snapshot id.
fn delete_button(profile_id: String) -> impl IntoElement {
    button()
        .on_press(move || dispatch_intent(delete_intent(&profile_id)))
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .child(text(store::tr("delete")).text_color(move || theme().foreground))
}

/// One catalog row's one-step move button in the given direction.
fn move_button(profile_id: String, up: bool) -> impl IntoElement {
    let glyph = if up { "↑" } else { "↓" };
    button()
        .on_press(move || {
            let snapshot = store::snapshot();
            let Some(intent) = snapshot
                .as_ref()
                .and_then(|snapshot| move_intent(snapshot, &profile_id, up))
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

/// The summary line: catalog count and the active profile's name from
/// the shared projection. No snapshot reads as unobserved.
fn summary_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let page = &snapshot.pages.profiles;
    let Some(data) = page.data.as_ref() else {
        return match &page.status {
            PageStatus::Failed { failure } => {
                format!(
                    "{}: {}",
                    lang.text("shell_readout_unknown"),
                    failure.message
                )
            }
            _ => lang.text("shell_readout_unknown").into_owned(),
        };
    };
    let active = data
        .profiles
        .iter()
        .find(|profile| profile.is_active)
        .map(|profile| profile.name.as_str());
    summary(data.profiles.len(), active, &lang)
}

/// Every catalog row in snapshot order. The active row carries no
/// switch press action; every other row switches on press. Move
/// bounds come from the row's own position in the catalog.
fn rows_for(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let Some(data) = snapshot.pages.profiles.data.as_ref() else {
        return Vec::new();
    };
    let last_index = data.profiles.len().saturating_sub(1);
    data.profiles
        .iter()
        .enumerate()
        .map(|(index, profile)| Row {
            profile_id: profile.id.clone(),
            profile_name: profile.name.clone(),
            label: row_label(profile, &lang),
            detail: row_detail(profile, &lang),
            is_active: profile.is_active,
            can_move_up: index > 0,
            can_move_down: index < last_index,
        })
        .collect()
}

fn row_label(profile: &ProfileSnapshot, lang: &Lang<'_>) -> String {
    let badge = if profile.url.is_empty() {
        lang.text("profiles_badge_local")
    } else {
        lang.text("subscription")
    };
    format!("{} · {}", profile.name, badge)
}

fn row_detail(profile: &ProfileSnapshot, lang: &Lang<'_>) -> String {
    let mut parts: Vec<String> = Vec::new();
    if profile.upload_bytes.is_some()
        || profile.download_bytes.is_some()
        || profile.total_bytes.is_some()
    {
        let facts = traffic(
            profile.upload_bytes,
            profile.download_bytes,
            profile.total_bytes,
        );
        parts.push(traffic_caption(&facts, lang));
    }
    if !profile.updated_at.trim().is_empty() {
        parts.push(updated(&profile.updated_at, lang));
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::subscription_import::SubscriptionFilterDraft;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use infiltrator_contract::surface_snapshot::ProfilesPageSnapshot;
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::page::PageData;
    use lurker_core_contract::profile_protection::ProfileWriteProtection;

    fn profile(id: &str, name: &str, is_active: bool) -> ProfileSnapshot {
        ProfileSnapshot {
            id: id.to_owned(),
            name: name.to_owned(),
            url: "https://example.test/sub".to_owned(),
            updated_at: "2026-12-01 08:00:00".to_owned(),
            upload_bytes: Some(1024),
            download_bytes: Some(2048),
            total_bytes: Some(10_737_418_240),
            is_active,
            user_agent: String::new(),
            insecure_skip_verify: false,
            etag: None,
            last_modified: None,
            has_backup: false,
            cron_expression: None,
            auto_update_enabled: false,
            update_interval_hours: None,
            next_update: None,
            auto_reload_core: true,
            filter: SubscriptionFilterDraft::default(),
            filter_source: Err(Failure::unsupported("test fixture")),
            write_protection: ProfileWriteProtection::Editable,
        }
    }

    fn fixture_snapshot() -> SurfaceSnapshot {
        let mut snapshot = SurfaceSnapshot::unavailable(
            SurfaceKind::NshDesktop,
            HostKind::Desktop,
            Failure::unsupported("test host"),
        );
        snapshot.pages.profiles = PageData {
            status: PageStatus::Ready,
            data: Some(ProfilesPageSnapshot {
                profiles: vec![
                    profile("id-a", "Alpha", true),
                    profile("id-b", "Beta", false),
                ],
                auto_update_interval_hours: 0,
                updating: false,
                aggregation: None,
                aggregation_templates: Vec::new(),
                aggregation_templates_available: false,
                snapshot_history: None,
                apply_transaction: None,
                named_overrides: Default::default(),
            }),
        };
        snapshot
    }

    #[test]
    fn rows_carry_active_fact_and_traffic_caption() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot));
        assert_eq!(rows.len(), 2);
        assert!(rows[0].is_active);
        assert_eq!(rows[0].profile_id, "id-a");
        assert!(rows[0].label.starts_with("Alpha"), "{}", rows[0].label);
        assert!(rows[0].detail.contains("KB"), "{}", rows[0].detail);
        assert!(!rows[1].is_active);
        assert_eq!(rows[1].profile_id, "id-b");
        let line = summary_line("zh-CN", Some(&snapshot));
        assert!(line.contains("Alpha"), "{line}");
        assert!(line.contains('2'), "{line}");
    }

    #[test]
    fn without_a_snapshot_the_page_is_honestly_empty() {
        assert!(rows_for("zh-CN", None).is_empty());
        assert_eq!(
            summary_line("zh-CN", None),
            Lang("zh-CN").text("shell_readout_unknown")
        );
    }

    #[test]
    fn rows_carry_move_bounds_from_their_catalog_position() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot));
        assert!(
            !rows[0].can_move_up,
            "the first profile has nowhere to move up"
        );
        assert!(rows[0].can_move_down);
        assert!(rows[1].can_move_up);
        assert!(
            !rows[1].can_move_down,
            "the last profile has nowhere to move down"
        );
    }

    #[test]
    fn delete_and_move_intents_carry_snapshot_identity_and_order() {
        match delete_intent("id-a") {
            CommandIntent::DeleteProfile { profile_id } => assert_eq!(profile_id, "id-a"),
            other => panic!("expected a delete intent: {other:?}"),
        }
        let ids: Vec<String> = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
        assert_eq!(
            moved_order(&ids, 0, false),
            Some(vec!["b".to_owned(), "a".to_owned(), "c".to_owned()])
        );
        assert_eq!(
            moved_order(&ids, 1, true),
            Some(vec!["b".to_owned(), "a".to_owned(), "c".to_owned()])
        );
        assert_eq!(moved_order(&ids, 0, true), None);
        assert_eq!(moved_order(&ids, 2, false), None);
        let snapshot = fixture_snapshot();
        match move_intent(&snapshot, "id-b", true).unwrap() {
            CommandIntent::ReorderProfiles { order } => {
                assert_eq!(order, vec!["id-b".to_owned(), "id-a".to_owned()])
            }
            other => panic!("expected a reorder intent: {other:?}"),
        }
        assert_eq!(move_intent(&snapshot, "id-missing", true), None);
        assert_eq!(move_intent(&snapshot, "id-a", true), None);
    }
}
