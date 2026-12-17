//! Read-only local archive observation, separate from sync and profile history.

use crate::store;
use infiltrator_contract::backup_restore::{
    BackupDeliveryTarget, BackupOperationReceipt, BackupOwnerObservation,
};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use nsh_base::theme;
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
}
