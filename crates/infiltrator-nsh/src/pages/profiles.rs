//! The Profiles page: the subscription catalog from the host's profiles
//! snapshot. Activating a profile is the typed `SwitchProfile` intent
//! carrying the snapshot's own profile id; traffic and schedule lines
//! come from the shared metadata projection every surface renders.
//! Each row also carries delete and one-step move actions as typed
//! intents over the snapshot's own catalog order, an inline rename
//! editor, and a native import dialog for URL, local file or the
//! owner's system clipboard.

use super::protocol_studio::{create_form, protocol_panel};
use crate::components::ui;
use crate::components::ui_widgets;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_presentation::profiles_page_model::{ProfileFilterTarget, ProfilesPageModel};
#[path = "profile_activation.rs"]
mod activation;
#[path = "profile_aggregation.rs"]
mod aggregation;
#[path = "profile_catalog.rs"]
mod catalog;
#[path = "profile_delete.rs"]
mod delete;
#[path = "profile_filter.rs"]
pub(super) mod filter;
#[path = "profile_import.rs"]
mod import;
#[path = "profile_overrides.rs"]
mod overrides;
#[path = "profile_refresh.rs"]
mod refresh;
#[path = "profile_rename.rs"]
mod rename;
#[path = "profile_restore.rs"]
mod restore;
#[path = "profile_settings.rs"]
mod settings;
use infiltrator_contract::profile_import::ProfileImportNetworkPolicy;
use infiltrator_contract::responsive_viewport::{ProfileGridForm, profile_columns};
#[path = "profile_row.rs"]
mod row;
use infiltrator_contract::subscription_import::SubscriptionImportChannel;
use infiltrator_contract::surface_snapshot::{ProfileSnapshot, SurfaceSnapshot};
use infiltrator_presentation::profile_metadata_projection::{
    TrafficProjection, schedule, traffic, updated,
};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::redact::redact_line;
use lurker_ui_presentation::copy::TextCatalog;
use lurker_ui_presentation::failure_projection::failure_message;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::store;

pub(crate) fn profiles() -> NavPage {
    let heading = store::tr("nav_profiles");
    let selection = signal(RowAction::Closed);
    filter::retire_inline_on_owner_change(selection);
    let aggregating = signal(false);
    let query = signal(String::new());
    let rename = rename::Rename::new(selection);
    let delete = delete::Delete::new(selection);
    let restore = restore::Restore::new(selection);
    let importing = signal(false);
    let activation = activation::Activation::new();
    let refresh = refresh::Refresh::new();
    let catalog_rows = computed(move || {
        let action = selection.get();
        let locale = store::locale();
        store::read(|snapshot| rows_for(&locale, snapshot, action.renaming()))
    });
    // Typing re-runs only the shared filter, not the quota and schedule
    // formatting for profiles that do not change.
    let rows = computed(move || catalog_rows.with(|rows| filtered_rows(rows, &query.get())));
    let body_width = signal(0_u16);
    let columns = move || {
        profile_columns(
            ProfileGridForm::of_tier(ui::viewport_tier()),
            body_width.get(),
            ui::card_spacing_u16(),
        )
    };
    nav_page()
        .title(heading.clone())
        .child(
            scroll().flex_1().child(
                view()
                    .flex_col()
                    .gap_2()
                    .p(ui::page_padding())
                    .child(
                        text(move || {
                            let locale = store::locale();
                            store::read(|snapshot| catalog::summary_line(&locale, snapshot))
                        })
                        .test_id("profiles-catalog-summary")
                        .text_color(move || theme().foreground),
                    )
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(refresh.all())
                            .child(
                                button()
                                    .test_id("profiles-import-open")
                                    .on_press(move || importing.set(true))
                                    .px_3()
                                    .py(px(4.0))
                                    .rounded(px(999.0))
                                    .bg(|| theme().primary)
                                    .child(ui_widgets::action_label(
                                        IconSemantic::Add,
                                        TextRole::Caption,
                                        || theme().primary_foreground,
                                        || store::tr("profiles_import_channels_title"),
                                    )),
                            )
                            .child(action_id(
                                IconSemantic::LayoutGrid,
                                "profiles-aggregator-open",
                                "aggregator_title",
                                move || aggregating.set(true),
                            )),
                    )
                    .child(
                        when(
                            move || aggregating.get(),
                            move || aggregation::wizard(aggregating),
                        )
                        .otherwise(view),
                    )
                    .child(activation.status())
                    .child(catalog::search(query))
                    .child(catalog::search_feedback(query, rows))
                    .child(
                        view()
                            .w_full()
                            .min_w(px(0.0))
                            .test_id("profiles-catalog-rows")
                            .on_layout(move |bounds: &Bounds<Points>| {
                                let width = bounds.size.width.0.max(0.0) as u16;
                                if body_width.get_untracked() != width {
                                    body_width.set(width);
                                }
                            })
                            .grid()
                            .grid_cols(columns)
                            .gap(ui::card_spacing)
                            .child(each(
                                move || rows.get(),
                                |row: &Row| row.key(),
                                move |row, _depth| {
                                    row::profile_row(
                                        row, selection, rename, delete, restore, activation,
                                        refresh,
                                    )
                                },
                            )),
                    )
                    .child(create_form())
                    .child(protocol_panel())
                    .child(aggregation::templates())
                    .child(overrides::section()),
            ),
        )
        .child(when(move || importing.get(), move || import::modal(importing)).otherwise(view))
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum RowAction {
    Closed,
    Rename(String),
    Settings(String),
    Filter(filter::Opening),
    Delete(String),
    RestoreBackup(String),
}

impl RowAction {
    fn renaming(&self) -> Option<&str> {
        if let Self::Rename(id) = self {
            Some(id)
        } else {
            None
        }
    }
}

/// One catalog row: the profile's own name, its observed traffic and
/// update facts, and whether it is the active one. No second truth:
/// `is_active` is the snapshot's field, forwarded untouched.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    profile_id: String,
    profile_name: String,
    profile_kind: String,
    scope: Option<CoreScope>,
    label: String,
    /// The observed traffic facts, kept apart so the row renders them as
    /// separate chips instead of one joined sentence.
    traffic: Option<TrafficProjection>,
    /// The update timestamp, when the owner published one.
    updated: Option<String>,
    /// The auto-update schedule, when the owner published one.
    schedule: Option<String>,
    is_active: bool,
    can_move_up: bool,
    can_move_down: bool,
    is_editing: bool,
    has_backup: bool,
    usage_pct: Option<u8>,
}

impl Row {
    /// The key names the profile, not its rendered facts: a keyed list
    /// keeps the element that owns an open disclosure and the keyboard
    /// focus, so remaking a profile on every readback would retire the
    /// form the user is editing.
    fn key(&self) -> String {
        format!("profile:{}", self.profile_id)
    }
}

impl ProfileFilterTarget for Row {
    fn profile_name(&self) -> &str {
        &self.profile_name
    }
    fn profile_kind(&self) -> &str {
        &self.profile_kind
    }
}

fn filtered_rows(rows: &[Row], query: &str) -> Vec<Row> {
    let mut model = ProfilesPageModel::default();
    model.edit_filter(query);
    model.visible_profiles(rows).into_iter().cloned().collect()
}

/// One row action as an icon + label pill: the canonical glyph carries the
/// affordance and the label text node stays the button's accessible name.
pub(super) fn action(
    icon: IconSemantic,
    label: &'static str,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    action_element(icon, None, label, press)
}

/// The same labelled action, with the stable capture identity the real
/// widget exposes to the native receipt driver.
pub(super) fn action_id(
    icon: IconSemantic,
    test_id: &'static str,
    label: &'static str,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    action_element(icon, Some(test_id), label, press)
}

fn action_element(
    icon: IconSemantic,
    test_id: Option<&'static str>,
    label: &'static str,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    let mut element = button().on_press(press);
    if let Some(test_id) = test_id {
        element = element.test_id(test_id);
    }
    element
        .px_2()
        .py(px(4.0))
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(ui_widgets::action_label(
            icon,
            TextRole::Caption,
            || theme().foreground,
            move || store::tr(label),
        ))
}

/// A dense action for a row that already carries many controls: the
/// canonical glyph shows the affordance, and the label stays the
/// button's accessible name so a text-driven press still finds it.
pub(super) fn compact_action(
    icon: IconSemantic,
    label: &'static str,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .on_press(press)
        .px_2()
        .py(px(3.0))
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(ui_widgets::action_label(
            icon,
            TextRole::Micro,
            || theme().foreground,
            move || store::tr(label),
        ))
}

/// The typed intent that deletes exactly this catalog row.
fn delete_intent(profile_id: &str) -> CommandIntent {
    CommandIntent::DeleteProfile {
        profile_id: profile_id.to_owned(),
    }
}

/// The typed intent that refreshes exactly this subscription now;
/// retry, backoff and the single-flight guard are the
/// application's job.
fn update_intent(profile_id: &str) -> CommandIntent {
    CommandIntent::UpdateProfile {
        profile_id: profile_id.to_owned(),
    }
}

/// The typed intent that refreshes every subscription now,
/// ignoring schedules, through the shared conditional batch path.
fn update_all_intent() -> CommandIntent {
    CommandIntent::UpdateAllSubscriptions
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
        let _ = store::dispatch(intent).await;
    });
}

/// The editing selection a rename press produces: pressing the row
/// already being renamed closes its editor, pressing any other row
/// edits exactly that one.
fn toggled_editing(current: Option<&str>, profile_id: &str) -> Option<String> {
    if current == Some(profile_id) {
        None
    } else {
        Some(profile_id.to_owned())
    }
}

/// The typed rename intent for one row. An empty name, or the name
/// the snapshot already publishes for this profile, is no rename
/// and builds no intent.
fn rename_intent(
    snapshot: &SurfaceSnapshot,
    profile_id: &str,
    name: &str,
) -> Option<CommandIntent> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let data = snapshot.pages.profiles.data.as_ref()?;
    let profile = data
        .profiles
        .iter()
        .find(|profile| profile.id == profile_id)?;
    if profile.name == name {
        return None;
    }
    Some(CommandIntent::RenameProfile {
        profile_id: profile_id.to_owned(),
        name: name.to_owned(),
    })
}

/// The typed import intent from the form's name, source and
/// channel. The trimmed name doubles as the new profile's id, the
/// same convention the other surfaces submit; the fetch is direct
/// unless a surface explicitly asks the runtime proxy.
fn import_intent(
    name: &str,
    source: &str,
    channel: SubscriptionImportChannel,
) -> Option<CommandIntent> {
    let name = name.trim();
    let source = if channel == SubscriptionImportChannel::Clipboard {
        // The shared import owner reads the live clipboard on confirmation.
        // Do not attach a second (possibly different) copy from the UI.
        ""
    } else {
        source.trim()
    };
    if name.is_empty() || (source.is_empty() && channel != SubscriptionImportChannel::Clipboard) {
        return None;
    }
    Some(CommandIntent::ImportSubscription {
        profile_id: name.to_owned(),
        channel,
        source: source.to_owned(),
        network_policy: ProfileImportNetworkPolicy::Direct,
    })
}

// Keep diagnostics scoped to the initiating panel. The shared projection
// preserves typed reasons; credential redaction precedes bounded display.
fn operation_failure(failure: &Failure) -> String {
    profile_failure_message(failure, &Lang(&store::locale()))
}

fn profile_failure_message(failure: &Failure, lang: &Lang<'_>) -> String {
    let rendered = failure_message(failure, lang);
    redact_line(&rendered, &[]).chars().take(300).collect()
}

/// Every catalog row in snapshot order. The active row carries no
/// switch press action; every other row switches on press. Move
/// bounds come from the row's own position in the catalog, and the
/// row being renamed (if any) carries its editing fact.
fn rows_for(locale: &str, snapshot: Option<&SurfaceSnapshot>, editing: Option<&str>) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let Some(data) = catalog::observed(snapshot) else {
        return Vec::new();
    };
    let scope = snapshot.core.scope();
    let last_index = data.profiles.len().saturating_sub(1);
    data.profiles
        .iter()
        .enumerate()
        .map(|(index, profile)| {
            let remote = !profile.url.trim().is_empty();
            let kind = lang
                .text(if remote {
                    "subscription"
                } else {
                    "profiles_badge_local"
                })
                .into_owned();
            Row {
                profile_id: profile.id.clone(),
                profile_name: profile.name.clone(),
                // The row's label names the profile only; its kind is the
                // separate `profile_kind` field the filter consumes.
                label: profile.name.clone(),
                profile_kind: kind,
                scope: scope.clone(),
                traffic: row_traffic(profile),
                updated: row_updated(profile, &lang),
                schedule: row_schedule(profile, &lang),
                is_active: profile.is_active,
                can_move_up: index > 0,
                can_move_down: index < last_index,
                is_editing: editing == Some(profile.id.as_str()),
                has_backup: profile.has_backup,
                usage_pct: profile.total_bytes.filter(|total| *total > 0).map(|total| {
                    let used =
                        profile.upload_bytes.unwrap_or(0) + profile.download_bytes.unwrap_or(0);
                    ((used as f64 / total as f64).clamp(0.0, 1.0) * 100.0).round() as u8
                }),
            }
        })
        .collect()
}

/// The observed traffic facts, or none when the owner published no
/// traffic at all for this profile.
fn row_traffic(profile: &ProfileSnapshot) -> Option<TrafficProjection> {
    (profile.upload_bytes.is_some()
        || profile.download_bytes.is_some()
        || profile.total_bytes.is_some())
    .then(|| {
        traffic(
            profile.upload_bytes,
            profile.download_bytes,
            profile.total_bytes,
        )
    })
}

/// The update timestamp, when the owner published one.
fn row_updated(profile: &ProfileSnapshot, lang: &Lang<'_>) -> Option<String> {
    (!profile.updated_at.trim().is_empty()).then(|| updated(&profile.updated_at, lang))
}

/// The auto-update schedule, when the owner published one.
fn row_schedule(profile: &ProfileSnapshot, lang: &Lang<'_>) -> Option<String> {
    (!profile.url.trim().is_empty()).then(|| {
        schedule(
            profile.auto_update_enabled,
            profile.cron_expression.as_deref(),
            profile.update_interval_hours,
            profile.next_update.as_deref(),
            lang,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::subscription_import::SubscriptionFilterDraft;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use infiltrator_contract::surface_snapshot::ProfilesPageSnapshot;
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::page::{PageData, PageStatus};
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
    fn filtering_preserves_full_catalog_reorder_bounds_and_row_id() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot), Some("id-b"));
        let visible = filtered_rows(&rows, " BETa ");
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].profile_id, "id-b");
        assert!(visible[0].can_move_up && visible[0].is_editing);
    }

    #[test]
    fn rows_carry_active_fact_and_traffic_facts() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot), None);
        assert_eq!(rows.len(), 2);
        assert!(rows[0].is_active);
        assert_eq!(rows[0].profile_id, "id-a");
        assert!(rows[0].label.starts_with("Alpha"), "{}", rows[0].label);
        let facts = rows[0]
            .traffic
            .as_ref()
            .expect("the observed traffic facts");
        assert!(facts.upload.contains("KB"), "{}", facts.upload);
        assert!(facts.download.contains("KB"), "{}", facts.download);
        assert!(facts.used.contains("KB"), "{}", facts.used);
        assert!(facts.fraction.is_some(), "{facts:?}");
        assert!(rows[0].updated.is_some());
        assert!(!rows[1].is_active);
        assert_eq!(rows[1].profile_id, "id-b");
        let line = catalog::summary_line("zh-CN", Some(&snapshot));
        assert!(line.contains("Alpha"), "{line}");
        assert!(line.contains('2'), "{line}");
    }

    #[test]
    fn without_a_snapshot_the_page_is_honestly_empty() {
        assert!(rows_for("zh-CN", None, None).is_empty());
        assert_eq!(
            catalog::summary_line("zh-CN", None),
            Lang("zh-CN").text("shell_readout_unknown")
        );
    }

    #[test]
    fn rows_carry_move_bounds_from_their_catalog_position() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot), None);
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

    #[test]
    fn rename_intent_trims_and_rejects_empty_or_unchanged_names() {
        let snapshot = fixture_snapshot();
        match rename_intent(&snapshot, "id-a", " Alpha Two ").unwrap() {
            CommandIntent::RenameProfile { profile_id, name } => {
                assert_eq!(profile_id, "id-a");
                assert_eq!(name, "Alpha Two");
            }
            other => panic!("expected a rename intent: {other:?}"),
        }
        assert_eq!(rename_intent(&snapshot, "id-a", "Alpha"), None);
        assert_eq!(rename_intent(&snapshot, "id-a", "  "), None);
        assert_eq!(rename_intent(&snapshot, "id-missing", "Beta"), None);
        let rows = rows_for("zh-CN", Some(&snapshot), Some("id-b"));
        assert!(!rows[0].is_editing);
        assert!(rows[1].is_editing);
    }

    #[test]
    fn editing_toggle_switches_collapses_and_replaces() {
        assert_eq!(toggled_editing(None, "id-a"), Some("id-a".to_owned()));
        assert_eq!(
            toggled_editing(Some("id-b"), "id-a"),
            Some("id-a".to_owned())
        );
        assert_eq!(toggled_editing(Some("id-a"), "id-a"), None);
    }

    #[test]
    fn import_intent_uses_the_trimmed_name_as_profile_id() {
        match import_intent(
            " My Proxy ",
            " https://example.test/sub ",
            SubscriptionImportChannel::Url,
        )
        .unwrap()
        {
            CommandIntent::ImportSubscription {
                profile_id,
                channel,
                source,
                network_policy,
            } => {
                assert_eq!(profile_id, "My Proxy");
                assert_eq!(channel, SubscriptionImportChannel::Url);
                assert_eq!(source, "https://example.test/sub");
                assert_eq!(network_policy, ProfileImportNetworkPolicy::Direct);
            }
            other => panic!("expected an import intent: {other:?}"),
        }
        match import_intent("Local", "/tmp/a.yaml", SubscriptionImportChannel::LocalFile).unwrap() {
            CommandIntent::ImportSubscription { channel, .. } => {
                assert_eq!(channel, SubscriptionImportChannel::LocalFile)
            }
            other => panic!("expected an import intent: {other:?}"),
        }
        assert_eq!(
            import_intent(
                " ",
                "https://example.test/sub",
                SubscriptionImportChannel::Url
            ),
            None
        );
        assert_eq!(
            import_intent("Name", " ", SubscriptionImportChannel::Url),
            None
        );
    }

    #[test]
    fn clipboard_import_names_the_owner_channel_without_forwarding_an_unowned_copy() {
        let intent = import_intent(
            "Pasted",
            "irrelevant draft",
            SubscriptionImportChannel::Clipboard,
        );
        assert_eq!(
            intent,
            Some(CommandIntent::ImportSubscription {
                profile_id: "Pasted".into(),
                channel: SubscriptionImportChannel::Clipboard,
                source: String::new(),
                network_policy: ProfileImportNetworkPolicy::Direct,
            })
        );
    }

    #[test]
    fn update_intents_carry_the_profile_id_and_the_all_variant() {
        match update_intent("id-a") {
            CommandIntent::UpdateProfile { profile_id } => assert_eq!(profile_id, "id-a"),
            other => panic!("expected an update intent: {other:?}"),
        }
        assert_eq!(
            update_all_intent(),
            CommandIntent::UpdateAllSubscriptions,
            "update-all refreshes every subscription through the shared batch path"
        );
    }
}
