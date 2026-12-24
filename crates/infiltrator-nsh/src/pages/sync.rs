//! The Sync page: the WebDAV sync observation from the host's sync
//! snapshot — status, server, account, last sync, auto-sync mode,
//! any pending conflict headline and the owner's snapshot history.
//! Status and server lines come from the shared sync projection.
//! Creating a backup snapshot and resolving a pending conflict
//! (keep local / take remote) are header and conflict-row actions
//! dispatched as typed intents. Editing credentials is not wired
//! yet.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::sync_snapshot::SyncPageSnapshot;
use infiltrator_presentation::sync_projection;
use infiltrator_shared::byte_units::format_bytes;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_core_contract::redact::redact_line;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use super::workspace_status;
use crate::components::ui;
use crate::components::ui_widgets;
use crate::store;
use infiltrator_contract::snapshot_restore::SnapshotRestoreTarget;
#[path = "sync_archive.rs"]
mod archive;
#[path = "sync_command.rs"]
mod command;
#[path = "sync_history.rs"]
mod history;
#[path = "sync_review.rs"]
pub(crate) mod review;
use review::ReviewPanel;
use review::authority::HistorySource;

pub(crate) fn sync() -> NavPage {
    let review = ReviewPanel::new(HistorySource::Sync);
    let manual = command::ManualSync::new();
    let history = history::HistoryReload::new();
    let heading = store::tr("nav_sync");
    let rows = computed(move || {
        let locale = store::locale();
        store::read(|s| rows_for(&locale, s))
    });
    let has_data = computed(|| store::read(|s| ready_page(s).is_some()));
    let has_conflict =
        computed(|| store::read(|s| ready_page(s).is_some_and(|data| data.conflict.is_some())));
    let conflict_review = signal(ConflictReview::Collapsed);
    effect(move || {
        if !has_conflict.get() {
            conflict_review.set(ConflictReview::Collapsed);
        }
    });
    nav_page().title(heading.clone()).child(
        scroll().flex_1().child(
            view()
                .flex_col()
                .gap_3()
                .p_4()
                .child(
                    when(
                        move || has_data.get(),
                        move || {
                            view()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(manual.button())
                                .child(header_button(
                                    "sync-create-backup",
                                    IconSemantic::Copy,
                                    "common_create_backup",
                                    backup_snapshot_intent(),
                                ))
                        },
                    )
                    .otherwise(view),
                )
                .child(workspace_status::banner(
                    "sync-page-observation",
                    "nav_sync",
                    "sync_observation_unknown",
                    || store::read(|s| workspace_status::status(s.map(|s| &s.pages.sync))),
                ))
                .child(archive::panel())
                .child(
                    when(
                        move || has_data.get(),
                        move || {
                            view()
                                .flex_col()
                                .gap_2()
                                .child(
                                    view()
                                        .test_id("sync-summary")
                                        .flex_row()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            text(move || {
                                                let locale = store::locale();
                                                store::read(|s| summary_line(&locale, s).status)
                                            })
                                            .text_color(|| theme().foreground),
                                        )
                                        .child(
                                            text(move || {
                                                let locale = store::locale();
                                                store::read(|s| summary_line(&locale, s).last_sync)
                                            })
                                            .text_color(|| theme().muted_foreground),
                                        ),
                                )
                                .child(manual.feedback())
                                .child(review.panel())
                        },
                    )
                    .otherwise(view),
                )
                .child(each(
                    move || rows.get(),
                    |row: &Row| row.key(),
                    move |row, _depth| match row.get_untracked() {
                        Row::Snapshot {
                            target,
                            timestamp,
                            device,
                            size,
                        } => {
                            let mut facts = view()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    text(timestamp)
                                        .text_size(ui::role_size(TextRole::Micro))
                                        .text_color(move || theme().muted_foreground),
                                )
                                .child(ui_widgets::action_label(
                                    IconSemantic::Server,
                                    TextRole::Micro,
                                    || theme().muted_foreground,
                                    move || device.clone(),
                                ));
                            if let Some(size) = size {
                                facts = facts.child(ui_widgets::action_label(
                                    IconSemantic::FileText,
                                    TextRole::Micro,
                                    || theme().muted_foreground,
                                    move || size.clone(),
                                ));
                            }
                            view()
                                .flex_col()
                                .gap_1()
                                .px_3()
                                .py_1()
                                .child(
                                    text(target.profile.clone())
                                        .text_color(move || theme().foreground),
                                )
                                .child(facts)
                                .child(when(
                                    move || history.allows_actions(),
                                    move || review.actions(target.clone()),
                                ))
                        }
                        Row::History { .. } => view()
                            .flex_col()
                            .gap_2()
                            .child(
                                text(move || {
                                    row.with(|row| match row {
                                        Row::History { label } => label.clone(),
                                        _ => String::new(),
                                    })
                                })
                                .text_color(|| theme().foreground),
                            )
                            .child(history.controls()),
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
                            when(
                                move || conflict_review.get() == ConflictReview::Open,
                                move || conflict_detail(conflict_review),
                            )
                            .otherwise(move || {
                                conflict_local_button(
                                    IconSemantic::ChevronRight,
                                    "sync-conflict-open",
                                    "sync_conflict_title",
                                    move || conflict_review.set(ConflictReview::Open),
                                )
                            })
                        },
                    )
                    .otherwise(view),
                )
                .child(
                    when(
                        move || history.allows_actions(),
                        move || {
                            header_button_when(
                                "sync-prune-now",
                                IconSemantic::Delete,
                                "editor_prune_now",
                                prune_intent(),
                                move || history.allows_actions(),
                            )
                        },
                    )
                    .otherwise(view),
                ),
        ),
    )
}

/// Whether the local conflict review is open. The conflict facts themselves
/// always come from the owner snapshot; this only tracks the local disclosure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ConflictReview {
    #[default]
    Collapsed,
    Open,
}

fn conflict_detail(review: Signal<ConflictReview>) -> impl IntoElement {
    view()
        .test_id("sync-conflict-detail")
        .flex_col()
        .gap_2()
        .p_3()
        .rounded(move || theme().radius)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border)
        .child(
            text(|| store::tr("sync_conflict_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().foreground),
        )
        .child(
            text(|| store::tr("sync_conflict_hint")).text_color(move || theme().muted_foreground),
        )
        .child(
            text(conflict_line)
                .test_id("sync-conflict-line")
                .text_color(move || theme().foreground),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(conflict_action(
                    IconSemantic::Check,
                    "sync-conflict-keep-local",
                    "sync_conflict_keep_local",
                    keep_local_intent(),
                ))
                .child(conflict_action(
                    IconSemantic::ArrowDown,
                    "sync-conflict-take-remote",
                    "sync_conflict_take_remote",
                    take_remote_intent(),
                ))
                .child(conflict_local_button(
                    IconSemantic::Close,
                    "sync-conflict-cancel",
                    "btn_cancel",
                    move || review.set(ConflictReview::Collapsed),
                )),
        )
}

fn conflict_line() -> String {
    let locale = store::locale();
    let lang = Lang(&locale);
    store::read(|snapshot| {
        ready_page(snapshot)
            .and_then(|data| data.conflict.as_ref())
            .map(|conflict| {
                sync_projection::conflict(
                    &conflict.remote_device,
                    &conflict.conflict_time,
                    conflict.conflicting_keys.len(),
                    &lang,
                )
            })
            .unwrap_or_default()
    })
}

fn conflict_action(
    icon: IconSemantic,
    test_id: &'static str,
    label_key: &'static str,
    intent: CommandIntent,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .on_press(move || {
            if store::read(|s| action_allowed(&intent, s)) {
                dispatch_intent(intent.clone());
            }
        })
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(ui_widgets::action_label(
            icon,
            TextRole::Caption,
            || theme().foreground,
            move || store::tr(label_key),
        ))
}

fn conflict_local_button(
    icon: IconSemantic,
    test_id: &'static str,
    label_key: &'static str,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .on_press(press)
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .bg(move || theme().sidebar_accent)
        .child(ui_widgets::action_label(
            icon,
            TextRole::Caption,
            || theme().foreground,
            move || store::tr(label_key),
        ))
}

/// One rendered line: a section header or one observed sync fact.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Snapshot {
        target: SnapshotRestoreTarget,
        timestamp: String,
        device: String,
        size: Option<String>,
    },
    Section {
        title: String,
    },
    History {
        label: String,
    },
    Entry {
        label: String,
        detail: String,
    },
}

impl Row {
    fn key(&self) -> String {
        match self {
            Self::Snapshot {
                target,
                timestamp,
                device,
                size,
            } => format!("snapshot:{target:?}:{timestamp}:{device}:{size:?}"),
            Self::Section { title } => format!("section:{title}"),
            Self::History { .. } => "history".into(),
            Self::Entry { label, detail } => format!("entry:{label}:{detail}"),
        }
    }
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
fn header_button(
    test_id: &'static str,
    icon: IconSemantic,
    label_key: &'static str,
    intent: CommandIntent,
) -> impl IntoElement {
    header_button_when(test_id, icon, label_key, intent, || true)
}

fn header_button_when(
    test_id: &'static str,
    icon: IconSemantic,
    label_key: &'static str,
    intent: CommandIntent,
    can_press: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .on_press(move || {
            // Reject gestures from a stale still-mounted action after the
            // owner withdraws the corresponding page or history.
            if can_press() && store::read(|s| action_allowed(&intent, s)) {
                dispatch_intent(intent.clone());
            }
        })
        .px_3()
        .py_1()
        .rounded(move || theme().radius)
        .child(ui_widgets::action_label(
            icon,
            TextRole::Caption,
            || theme().foreground,
            move || store::tr(label_key),
        ))
}

fn action_allowed(intent: &CommandIntent, snapshot: Option<&SurfaceSnapshot>) -> bool {
    let Some(data) = ready_page(snapshot) else {
        return false;
    };
    match intent {
        CommandIntent::ResolveConflictKeepLocal | CommandIntent::ResolveConflictTakeRemote => {
            data.conflict.is_some()
        }
        CommandIntent::PruneSnapshots { .. } => data.history_status == PageStatus::Ready,
        CommandIntent::CreateBackupSnapshot { .. } => true,
        _ => false,
    }
}

pub(super) fn ready_page(snapshot: Option<&SurfaceSnapshot>) -> Option<&SyncPageSnapshot> {
    workspace_status::ready(&snapshot?.pages.sync)
}

fn history_notice(status: &PageStatus, lang: &Lang<'_>) -> String {
    let mut status = status.clone();
    if let PageStatus::Failed { failure } | PageStatus::Unavailable { failure } = &mut status {
        failure.message = redact_line(&failure.message, &[])
            .chars()
            .take(240)
            .collect();
    }
    sync_projection::history_notice(&status, lang)
}

/// The sync header as independent facts: the connection status word and the
/// last-sync time, each rendered as its own field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SummaryFacts {
    status: String,
    last_sync: String,
}

fn summary_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> SummaryFacts {
    let lang = Lang(locale);
    let Some(data) = ready_page(snapshot) else {
        return SummaryFacts {
            status: lang.text("shell_readout_unknown").into_owned(),
            last_sync: String::new(),
        };
    };
    SummaryFacts {
        status: sync_projection::summary(data.status, &lang),
        last_sync: sync_projection::last_sync(data.last_sync.as_deref(), &lang),
    }
}

/// Server/account/auto facts, the conflict headline when present,
/// then the remote snapshot history in owner order.
fn rows_for(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> Vec<Row> {
    let lang = Lang(locale);
    let Some(data) = ready_page(snapshot) else {
        return Vec::new();
    };
    let mut rows = vec![
        Row::Entry {
            label: lang.text("sync_url").into_owned(),
            detail: sync_projection::server(&redact_line(&data.server_url, &[]), &lang),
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
    rows.push(Row::History {
        label: history_notice(&data.history_status, &lang),
    });
    if data.history_status == PageStatus::Ready && !data.snapshots.is_empty() {
        rows.push(Row::Section {
            title: lang.text("editor_history").into_owned(),
        });
        for item in &data.snapshots {
            rows.push(Row::Snapshot {
                target: SnapshotRestoreTarget {
                    profile: item.profile.clone(),
                    snapshot_id: item.id.clone(),
                },
                timestamp: item.timestamp.clone(),
                device: item.device.clone(),
                size: item.size_bytes.map(format_bytes),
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
            Row::History { label } => {
                assert_eq!(
                    *label,
                    Lang("zh-CN").text("sync_observation_history_hint"),
                    "the history notice renders the readback status"
                );
            }
            other => panic!("fourth row must be the history notice: {other:?}"),
        }
        match &rows[5] {
            Row::Snapshot {
                target,
                timestamp,
                device,
                size,
            } => {
                assert_eq!(target.profile, "Alpha");
                assert_eq!(target.snapshot_id, "snap-1");
                assert_eq!(timestamp, "2026-12-11 09:00");
                assert_eq!(device, "desktop");
                assert!(
                    size.as_deref().is_some_and(|size| size.contains("KB")),
                    "{size:?}"
                );
            }
            other => panic!("last row must be the snapshot history: {other:?}"),
        }
        let line = summary_line("zh-CN", Some(&snapshot));
        assert!(line.last_sync.contains("2026-12-11"), "{line:?}");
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
            summary_line("zh-CN", None).status,
            Lang("zh-CN").text("shell_readout_unknown")
        );
    }
}
