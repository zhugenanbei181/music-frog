//! Typed row-level edit, insert and delete interactions for the rule draft.

use super::{NEXT_ROW, RuleListEditor};
use crate::rule_row_projection::rule_row;
use infiltrator_contract::rule_document::{RuleDefinition, RuleRowId};
use infiltrator_contract::rule_edit::RuleDraft;
use infiltrator_domain::rules::edit::{
    DEFAULT_RULE_TARGET, build_custom_rule, is_logical_rule_type,
};
use lurker_core_contract::error::{ErrorCode, Failure};
use std::collections::HashSet;
use std::mem::take;
use std::sync::atomic::Ordering;

/// Typed refusals for row-level draft edits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleListEditError {
    /// The current source is loading, saving, stale, or otherwise read-only.
    NotEditable,
    /// Another modal interaction already owns the editor.
    InteractionBusy,
    /// The row identity no longer exists in the current draft.
    MissingRow(RuleRowId),
    /// An insertion index outside `0..=draft.len()`.
    IndexOutOfBounds { index: usize, len: usize },
    /// The private row-identity vector contains a duplicate.
    DuplicateRowId(RuleRowId),
    /// Draft entries and their row identities no longer have the same length.
    RowIdentityMismatch { rows: usize, identities: usize },
    /// The process-wide row identity counter is exhausted.
    IdentityExhausted,
    /// The existing rule uses syntax the structured draft cannot round-trip.
    UnrepresentableRow(RuleRowId),
    /// The structured draft is invalid for the shared rule builder.
    InvalidDraft(String),
}

impl RuleListEditError {
    /// Convert the typed refusal into the editor's user-facing failure slot.
    pub fn into_failure(self) -> Failure {
        match self {
            Self::NotEditable => Failure::new(
                ErrorCode::InvalidState,
                "The rule draft is unavailable, busy, or belongs to another document",
                true,
            ),
            Self::InteractionBusy => Failure::new(
                ErrorCode::InvalidState,
                "Finish or cancel the current rule interaction first",
                true,
            ),
            Self::MissingRow(id) => Failure::new(
                ErrorCode::InvalidState,
                format!("Rule row {} is no longer present", id.0),
                true,
            ),
            Self::IndexOutOfBounds { index, len } => Failure::new(
                ErrorCode::InvalidInput,
                format!("Rule insertion index {index} is outside 0..={len}"),
                false,
            ),
            Self::DuplicateRowId(id) => Failure::new(
                ErrorCode::InvalidState,
                format!("Rule row identity {} is duplicated", id.0),
                false,
            ),
            Self::RowIdentityMismatch { rows, identities } => Failure::new(
                ErrorCode::InvalidState,
                format!("Rule draft has {rows} rows but {identities} row identities"),
                false,
            ),
            Self::IdentityExhausted => Failure::new(
                ErrorCode::InvalidState,
                "Rule row identity space is exhausted",
                false,
            ),
            Self::UnrepresentableRow(id) => Failure::new(
                ErrorCode::Unsupported,
                format!(
                    "Rule row {} carries parameters that the structured editor cannot preserve; edit it in YAML instead",
                    id.0
                ),
                false,
            ),
            Self::InvalidDraft(message) => Failure::new(ErrorCode::InvalidInput, message, false),
        }
    }
}

/// The one-row editor and delete-confirmation process.
///
/// Each variant owns the facts legal in that stage. There is no separate
/// `is_editing` / `confirming_delete` pair that can disagree.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RuleListInteraction {
    #[default]
    Idle,
    Editing {
        row_id: RuleRowId,
        draft: RuleDraft,
        enabled: bool,
    },
    InsertingAfter {
        anchor: RuleRowId,
        draft: RuleDraft,
    },
    ConfirmingDelete {
        row_id: RuleRowId,
    },
}

impl RuleListInteraction {
    pub fn is_idle(&self) -> bool {
        matches!(self, Self::Idle)
    }
}

fn structured_payload(rule_type: &str, rendered_payload: String) -> String {
    if !is_logical_rule_type(rule_type) {
        return rendered_payload;
    }
    let Some(without_operator) = rendered_payload.strip_prefix(&format!("{rule_type},")) else {
        return rendered_payload;
    };
    if rule_type.eq_ignore_ascii_case("SUB-RULE") {
        return without_operator.to_owned();
    }
    without_operator
        .strip_prefix('(')
        .and_then(|payload| payload.strip_suffix(')'))
        .unwrap_or(without_operator)
        .to_owned()
}

impl RuleListEditor {
    fn validate_row_identities(&self) -> Result<(), RuleListEditError> {
        if self.row_ids.len() != self.draft.len() {
            return Err(RuleListEditError::RowIdentityMismatch {
                rows: self.draft.len(),
                identities: self.row_ids.len(),
            });
        }
        let mut seen = HashSet::with_capacity(self.row_ids.len());
        for id in &self.row_ids {
            if !seen.insert(*id) {
                return Err(RuleListEditError::DuplicateRowId(*id));
            }
        }
        Ok(())
    }

    fn try_new_row_id() -> Result<RuleRowId, RuleListEditError> {
        NEXT_ROW
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |value| {
                value.checked_add(1)
            })
            .map(RuleRowId)
            .map_err(|_| RuleListEditError::IdentityExhausted)
    }

    /// Replace one existing row while preserving its row identity. The caller
    /// supplies the complete replacement entry, including its enabled fact.
    pub fn replace(
        &mut self,
        id: RuleRowId,
        entry: RuleDefinition,
    ) -> Result<bool, RuleListEditError> {
        if !self.editable() {
            return Err(RuleListEditError::NotEditable);
        }
        self.validate_row_identities()?;
        let index = self
            .row_index(id)
            .ok_or(RuleListEditError::MissingRow(id))?;
        if self.draft[index] == entry {
            return Ok(false);
        }
        self.draft[index] = entry;
        Ok(true)
    }

    /// Insert a batch at `index`, where `index == draft.len()` appends. The
    /// whole batch and its fresh identities are prepared before either vector
    /// changes, so a refused insert leaves the draft untouched.
    pub fn insert_at(
        &mut self,
        index: usize,
        entries: impl IntoIterator<Item = RuleDefinition>,
    ) -> Result<usize, RuleListEditError> {
        if !self.editable() {
            return Err(RuleListEditError::NotEditable);
        }
        self.validate_row_identities()?;
        let len = self.draft.len();
        if index > len {
            return Err(RuleListEditError::IndexOutOfBounds { index, len });
        }
        let entries: Vec<_> = entries.into_iter().collect();
        if entries.is_empty() {
            return Ok(0);
        }
        let existing: HashSet<_> = self.row_ids.iter().copied().collect();
        let mut identities = Vec::with_capacity(entries.len());
        for _ in 0..entries.len() {
            let id = Self::try_new_row_id()?;
            if existing.contains(&id) {
                return Err(RuleListEditError::DuplicateRowId(id));
            }
            identities.push(id);
        }
        let inserted = entries.len();
        self.draft.splice(index..index, entries);
        self.row_ids.splice(index..index, identities);
        Ok(inserted)
    }

    fn begin_interaction(&mut self, next: RuleListInteraction) -> Result<(), RuleListEditError> {
        if !self.editable() {
            return Err(RuleListEditError::NotEditable);
        }
        if !self.interaction.is_idle() {
            return Err(RuleListEditError::InteractionBusy);
        }
        self.validate_row_identities()?;
        self.interaction = next;
        Ok(())
    }

    /// Open the structured editor for one row. Rows carrying native trailing
    /// parameters are refused instead of silently dropping those parameters.
    pub fn begin_edit(&mut self, id: RuleRowId) -> Result<(), RuleListEditError> {
        let index = self
            .row_index(id)
            .ok_or(RuleListEditError::MissingRow(id))?;
        let entry = self
            .draft
            .get(index)
            .cloned()
            .ok_or(RuleListEditError::MissingRow(id))?;
        let facts = rule_row(&entry.rule);
        if facts.failure.is_some() || facts.source_ip || facts.no_resolve {
            return Err(RuleListEditError::UnrepresentableRow(id));
        }
        let rule_type = facts.rule_type;
        let payload = structured_payload(&rule_type, facts.payload);
        self.begin_interaction(RuleListInteraction::Editing {
            row_id: id,
            draft: RuleDraft {
                rule_type,
                payload,
                target: facts.target,
            },
            enabled: entry.enabled,
        })
    }

    /// Open a new-rule form anchored after `anchor`.
    pub fn begin_insert_after(&mut self, anchor: RuleRowId) -> Result<(), RuleListEditError> {
        if self.row_index(anchor).is_none() {
            return Err(RuleListEditError::MissingRow(anchor));
        }
        self.begin_interaction(RuleListInteraction::InsertingAfter {
            anchor,
            draft: RuleDraft {
                rule_type: "DOMAIN-SUFFIX".to_owned(),
                payload: String::new(),
                target: DEFAULT_RULE_TARGET.to_owned(),
            },
        })
    }

    /// Arm deletion for one row; the draft does not change until
    /// [`confirm_delete`](Self::confirm_delete).
    pub fn request_delete(&mut self, row_id: RuleRowId) -> Result<(), RuleListEditError> {
        if self.row_index(row_id).is_none() {
            return Err(RuleListEditError::MissingRow(row_id));
        }
        self.begin_interaction(RuleListInteraction::ConfirmingDelete { row_id })
    }

    fn active_draft_mut(&mut self) -> Option<&mut RuleDraft> {
        match &mut self.interaction {
            RuleListInteraction::Editing { draft, .. }
            | RuleListInteraction::InsertingAfter { draft, .. } => Some(draft),
            RuleListInteraction::Idle | RuleListInteraction::ConfirmingDelete { .. } => None,
        }
    }

    pub fn set_interaction_rule_type(&mut self, rule_type: String) -> bool {
        match self.active_draft_mut() {
            Some(draft) => {
                draft.rule_type = rule_type;
                true
            }
            None => false,
        }
    }

    pub fn set_interaction_payload(&mut self, payload: String) -> bool {
        match self.active_draft_mut() {
            Some(draft) => {
                draft.payload = payload;
                true
            }
            None => false,
        }
    }

    pub fn set_interaction_target(&mut self, target: String) -> bool {
        match self.active_draft_mut() {
            Some(draft) => {
                draft.target = target;
                true
            }
            None => false,
        }
    }

    fn rule_entry_from_draft(
        draft: &RuleDraft,
        enabled: bool,
    ) -> Result<RuleDefinition, RuleListEditError> {
        if draft.rule_type.trim().eq_ignore_ascii_case("MATCH") {
            let target = draft.target.trim();
            if target.is_empty() {
                return Err(RuleListEditError::InvalidDraft(
                    "MATCH requires a non-empty outbound target".to_owned(),
                ));
            }
            return Ok(RuleDefinition {
                rule: format!("MATCH,{target}"),
                enabled,
            });
        }
        let mut entry = build_custom_rule(draft).map_err(RuleListEditError::InvalidDraft)?;
        entry.enabled = enabled;
        Ok(entry)
    }

    /// Apply the current edit/insert form. On failure the interaction remains
    /// open with its typed draft intact.
    pub fn apply_interaction(&mut self) -> Result<bool, RuleListEditError> {
        let interaction = take(&mut self.interaction);
        match interaction {
            RuleListInteraction::Idle => Ok(false),
            RuleListInteraction::ConfirmingDelete { row_id } => {
                self.interaction = RuleListInteraction::ConfirmingDelete { row_id };
                Err(RuleListEditError::InteractionBusy)
            }
            RuleListInteraction::Editing {
                row_id,
                draft,
                enabled,
            } => {
                let entry = match Self::rule_entry_from_draft(&draft, enabled) {
                    Ok(entry) => entry,
                    Err(error) => {
                        self.interaction = RuleListInteraction::Editing {
                            row_id,
                            draft,
                            enabled,
                        };
                        return Err(error);
                    }
                };
                match self.replace(row_id, entry) {
                    Ok(changed) => Ok(changed),
                    Err(error) => {
                        self.interaction = RuleListInteraction::Editing {
                            row_id,
                            draft,
                            enabled,
                        };
                        Err(error)
                    }
                }
            }
            RuleListInteraction::InsertingAfter { anchor, draft } => {
                let entry = match Self::rule_entry_from_draft(&draft, true) {
                    Ok(entry) => entry,
                    Err(error) => {
                        self.interaction = RuleListInteraction::InsertingAfter { anchor, draft };
                        return Err(error);
                    }
                };
                let Some(index) = self.row_index(anchor) else {
                    self.interaction = RuleListInteraction::InsertingAfter { anchor, draft };
                    return Err(RuleListEditError::MissingRow(anchor));
                };
                match self.insert_at(index + 1, [entry]) {
                    Ok(inserted) => Ok(inserted > 0),
                    Err(error) => {
                        self.interaction = RuleListInteraction::InsertingAfter { anchor, draft };
                        Err(error)
                    }
                }
            }
        }
    }

    /// Commit the armed deletion through the same row-identity guard.
    pub fn confirm_delete(&mut self) -> Result<bool, RuleListEditError> {
        let row_id = match &self.interaction {
            RuleListInteraction::ConfirmingDelete { row_id } => *row_id,
            RuleListInteraction::Idle
            | RuleListInteraction::Editing { .. }
            | RuleListInteraction::InsertingAfter { .. } => {
                return Err(RuleListEditError::InteractionBusy);
            }
        };
        self.interaction = RuleListInteraction::Idle;
        if !self.editable() {
            self.interaction = RuleListInteraction::ConfirmingDelete { row_id };
            return Err(RuleListEditError::NotEditable);
        }
        if self.remove(row_id) {
            Ok(true)
        } else {
            self.interaction = RuleListInteraction::ConfirmingDelete { row_id };
            Err(RuleListEditError::MissingRow(row_id))
        }
    }

    pub fn cancel_interaction(&mut self) -> bool {
        if self.interaction.is_idle() {
            return false;
        }
        self.interaction = RuleListInteraction::Idle;
        true
    }
}
