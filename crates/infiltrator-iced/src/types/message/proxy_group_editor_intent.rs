//! Typed intents of the proxy-group editor.
//!
//! The proxy groups a profile document declares are owned by the Core
//! (`ProxyGroupApplication`). The editor never invents a group and never
//! edits a copy of the declaration: every intent below either names one
//! group the owner published or carries one typed
//! [`ProxyGroupEdit`](lurker_core_contract::proxy_group::ProxyGroupEdit)
//! the owner will validate against the document it still holds.
//!
//! The whole family is one typed enum instead of a dozen `Message`
//! variants, so the message bus stays inside its line budget and the
//! editor's vocabulary has one owner.

use lurker_core_contract::error::Failure;
use lurker_core_contract::proxy_group::{ProxyGroupConfigurationSnapshot, ProxyGroupKind};

/// Which way one member of a group moves.
///
/// The direction is the only thing the surface states: the position the
/// member moves to is resolved against the owner's readback, so the editor
/// never keeps a second copy of the member order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProxyGroupMemberMove {
    /// One position towards the start of the group.
    Up,
    /// One position towards the end of the group.
    Down,
}

/// One intent of the proxy-group editor.
#[derive(Clone, Debug)]
pub enum ProxyGroupEditorIntent {
    /// Open the editor and ask the owner for the declared groups.
    Open,
    /// Close the editor without sending anything to the owner.
    Close,
    /// Select one group the owner published.
    SelectGroup(String),
    /// Start creating a group.
    BeginCreate,
    /// Replace the name of the group being created.
    SetCreateName(String),
    /// Replace the policy of the group being created.
    SetCreateKind(ProxyGroupKind),
    /// Replace the first member of the group being created.
    SetCreateMember(String),
    /// Send the new group to the owner.
    SubmitCreate,
    /// Start renaming the selected group.
    BeginRename,
    /// Replace the new name of the group being renamed.
    SetRename(String),
    /// Send the rename to the owner.
    SubmitRename,
    /// Change the policy of the selected group.
    ChangeKind(ProxyGroupKind),
    /// Start adding a member to the selected group.
    BeginAddMember,
    /// Replace the name of the member being added.
    SetMemberName(String),
    /// Send the new member to the owner.
    SubmitAddMember,
    /// Remove one member of the selected group.
    RemoveMember(String),
    /// Move one member of the selected group to another position.
    MoveMember {
        /// The member to move.
        member: String,
        /// The direction the member moves.
        direction: ProxyGroupMemberMove,
    },
    /// Delete the selected group.
    DeleteGroup,
    /// Drop the text the user has typed without sending it.
    CancelDraft,
    /// The owner answered one read.
    ReadFinished {
        /// The token the surface issued the read with.
        token: u64,
        /// The owner's readback, or the typed reason it failed.
        result: Result<ProxyGroupConfigurationSnapshot, Failure>,
    },
    /// The owner answered one edit.
    Applied {
        /// The token the surface issued the edit with.
        token: u64,
        /// The owner's readback, or the typed reason it refused.
        result: Result<ProxyGroupConfigurationSnapshot, Failure>,
    },
}
