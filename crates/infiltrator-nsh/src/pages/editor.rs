//! Native profile editor tabs. The application owns every observed revision,
//! the shared reducers own draft status and the native controls own no files.
use super::profiles::{action, filter};
use super::sync::review::ReviewPanel;
use super::sync::review::authority::HistorySource;
use crate::components::ui;
use crate::components::ui_widgets;
use crate::store;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::profile_editor_read::ProfileEditorSnapshot;
use infiltrator_contract::snapshot_history::{SNAPSHOT_DEFAULT_KEEP, SnapshotHistorySnapshot};
use infiltrator_contract::snapshot_restore::SnapshotRestoreTarget;
use infiltrator_contract::subscription_filter_form::FilterObservation;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::profile_edit_session::ProfileEditReadTarget;
use infiltrator_presentation::profile_editor_projection::transaction;
use infiltrator_shared::locales::Lang;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

#[path = "editor_buffer.rs"]
mod buffer;
#[path = "editor_inspection.rs"]
mod inspection;
#[path = "editor_script.rs"]
mod script;
#[path = "editor_snippets.rs"]
mod snippets;
use buffer::Buffer;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Document,
    Mixin,
    Filter,
    History,
    Script,
}

impl Tab {
    fn key(self) -> &'static str {
        match self {
            Self::Document => "editor_pane_yaml",
            Self::Mixin => "editor_pane_mixin",
            Self::Filter => "editor_pane_filter",
            Self::History => "editor_history",
            Self::Script => "script_sandbox_title",
        }
    }

    fn load(self, id: String) -> Option<CommandIntent> {
        let profile = Some(id);
        Some(match self {
            Self::Script => return None,
            Self::Document => CommandIntent::LoadProfileDocument { profile },
            Self::Mixin | Self::Filter => CommandIntent::LoadProfileOptions { profile },
            Self::History => CommandIntent::LoadSnapshotHistory {
                profile,
                keep: SNAPSHOT_DEFAULT_KEEP,
            },
        })
    }
}

fn load(tab: Tab, id: String) {
    spawn(async move {
        if let Some(intent) = tab.load(id) {
            let _ = store::dispatch(intent).await;
        }
    });
}

fn selected_id(editor: &ProfileEditorSnapshot) -> Option<String> {
    editor
        .document
        .as_ref()
        .map(|doc| {
            doc.workspace_identity
                .document
                .profile_id
                .as_str()
                .to_owned()
        })
        .or_else(|| editor.read.profile.clone())
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PickerRow {
    id: String,
    label: String,
    selected: bool,
}

fn picker_rows_for(snapshot: Option<&SurfaceSnapshot>) -> Vec<PickerRow> {
    let Some(snapshot) = snapshot else {
        return vec![];
    };
    let Some(page) = &snapshot.pages.profiles.data else {
        return vec![];
    };
    let selected = selected_id(&snapshot.profile_editor);
    page.profiles
        .iter()
        .map(|profile| PickerRow {
            id: profile.id.clone(),
            label: profile.name.clone(),
            selected: selected.as_ref() == Some(&profile.id),
        })
        .collect()
}

fn choice(
    selected: impl Fn() -> bool + Copy + 'static,
    disabled: impl Fn() -> bool + 'static,
    label: impl Fn() -> String + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .selected(selected)
        .disabled(disabled)
        .on_press(press)
        .px_3()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || {
            if selected() {
                theme().primary
            } else {
                theme().sidebar_accent
            }
        })
        .child(text(label).text_color(move || {
            if selected() {
                theme().primary_foreground
            } else {
                theme().foreground
            }
        }))
}

fn history_for(
    snapshot: Option<&SurfaceSnapshot>,
    selected: Option<&str>,
) -> Option<SnapshotHistorySnapshot> {
    snapshot?
        .profile_editor
        .verified_snapshot_history()
        .filter(|history| Some(history.profile.as_str()) == selected)
        .cloned()
}

/// One snapshot-history row: the restore target plus the two facts the row
/// publishes. The stamp and the content hash stay separate fields so each
/// keeps its own style and order instead of one glued label.
#[derive(Clone, Debug, PartialEq, Eq)]
struct HistoryRow {
    target: SnapshotRestoreTarget,
    stamp: String,
    hash: String,
}

fn history_rows(history: Option<SnapshotHistorySnapshot>) -> Vec<HistoryRow> {
    history
        .map(|history| {
            history
                .entries
                .into_iter()
                .map(|entry| HistoryRow {
                    target: SnapshotRestoreTarget {
                        profile: history.profile.clone(),
                        snapshot_id: entry.id.clone(),
                    },
                    stamp: entry.stamp_label(),
                    hash: entry.short_hash().to_owned(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn history_panel(editor: Memo<ProfileEditorSnapshot>, review: ReviewPanel) -> impl IntoElement {
    let history = computed(move || {
        let selected = editor.with(selected_id);
        store::read(|s| history_for(s, selected.as_deref()))
    });
    view()
        .test_id("editor-history-panel")
        .flex_col()
        .gap_2()
        .child(action(
            IconSemantic::Refresh,
            "editor_history_refresh",
            move || {
                if let Some(id) = editor.with(selected_id) {
                    load(Tab::History, id);
                }
            },
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    text(move || match history.get() {
                        Some(history) if history.entries.is_empty() => {
                            store::tr("editor_history_empty")
                        }
                        Some(history) => history.profile,
                        None => store::tr("shell_readout_unknown"),
                    })
                    .text_size(ui::role_size(TextRole::Caption))
                    .text_color(move || theme().muted_foreground),
                )
                .child(
                    when(
                        move || {
                            history
                                .get()
                                .is_some_and(|history| !history.entries.is_empty())
                        },
                        move || {
                            view()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(ui_widgets::numeric_action_label(
                                    IconSemantic::FileText,
                                    TextRole::NumericSmall,
                                    || theme().muted_foreground,
                                    move || {
                                        history
                                            .get()
                                            .map(|history| history.entries.len().to_string())
                                            .unwrap_or_default()
                                    },
                                ))
                                .child(ui_widgets::action_label(
                                    IconSemantic::Pin,
                                    TextRole::Micro,
                                    || theme().muted_foreground,
                                    move || {
                                        history
                                            .get()
                                            .map(|history| {
                                                format!(
                                                    "{} {}",
                                                    store::tr("editor_prune_keep"),
                                                    history.keep_limit
                                                )
                                            })
                                            .unwrap_or_default()
                                    },
                                ))
                        },
                    )
                    .otherwise(view),
                ),
        )
        .child(each(
            move || history_rows(history.get()),
            |row: &HistoryRow| (row.target.profile.clone(), row.target.snapshot_id.clone()),
            move |row, _| {
                let target = row.get_untracked().target;
                view()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(
                                text(move || row.with(|row| row.stamp.clone()))
                                    .text_size(ui::role_size(TextRole::Micro))
                                    .text_color(move || theme().muted_foreground),
                            )
                            .child(ui_widgets::action_label(
                                IconSemantic::Code2,
                                TextRole::MonoMicro,
                                || theme().muted_foreground,
                                move || row.with(|row| row.hash.clone()),
                            )),
                    )
                    .child(review.actions(target))
            },
        ))
}

pub(crate) fn editor() -> NavPage {
    let tab = signal(Tab::Document);
    let editor =
        computed(move || store::read(|s| s.map(|s| s.profile_editor.clone()).unwrap_or_default()));
    let picker = computed(move || store::read(picker_rows_for));
    let document = Buffer::new(editor, ProfileEditReadTarget::Document);
    let mixin = Buffer::new(editor, ProfileEditReadTarget::Options);
    let filter = filter::model(computed(move || {
        editor.with(|s| {
            if !buffer::current(s, ProfileEditReadTarget::Options) {
                return None;
            }
            let options = s.options.as_ref()?;
            Some((
                options
                    .workspace_identity
                    .document
                    .profile_id
                    .as_str()
                    .to_owned(),
                Ok(FilterObservation {
                    workspace_identity: options.workspace_identity.clone(),
                    filter: options.filter.clone(),
                }),
            ))
        })
    }));
    let busy = move || {
        document.busy() || mixin.busy() || filter.with(|f| f.dirty() || f.pending().is_some())
    };
    let review = ReviewPanel::new(HistorySource::Editor);
    let script = script::model();
    let mut tabs = ui_widgets::segmented_track();
    for pane in [
        Tab::Document,
        Tab::Mixin,
        Tab::Filter,
        Tab::History,
        Tab::Script,
    ] {
        let tab_id = match pane {
            Tab::Document => "editor-tab-document",
            Tab::Mixin => "editor-tab-mixin",
            Tab::Filter => "editor-tab-filter",
            Tab::History => "editor-tab-history",
            Tab::Script => "editor-tab-script",
        };
        tabs = tabs.child(
            ui_widgets::segmented_item(
                move || store::tr(pane.key()),
                move || tab.get() == pane,
                move || pane != Tab::Script && editor.with(selected_id).is_none(),
                move || {
                    tab.set(pane);
                    if let Some(id) = editor.with(selected_id) {
                        let needs_read = editor.with(|s| match pane {
                            Tab::Document => !buffer::current(s, ProfileEditReadTarget::Document),
                            Tab::Mixin | Tab::Filter => {
                                !buffer::current(s, ProfileEditReadTarget::Options)
                            }
                            Tab::History => true,
                            Tab::Script => false,
                        });
                        if needs_read {
                            load(pane, id);
                        }
                    }
                },
            )
            .test_id(tab_id),
        );
    }
    nav_page().title(store::tr("tools_editor_title")).child(
        scroll().flex_1().child(
            view()
                .flex_col()
                .gap_3()
                .p_4()
                .child(
                    ui::surface_card()
                        .gap_2()
                        .p_3()
                        .child(view().flex_row().flex_wrap().gap_2().child(each(
                            move || picker.get(),
                            |row: &PickerRow| row.id.clone(),
                            move |row, _| {
                                choice(
                                    move || row.get().selected,
                                    move || busy() && !row.get().selected,
                                    move || row.get().label,
                                    move || {
                                        let row = row.get();
                                        if !busy() || row.selected {
                                            tab.set(Tab::Document);
                                            load(Tab::Document, row.id);
                                        }
                                    },
                                )
                            },
                        )))
                        .child(tabs),
                )
                .child(
                    text(move || {
                        let locale = store::locale();
                        store::read(|s| {
                            s.and_then(|s| {
                                s.pages.profiles.data.as_ref()?.apply_transaction.as_ref()
                            })
                            .map(|record| transaction(record, &Lang(&locale)))
                            .unwrap_or_default()
                        })
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(review.panel())
                .child(dynamic(move || match tab.get() {
                    Tab::Script => script::panel(script).into_element(),
                    Tab::Document => document.panel().into_element(),
                    Tab::Mixin => view()
                        .flex_col()
                        .gap_2()
                        .child(action(
                            IconSemantic::Refresh,
                            "profiles_mixin_reload_action",
                            move || {
                                if let Some(id) = editor.with(selected_id) {
                                    load(Tab::Mixin, id);
                                }
                            },
                        ))
                        .child(mixin.panel())
                        .into_element(),
                    Tab::Filter => view()
                        .flex_col()
                        .gap_2()
                        .child(action(
                            IconSemantic::Refresh,
                            "profiles_mixin_reload_action",
                            move || {
                                if let Some(id) = editor.with(selected_id) {
                                    load(Tab::Mixin, id);
                                }
                            },
                        ))
                        .child(filter::controls(filter))
                        .into_element(),
                    Tab::History => history_panel(editor, review).into_element(),
                })),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::profile_document::ProfileDocumentSnapshot;
    use infiltrator_contract::profile_editor_read::ProfileReadStatus;
    use infiltrator_contract::profile_options::ProfileOptionsSnapshot;
    use infiltrator_contract::subscription_import::SubscriptionFilterDraft;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use infiltrator_contract::surface_snapshot::{ProfileSnapshot, ProfilesPageSnapshot};
    use infiltrator_presentation::profile_edit_session::ProfileEditSession;
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::identity::EngineId;
    use lurker_core_contract::page::PageData;
    use lurker_core_contract::page::PageStatus;
    use lurker_core_contract::profile_document_identity::{
        ProfileDocumentIdentity, ProfileDocumentRevision, ProfileDocumentSourceIdentity,
        ProfileDocumentSourceKind, ProfileFormatId, ProfileId, ProfileSchemaVersion,
        ProfileSidecarRevision, ProfileSourceId, ProfileWorkspaceIdentity,
    };
    use lurker_core_contract::profile_protection::ProfileWriteAuthorization;
    use lurker_core_contract::profile_protection::ProfileWriteProtection;

    fn profile(name: &str) -> ProfileSnapshot {
        ProfileSnapshot {
            id: format!("id-{name}"),
            name: name.to_owned(),
            url: String::new(),
            updated_at: String::new(),
            upload_bytes: None,
            download_bytes: None,
            total_bytes: None,
            is_active: false,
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
                profiles: vec![profile("Alpha"), profile("Beta")],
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
        let document_identity = ProfileDocumentIdentity::new(
            ProfileId::new("id-Alpha").unwrap(),
            EngineId::new("mihomo").unwrap(),
            ProfileDocumentSourceIdentity::new(
                ProfileDocumentSourceKind::Local,
                ProfileSourceId::new("src-1").unwrap(),
            ),
            ProfileDocumentRevision::new("rev-1").unwrap(),
            ProfileFormatId::new("mihomo-yaml").unwrap(),
            ProfileSchemaVersion::new(1).unwrap(),
        );
        let workspace =
            ProfileWorkspaceIdentity::new(document_identity, ProfileSidecarRevision::Absent);
        snapshot.profile_editor.document = Some(ProfileDocumentSnapshot::new(
            workspace,
            "mixed-port: 7890\n",
            ProfileWriteProtection::Editable,
        ));
        let source = snapshot
            .profile_editor
            .document
            .as_ref()
            .unwrap()
            .workspace_identity
            .clone();
        snapshot.profile_editor.options = Some(ProfileOptionsSnapshot::new(
            source.clone(),
            "{}\n",
            Default::default(),
        ));
        snapshot.profile_editor.read.options = ProfileReadStatus::Ready;
        snapshot.profile_editor.read.observed_workspace_identity = Some(source.clone());
        snapshot.profile_editor.read.verified_workspace_identity = Some(source);
        snapshot.profile_editor.read.profile = Some("id-Alpha".to_owned());
        snapshot.profile_editor.read.document = ProfileReadStatus::Ready;
        snapshot
    }

    #[test]
    fn picker_and_tabs_keep_labels_separate_from_owner_ids() {
        let snapshot = fixture_snapshot();
        let picker = picker_rows_for(Some(&snapshot));
        assert_eq!(picker.len(), 2);
        assert!(picker[0].selected);
        assert_eq!(picker[0].label, "Alpha");
        assert!(!picker[1].selected);
        assert_eq!(
            Tab::Document.load(picker[1].id.clone()).unwrap(),
            CommandIntent::LoadProfileDocument {
                profile: Some("id-Beta".into())
            }
        );
        for tab in [Tab::Mixin, Tab::Filter] {
            assert_eq!(
                tab.load(picker[0].id.clone()).unwrap(),
                CommandIntent::LoadProfileOptions {
                    profile: Some("id-Alpha".into())
                }
            );
        }
        assert!(picker_rows_for(None).is_empty());
    }

    #[test]
    fn save_intent_is_fenced_to_the_verified_published_identity() {
        let mut editor = fixture_snapshot().profile_editor;
        let identity = editor.document.as_ref().unwrap().workspace_identity.clone();
        let content = editor.document.as_ref().unwrap().content.clone();
        for (protection, unlocked, expected) in [
            (
                ProfileWriteProtection::Editable,
                None,
                Some(ProfileWriteAuthorization::RequireUnlock),
            ),
            (ProfileWriteProtection::RemoteSubscription, None, None),
            (
                ProfileWriteProtection::RemoteSubscription,
                Some(&identity),
                Some(ProfileWriteAuthorization::ExplicitUnlock),
            ),
        ] {
            editor.document.as_mut().unwrap().write_protection = protection;
            let mut session = ProfileEditSession::default();
            session.observe(&identity, &content, "");
            session.observe_read_status(&editor.read, ProfileEditReadTarget::Document);
            assert!(
                buffer::begin(
                    &editor,
                    ProfileEditReadTarget::Document,
                    &mut session,
                    content.clone(),
                    unlocked
                )
                .is_none()
            );
            let draft = "mixed-port: 7891\n".to_owned();
            let result = buffer::begin(
                &editor,
                ProfileEditReadTarget::Document,
                &mut session,
                draft.clone(),
                unlocked,
            );
            assert_eq!(
                result.map(|p| p.intent),
                expected.map(|authorization| CommandIntent::SaveProfileDocument {
                    workspace_identity: identity.clone(),
                    content: draft.clone(),
                    authorization
                })
            );
            assert!(
                buffer::begin(
                    &editor,
                    ProfileEditReadTarget::Document,
                    &mut session,
                    draft,
                    unlocked
                )
                .is_none()
            );
        }
    }

    #[test]
    fn mixin_writes_only_the_verified_sidecar_and_never_the_document() {
        let mut editor = fixture_snapshot().profile_editor;
        let identity = editor.options.as_ref().unwrap().workspace_identity.clone();
        let mut session = ProfileEditSession::default();
        session.observe(&identity, "{}\n", "");
        session.observe_read_status(&editor.read, ProfileEditReadTarget::Options);
        let draft = "mode: rule\n".to_owned();
        editor.read.verified_workspace_identity = None;
        assert!(
            buffer::begin(
                &editor,
                ProfileEditReadTarget::Options,
                &mut session,
                draft.clone(),
                None
            )
            .is_none()
        );
        editor.read.verified_workspace_identity = Some(identity.clone());
        editor.read.options = ProfileReadStatus::Loading;
        assert!(
            buffer::begin(
                &editor,
                ProfileEditReadTarget::Options,
                &mut session,
                draft.clone(),
                None
            )
            .is_none()
        );
        editor.read.options = ProfileReadStatus::Ready;
        let pending = buffer::begin(
            &editor,
            ProfileEditReadTarget::Options,
            &mut session,
            draft.clone(),
            None,
        )
        .unwrap();
        assert_eq!(
            pending.intent,
            CommandIntent::SaveMixinOverlay {
                workspace_identity: identity,
                mixin_yaml: draft
            }
        );
    }

    #[test]
    fn history_is_never_reused_for_another_profile() {
        let mut snapshot = fixture_snapshot();
        let selected = selected_id(&snapshot.profile_editor).unwrap();
        assert_eq!(
            Tab::History.load(selected.clone()).unwrap(),
            CommandIntent::LoadSnapshotHistory {
                profile: Some(selected.clone()),
                keep: SNAPSHOT_DEFAULT_KEEP
            }
        );
        snapshot
            .pages
            .profiles
            .data
            .as_mut()
            .unwrap()
            .snapshot_history = Some(SnapshotHistorySnapshot::empty(&selected));
        assert!(history_for(Some(&snapshot), Some(&selected)).is_none());
        snapshot.profile_editor.snapshot_history = Some(SnapshotHistorySnapshot::empty(&selected));
        assert!(history_for(Some(&snapshot), Some("id-Beta")).is_none());
        assert!(history_for(Some(&snapshot), None).is_none());
        assert!(history_for(Some(&snapshot), Some(&selected)).is_some());
        snapshot.profile_editor.read.verified_workspace_identity = None;
        assert!(history_for(Some(&snapshot), Some(&selected)).is_none());
    }
}
