//! Iced's typed consumer state for the profile proxy-group editor.
//!
//! The owner is the Core's proxy-group use case: it reads the groups a
//! profile document declares and applies one typed edit at a time. This
//! state keeps three things and nothing else:
//!
//! * the owner's readback, fenced to the document identity it was read at;
//! * the text the user has typed but not yet sent;
//! * the token of the request that is in flight.
//!
//! It never keeps a second copy of the declared groups: every group the
//! editor shows is the one the owner published, and every group the editor
//! sends is a typed [`ProxyGroupEdit`] the owner validates against the
//! document it still holds.

use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::profile_document_identity::ProfileDocumentIdentity;
use lurker_core_contract::proxy_group::{
    ProxyGroupConfiguration, ProxyGroupConfigurationSnapshot, ProxyGroupDefinition, ProxyGroupEdit,
    ProxyGroupKind,
};

/// Which group the editor is working on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ProxyGroupEditorSelection {
    /// The group list is shown and no group is selected.
    #[default]
    List,
    /// One group the owner published is selected.
    Group {
        /// The group's name, exactly as the owner published it.
        name: String,
    },
}

impl ProxyGroupEditorSelection {
    /// The selected group's name, when one is selected.
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::List => None,
            Self::Group { name } => Some(name),
        }
    }
}

/// The text the editor has collected but not yet sent to the owner.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ProxyGroupEditorDraft {
    /// Nothing is being typed.
    #[default]
    Idle,
    /// The name, policy and first member of a group that does not exist yet.
    Create {
        /// The name the new group will carry.
        name: String,
        /// The policy the new group will declare.
        kind: ProxyGroupKind,
        /// The first member the new group will take.
        member: String,
    },
    /// The new name of a group the owner published.
    Rename {
        /// The group being renamed.
        group: String,
        /// The name the group will carry.
        name: String,
    },
    /// The name of a member being added to a group the owner published.
    AddMember {
        /// The group that gains the member.
        group: String,
        /// The name of the member.
        name: String,
    },
}

/// What the editor shows: the owner's readback plus the local form state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProxyGroupEditorSession {
    snapshot: ProxyGroupConfigurationSnapshot,
    selection: ProxyGroupEditorSelection,
    draft: ProxyGroupEditorDraft,
}

impl ProxyGroupEditorSession {
    /// A session over one owner readback, with nothing selected and nothing
    /// typed.
    pub fn new(snapshot: ProxyGroupConfigurationSnapshot) -> Self {
        Self {
            snapshot,
            selection: ProxyGroupEditorSelection::List,
            draft: ProxyGroupEditorDraft::Idle,
        }
    }

    /// The owner's readback.
    pub fn snapshot(&self) -> &ProxyGroupConfigurationSnapshot {
        &self.snapshot
    }

    /// The groups the owner published, when the document declares them.
    pub fn configuration(&self) -> Option<&ProxyGroupConfiguration> {
        self.snapshot.configuration()
    }

    /// The document identity the readback was observed at.
    pub fn identity(&self) -> &ProfileDocumentIdentity {
        self.snapshot.identity()
    }

    /// Which group the editor is working on.
    pub fn selection(&self) -> &ProxyGroupEditorSelection {
        &self.selection
    }

    /// The text the user has typed but not yet sent.
    pub fn draft(&self) -> &ProxyGroupEditorDraft {
        &self.draft
    }

    /// The policies the owner can create a group with.
    pub fn editable_kinds(&self) -> &[ProxyGroupKind] {
        self.configuration()
            .map(|configuration| configuration.editable_kinds.as_slice())
            .unwrap_or(&[])
    }

    /// The selected group, when the owner published it.
    pub fn selected_group(&self) -> Option<&ProxyGroupDefinition> {
        let name = self.selection.name()?;
        self.configuration()?.group(name)
    }

    /// Drop a selection the owner's readback no longer declares.
    ///
    /// A renamed or deleted group is not "kept alive" by the surface: the
    /// owner's readback is the only list of declared groups, so a selection
    /// that is not in it stops being a selection.
    fn retain_declared_selection(&mut self) {
        let Some(name) = self.selection.name().map(str::to_owned) else {
            return;
        };
        let declared = self
            .configuration()
            .is_some_and(|configuration| configuration.group(&name).is_some());
        if !declared {
            self.selection = ProxyGroupEditorSelection::List;
        }
    }
}

/// The proxy-group editor's typed phase.
///
/// The editor is one process with four exclusive stages: it is closed, it
/// is reading the owner's groups, it shows what the owner published, or it
/// is waiting for the owner to answer one edit. The refusals are stages of
/// their own, so "the groups are on screen and the last edit was refused"
/// is one state instead of a group list plus a failure flag.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ProxyGroupEditorPhase {
    /// The editor is closed.
    #[default]
    Closed,
    /// The editor is reading the owner's groups.
    Loading {
        /// The token this read was issued with.
        token: u64,
    },
    /// The owner published an observation of the document's proxy groups.
    Observed(ProxyGroupEditorSession),
    /// One typed edit is in flight, fenced to the observed document identity.
    Applying {
        /// The session the edit was prepared against.
        session: ProxyGroupEditorSession,
        /// The token this edit was issued with.
        token: u64,
        /// The exact edit the owner is applying.
        edit: ProxyGroupEdit,
    },
    /// The owner refused the last edit. The groups it published stay on
    /// screen, so the request can be adjusted and sent again.
    Refused {
        /// The groups the editor still shows.
        session: ProxyGroupEditorSession,
        /// The typed reason the owner gave.
        failure: Failure,
    },
    /// The editor could not read the groups at all.
    Unreadable {
        /// The typed reason the read failed.
        failure: Failure,
    },
}

impl ProxyGroupEditorPhase {
    /// Whether the editor is on screen.
    pub fn is_open(&self) -> bool {
        !matches!(self, Self::Closed)
    }

    /// Whether one request is in flight.
    pub fn is_pending(&self) -> bool {
        matches!(self, Self::Loading { .. } | Self::Applying { .. })
    }

    /// The owner's last readback, when the editor has one.
    pub fn snapshot(&self) -> Option<&ProxyGroupConfigurationSnapshot> {
        match self {
            Self::Observed(session)
            | Self::Applying { session, .. }
            | Self::Refused { session, .. } => Some(session.snapshot()),
            Self::Closed | Self::Loading { .. } | Self::Unreadable { .. } => None,
        }
    }

    /// The session the editor shows, when it has one.
    pub fn session(&self) -> Option<&ProxyGroupEditorSession> {
        match self {
            Self::Observed(session) | Self::Applying { session, .. } => Some(session),
            Self::Refused { session, .. } => Some(session),
            Self::Closed | Self::Loading { .. } | Self::Unreadable { .. } => None,
        }
    }

    /// The typed failure the owner published, when the last request failed.
    pub fn failure(&self) -> Option<&Failure> {
        match self {
            Self::Refused { failure, .. } | Self::Unreadable { failure } => Some(failure),
            Self::Closed | Self::Loading { .. } | Self::Observed(_) | Self::Applying { .. } => None,
        }
    }

    /// The edit the owner is applying, when one is in flight.
    pub fn pending_edit(&self) -> Option<&ProxyGroupEdit> {
        match self {
            Self::Applying { edit, .. } => Some(edit),
            _ => None,
        }
    }
}

/// The proxy-group editor's surface-local state.
///
/// The phase is one typed enum and the token is a monotonic counter, so
/// "a request is in flight" and "the last request was refused" can never be
/// combined into a state the product never meant to show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProxyGroupEditor {
    phase: ProxyGroupEditorPhase,
    next_token: u64,
}

impl ProxyGroupEditor {
    /// The editor's typed phase.
    pub fn phase(&self) -> &ProxyGroupEditorPhase {
        &self.phase
    }

    /// Open the editor and start one read.
    ///
    /// The token the read was issued with is returned so the answer can be
    /// matched to it; a stale answer is refused. An editor that is already
    /// open keeps its groups and does not start a second read.
    pub fn open(&mut self) -> Option<u64> {
        if self.phase.is_open() {
            return None;
        }
        let token = self.issue_token();
        self.phase = ProxyGroupEditorPhase::Loading { token };
        Some(token)
    }

    /// Accept exactly the read the owner answered.
    ///
    /// A stale answer is refused: the editor never adopts a readback it did
    /// not ask for.
    pub fn finish_read(
        &mut self,
        token: u64,
        result: Result<ProxyGroupConfigurationSnapshot, Failure>,
    ) -> bool {
        match &self.phase {
            ProxyGroupEditorPhase::Loading { token: current } if *current == token => {}
            _ => return false,
        }
        self.phase = match result {
            Ok(snapshot) => ProxyGroupEditorPhase::Observed(ProxyGroupEditorSession::new(snapshot)),
            Err(failure) => ProxyGroupEditorPhase::Unreadable { failure },
        };
        true
    }

    /// Begin one typed edit, fenced to the observed document identity.
    ///
    /// The token and the identity are returned so the caller can send the
    /// edit with exactly the revision the owner published. An editor without
    /// an observation refuses the edit instead of sending an unfenced one.
    pub fn begin_edit(
        &mut self,
        edit: ProxyGroupEdit,
    ) -> Result<(u64, ProfileDocumentIdentity), Failure> {
        if self.phase.is_pending() {
            return Err(Failure::new(
                ErrorCode::NotReady,
                "the proxy group editor is already waiting for the owner",
                true,
            ));
        }
        let session = match &self.phase {
            ProxyGroupEditorPhase::Observed(session)
            | ProxyGroupEditorPhase::Refused { session, .. } => session.clone(),
            _ => {
                return Err(Failure::new(
                    ErrorCode::NotReady,
                    "the proxy groups have not been observed",
                    true,
                ));
            }
        };
        let identity = session.identity().clone();
        let token = self.issue_token();
        self.phase = ProxyGroupEditorPhase::Applying {
            session,
            token,
            edit,
        };
        Ok((token, identity))
    }

    /// Accept exactly the edit the owner answered.
    ///
    /// A successful answer replaces the observation with the owner's own
    /// readback, so the editor never shows a group the owner did not
    /// publish. The selection follows the edit that was applied.
    pub fn finish_edit(
        &mut self,
        token: u64,
        result: Result<ProxyGroupConfigurationSnapshot, Failure>,
    ) -> bool {
        let (session, edit) = match &self.phase {
            ProxyGroupEditorPhase::Applying {
                session,
                token: current,
                edit,
            } if *current == token => (session.clone(), edit.clone()),
            _ => return false,
        };
        self.phase = match result {
            Ok(snapshot) => {
                let mut next = ProxyGroupEditorSession::new(snapshot);
                next.selection = match &edit {
                    ProxyGroupEdit::Rename { name, .. } => {
                        ProxyGroupEditorSelection::Group { name: name.clone() }
                    }
                    _ => session.selection.clone(),
                };
                next.retain_declared_selection();
                ProxyGroupEditorPhase::Observed(next)
            }
            Err(failure) => ProxyGroupEditorPhase::Refused { session, failure },
        };
        true
    }

    /// Keep a request that never reached the owner as an explicit refusal.
    ///
    /// The groups the owner published stay on screen, so the request can be
    /// adjusted and sent again; an editor without an observation has nothing
    /// to keep and publishes the failure instead.
    pub fn refuse(&mut self, failure: Failure) {
        let session = match &self.phase {
            ProxyGroupEditorPhase::Observed(session)
            | ProxyGroupEditorPhase::Refused { session, .. } => Some(session.clone()),
            _ => None,
        };
        self.phase = match session {
            Some(session) => ProxyGroupEditorPhase::Refused { session, failure },
            None => ProxyGroupEditorPhase::Unreadable { failure },
        };
    }

    /// Select one group the owner published.
    ///
    /// A name the owner never published is not a selection: the editor only
    /// ever points at a group in the owner's readback.
    pub fn select_group(&mut self, name: &str) -> bool {
        let Some(session) = self.session_mut() else {
            return false;
        };
        let declared = session
            .configuration()
            .is_some_and(|configuration| configuration.group(name).is_some());
        if !declared {
            return false;
        }
        session.selection = ProxyGroupEditorSelection::Group {
            name: name.to_owned(),
        };
        true
    }

    /// Start creating a group.
    ///
    /// The new group's policy starts at one the owner says it can create,
    /// so the form never offers a policy the owner would refuse.
    pub fn begin_create(&mut self) -> bool {
        let Some(session) = self.session_mut() else {
            return false;
        };
        let kind = session.editable_kinds().first().cloned();
        let Some(kind) = kind else {
            return false;
        };
        session.draft = ProxyGroupEditorDraft::Create {
            name: String::new(),
            kind,
            member: String::new(),
        };
        true
    }

    /// Replace the name of the group being created.
    pub fn set_create_name(&mut self, name: String) -> bool {
        let Some(session) = self.session_mut() else {
            return false;
        };
        let ProxyGroupEditorDraft::Create { name: current, .. } = &mut session.draft else {
            return false;
        };
        *current = name;
        true
    }

    /// Replace the policy of the group being created.
    ///
    /// A policy the owner cannot express is refused: the owner publishes
    /// the policies it can create, and the form only offers those.
    pub fn set_create_kind(&mut self, kind: ProxyGroupKind) -> bool {
        let Some(session) = self.session_mut() else {
            return false;
        };
        let editable = session
            .configuration()
            .is_some_and(|configuration| configuration.can_edit_kind(&kind));
        if !editable {
            return false;
        }
        let ProxyGroupEditorDraft::Create { kind: current, .. } = &mut session.draft else {
            return false;
        };
        *current = kind;
        true
    }

    /// Replace the first member of the group being created.
    pub fn set_create_member(&mut self, member: String) -> bool {
        let Some(session) = self.session_mut() else {
            return false;
        };
        let ProxyGroupEditorDraft::Create {
            member: current, ..
        } = &mut session.draft
        else {
            return false;
        };
        *current = member;
        true
    }

    /// Start renaming the selected group.
    pub fn begin_rename(&mut self) -> bool {
        let Some(session) = self.session_mut() else {
            return false;
        };
        let Some(name) = session.selection.name().map(str::to_owned) else {
            return false;
        };
        session.draft = ProxyGroupEditorDraft::Rename {
            group: name.clone(),
            name,
        };
        true
    }

    /// Replace the new name of the group being renamed.
    pub fn set_rename(&mut self, name: String) -> bool {
        let Some(session) = self.session_mut() else {
            return false;
        };
        let ProxyGroupEditorDraft::Rename { name: current, .. } = &mut session.draft else {
            return false;
        };
        *current = name;
        true
    }

    /// Start adding a member to the selected group.
    pub fn begin_add_member(&mut self) -> bool {
        let Some(session) = self.session_mut() else {
            return false;
        };
        let Some(group) = session.selection.name().map(str::to_owned) else {
            return false;
        };
        session.draft = ProxyGroupEditorDraft::AddMember {
            group,
            name: String::new(),
        };
        true
    }

    /// Replace the name of the member being added.
    pub fn set_member_name(&mut self, name: String) -> bool {
        let Some(session) = self.session_mut() else {
            return false;
        };
        let ProxyGroupEditorDraft::AddMember { name: current, .. } = &mut session.draft else {
            return false;
        };
        *current = name;
        true
    }

    /// Drop the text the user has typed.
    pub fn cancel_draft(&mut self) -> bool {
        let Some(session) = self.session_mut() else {
            return false;
        };
        if matches!(&session.draft, ProxyGroupEditorDraft::Idle) {
            return false;
        }
        session.draft = ProxyGroupEditorDraft::Idle;
        true
    }

    /// Close the editor.
    pub fn close(&mut self) {
        self.phase = ProxyGroupEditorPhase::Closed;
    }

    fn session_mut(&mut self) -> Option<&mut ProxyGroupEditorSession> {
        match &mut self.phase {
            ProxyGroupEditorPhase::Observed(session) => Some(session),
            ProxyGroupEditorPhase::Refused { session, .. } => Some(session),
            ProxyGroupEditorPhase::Closed
            | ProxyGroupEditorPhase::Loading { .. }
            | ProxyGroupEditorPhase::Applying { .. }
            | ProxyGroupEditorPhase::Unreadable { .. } => None,
        }
    }

    fn issue_token(&mut self) -> u64 {
        self.next_token = self.next_token.saturating_add(1);
        self.next_token
    }
}

#[cfg(test)]
#[path = "../../tests/gui/proxy_group_editor_tests.rs"]
mod tests;
