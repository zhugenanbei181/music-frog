//! Read-only local archive observation, separate from sync and profile history.

use super::dispatch_intent;
use crate::components::field::styled_input;
use crate::store;
use infiltrator_contract::backup_restore::{
    BackupDeliveryTarget, BackupExportIntent, BackupOperationReceipt, BackupOwnerObservation,
    BackupRestoreIntent,
};
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::backup_restore_projection::{
    canonical_export_destination, canonical_restore_source,
};
use nsh_base::{button, theme};
use nsh_core::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Status {
    Unavailable,
    Observed,
    Confirmed,
}

impl Status {
    fn read(snapshot: Option<&SurfaceSnapshot>) -> Self {
        let Some(snapshot) = snapshot else {
            return Self::Unavailable;
        };
        let backup = &snapshot.backup_restore;
        let BackupOwnerObservation::Observed { local_export_scope } = &backup.observation else {
            return Self::Unavailable;
        };
        if local_export_scope
            .as_ref()
            .is_some_and(|scope| snapshot.core.scope().as_ref() == Some(scope))
            && matches!(
                &backup.last_receipt,
                BackupOperationReceipt::ExportSucceeded {
                    target: BackupDeliveryTarget::LocalFile,
                    ..
                }
            )
        {
            Self::Confirmed
        } else {
            Self::Observed
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Unavailable => "sync_local_archive_unavailable",
            Self::Observed => "sync_local_archive_observed",
            Self::Confirmed => "sync_local_archive_confirmed",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Unavailable => "sync-local-archive-unavailable",
            Self::Observed => "sync-local-archive-observed",
            Self::Confirmed => "sync-local-archive-confirmed",
        }
    }
}

pub(super) fn panel() -> impl IntoElement {
    let status = computed(|| store::read(Status::read));
    view()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded(|| theme().radius)
        .bg(|| theme().card)
        .test_id("sync-local-archive")
        .child(
            text(|| store::tr("sync_local_archive_title"))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().card_foreground),
        )
        .child(each(
            move || vec![status.get()],
            |status: &Status| *status,
            move |row, _| {
                let status = row.get_untracked();
                // Never copy the owner's raw failure, path, digest or
                // append-only bundle catalogue into this status.
                text(move || store::tr(status.label()))
                    .test_id(status.id())
                    .text_color(|| theme().card_foreground)
            },
        ))
        .child(controls(status))
}

fn controls(status: Memo<Status>) -> impl IntoElement {
    let passphrase = signal(String::new());
    let observed = computed(move || status.get() != Status::Unavailable);
    let ready =
        computed(move || observed.get() && passphrase.with(|value| !value.trim().is_empty()));
    when(
        move || observed.get(),
        move || {
            view()
                .flex_col()
                .gap_2()
                .child(
                    text(|| store::tr("encpkg_pass_placeholder")).text_color(|| theme().foreground),
                )
                .child(
                    styled_input()
                        .test_id("sync-backup-passphrase")
                        .masked(true)
                        .value(move || passphrase.get())
                        .on_change(move |value: &str| passphrase.set(value.to_owned()))
                        .px_3()
                        .py_2(),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            button()
                                .test_id("sync-backup-export")
                                .disabled(move || !ready.get())
                                .on_press(move || {
                                    submit(passphrase, true);
                                })
                                .px_3()
                                .py_1()
                                .rounded(move || theme().radius)
                                .bg(move || theme().sidebar_accent)
                                .child(
                                    text(|| store::tr("encpkg_btn_export"))
                                        .text_color(move || theme().card_foreground),
                                ),
                        )
                        .child(
                            button()
                                .test_id("sync-backup-restore")
                                .disabled(move || !ready.get())
                                .on_press(move || {
                                    submit(passphrase, false);
                                })
                                .px_3()
                                .py_1()
                                .rounded(move || theme().radius)
                                .bg(move || theme().sidebar_accent)
                                .child(
                                    text(|| store::tr("encpkg_btn_import"))
                                        .text_color(move || theme().card_foreground),
                                ),
                        ),
                )
        },
    )
    .otherwise(view)
}

/// Build the typed backup intent from the owner's selected target and scope.
/// The passphrase is a page-local secret: it is cleared from the surface as
/// soon as the intent is handed to the typed dispatch path.
fn submit(passphrase: Signal<String>, export: bool) {
    let secret = passphrase.get_untracked();
    if secret.trim().is_empty() {
        return;
    }
    let Some(snapshot) = store::snapshot() else {
        return;
    };
    if Status::read(Some(&snapshot)) == Status::Unavailable {
        return;
    }
    let backup = &snapshot.backup_restore;
    let intent = if export {
        CommandIntent::ExportBackup {
            intent: BackupExportIntent {
                destination: canonical_export_destination(backup.selected_target),
                scope: backup.selected_scope,
            },
            passphrase: secret,
        }
    } else {
        CommandIntent::RestoreBackup {
            intent: BackupRestoreIntent {
                source: canonical_restore_source(backup.selected_target),
                scope: backup.selected_scope,
            },
            passphrase: secret,
        }
    };
    passphrase.set(String::new());
    dispatch_intent(intent);
}
