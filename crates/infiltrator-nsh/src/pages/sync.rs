//! The Sync page: the WebDAV sync observation from the host's sync
//! snapshot — status, server, account, last sync, auto-sync mode,
//! any pending conflict headline and the remote snapshot history.
//! Status and server lines come from the shared sync projection.
//! Creating a backup snapshot and resolving a pending conflict
//! (keep local / take remote) are header and conflict-row actions
//! dispatched as typed intents. Editing credentials is not wired
//! yet.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::snapshot_history::SNAPSHOT_DEFAULT_KEEP;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::sync_projection;
use infiltrator_shared::byte_units::format_bytes;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::store;
use infiltrator_contract::snapshot_restore::SnapshotRestoreTarget;
#[path = "sync_review.rs"]
pub(super) mod review;

pub(crate) fn sync() -> NavPage {
    let review = review::ReviewPanel::new();
    let heading = store::tr("nav_sync");
    let rows = computed(move || {
        let locale = store::locale();
        store::read(|s| rows_for(&locale, s))
    });
    let has_data = computed(move || {
        store::read(|s| s.is_some_and(|snapshot| snapshot.pages.sync.data.is_some()))
    });
    let has_conflict = computed(move || {
        store::read(|s| {
            s.and_then(|snapshot| snapshot.pages.sync.data.as_ref())
                .is_some_and(|data| data.conflict.is_some())
        })
    });
    nav_page()
        .title(heading.clone())
        .header(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_3()
                .p_3()
                .border_b_1()
                .border_b_color(move || theme().border)
                .child(
                    text(move || store::tr("nav_sync"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                )
                .child(
                    when(
                        move || has_data.get(),
                        move || {
                            view()
                                .flex_row()
                                .flex_wrap()
                                .gap_2()
                                .child(header_button("sync_now", sync_now_intent()))
                                .child(header_button(
                                    "common_create_backup",
                                    backup_snapshot_intent(),
                                ))
                        },
                    )
                    .otherwise(view),
                ),
        )
        .child(
            scroll().flex_1().child(
                view()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .child(
                        text(move || {
                            let locale = store::locale();
                            store::read(|s| summary_line(&locale, s))
                        })
                        .text_color(move || theme().foreground),
                    )
                    .child(review.panel())
                    .child(each(
                        move || rows.get(),
                        |row: &Row| row.key(),
                        move |row, _depth| match row.get_untracked() {
                            Row::Snapshot { target, detail } => view()
                                .flex_col()
                                .gap_1()
                                .px_3()
                                .py_1()
                                .child(
                                    text(target.profile.clone())
                                        .text_color(move || theme().foreground),
                                )
                                .child(text(detail).text_color(move || theme().muted_foreground))
                                .child(review.actions(target)),
                            Row::Section { title } => view().child(
                                text(title)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(move || theme().foreground),
                            ),
                            Row::Entry { label, detail } => view()
                                .flex_col()
                                .gap_1()
                                .px_3()
                                .py_1()
                                .child(text(label).text_color(move || theme().foreground))
                                .child(text(detail).text_color(move || theme().muted_foreground)),
                        },
                    ))
                    .child(
                        when(
                            move || has_conflict.get(),
                            move || {
                                view()
                                    .flex_row()
                                    .flex_wrap()
                                    .gap_2()
                                    .child(header_button(
                                        "sync_conflict_keep_local",
                                        keep_local_intent(),
                                    ))
                                    .child(header_button(
                                        "sync_conflict_take_remote",
                                        take_remote_intent(),
                                    ))
                            },
                        )
                        .otherwise(view),
                    )
                    .child(
                        when(
                            move || has_data.get(),
                            move || {
                                view()
                                    .flex_row()
                                    .flex_wrap()
                                    .gap_2()
                                    .child(header_button(
                                        "editor_history_refresh",
                                        load_history_intent(),
                                    ))
                                    .child(header_button("editor_prune_now", prune_intent()))
                            },
                        )
                        .otherwise(view),
                    ),
            ),
        )
}

/// One rendered line: a section header or one observed sync fact.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Snapshot {
        target: SnapshotRestoreTarget,
        detail: String,
    },
    Section {
        title: String,
    },
    Entry {
        label: String,
        detail: String,
    },
}

impl Row {
    fn key(&self) -> String {
        match self {
            Self::Snapshot { target, detail } => format!("snapshot:{target:?}:{detail}"),
            Self::Section { title } => format!("section:{title}"),
            Self::Entry { label, detail } => format!("entry:{label}:{detail}"),
        }
    }
}

/// The typed manual-sync intent.
fn sync_now_intent() -> CommandIntent {
    CommandIntent::SyncNow
}

/// The typed backup-snapshot intent for the active profile.
fn backup_snapshot_intent() -> CommandIntent {
    CommandIntent::CreateBackupSnapshot { profile: None }
}

/// The typed conflict-resolution intent keeping the local side.
fn keep_local_intent() -> CommandIntent {
    CommandIntent::ResolveConflictKeepLocal
}

/// The typed conflict-resolution intent taking the remote side.
fn take_remote_intent() -> CommandIntent {
    CommandIntent::ResolveConflictTakeRemote
}

/// The typed intent that refreshes the active profile's snapshot
/// history at the shared default retention.
fn load_history_intent() -> CommandIntent {
    CommandIntent::LoadSnapshotHistory {
        profile: None,
        keep: SNAPSHOT_DEFAULT_KEEP,
    }
}

/// The typed intent that runs the shared dedupe+LRU prune now at
/// the default retention.
fn prune_intent() -> CommandIntent {
    CommandIntent::PruneSnapshots {
        profile: None,
        keep: None,
    }
}

fn dispatch_intent(intent: CommandIntent) {
    spawn(async move {
        let _ = store::dispatch(intent).await;
    });
}

/// One header/conflict-row action button over a typed intent.
fn header_button(label_key: &'static str, intent: CommandIntent) -> impl IntoElement {
    button()
        .on_press(move || dispatch_intent(intent.clone()))
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .child(text(move || store::tr(label_key)).text_color(move || theme().foreground))
}

/// Status summary plus last-sync time through the shared projection.
fn summary_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let page = &snapshot.pages.sync;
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
    format!(
        "{} · {}",
        sync_projection::summary(data.status, &lang),
        sync_projection::last_sync(data.last_sync.as_deref(), &lang)
    )
}

/// Server/account/auto facts, the conflict headline when present,
/// then the remote snapshot history in owner order.
fn rows_for(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let Some(data) = snapshot.pages.sync.data.as_ref() else {
        return Vec::new();
    };
    let mut rows = vec![
        Row::Entry {
            label: lang.text("sync_url").into_owned(),
            detail: sync_projection::server(&data.server_url, &lang),
        },
        Row::Entry {
            label: lang.text("sync_user").into_owned(),
            detail: sync_projection::username(&data.username, &lang),
        },
        Row::Entry {
            label: lang.text("sync_auto_enabled").into_owned(),
            detail: if data.auto_sync {
                lang.text("enabled").into_owned()
            } else {
                lang.text("sync_manual_only").into_owned()
            },
        },
    ];
    if let Some(conflict) = &data.conflict {
        rows.push(Row::Section {
            title: lang.text("sync_conflict_title").into_owned(),
        });
        rows.push(Row::Entry {
            label: sync_projection::conflict(
                &conflict.remote_device,
                &conflict.conflict_time,
                conflict.conflicting_keys.len(),
                &lang,
            ),
            detail: String::new(),
        });
    }
    rows.push(Row::Entry {
        label: sync_projection::history_notice(&data.history_status, &lang),
        detail: String::new(),
    });
    if !data.snapshots.is_empty() {
        rows.push(Row::Section {
            title: lang.text("editor_history").into_owned(),
        });
        for item in &data.snapshots {
            let size = match item.size_bytes {
                Some(bytes) => format_bytes(bytes),
                None => "—".to_owned(),
            };
            rows.push(Row::Snapshot {
                target: SnapshotRestoreTarget {
                    profile: item.profile.clone(),
                    snapshot_id: item.id.clone(),
                },
                detail: format!("{} · {} · {size}", item.timestamp, item.device),
            });
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use infiltrator_contract::sync::SyncStatus;
    use infiltrator_contract::sync_snapshot::{SnapshotItemSnapshot, SyncPageSnapshot};
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::page::PageData;

    fn fixture_snapshot() -> SurfaceSnapshot {
        let mut snapshot = SurfaceSnapshot::unavailable(
            SurfaceKind::NshDesktop,
            HostKind::Desktop,
            Failure::unsupported("test host"),
        );
        snapshot.pages.sync = PageData {
            status: PageStatus::Ready,
            data: Some(SyncPageSnapshot {
                status: SyncStatus::Connected,
                server_url: "https://dav.example.test".to_owned(),
                username: "alice".to_owned(),
                last_sync: Some("2026-12-11 09:00".to_owned()),
                auto_sync: true,
                conflict: None,
                snapshots: vec![SnapshotItemSnapshot {
                    profile: "Alpha".to_owned(),
                    id: "snap-1".to_owned(),
                    timestamp: "2026-12-11 09:00".to_owned(),
                    device: "desktop".to_owned(),
                    size_bytes: Some(4096),
                }],
                history_status: PageStatus::Ready,
            }),
        };
        snapshot
    }

    #[test]
    fn rows_carry_server_account_and_snapshot_history() {
        let snapshot = fixture_snapshot();
        let rows = rows_for("zh-CN", Some(&snapshot));
        assert_eq!(rows.len(), 6);
        match &rows[0] {
            Row::Entry { detail, .. } => {
                assert!(detail.contains("dav.example.test"), "{detail}");
            }
            other => panic!("first row must be the server: {other:?}"),
        }
        match &rows[2] {
            Row::Entry { detail, .. } => assert_eq!(detail, "已开启"),
            other => panic!("third row must be the auto-sync mode: {other:?}"),
        }
        match &rows[3] {
            Row::Entry { label, .. } => {
                assert_eq!(
                    *label,
                    Lang("zh-CN").text("sync_observation_history_hint"),
                    "the history notice renders the readback status"
                );
            }
            other => panic!("fourth row must be the history notice: {other:?}"),
        }
        match &rows[5] {
            Row::Snapshot { target, detail } => {
                assert_eq!(target.profile, "Alpha");
                assert_eq!(target.snapshot_id, "snap-1");
                assert!(detail.contains("desktop"), "{detail}");
                assert!(detail.contains("KB"), "{detail}");
            }
            other => panic!("last row must be the snapshot history: {other:?}"),
        }
        let line = summary_line("zh-CN", Some(&snapshot));
        assert!(line.contains("2026-12-11"), "{line}");
        assert_eq!(sync_now_intent(), CommandIntent::SyncNow);
        assert_eq!(
            backup_snapshot_intent(),
            CommandIntent::CreateBackupSnapshot { profile: None },
            "the backup targets the active profile"
        );
        assert_eq!(keep_local_intent(), CommandIntent::ResolveConflictKeepLocal);
        assert_eq!(
            take_remote_intent(),
            CommandIntent::ResolveConflictTakeRemote
        );
        assert_eq!(
            load_history_intent(),
            CommandIntent::LoadSnapshotHistory {
                profile: None,
                keep: SNAPSHOT_DEFAULT_KEEP,
            }
        );
        assert_eq!(
            prune_intent(),
            CommandIntent::PruneSnapshots {
                profile: None,
                keep: None,
            },
            "prune without a keep keeps the default retention"
        );
    }

    #[test]
    fn without_a_snapshot_the_page_is_honestly_empty() {
        assert!(rows_for("zh-CN", None).is_empty());
        assert_eq!(
            summary_line("zh-CN", None),
            Lang("zh-CN").text("shell_readout_unknown")
        );
    }
}
