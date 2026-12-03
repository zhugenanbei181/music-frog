//! Typed proxy-group editor commands against the profile document owner.
//!
//! The surface owns no proxy-group rule. Every gesture is turned into one
//! typed [`ProxyGroupEdit`], the contract's own validator checks it against
//! the groups the owner published, and the owner applies it against the
//! document revision the surface observed. The owner's readback — never a
//! local guess — is what the editor shows afterwards.

use super::profile_apply::runtime_access;
use crate::state::AppState;
use crate::state::proxy_group_editor::ProxyGroupEditorDraft;
use crate::types::message::bus::Message;
use crate::types::message::proxy_group_editor_intent::{
    ProxyGroupEditorIntent, ProxyGroupMemberMove,
};
use iced::Task;
use infiltrator_application::configuration_application::ConfigurationApplication;
use infiltrator_application::proxy_group_application::ProxyGroupApplication;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::proxy_group::{ProxyGroupEdit, ProxyGroupKind, ProxyGroupMember};

impl AppState {
    /// The proxy-group editor slice of the core message chain.
    ///
    /// Unmatched messages fall through to the next domain in the
    /// [`crate::update::core`] chain.
    pub(super) fn update_core_proxy_group_editor(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::ProxyGroupEditor(intent) => self.update_proxy_group_editor(intent),
            other => self.update_core_runtime_config(other),
        }
    }

    /// Route one typed proxy-group editor intent.
    pub(super) fn update_proxy_group_editor(
        &mut self,
        intent: ProxyGroupEditorIntent,
    ) -> Task<Message> {
        match intent {
            ProxyGroupEditorIntent::Open => self.open_proxy_group_editor(),
            ProxyGroupEditorIntent::Close => {
                self.runtime.proxy_group_editor.close();
                Task::none()
            }
            ProxyGroupEditorIntent::SelectGroup(name) => {
                self.runtime.proxy_group_editor.select_group(&name);
                Task::none()
            }
            ProxyGroupEditorIntent::BeginCreate => {
                self.runtime.proxy_group_editor.begin_create();
                Task::none()
            }
            ProxyGroupEditorIntent::SetCreateName(name) => {
                self.runtime.proxy_group_editor.set_create_name(name);
                Task::none()
            }
            ProxyGroupEditorIntent::SetCreateKind(kind) => {
                self.runtime.proxy_group_editor.set_create_kind(kind);
                Task::none()
            }
            ProxyGroupEditorIntent::SetCreateMember(member) => {
                self.runtime.proxy_group_editor.set_create_member(member);
                Task::none()
            }
            ProxyGroupEditorIntent::SubmitCreate => self.submit_proxy_group_create(),
            ProxyGroupEditorIntent::BeginRename => {
                self.runtime.proxy_group_editor.begin_rename();
                Task::none()
            }
            ProxyGroupEditorIntent::SetRename(name) => {
                self.runtime.proxy_group_editor.set_rename(name);
                Task::none()
            }
            ProxyGroupEditorIntent::SubmitRename => self.submit_proxy_group_rename(),
            ProxyGroupEditorIntent::ChangeKind(kind) => self.submit_proxy_group_kind(kind),
            ProxyGroupEditorIntent::BeginAddMember => {
                self.runtime.proxy_group_editor.begin_add_member();
                Task::none()
            }
            ProxyGroupEditorIntent::SetMemberName(name) => {
                self.runtime.proxy_group_editor.set_member_name(name);
                Task::none()
            }
            ProxyGroupEditorIntent::SubmitAddMember => self.submit_proxy_group_add_member(),
            ProxyGroupEditorIntent::RemoveMember(member) => {
                let Some(group) = self.selected_proxy_group() else {
                    return Task::none();
                };
                self.submit_proxy_group_edit(ProxyGroupEdit::RemoveMember { group, member })
            }
            ProxyGroupEditorIntent::MoveMember { member, direction } => {
                self.submit_proxy_group_move(member, direction)
            }
            ProxyGroupEditorIntent::DeleteGroup => {
                let Some(group) = self.selected_proxy_group() else {
                    return Task::none();
                };
                self.submit_proxy_group_edit(ProxyGroupEdit::Delete { group })
            }
            ProxyGroupEditorIntent::CancelDraft => {
                self.runtime.proxy_group_editor.cancel_draft();
                Task::none()
            }
            ProxyGroupEditorIntent::ReadFinished { token, result } => {
                self.runtime.proxy_group_editor.finish_read(token, result);
                Task::none()
            }
            ProxyGroupEditorIntent::Applied { token, result } => {
                self.runtime.proxy_group_editor.finish_edit(token, result);
                Task::none()
            }
        }
    }

    /// The proxy-group use case over the same profile owner as the Core.
    ///
    /// The owner comes from the desktop product session, so the editor reads
    /// and commits the same engine-scoped document the Core owns.
    fn proxy_group_application(&self) -> Result<ProxyGroupApplication, Failure> {
        let profiles = self.profiles().into_result()?;
        Ok(ConfigurationApplication::from_profile_application(profiles).proxy_group_application())
    }

    /// Open the editor and ask the owner for the declared groups.
    fn open_proxy_group_editor(&mut self) -> Task<Message> {
        let Some(token) = self.runtime.proxy_group_editor.open() else {
            return Task::none();
        };
        let application = match self.proxy_group_application() {
            Ok(application) => application,
            Err(failure) => {
                self.runtime
                    .proxy_group_editor
                    .finish_read(token, Err(failure));
                return Task::none();
            }
        };
        Task::perform(async move { application.read().await }, move |result| {
            Message::ProxyGroupEditor(ProxyGroupEditorIntent::ReadFinished { token, result })
        })
    }

    /// The group the editor is working on, exactly as the owner published it.
    fn selected_proxy_group(&self) -> Option<String> {
        self.runtime
            .proxy_group_editor
            .phase()
            .session()?
            .selection()
            .name()
            .map(str::to_owned)
    }

    /// The name, policy and first member the user typed for a new group.
    fn proxy_group_create_draft(&self) -> Option<(String, ProxyGroupKind, String)> {
        match self.runtime.proxy_group_editor.phase().session()?.draft() {
            ProxyGroupEditorDraft::Create { name, kind, member } => {
                Some((name.clone(), kind.clone(), member.clone()))
            }
            ProxyGroupEditorDraft::Idle
            | ProxyGroupEditorDraft::Rename { .. }
            | ProxyGroupEditorDraft::AddMember { .. } => None,
        }
    }

    /// Send the new group to the owner.
    fn submit_proxy_group_create(&mut self) -> Task<Message> {
        let Some((name, kind, member)) = self.proxy_group_create_draft() else {
            return Task::none();
        };
        let member = match ProxyGroupMember::new(member) {
            Ok(member) => member,
            Err(error) => return self.refuse_proxy_group_edit(error.to_string()),
        };
        self.submit_proxy_group_edit(ProxyGroupEdit::Create {
            name,
            kind,
            members: vec![member],
        })
    }

    /// The group and the new name the user typed.
    fn proxy_group_rename_draft(&self) -> Option<(String, String)> {
        match self.runtime.proxy_group_editor.phase().session()?.draft() {
            ProxyGroupEditorDraft::Rename { group, name } => Some((group.clone(), name.clone())),
            ProxyGroupEditorDraft::Idle
            | ProxyGroupEditorDraft::Create { .. }
            | ProxyGroupEditorDraft::AddMember { .. } => None,
        }
    }

    /// Send the new name of a group to the owner.
    fn submit_proxy_group_rename(&mut self) -> Task<Message> {
        let Some((group, name)) = self.proxy_group_rename_draft() else {
            return Task::none();
        };
        self.submit_proxy_group_edit(ProxyGroupEdit::Rename { group, name })
    }

    /// The group and the member name the user typed.
    fn proxy_group_add_member_draft(&self) -> Option<(String, String)> {
        match self.runtime.proxy_group_editor.phase().session()?.draft() {
            ProxyGroupEditorDraft::AddMember { group, name } => Some((group.clone(), name.clone())),
            ProxyGroupEditorDraft::Idle
            | ProxyGroupEditorDraft::Create { .. }
            | ProxyGroupEditorDraft::Rename { .. } => None,
        }
    }

    /// Send the new member of a group to the owner.
    fn submit_proxy_group_add_member(&mut self) -> Task<Message> {
        let Some((group, name)) = self.proxy_group_add_member_draft() else {
            return Task::none();
        };
        let member = match ProxyGroupMember::new(name) {
            Ok(member) => member,
            Err(error) => return self.refuse_proxy_group_edit(error.to_string()),
        };
        self.submit_proxy_group_edit(ProxyGroupEdit::AddMember { group, member })
    }

    /// Send a new policy for the selected group to the owner.
    fn submit_proxy_group_kind(&mut self, kind: ProxyGroupKind) -> Task<Message> {
        let Some(group) = self.selected_proxy_group() else {
            return Task::none();
        };
        self.submit_proxy_group_edit(ProxyGroupEdit::ChangeKind { group, kind })
    }

    /// Send one member move to the owner.
    ///
    /// The target position is resolved against the owner's readback: the
    /// surface states the direction, the owner owns the order.
    fn submit_proxy_group_move(
        &mut self,
        member: String,
        direction: ProxyGroupMemberMove,
    ) -> Task<Message> {
        let Some(group) = self.selected_proxy_group() else {
            return Task::none();
        };
        let Some(session) = self.runtime.proxy_group_editor.phase().session() else {
            return Task::none();
        };
        let Some(configuration) = session.configuration() else {
            return Task::none();
        };
        let Some(declared) = configuration.group(&group) else {
            return Task::none();
        };
        let Some(position) = declared
            .members
            .iter()
            .position(|owned| owned.name() == member)
        else {
            return Task::none();
        };
        let to_index = match direction {
            ProxyGroupMemberMove::Up => match position.checked_sub(1) {
                Some(index) => index,
                None => return Task::none(),
            },
            ProxyGroupMemberMove::Down => {
                let index = position + 1;
                if index >= declared.members.len() {
                    return Task::none();
                }
                index
            }
        };
        self.submit_proxy_group_edit(ProxyGroupEdit::MoveMember {
            group,
            member,
            to_index,
        })
    }

    /// Keep a request the owner never saw as an explicit refusal.
    fn refuse_proxy_group_edit(&mut self, reason: String) -> Task<Message> {
        self.runtime.proxy_group_editor.refuse(Failure::new(
            ErrorCode::InvalidInput,
            reason,
            false,
        ));
        Task::none()
    }

    /// Send one typed edit to the owner, fenced to the observed revision.
    fn submit_proxy_group_edit(&mut self, edit: ProxyGroupEdit) -> Task<Message> {
        if self.runtime.proxy_group_editor.phase().is_pending() {
            return Task::none();
        }
        let Some(session) = self.runtime.proxy_group_editor.phase().session() else {
            return Task::none();
        };
        let Some(configuration) = session.configuration() else {
            return Task::none();
        };
        // The contract's own rule decides whether the edit is legal; the
        // owner applies the same rule against the document it still holds.
        let refusal = edit.validate(configuration).err();
        if let Some(error) = refusal {
            return self.refuse_proxy_group_edit(error.to_string());
        }
        let (token, expected) = match self.runtime.proxy_group_editor.begin_edit(edit.clone()) {
            Ok(pending) => pending,
            Err(failure) => {
                self.runtime.proxy_group_editor.refuse(failure);
                return Task::none();
            }
        };
        let application = match self.proxy_group_application() {
            Ok(application) => application,
            Err(failure) => {
                self.runtime
                    .proxy_group_editor
                    .finish_edit(token, Err(failure));
                return Task::none();
            }
        };
        let runtime = runtime_access(self.runtime.runtime.clone());
        Task::perform(
            async move { application.apply(runtime, &expected, edit).await },
            move |result| {
                Message::ProxyGroupEditor(ProxyGroupEditorIntent::Applied { token, result })
            },
        )
    }
}
