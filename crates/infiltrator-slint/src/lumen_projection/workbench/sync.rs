//! The synchronisation page of the Slint surface.
//!
//! The conflict resolver and the backup restore share one page.

use super::{Tone, button, header, row, row_action, text};
use crate::WorkbenchItem;
use crate::surface::action::workbench::{
    RESTORE_CANCEL, RESTORE_CONFIRM, SYNC_BACKUP, SYNC_CONFLICT_CANCEL, SYNC_EXPORT_BACKUP,
    SYNC_KEEP_LOCAL, SYNC_NOW, SYNC_RESTORE, SYNC_RESTORE_BACKUP, SYNC_TAKE_REMOTE,
};
use crate::surface::sync_observation::{ready_sync_history, ready_sync_page};
use crate::surface::workbenches::Workbenches;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::sync::SyncStatus;
use infiltrator_presentation::backup_restore_projection::project_backup_restore;
use infiltrator_presentation::sync_projection;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_core_contract::redact::redact_line;
use lurker_ui_presentation::copy::TextCatalog;

/// The synchronisation conflict and the backup page.
pub(super) fn page(
    snapshot: &SurfaceSnapshot,
    catalog: &Lang<'_>,
    workbenches: &Workbenches,
) -> (
    Vec<WorkbenchItem>,
    Option<String>,
    Option<String>,
    String,
    String,
) {
    let mut items = Vec::new();
    let page = ready_sync_page(snapshot);
    let history = ready_sync_history(snapshot);
    items.push(header(
        "sync-conflict",
        &catalog.text("sync_conflict_resolver_title"),
        &sync_projection::summary(
            page.map_or(SyncStatus::Unknown, |page| page.status),
            catalog,
        ),
        Tone::Neutral,
    ));
    let resolver = super::lock(&workbenches.conflict);
    let conflict = page.and_then(|page| page.conflict.as_ref());
    let shown = conflict.filter(|conflict| resolver.shows(&conflict.conflict_time));
    if let Some(page) = page {
        items.push(text(
            "sync-server",
            &format!(
                "{} · {}",
                sync_projection::server(&page.server_url, catalog),
                sync_projection::username(&page.username, catalog)
            ),
        ));
        items.push(text(
            "sync-last",
            &sync_projection::last_sync(page.last_sync.as_deref(), catalog),
        ));
        if let Some(conflict) = shown {
            items.push(text(
                "sync-conflict-detail",
                &sync_projection::conflict(
                    &conflict.remote_device,
                    &conflict.conflict_time,
                    conflict.conflicting_keys.len(),
                    catalog,
                ),
            ));
            for (key, local, remote) in &conflict.conflicting_keys {
                items.push(row(
                    &format!("sync-conflict/{}", key),
                    key,
                    &format!(
                        "{}: {} · {}: {}",
                        catalog.text("sync_diff_local"),
                        local,
                        catalog.text("sync_diff_remote"),
                        remote
                    ),
                    "",
                ));
            }
        }
    }
    for item in history.into_iter().flatten() {
        items.push(row_action(
            &format!("sync-snapshot/{}", item.id),
            &item.id,
            &item.profile,
            &item.timestamp,
            &item.device,
            SYNC_RESTORE,
            &catalog.text("sync_restore_version_action"),
        ));
    }
    let status = page.map_or(&snapshot.pages.sync.status, |page| &page.history_status);
    items.push(text(
        "sync-history",
        &visible_history_notice(status, history.is_some(), catalog),
    ));
    items.push(button(
        "sync-now",
        &catalog.text("sync_now"),
        SYNC_NOW,
        page.is_some(),
    ));
    items.push(button(
        "sync-keep-local",
        &catalog.text("sync_conflict_keep_local"),
        SYNC_KEEP_LOCAL,
        shown.is_some(),
    ));
    items.push(button(
        "sync-take-remote",
        &catalog.text("sync_conflict_take_remote"),
        SYNC_TAKE_REMOTE,
        shown.is_some(),
    ));
    items.push(button(
        "sync-conflict-cancel",
        &catalog.text("common_confirm"),
        SYNC_CONFLICT_CANCEL,
        shown.is_some(),
    ));
    items.push(button(
        "sync-backup",
        &catalog.text("common_create_backup"),
        SYNC_BACKUP,
        page.is_some(),
    ));
    // The restoration review belongs to the shared workbench, so the page
    // that opens it also shows how it is confirmed or dismissed.
    let restore = super::lock(&workbenches.restore);
    if let Some(failure) = restore.failure() {
        items.push(text("snapshot-restore-error", &failure.message));
    }
    items.push(button(
        "snapshot-restore-confirm",
        &catalog.text("snapshot_restore_confirm"),
        RESTORE_CONFIRM,
        restore.can_confirm(),
    ));
    items.push(button(
        "snapshot-restore-cancel",
        &catalog.text("snapshot_restore_cancel"),
        RESTORE_CANCEL,
        restore.can_cancel(),
    ));
    // The shared encrypted-backup owner's projection and its typed entry.
    // The passphrase is the page's shared draft field; the surface never
    // builds the archive, a filename rule or a temporary path.
    let backup = project_backup_restore(&snapshot.backup_restore);
    items.push(header(
        "backup-restore",
        &catalog.text("encpkg_title"),
        &backup.status_badge_label,
        backup_tone(&backup.status_badge_tone),
    ));
    items.push(text("backup-receipt-headline", &backup.receipt_headline));
    items.push(text("backup-receipt-detail", &backup.receipt_detail));
    items.push(text(
        "backup-target",
        &format!("{} · {}", backup.target_label, backup.scope_label),
    ));
    items.push(text(
        "backup-bundles",
        &catalog
            .text("backup_bundle_count")
            .replace("{count}", &backup.available_bundle_count.to_string()),
    ));
    items.push(button(
        "backup-export",
        &catalog.text("encpkg_btn_export"),
        SYNC_EXPORT_BACKUP,
        true,
    ));
    items.push(button(
        "backup-restore",
        &catalog.text("encpkg_btn_import"),
        SYNC_RESTORE_BACKUP,
        true,
    ));
    (
        items,
        None,
        None,
        "backup-passphrase".to_owned(),
        String::new(),
    )
}

fn visible_history_notice(status: &PageStatus, observed: bool, catalog: &Lang<'_>) -> String {
    let mut status = status.clone();
    match &mut status {
        PageStatus::Ready if !observed => status = PageStatus::Loading,
        PageStatus::Failed { failure } | PageStatus::Unavailable { failure } => {
            failure.message = redact_line(&failure.message, &[])
                .chars()
                .take(240)
                .collect();
        }
        _ => {}
    }
    sync_projection::history_notice(&status, catalog)
}

/// Map the projected badge tone string to the workbench tone.
fn backup_tone(tone: &str) -> Tone {
    match tone {
        "success" => Tone::Success,
        "warning" => Tone::Warning,
        "danger" => Tone::Danger,
        _ => Tone::Neutral,
    }
}
