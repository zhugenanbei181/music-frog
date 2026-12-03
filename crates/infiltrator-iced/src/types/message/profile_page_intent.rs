//! Typed intents for profile cards that need the shared profile owner.
//!
//! The base message bus stays a routing table. These actions carry the
//! profile identity and the owner's terminal result through one sibling enum
//! instead of growing a second family of loose message variants.

use infiltrator_contract::subscription_import::SubscriptionUpdateReport;
use lurker_core_contract::error::{Failure, InfiltratorError};

/// One user action or owner result on the profiles page.
#[derive(Clone, Debug)]
pub enum ProfilePageIntent {
    /// Refresh the profile currently selected in the subscription editor.
    RefreshSelectedSubscription,
    /// The shared refresh application settled the selected profile.
    SelectedSubscriptionRefreshed(Result<SubscriptionUpdateReport, InfiltratorError>),
    /// Restore the selected profile's transient pre-save backup.
    RestoreSelectedSubscriptionBackup,
    /// The shared restore application settled the selected profile.
    SelectedSubscriptionBackupRestored(Result<bool, InfiltratorError>),
    /// Refresh exactly one subscription card, never the editor's selection.
    RefreshSubscriptionCard { profile_name: String },
    /// The shared command seam settled one subscription card refresh.
    SubscriptionCardRefreshed {
        profile_name: String,
        result: Result<(), Failure>,
    },
    /// Move one profile in the owner-published catalog order.
    MoveProfile {
        profile_name: String,
        direction: ProfileMoveDirection,
    },
    /// The snapshot-fenced catalog mutation settled.
    ProfileOrderFinished(Result<(), Failure>),
    /// Open the QR share overlay for one owner-published profile card.
    OpenShareQr { profile_name: String },
    /// Dismiss the QR share overlay without changing the profile.
    CloseShareQr,
}

/// One step in the complete profile-catalog order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileMoveDirection {
    Up,
    Down,
    ToTop,
}
