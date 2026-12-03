//! Encrypted backup and restore card for the Sync page.
//!
//! Owns the typed card markers, the command-terminal resource, the card scene,
//! and the observers that submit and correlate the shared backup owner's
//! commands. The card renders only the shared owner projection; it never
//! builds an archive, a filename rule or a temporary path.

use super::LastSyncProjection;
use crate::command::{CommandSinkHandle, UiCommand};
use crate::command_events::CommandExecutedEvent;
use bevy::ecs::change_detection::DetectChanges;
use bevy::ecs::component::Component;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::observer::On;
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::feathers::theme::ThemeBackgroundColor;
use bevy::scene::{Scene, bsn};
use bevy::ui::prelude::{
    AlignItems, BorderRadius, FlexDirection, JustifyContent, Node, UiRect, percent,
};
use bevy::ui::widget::Text;
use bevy::ui_widgets::{Activate, Button};
use infiltrator_bevy_widgets::feathers_theme::Token;
use infiltrator_bevy_widgets::localization::{LocalizedText, UiLocale};
use infiltrator_bevy_widgets::palette::UiPalette;
use infiltrator_bevy_widgets::palette::rem;
use infiltrator_bevy_widgets::surface::surface_scene;
use infiltrator_bevy_widgets::text::TextRole;
use infiltrator_bevy_widgets::text_input::state::TextFieldState;
use infiltrator_bevy_widgets::text_input::{TextField, password_field_scene};
use infiltrator_bevy_widgets::theme::space;
use infiltrator_contract::backup_restore::{
    BackupExportIntent, BackupRestoreIntent, BackupRestoreSnapshot,
};
use infiltrator_contract::design_resources;
use infiltrator_presentation::backup_restore_projection::{
    canonical_export_destination, canonical_restore_source, project_backup_restore,
};
use lurker_core_contract::error::ErrorCode;

/// Marker for the encrypted-backup "Export" button.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BackupExportButton;

/// Marker for the encrypted-backup "Restore" button.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BackupRestoreButton;

/// Marker on the encrypted-backup passphrase password field.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BackupPassphraseField;

/// One typed text line of the encrypted-backup card.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BackupCardText(pub BackupCardLine);

/// Which encrypted-backup card line a text node renders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackupCardLine {
    /// The projected status badge label.
    #[default]
    StatusBadge,
    /// The receipt headline.
    ReceiptHeadline,
    /// The receipt detail.
    ReceiptDetail,
    /// The delivery target label.
    Target,
    /// The restore scope label.
    Scope,
    /// The count of verified archives.
    BundleCount,
}

/// Marker on the encrypted-backup command-terminal feedback text.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BackupFeedbackText;

/// The terminal verdict of the last encrypted-backup command the surface
/// submitted.
///
/// This is the command's own typed outcome, distinct from the owner's recorded
/// receipt: when the shared owner is absent the command returns typed
/// `Unsupported` and no receipt is recorded, so the surface shows the honest
/// verdict instead of a fabricated success.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct BackupRestoreFeedback(pub BackupFeedback);

/// The typed terminal of one encrypted-backup command.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum BackupFeedback {
    /// No backup command has been submitted in this session.
    #[default]
    Idle,
    /// The host injected no backup/restore owner; the capability is absent.
    Unsupported { message: String },
    /// The owner refused the command with a typed failure.
    Failed { message: String },
    /// The owner completed the command.
    Succeeded,
}

/// The encrypted backup & restore card: the shared owner's projected receipt
/// plus the typed export/restore entry.
///
/// Every business fact shown here comes from [`project_backup_restore`]; the
/// card never builds an archive, a filename rule or a temporary path. The
/// destination is derived from the shared owner's selected delivery target
/// through the presentation helper, so all surfaces share one naming source.
pub(super) fn backup_restore_card_scene(
    snapshot: &BackupRestoreSnapshot,
    palette: &UiPalette,
) -> impl Scene + use<> {
    let projection = project_backup_restore(snapshot);
    let badge_token = match projection.status_badge_tone.as_str() {
        "success" => Token::Success,
        "danger" => Token::Danger,
        _ => Token::SurfaceElevated,
    };
    let available = UiLocale::default()
        .text("backup_bundle_count")
        .replace("{count}", &projection.available_bundle_count.to_string());
    let placeholder = UiLocale::default().text("encpkg_pass_placeholder");
    let status_badge = projection.status_badge_label.clone();
    let receipt_headline = projection.receipt_headline.clone();
    let receipt_detail = projection.receipt_detail.clone();
    let target_label = projection.target_label.clone();
    let scope_label = projection.scope_label.clone();
    surface_scene(
        vec![
            Box::new(bsn! {
                            Node {
                                width: percent(100),
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::SpaceBetween,
                                padding: UiRect::bottom(rem(space::S8)),
                            }
                            Children [
                                LocalizedText::plain("encpkg_title") TextRole(design_resources::TextRole::BodyStrong)
                                --
                                Node {
                                    min_height: rem(palette.control_height_px * 0.7),
                                    padding: UiRect::horizontal(rem(space::S12)),
                                    align_items: AlignItems::Center,
                                    justify_content: JustifyContent::Center,
                                    border_radius: BorderRadius::all(rem(palette.control_radius_px)),
                                }
                                ThemeBackgroundColor({ badge_token })
                                Children [
                                    Text(status_badge) BackupCardText(BackupCardLine::StatusBadge) TextRole(design_resources::TextRole::BodyStrong)
                                ]
                            ]
            }),
            Box::new(bsn! {
                            Node {
                                width: percent(100),
                                flex_direction: FlexDirection::Column,
                                row_gap: rem(space::S8),
                            }
                            Children [
                                Text(receipt_headline) BackupCardText(BackupCardLine::ReceiptHeadline) TextRole(design_resources::TextRole::Body)
                                --
                                Text(receipt_detail) BackupCardText(BackupCardLine::ReceiptDetail) TextRole(design_resources::TextRole::Caption)
                                --
                                Text(target_label) BackupCardText(BackupCardLine::Target) TextRole(design_resources::TextRole::Caption)
                                --
                                Text(scope_label) BackupCardText(BackupCardLine::Scope) TextRole(design_resources::TextRole::Caption)
                                --
                                Text(available) BackupCardText(BackupCardLine::BundleCount) TextRole(design_resources::TextRole::Caption)
                                --
                                Text({ String::new() }) BackupFeedbackText TextRole(design_resources::TextRole::Caption)
                                --
                                @{ password_field_scene(String::new(), placeholder, palette) } BackupPassphraseField
                                --
                                Node {
                                    width: percent(100),
                                    flex_direction: FlexDirection::Column,
                                    row_gap: rem(space::S8),
                                }
                                Children [
                                    Node {
                                        width: percent(100),
                                        min_height: rem(palette.control_height_px),
                                        padding: UiRect::horizontal(rem(space::S12)),
                                        align_items: AlignItems::Center,
                                        justify_content: JustifyContent::Center,
                                        border_radius: BorderRadius::all(rem(palette.control_radius_px)),
                                    }
                                    ThemeBackgroundColor({ Token::Accent })
                                    BackupExportButton
                                    Button
                                    Children [
                                        LocalizedText::plain("encpkg_btn_export") TextRole(design_resources::TextRole::Body)
                                    ]
                                    --
                                    Node {
                                        width: percent(100),
                                        min_height: rem(palette.control_height_px),
                                        padding: UiRect::horizontal(rem(space::S12)),
                                        align_items: AlignItems::Center,
                                        justify_content: JustifyContent::Center,
                                        border_radius: BorderRadius::all(rem(palette.control_radius_px)),
                                    }
                                    ThemeBackgroundColor({ Token::SurfaceElevated })
                                    BackupRestoreButton
                                    Button
                                    Children [
                                        LocalizedText::plain("encpkg_btn_import") TextRole(design_resources::TextRole::Body)
                                    ]
                                ]
                            ]
            }),
        ],
        palette,
    )
}

/// Submit the encrypted-backup intent the shared owner exposes.
///
/// The surface reads the passphrase the user typed, derives the controlled
/// destination from the shared snapshot's selected target through the
/// presentation helper, and submits the typed command. It never builds an
/// archive, a filename rule or a temporary path.
pub(super) fn on_backup_action_activated(
    activate: On<Activate>,
    export_buttons: Query<(), With<BackupExportButton>>,
    restore_buttons: Query<(), With<BackupRestoreButton>>,
    mut passphrase_fields: Query<&mut TextField, With<BackupPassphraseField>>,
    last: Option<Res<LastSyncProjection>>,
    handle: Option<Res<CommandSinkHandle>>,
) {
    let Some(handle) = handle else {
        return;
    };
    let Some(last) = last else {
        return;
    };
    let Some(projection) = last.0.as_ref() else {
        return;
    };
    let snapshot = &projection.backup_restore;
    let passphrase = passphrase_fields
        .iter()
        .next()
        .map(|field| field.0.text().to_owned())
        .unwrap_or_default();
    if export_buttons.contains(activate.entity) {
        let intent = BackupExportIntent {
            destination: canonical_export_destination(snapshot.selected_target),
            scope: snapshot.selected_scope,
        };
        handle.submit(UiCommand::ExportBackup { intent, passphrase });
        clear_backup_passphrase(&mut passphrase_fields);
    } else if restore_buttons.contains(activate.entity) {
        let intent = BackupRestoreIntent {
            source: canonical_restore_source(snapshot.selected_target),
            scope: snapshot.selected_scope,
        };
        handle.submit(UiCommand::RestoreBackup { intent, passphrase });
        clear_backup_passphrase(&mut passphrase_fields);
    }
}

/// Forget the typed passphrase after the command carries it to the owner.
fn clear_backup_passphrase(fields: &mut Query<&mut TextField, With<BackupPassphraseField>>) {
    let placeholder = UiLocale::default().text("encpkg_pass_placeholder");
    for mut field in fields.iter_mut() {
        field.0 = TextFieldState::new("")
            .with_masked(true)
            .with_placeholder(placeholder.clone());
    }
}

/// Correlate the owner's terminal for the two encrypted-backup commands.
///
/// The owner records the receipt in its own state, which the next surface
/// snapshot publishes. This observer keeps the command terminal itself: when
/// the host injected no backup owner the command returns typed `Unsupported`
/// and no receipt is recorded, so the card shows the honest verdict instead of
/// a fabricated success.
pub(super) fn finish_backup_command(
    event: On<CommandExecutedEvent>,
    mut feedback: ResMut<BackupRestoreFeedback>,
    mut texts: Query<&mut Text, With<BackupFeedbackText>>,
) {
    let typed = match &event.command {
        UiCommand::ExportBackup { .. } | UiCommand::RestoreBackup { .. } => match &event.result {
            Ok(_) => BackupFeedback::Succeeded,
            Err(failure) if failure.code == ErrorCode::Unsupported => BackupFeedback::Unsupported {
                message: failure.message.clone(),
            },
            Err(failure) => BackupFeedback::Failed {
                message: failure.message.clone(),
            },
        },
        _ => return,
    };
    let copy = match &typed {
        BackupFeedback::Idle | BackupFeedback::Succeeded => String::new(),
        BackupFeedback::Unsupported { message } | BackupFeedback::Failed { message } => {
            message.clone()
        }
    };
    for mut text in &mut texts {
        text.0.clone_from(&copy);
    }
    feedback.0 = typed;
}

/// The card's typed command terminal, re-applied when the resource changes
/// outside a command (for example a host reset).
pub(super) fn restamp_backup_feedback(
    feedback: Res<BackupRestoreFeedback>,
    mut texts: Query<&mut Text, With<BackupFeedbackText>>,
) {
    if !feedback.is_changed() {
        return;
    }
    let copy = match &feedback.0 {
        BackupFeedback::Idle | BackupFeedback::Succeeded => String::new(),
        BackupFeedback::Unsupported { message } | BackupFeedback::Failed { message } => {
            message.clone()
        }
    };
    for mut text in &mut texts {
        text.0.clone_from(&copy);
    }
}
