//! Engine-neutral proxy-group configuration contract.
//!
//! A *proxy group* is the one concept Mihomo (`proxy-groups`) and sing-box
//! (`outbounds` of type `selector`/`urltest`) both express: a named
//! collection of outbound members plus the policy that picks one of them.
//! This module owns that shared vocabulary so one editor can drive both
//! engines without inventing a second model per engine.
//!
//! The contract is deliberately *document-level*: the groups are the ones a
//! profile document declares, not the collections a running core happens to
//! publish at runtime. The runtime inventory is
//! [`crate::outbound::inventory`]; the editor owns the declaration.
//!
//! Every multi-stage fact is an explicit enum: the policy of a group, the
//! observation state of a configuration and the edit transitions. No boolean
//! encodes a stage, and the edit transitions are a closed enum so an illegal
//! move cannot be spelled.

use crate::error::Failure;
use crate::outbound::inventory::OutboundGroupVisibility;
use crate::profile_document_identity::ProfileDocumentIdentity;
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt::{self, Display, Formatter};

/// The policy a proxy group declares for picking one of its members.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyGroupKind {
    /// The user picks one member by hand.
    Select,
    /// The engine measures the members and picks the fastest one.
    UrlTest,
    /// The engine picks the first member that answers.
    Fallback,
    /// The engine spreads traffic over the healthy members.
    LoadBalance,
    /// The engine chains the members in order.
    Relay,
    /// A policy the engine declared that this contract does not model.
    EngineSpecific {
        /// The engine-native policy name.
        engine_value: String,
    },
}

impl ProxyGroupKind {
    /// The neutral name of this policy.
    ///
    /// The name is the shared vocabulary, not a wire value: every adapter
    /// maps it to the spelling its own format uses (`url-test` in Mihomo,
    /// `urltest` in sing-box).
    pub fn canonical_name(&self) -> &str {
        match self {
            Self::Select => "select",
            Self::UrlTest => "url-test",
            Self::Fallback => "fallback",
            Self::LoadBalance => "load-balance",
            Self::Relay => "relay",
            Self::EngineSpecific { engine_value } => engine_value,
        }
    }

    /// Whether this policy is one a user can pick in an editor.
    ///
    /// An engine-specific policy is still readable and renameable, but the
    /// editor cannot offer it as a choice because the contract does not know
    /// what it does.
    pub const fn is_known(&self) -> bool {
        !matches!(self, Self::EngineSpecific { .. })
    }
}

impl Display for ProxyGroupKind {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.canonical_name())
    }
}

/// One member reference inside a proxy group.
///
/// A member is referenced by the name the profile document uses, not by an
/// engine identity: the declaration is the source of truth, and the runtime
/// inventory is a different observation.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProxyGroupMember {
    /// The member name exactly as the profile document references it.
    pub name: String,
}

impl ProxyGroupMember {
    /// Builds a member reference.
    ///
    /// Fails with [`ProxyGroupEditError::InvalidMemberName`] for a blank name
    /// or a name that carries control characters.
    pub fn new(name: impl Into<String>) -> Result<Self, ProxyGroupEditError> {
        let name = name.into();
        if !valid_reference(&name) {
            return Err(ProxyGroupEditError::InvalidMemberName(name));
        }
        Ok(Self { name })
    }

    /// Borrows the member name.
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// One proxy group as a profile document declares it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProxyGroupDefinition {
    /// The group name; unique inside one document.
    pub name: String,
    /// The policy the group declares for picking one of its members.
    pub kind: ProxyGroupKind,
    /// The ordered member references of the group.
    pub members: Vec<ProxyGroupMember>,
    /// Whether the document declares the group hidden.
    pub hidden: OutboundGroupVisibility,
}

impl ProxyGroupDefinition {
    /// Builds a group declaration.
    ///
    /// Fails with [`ProxyGroupEditError::InvalidGroupName`] for a blank group
    /// name or a name that carries control characters.
    pub fn new(
        name: impl Into<String>,
        kind: ProxyGroupKind,
        members: Vec<ProxyGroupMember>,
    ) -> Result<Self, ProxyGroupEditError> {
        let name = name.into();
        if !valid_reference(&name) {
            return Err(ProxyGroupEditError::InvalidGroupName(name));
        }
        Ok(Self {
            name,
            kind,
            members,
            hidden: OutboundGroupVisibility::Visible,
        })
    }
}

/// The proxy groups one document declares.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProxyGroupConfiguration {
    /// Every declared group, in document order.
    pub groups: Vec<ProxyGroupDefinition>,
    /// The outbound names the document declares, in document order.
    ///
    /// These are the members a group can take. A group may also contain
    /// another group, so a candidate list is the document's whole outbound
    /// namespace and not only the groups.
    pub member_candidates: Vec<ProxyGroupMember>,
    /// The policies this backend can create a group with.
    ///
    /// A backend that cannot express a policy at all does not list it, so a
    /// surface never offers a choice the owner would reject.
    pub editable_kinds: Vec<ProxyGroupKind>,
}

impl ProxyGroupConfiguration {
    /// Borrows the group with this name, when the document declares one.
    pub fn group(&self, name: &str) -> Option<&ProxyGroupDefinition> {
        self.groups.iter().find(|group| group.name == name)
    }

    /// Borrows every declared group name, in document order.
    pub fn group_names(&self) -> Vec<&str> {
        self.groups
            .iter()
            .map(|group| group.name.as_str())
            .collect()
    }

    /// Whether this backend can create a group with this policy.
    pub fn can_edit_kind(&self, kind: &ProxyGroupKind) -> bool {
        self.editable_kinds.contains(kind)
    }

    /// Whether the document declares this name as a member candidate.
    pub fn has_member_candidate(&self, name: &str) -> bool {
        self.member_candidates
            .iter()
            .any(|candidate| candidate.name == name)
    }
}

/// The observation state of one document's proxy groups.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyGroupConfigurationState {
    /// The proxy groups have not been observed yet.
    Unknown,
    /// The proxy groups were observed.
    Ready {
        /// The declared groups.
        configuration: ProxyGroupConfiguration,
    },
    /// The document format cannot express proxy groups.
    Unsupported,
    /// Reading the proxy groups failed.
    Failed {
        /// The typed reason the read failed.
        failure: Failure,
    },
}

/// The proxy groups of one profile document, fenced to its identity.
///
/// The identity carries the document's compare-and-swap revision, so a
/// surface that binds a draft to this snapshot can prove that the draft was
/// made against the document the owner still holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProxyGroupConfigurationSnapshot {
    identity: ProfileDocumentIdentity,
    state: ProxyGroupConfigurationState,
}

impl ProxyGroupConfigurationSnapshot {
    /// Builds a snapshot for one document identity.
    pub const fn new(
        identity: ProfileDocumentIdentity,
        state: ProxyGroupConfigurationState,
    ) -> Self {
        Self { identity, state }
    }

    /// The identity of the document the groups were read from.
    pub const fn identity(&self) -> &ProfileDocumentIdentity {
        &self.identity
    }

    /// The observed state of the proxy groups.
    pub const fn state(&self) -> &ProxyGroupConfigurationState {
        &self.state
    }

    /// Borrows the observed configuration, when the groups were observed.
    pub fn configuration(&self) -> Option<&ProxyGroupConfiguration> {
        match &self.state {
            ProxyGroupConfigurationState::Ready { configuration } => Some(configuration),
            ProxyGroupConfigurationState::Unknown
            | ProxyGroupConfigurationState::Unsupported
            | ProxyGroupConfigurationState::Failed { .. } => None,
        }
    }

    /// Consumes the snapshot and returns the observed configuration.
    pub fn into_configuration(self) -> Option<ProxyGroupConfiguration> {
        match self.state {
            ProxyGroupConfigurationState::Ready { configuration } => Some(configuration),
            ProxyGroupConfigurationState::Unknown
            | ProxyGroupConfigurationState::Unsupported
            | ProxyGroupConfigurationState::Failed { .. } => None,
        }
    }
}

/// One typed transition of a proxy-group configuration.
///
/// The transitions are the whole legal vocabulary of the editor: an adapter
/// and the application both validate an edit against the observed
/// configuration before any byte is written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyGroupEdit {
    /// Create a group with a name, a policy and its first members.
    Create {
        /// The new group's name.
        name: String,
        /// The new group's policy.
        kind: ProxyGroupKind,
        /// The new group's first members, in order.
        members: Vec<ProxyGroupMember>,
    },
    /// Rename one group.
    Rename {
        /// The group to rename.
        group: String,
        /// The new group name.
        name: String,
    },
    /// Change the policy of one group.
    ChangeKind {
        /// The group whose policy changes.
        group: String,
        /// The new policy.
        kind: ProxyGroupKind,
    },
    /// Append one member to a group.
    AddMember {
        /// The group that gains the member.
        group: String,
        /// The member to append.
        member: ProxyGroupMember,
    },
    /// Remove one member from a group.
    RemoveMember {
        /// The group that loses the member.
        group: String,
        /// The member to remove.
        member: String,
    },
    /// Move one member to another position inside its group.
    MoveMember {
        /// The group that owns the member.
        group: String,
        /// The member to move.
        member: String,
        /// The zero-based position the member moves to.
        to_index: usize,
    },
    /// Delete one group.
    Delete {
        /// The group to delete.
        group: String,
    },
}

impl ProxyGroupEdit {
    /// The existing group this edit targets, when it targets one.
    pub fn target_group(&self) -> Option<&str> {
        match self {
            Self::Create { .. } => None,
            Self::Rename { group, .. }
            | Self::ChangeKind { group, .. }
            | Self::AddMember { group, .. }
            | Self::RemoveMember { group, .. }
            | Self::MoveMember { group, .. }
            | Self::Delete { group } => Some(group),
        }
    }

    /// Validate this edit against the configuration the caller observed.
    ///
    /// The rules are the shared ones both engines accept: a group name is
    /// unique and non-blank, a member name is non-blank, a member appears at
    /// most once per group, and a policy change only targets a policy the
    /// backend can express.
    pub fn validate(
        &self,
        configuration: &ProxyGroupConfiguration,
    ) -> Result<(), ProxyGroupEditError> {
        match self {
            Self::Create {
                name,
                kind,
                members,
            } => {
                validate_group_name(name)?;
                if configuration.groups.iter().any(|group| &group.name == name) {
                    return Err(ProxyGroupEditError::GroupAlreadyExists(name.clone()));
                }
                if !configuration.can_edit_kind(kind) {
                    return Err(ProxyGroupEditError::UnsupportedKind(
                        kind.canonical_name().to_owned(),
                    ));
                }
                validate_members(name, members)?;
                Ok(())
            }
            Self::Rename { group, name } => {
                let group = find_group(configuration, group)?;
                validate_group_name(name)?;
                if &group.name != name
                    && configuration.groups.iter().any(|other| &other.name == name)
                {
                    return Err(ProxyGroupEditError::GroupAlreadyExists(name.clone()));
                }
                Ok(())
            }
            Self::ChangeKind { group, kind } => {
                find_group(configuration, group)?;
                if !configuration.can_edit_kind(kind) {
                    return Err(ProxyGroupEditError::UnsupportedKind(
                        kind.canonical_name().to_owned(),
                    ));
                }
                Ok(())
            }
            Self::AddMember { group, member } => {
                let group = find_group(configuration, group)?;
                if !valid_reference(&member.name) {
                    return Err(ProxyGroupEditError::InvalidMemberName(member.name.clone()));
                }
                if group.members.iter().any(|owned| owned == member) {
                    return Err(ProxyGroupEditError::DuplicateMember {
                        group: group.name.clone(),
                        member: member.name.clone(),
                    });
                }
                Ok(())
            }
            Self::RemoveMember { group, member } => {
                let group = find_group(configuration, group)?;
                if !group.members.iter().any(|owned| owned.name == *member) {
                    return Err(ProxyGroupEditError::UnknownMember {
                        group: group.name.clone(),
                        member: member.clone(),
                    });
                }
                Ok(())
            }
            Self::MoveMember {
                group,
                member,
                to_index,
            } => {
                let group = find_group(configuration, group)?;
                if !group.members.iter().any(|owned| owned.name == *member) {
                    return Err(ProxyGroupEditError::UnknownMember {
                        group: group.name.clone(),
                        member: member.clone(),
                    });
                }
                if *to_index >= group.members.len() {
                    return Err(ProxyGroupEditError::MemberIndexOutOfRange {
                        group: group.name.clone(),
                        index: *to_index,
                        len: group.members.len(),
                    });
                }
                Ok(())
            }
            Self::Delete { group } => {
                find_group(configuration, group)?;
                Ok(())
            }
        }
    }
}

/// Why a typed proxy-group edit was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProxyGroupEditError {
    /// The group name was blank or carried control characters.
    InvalidGroupName(String),
    /// The member name was blank or carried control characters.
    InvalidMemberName(String),
    /// A group with this name already exists.
    GroupAlreadyExists(String),
    /// The group does not exist.
    UnknownGroup(String),
    /// The member already belongs to the group.
    DuplicateMember {
        /// The group that already owns the member.
        group: String,
        /// The member that is already a member.
        member: String,
    },
    /// The member does not belong to the group.
    UnknownMember {
        /// The group that was asked to change.
        group: String,
        /// The member that is not part of the group.
        member: String,
    },
    /// The target position is outside the group's member list.
    MemberIndexOutOfRange {
        /// The group that was asked to change.
        group: String,
        /// The requested position.
        index: usize,
        /// The number of members the group has.
        len: usize,
    },
    /// The backend cannot express this policy.
    UnsupportedKind(String),
}

impl Display for ProxyGroupEditError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidGroupName(name) => {
                write!(formatter, "proxy group name {name:?} is not a usable name")
            }
            Self::InvalidMemberName(name) => {
                write!(
                    formatter,
                    "proxy group member {name:?} is not a usable name"
                )
            }
            Self::GroupAlreadyExists(name) => {
                write!(formatter, "proxy group {name:?} already exists")
            }
            Self::UnknownGroup(name) => write!(formatter, "proxy group {name:?} does not exist"),
            Self::DuplicateMember { group, member } => write!(
                formatter,
                "proxy group {group:?} already contains member {member:?}"
            ),
            Self::UnknownMember { group, member } => write!(
                formatter,
                "proxy group {group:?} does not contain member {member:?}"
            ),
            Self::MemberIndexOutOfRange { group, index, len } => write!(
                formatter,
                "proxy group {group:?} has {len} members; index {index} is out of range"
            ),
            Self::UnsupportedKind(kind) => {
                write!(
                    formatter,
                    "proxy group policy {kind:?} cannot be edited here"
                )
            }
        }
    }
}

impl Error for ProxyGroupEditError {}

fn find_group<'a>(
    configuration: &'a ProxyGroupConfiguration,
    name: &str,
) -> Result<&'a ProxyGroupDefinition, ProxyGroupEditError> {
    configuration
        .group(name)
        .ok_or_else(|| ProxyGroupEditError::UnknownGroup(name.to_owned()))
}

fn validate_group_name(name: &str) -> Result<(), ProxyGroupEditError> {
    if valid_reference(name) {
        Ok(())
    } else {
        Err(ProxyGroupEditError::InvalidGroupName(name.to_owned()))
    }
}

fn validate_members(group: &str, members: &[ProxyGroupMember]) -> Result<(), ProxyGroupEditError> {
    for member in members {
        if !valid_reference(&member.name) {
            return Err(ProxyGroupEditError::InvalidMemberName(member.name.clone()));
        }
    }
    for (index, member) in members.iter().enumerate() {
        if members[index + 1..].iter().any(|other| other == member) {
            return Err(ProxyGroupEditError::DuplicateMember {
                group: group.to_owned(),
                member: member.name.clone(),
            });
        }
    }
    Ok(())
}

fn valid_reference(value: &str) -> bool {
    !value.trim().is_empty() && !value.chars().any(char::is_control)
}

#[cfg(test)]
#[path = "proxy_group_tests.rs"]
mod tests;
