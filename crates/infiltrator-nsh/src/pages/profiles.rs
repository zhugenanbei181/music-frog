//! The Profiles page: the subscription catalog from the host's profiles
//! snapshot. Activating a profile is the typed `SwitchProfile` intent
//! carrying the snapshot's own profile id; traffic and schedule lines
//! come from the shared metadata projection every surface renders.
//! Each row also carries delete and one-step move actions as typed
//! intents over the snapshot's own catalog order, an inline rename
//! editor, and the page carries the subscription import form
//! (URL, local path, or clipboard text; the clipboard read goes through
//! the framework's ambient clipboard service).

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::profile_import::ProfileImportNetworkPolicy;
use infiltrator_contract::subscription_import::SubscriptionImportChannel;
use infiltrator_contract::surface_snapshot::{ProfileSnapshot, SurfaceSnapshot};
use infiltrator_presentation::profile_metadata_projection::{
    summary, traffic, traffic_caption, updated,
};
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, input, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::nav;
use crate::route::Route;
use crate::store;

pub(crate) fn profiles() -> NavPage {
    let heading = store::tr("nav_profiles");
    let editing = signal(None::<String>);
    let rename_draft = signal(String::new());
    let import_name = signal(String::new());
    let import_source = signal(String::new());
    let import_channel = signal(SubscriptionImportChannel::Url);
    let rows = computed(move || {
        let snapshot = store::snapshot();
        rows_for(
            &store::locale(),
            snapshot.as_ref(),
            editing.get().as_deref(),
        )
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
                .child(update_all_button())
                .child(import_form(import_name, import_source, import_channel))
                .child(each(
                    move || rows.get(),
                    |row: &Row| row.key(),
                    move |row, _depth| {
                        let Row {
                            profile_id,
                            profile_name,
                            label,
                            detail,
                            is_active,
                            can_move_up,
                            can_move_down,
                            is_editing,
                        } = row.get_untracked();
                        profile_row(
                            ProfileRowProps {
                                profile_id,
                                profile_name,
                                label,
                                detail,
                                is_active,
                                can_move_up,
                                can_move_down,
                                is_editing,
                            },
                            editing,
                            rename_draft,
                        )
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
    is_editing: bool,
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
    is_editing: bool,
}

fn profile_row(
    props: ProfileRowProps,
    editing: Signal<Option<String>>,
    rename_draft: Signal<String>,
) -> impl IntoElement {
    let ProfileRowProps {
        profile_id,
        profile_name,
        label,
        detail,
        is_active,
        can_move_up,
        can_move_down,
        is_editing,
    } = props;
    let delete_id = profile_id.clone();
    let update_id = profile_id.clone();
    let move_id = profile_id.clone();
    let up_id = move_id.clone();
    let rename_id = profile_id.clone();
    let confirm_id = profile_id.clone();
    let rename_name = profile_name.clone();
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
    let rename = button()
        .selected(is_editing)
        .on_press(move || {
            let next = toggled_editing(editing.get().as_deref(), &rename_id);
            if next.is_some() {
                rename_draft.set(rename_name.clone());
            }
            editing.set(next);
        })
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .child(text(store::tr("profiles_rename_action")).text_color(move || theme().foreground));
    let line = view()
        .flex_row()
        .gap_2()
        .child(row)
        .child(edit)
        .child(rename)
        .child(update_button(update_id))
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
        );
    let mut column = view().flex_col().gap_2().child(line);
    if is_editing {
        column = column.child(
            view()
                .flex_row()
                .gap_2()
                .child(
                    input()
                        .value(move || rename_draft.get())
                        .on_change(move |text: &str| rename_draft.set(text.to_owned()))
                        .placeholder(store::tr("profiles_rename_action"))
                        .px_3()
                        .py_2(),
                )
                .child(
                    button()
                        .on_press(move || {
                            let snapshot = store::snapshot();
                            let Some(intent) = snapshot.as_ref().and_then(|snapshot| {
                                rename_intent(snapshot, &confirm_id, &rename_draft.get())
                            }) else {
                                return;
                            };
                            dispatch_intent(intent);
                            editing.set(None);
                        })
                        .px_3()
                        .py_1()
                        .rounded(move || theme().radius)
                        .child(
                            text(store::tr("profiles_rename_action"))
                                .text_color(move || theme().foreground),
                        ),
                ),
        );
    }
    column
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

/// One catalog row's update-now button, carrying its snapshot id.
fn update_button(profile_id: String) -> impl IntoElement {
    button()
        .on_press(move || dispatch_intent(update_intent(&profile_id)))
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .child(text(store::tr("profiles_update_now")).text_color(move || theme().foreground))
}

/// The page-head update-all button.
fn update_all_button() -> impl IntoElement {
    button()
        .on_press(move || dispatch_intent(update_all_intent()))
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .child(text(store::tr("profiles_update_all")).text_color(move || theme().foreground))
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
    let source = source.trim();
    if name.is_empty() || source.is_empty() {
        return None;
    }
    Some(CommandIntent::ImportSubscription {
        profile_id: name.to_owned(),
        channel,
        source: source.to_owned(),
        network_policy: ProfileImportNetworkPolicy::Direct,
    })
}

/// The subscription import form: name and source drafts, the three
/// text channels this surface can source honestly (URL, local path,
/// or clipboard). A successful submit consumes the drafts; selecting
/// clipboard reads the current text through the framework's ambient
/// clipboard service before submitting the typed import.
fn import_form(
    import_name: Signal<String>,
    import_source: Signal<String>,
    import_channel: Signal<SubscriptionImportChannel>,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap_2()
        .child(
            text(move || store::tr("profiles_import_sub"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(
                    input()
                        .value(move || import_name.get())
                        .on_change(move |text: &str| import_name.set(text.to_owned()))
                        .placeholder(store::tr("profiles_import_name_placeholder"))
                        .px_3()
                        .py_2(),
                )
                .child(
                    input()
                        .value(move || import_source.get())
                        .on_change(move |text: &str| import_source.set(text.to_owned()))
                        .placeholder(move || {
                            store::tr(match import_channel.get() {
                                SubscriptionImportChannel::Url => "profiles_subscription_url",
                                SubscriptionImportChannel::LocalFile => "profiles_local_path_placeholder",
                                SubscriptionImportChannel::Clipboard => "profiles_import_clipboard_action",
                            })
                        })
                        .px_3()
                        .py_2(),
                ),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(channel_button(
                    SubscriptionImportChannel::Url,
                    import_channel,
                    import_source,
                ))
                .child(channel_button(
                    SubscriptionImportChannel::LocalFile,
                    import_channel,
                    import_source,
                ))
                .child(channel_button(
                    SubscriptionImportChannel::Clipboard,
                    import_channel,
                    import_source,
                ))
                .child(
                    button()
                        .on_press(move || {
                            let Some(intent) = import_intent(
                                &import_name.get(),
                                &import_source.get(),
                                import_channel.get(),
                            ) else {
                                return;
                            };
                            dispatch_intent(intent);
                            import_name.set(String::new());
                            import_source.set(String::new());
                        })
                        .px_3()
                        .py_1()
                        .rounded(move || theme().radius)
                        .bg(move || theme().sidebar_accent)
                        .child(
                            text(move || {
                                store::tr(match import_channel.get() {
                                    SubscriptionImportChannel::Url => "profiles_import_btn",
                                    _ => "profiles_import_local_btn",
                                })
                            })
                            .text_color(move || theme().foreground),
                        ),
                ),
        )
}

/// One import-channel choice button.
fn channel_button(
    channel: SubscriptionImportChannel,
    import_channel: Signal<SubscriptionImportChannel>,
    import_source: Signal<String>,
) -> impl IntoElement {
    let label_key = match channel {
        SubscriptionImportChannel::Url => "profiles_import_url_action",
        SubscriptionImportChannel::LocalFile => "profiles_import_file_action",
        SubscriptionImportChannel::Clipboard => "profiles_import_clipboard_action",
    };
    button()
        .selected(move || import_channel.get() == channel)
        .on_press(move || {
            import_channel.set(channel);
            if channel == SubscriptionImportChannel::Clipboard {
                spawn(async move {
                    import_source.set(clipboard_text().await);
                });
            }
        })
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(text(move || store::tr(label_key)).text_color(move || theme().foreground))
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
/// bounds come from the row's own position in the catalog, and the
/// row being renamed (if any) carries its editing fact.
fn rows_for(locale: &str, snapshot: Option<&SurfaceSnapshot>, editing: Option<&str>) -> Vec<Row> {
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
            is_editing: editing == Some(profile.id.as_str()),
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
        let rows = rows_for("zh-CN", Some(&snapshot), None);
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
        assert!(rows_for("zh-CN", None, None).is_empty());
        assert_eq!(
            summary_line("zh-CN", None),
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
