//! The Editor page (surface-local): pick a profile, load its stored
//! document through the typed `LoadProfileDocument` intent, edit it
//! in the NSH code editor, and save through the guarded
//! `SaveProfileDocument` path fenced to the workspace identity the
//! owner published. The draft is seeded from the readback exactly
//! once per loaded identity; a protected (remote subscription)
//! document stays read-only until the explicit-unlock toggle
//! grants the typed write authorization for this loaded identity.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::profile_document::ProfileDocumentSnapshot;
use infiltrator_contract::profile_editor_read::ProfileReadStatus;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::profile_editor_projection::protection_action;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::profile_document_identity::ProfileWorkspaceIdentity;
use lurker_core_contract::profile_protection::{ProfileWriteAuthorization, ProfileWriteProtection};
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::store;

pub(crate) fn editor() -> NavPage {
    let heading = store::tr("nav_editor");
    let picker_rows = computed(move || {
        let snapshot = store::snapshot();
        picker_rows_for(snapshot.as_ref())
    });
    let document_rows = computed(move || {
        let snapshot = store::snapshot();
        document_rows_for(snapshot.as_ref())
    });
    let draft = signal(String::new());
    let loaded_identity = signal(None::<ProfileWorkspaceIdentity>);
    let authorization = signal(ProfileWriteAuthorization::RequireUnlock);
    // Seed the draft exactly once per loaded workspace identity: a
    // snapshot refresh of the same document never clobbers edits,
    // and loading a different document reseeds from its readback.
    // The unlock grant resets with the identity: unlocking one
    // protected document never carries over to the next.
    effect(move || {
        let Some(snapshot) = store::snapshot() else {
            return;
        };
        let Some(document) = snapshot.profile_editor.document.as_ref() else {
            return;
        };
        if loaded_identity.get().as_ref() != Some(&document.workspace_identity) {
            loaded_identity.set(Some(document.workspace_identity.clone()));
            draft.set(document.content.clone());
            authorization.set(ProfileWriteAuthorization::RequireUnlock);
        }
    });
    let can_save = computed(move || {
        let snapshot = store::snapshot();
        let draft_text = draft.get();
        snapshot.is_some_and(|snapshot| {
            snapshot
                .profile_editor
                .document
                .as_ref()
                .is_some_and(|document| {
                    can_save_document(
                        document.write_protection,
                        authorization.get(),
                        draft_text != document.content,
                    )
                })
        })
    });
    let show_unlock = computed(move || {
        store::snapshot().is_some_and(|snapshot| {
            snapshot
                .profile_editor
                .document
                .as_ref()
                .is_some_and(|document| document.write_protection.is_protected())
        })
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
                    text(move || store::tr("nav_editor"))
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
                        status_line(&store::locale(), snapshot.as_ref())
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(each(
                    move || picker_rows.get(),
                    |row: &PickerRow| row.key(),
                    |row, _depth| {
                        let PickerRow {
                            profile_name,
                            label,
                            selected,
                        } = row.get_untracked();
                        button()
                            .selected(selected)
                            .on_press(move || {
                                let intent = load_intent(&profile_name);
                                spawn(async move {
                                    if let Err(error) = store::dispatch(intent).await {
                                        log::warn!("nsh editor: dispatch failed: {error}");
                                    }
                                });
                            })
                            .px_3()
                            .py_2()
                            .rounded(move || theme().radius)
                            .bg(move || theme().sidebar_accent)
                            .child(text(label).text_color(move || theme().foreground))
                    },
                ))
                .child(each(
                    move || document_rows.get(),
                    |row: &Row| row.key(),
                    |row, _depth| {
                        let Row { label, detail } = row.get_untracked();
                        view()
                            .flex_col()
                            .gap_1()
                            .px_3()
                            .py_1()
                            .child(text(label).text_color(move || theme().foreground))
                            .child(text(detail).text_color(move || theme().muted_foreground))
                    },
                ))
                .child(
                    when(
                        move || show_unlock.get(),
                        move || protection_button(authorization),
                    )
                    .otherwise(view),
                )
                .child(
                    view().w(px(720.0)).h(px(420.0)).child(
                        nsh_base::editor()
                            .value(move || SharedString::from(draft.get()))
                            .on_change(move |edited: &SharedString| {
                                draft.set(edited.to_string());
                            })
                            .language("yaml")
                            .size_full(),
                    ),
                )
                .child(
                    when(
                        move || can_save.get(),
                        move || {
                            let mut action = button()
                                .px_3()
                                .py_1()
                                .rounded(move || theme().radius)
                                .bg(move || theme().primary)
                                .child(
                                    text(store::tr("btn_save"))
                                        .text_color(move || theme().primary_foreground),
                                );
                            action = action.on_press(move || {
                                let snapshot = store::snapshot();
                                let draft_text = draft.get();
                                let Some(intent) = snapshot
                                    .as_ref()
                                    .and_then(|s| s.profile_editor.document.as_ref())
                                    .and_then(|document| {
                                        save_intent(document, &draft_text, authorization.get())
                                    })
                                else {
                                    return;
                                };
                                spawn(async move {
                                    if let Err(error) = store::dispatch(intent).await {
                                        log::warn!("nsh editor: dispatch failed: {error}");
                                    }
                                });
                            });
                            action
                        },
                    )
                    .otherwise(view),
                ),
        )
}

/// One profile choice in the picker.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PickerRow {
    profile_name: String,
    label: String,
    selected: bool,
}

impl PickerRow {
    fn key(&self) -> String {
        format!("picker:{}", self.profile_name)
    }
}

/// One readback fact about the loaded document.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    label: String,
    detail: String,
}

impl Row {
    fn key(&self) -> String {
        format!("doc:{}:{}", self.label, self.detail)
    }
}

/// The typed intent that loads one profile's stored document.
fn load_intent(profile_name: &str) -> CommandIntent {
    CommandIntent::LoadProfileDocument {
        profile: Some(profile_name.to_owned()),
    }
}

/// Read status line: the owner's load state for the document, with
/// the failure reason verbatim on the failed arm.
fn status_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("editor_save_unobserved").into_owned();
    };
    match &snapshot.profile_editor.read.document {
        ProfileReadStatus::Ready => lang.text("editor_save_committed").into_owned(),
        ProfileReadStatus::Failed(failure) => {
            format!(
                "{}: {}",
                lang.text("shell_readout_unknown"),
                failure.message
            )
        }
        ProfileReadStatus::Loading => lang.text("shell_readout_unknown").into_owned(),
        ProfileReadStatus::Unobserved => lang.text("editor_save_unobserved").into_owned(),
    }
}

fn picker_rows_for(snapshot: Option<&SurfaceSnapshot>) -> Vec<PickerRow> {
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let Some(data) = snapshot.pages.profiles.data.as_ref() else {
        return Vec::new();
    };
    let loaded = snapshot.profile_editor.read.profile.as_deref();
    data.profiles
        .iter()
        .map(|profile| PickerRow {
            profile_name: profile.name.clone(),
            label: profile.name.clone(),
            selected: loaded == Some(profile.name.as_str()),
        })
        .collect()
}

/// The loaded document's facts: profile, line count, write
/// protection and the content verbatim. Nothing renders without a
/// loaded document.
fn document_rows_for(snapshot: Option<&SurfaceSnapshot>) -> Vec<Row> {
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let Some(document) = snapshot.profile_editor.document.as_ref() else {
        return Vec::new();
    };
    let profile_label = snapshot
        .profile_editor
        .read
        .profile
        .clone()
        .unwrap_or_else(|| "—".to_owned());
    vec![Row {
        label: profile_label,
        detail: format!("{} {:?}", document.line_count, document.write_protection),
    }]
}

/// The explicit-unlock toggle button for a protected document: its
/// label comes from the shared projection (unlock / restore per
/// the current grant), and the press toggles the typed write
/// authorization — only while the loaded document is protected.
fn protection_button(authorization: Signal<ProfileWriteAuthorization>) -> impl IntoElement {
    button()
        .on_press(move || {
            let protected = store::snapshot().is_some_and(|snapshot| {
                snapshot
                    .profile_editor
                    .document
                    .as_ref()
                    .is_some_and(|document| document.write_protection.is_protected())
            });
            if protected {
                authorization.update(|current| *current = current.toggled());
            }
        })
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .child(
            text(move || {
                let protection = store::snapshot()
                    .and_then(|snapshot| snapshot.profile_editor.document)
                    .map(|document| document.write_protection)
                    .unwrap_or(ProfileWriteProtection::Editable);
                protection_action(
                    protection,
                    authorization.get().allows_protected_write(),
                    &Lang(&store::locale()),
                )
            })
            .text_color(move || theme().foreground),
        )
}

/// Whether the current draft may be saved: something changed, and
/// either the document is not protected or the explicit-unlock
/// grant is currently held.
fn can_save_document(
    protection: ProfileWriteProtection,
    authorization: ProfileWriteAuthorization,
    changed: bool,
) -> bool {
    changed && (!protection.is_protected() || authorization.allows_protected_write())
}

/// The guarded save intent for the current draft, fenced to the
/// exact workspace identity the owner published. A protected
/// document yields an intent only under the explicit-unlock
/// grant; an editable one always carries the held authorization.
fn save_intent(
    document: &ProfileDocumentSnapshot,
    draft: &str,
    authorization: ProfileWriteAuthorization,
) -> Option<CommandIntent> {
    if document.write_protection.is_protected() && !authorization.allows_protected_write() {
        return None;
    }
    Some(CommandIntent::SaveProfileDocument {
        workspace_identity: document.workspace_identity.clone(),
        content: draft.to_owned(),
        authorization,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::profile_document::ProfileDocumentSnapshot;
    use infiltrator_contract::subscription_import::SubscriptionFilterDraft;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use infiltrator_contract::surface_snapshot::{ProfileSnapshot, ProfilesPageSnapshot};
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::identity::EngineId;
    use lurker_core_contract::page::PageData;
    use lurker_core_contract::page::PageStatus;
    use lurker_core_contract::profile_document_identity::{
        ProfileDocumentIdentity, ProfileDocumentRevision, ProfileDocumentSourceIdentity,
        ProfileDocumentSourceKind, ProfileFormatId, ProfileId, ProfileSchemaVersion,
        ProfileSidecarRevision, ProfileSourceId, ProfileWorkspaceIdentity,
    };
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
        snapshot.profile_editor.read.profile = Some("Alpha".to_owned());
        snapshot.profile_editor.read.document = ProfileReadStatus::Ready;
        snapshot
    }

    #[test]
    fn picker_and_document_rows_carry_owner_facts() {
        let snapshot = fixture_snapshot();
        let picker = picker_rows_for(Some(&snapshot));
        assert_eq!(picker.len(), 2);
        assert!(picker[0].selected);
        assert!(!picker[1].selected);
        let rows = document_rows_for(Some(&snapshot));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label, "Alpha");
        assert!(rows[0].detail.contains('1'), "{}", rows[0].detail);
        assert_eq!(
            load_intent("Beta"),
            CommandIntent::LoadProfileDocument {
                profile: Some("Beta".to_owned())
            }
        );
    }

    #[test]
    fn save_intent_is_fenced_to_the_published_identity() {
        let snapshot = fixture_snapshot();
        let document = snapshot.profile_editor.document.as_ref().unwrap();
        assert_eq!(
            save_intent(
                document,
                "mixed-port: 7891\n",
                ProfileWriteAuthorization::RequireUnlock,
            ),
            Some(CommandIntent::SaveProfileDocument {
                workspace_identity: document.workspace_identity.clone(),
                content: "mixed-port: 7891\n".to_owned(),
                authorization: ProfileWriteAuthorization::RequireUnlock,
            })
        );
        let mut protected = document.clone();
        protected.write_protection = ProfileWriteProtection::RemoteSubscription;
        assert_eq!(
            save_intent(&protected, "x", ProfileWriteAuthorization::RequireUnlock),
            None,
            "a protected document refuses the default authorization"
        );
        assert_eq!(
            save_intent(&protected, "x", ProfileWriteAuthorization::ExplicitUnlock),
            Some(CommandIntent::SaveProfileDocument {
                workspace_identity: document.workspace_identity.clone(),
                content: "x".to_owned(),
                authorization: ProfileWriteAuthorization::ExplicitUnlock,
            }),
            "the explicit unlock grants exactly this protected write"
        );
        // The save gate mirrors the same rule over the changed fact.
        assert!(can_save_document(
            ProfileWriteProtection::Editable,
            ProfileWriteAuthorization::RequireUnlock,
            true,
        ));
        assert!(!can_save_document(
            ProfileWriteProtection::Editable,
            ProfileWriteAuthorization::RequireUnlock,
            false,
        ));
        assert!(!can_save_document(
            ProfileWriteProtection::RemoteSubscription,
            ProfileWriteAuthorization::RequireUnlock,
            true,
        ));
        assert!(can_save_document(
            ProfileWriteProtection::RemoteSubscription,
            ProfileWriteAuthorization::ExplicitUnlock,
            true,
        ));
    }

    #[test]
    fn without_a_snapshot_the_page_is_honestly_empty() {
        assert!(picker_rows_for(None).is_empty());
        assert!(document_rows_for(None).is_empty());
        assert_eq!(
            status_line("zh-CN", None),
            Lang("zh-CN").text("editor_save_unobserved")
        );
    }
}
