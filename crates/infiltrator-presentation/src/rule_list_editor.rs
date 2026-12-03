//! One draft, cancellation and source-fence model for either native rules surface.
pub mod interaction;

use infiltrator_contract::rule_document::{
    RuleDefinition, RuleDocumentSnapshot, RuleListCommit, RuleListOperationId, RuleRowId,
};
use infiltrator_contract::rule_edit::{RuleDraft, RuleMoveDirection};
use infiltrator_contract::surface_snapshot::RulesPageSnapshot;
use infiltrator_domain::rules::document::{definitions_from_entries, entries_from_definitions};
use infiltrator_domain::rules::edit::{
    build_custom_rule, move_rule, prepend_rules, toggle_rule_enabled,
};
use infiltrator_domain::rules::game_routing_presets;
use interaction::RuleListInteraction;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::page::{PageData, PageStatus};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_OPERATION: AtomicU64 = AtomicU64::new(1);
static NEXT_ROW: AtomicU64 = AtomicU64::new(1);

fn new_row_id() -> RuleRowId {
    RuleRowId(
        NEXT_ROW
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |value| {
                value.checked_add(1)
            })
            .expect("rule row identity exhausted"),
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleListObservationPhase {
    Unobserved,
    Loading(Failure),
    Ready,
    Failed(Failure),
}

impl Default for RuleListObservationPhase {
    fn default() -> Self {
        Self::Unobserved
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleListSavePhase {
    Idle,
    Submitting(RuleListOperationId),
    AwaitingReadback,
    Failed(Failure),
}

impl Default for RuleListSavePhase {
    fn default() -> Self {
        Self::Idle
    }
}

#[derive(Clone, Debug)]
pub enum RuleListReadback {
    Loading,
    Failed(Failure),
    Missing,
    Observed(RuleDocumentSnapshot),
}

#[derive(Clone, Debug, Default)]
pub struct RuleListEditor {
    pub base: Option<RuleDocumentSnapshot>,
    pub latest: Option<RuleDocumentSnapshot>,
    pub draft: Vec<RuleDefinition>,
    row_ids: Vec<RuleRowId>,
    base_row_indices: HashMap<RuleRowId, usize>,
    observation: RuleListObservationPhase,
    save: RuleListSavePhase,
    interaction: RuleListInteraction,
}

impl RuleListEditor {
    pub fn observation(&self) -> &RuleListObservationPhase {
        &self.observation
    }

    pub fn save_phase(&self) -> &RuleListSavePhase {
        &self.save
    }

    pub fn interaction(&self) -> &RuleListInteraction {
        &self.interaction
    }

    pub fn pending_operation(&self) -> Option<RuleListOperationId> {
        match &self.save {
            RuleListSavePhase::Submitting(operation) => Some(*operation),
            RuleListSavePhase::Idle
            | RuleListSavePhase::AwaitingReadback
            | RuleListSavePhase::Failed(_) => None,
        }
    }

    pub fn is_pending(&self) -> bool {
        matches!(&self.save, RuleListSavePhase::Submitting(_))
    }

    pub fn is_awaiting_readback(&self) -> bool {
        matches!(&self.save, RuleListSavePhase::AwaitingReadback)
    }

    pub fn failure(&self) -> Option<&Failure> {
        match &self.save {
            RuleListSavePhase::Failed(failure) => Some(failure),
            RuleListSavePhase::Idle
            | RuleListSavePhase::Submitting(_)
            | RuleListSavePhase::AwaitingReadback => None,
        }
    }

    pub fn read_failure(&self) -> Option<&Failure> {
        match &self.observation {
            RuleListObservationPhase::Loading(failure)
            | RuleListObservationPhase::Failed(failure) => Some(failure),
            RuleListObservationPhase::Unobserved | RuleListObservationPhase::Ready => None,
        }
    }

    pub fn current_failure(&self) -> Option<&Failure> {
        self.read_failure().or_else(|| self.failure())
    }

    pub fn record_failure(&mut self, failure: Failure) {
        self.save = RuleListSavePhase::Failed(failure);
    }

    pub fn dismiss_failure(&mut self) -> bool {
        if matches!(&self.save, RuleListSavePhase::Failed(_)) {
            self.save = RuleListSavePhase::Idle;
            true
        } else {
            false
        }
    }

    pub fn row_id(&self, index: usize) -> Option<RuleRowId> {
        self.row_ids.get(index).copied()
    }

    pub fn base_row_index(&self, id: RuleRowId) -> Option<usize> {
        self.base_row_indices.get(&id).copied()
    }

    fn reset_row_identities(&mut self) {
        self.row_ids = self.draft.iter().map(|_| new_row_id()).collect();
        self.base_row_indices = self
            .row_ids
            .iter()
            .copied()
            .enumerate()
            .map(|(index, id)| (id, index))
            .collect();
    }

    pub fn row_index(&self, id: RuleRowId) -> Option<usize> {
        self.row_ids.iter().position(|candidate| *candidate == id)
    }

    pub fn can_guide(&self) -> bool {
        !self.is_pending()
            && !self.is_awaiting_readback()
            && self.current_failure().is_some_and(|failure| {
                matches!(
                    failure.code,
                    ErrorCode::Permission | ErrorCode::Authentication
                )
            })
    }

    pub fn observe_page(&mut self, page: &PageData<RulesPageSnapshot>) -> bool {
        let readback = match &page.status {
            PageStatus::Failed { failure } | PageStatus::Unavailable { failure } => {
                RuleListReadback::Failed(failure.clone())
            }
            PageStatus::Loading => RuleListReadback::Loading,
            PageStatus::Ready | PageStatus::Empty => page
                .data
                .as_ref()
                .and_then(|page| page.document.as_ref())
                .cloned()
                .map_or(RuleListReadback::Missing, RuleListReadback::Observed),
        };
        self.observe_readback(readback)
    }

    pub fn dirty(&self) -> bool {
        self.base
            .as_ref()
            .is_some_and(|base| base.rules != definitions_from_entries(&self.draft))
    }

    pub fn source_changed(&self) -> bool {
        self.base
            .as_ref()
            .zip(self.latest.as_ref())
            .is_some_and(|(base, latest)| base.source != latest.source)
    }

    pub fn editable(&self) -> bool {
        self.base.is_some()
            && matches!(&self.observation, RuleListObservationPhase::Ready)
            && !self.is_pending()
            && !self.is_awaiting_readback()
            && !self.source_changed()
    }

    pub fn can_save(&self) -> bool {
        self.editable() && self.dirty() && self.interaction.is_idle()
    }

    pub fn observe_readback(&mut self, readback: RuleListReadback) -> bool {
        let document = match readback {
            RuleListReadback::Loading => {
                let failure = Failure::new(
                    ErrorCode::NotReady,
                    "The current rule source is still loading",
                    true,
                );
                self.observation = RuleListObservationPhase::Loading(failure);
                return false;
            }
            RuleListReadback::Failed(failure) => {
                self.observation = RuleListObservationPhase::Failed(failure);
                return false;
            }
            RuleListReadback::Missing => {
                self.observation = RuleListObservationPhase::Failed(Failure::new(
                    ErrorCode::NotReady,
                    "当前规则文档未被观测到",
                    true,
                ));
                return false;
            }
            RuleListReadback::Observed(document) => document,
        };
        self.observation = RuleListObservationPhase::Ready;
        self.latest = Some(document.clone());
        if self.is_pending() {
            return false;
        }
        if self.is_awaiting_readback() {
            let same_profile = self
                .base
                .as_ref()
                .is_some_and(|base| base.source.profile == document.source.profile);
            if !same_profile {
                self.save = RuleListSavePhase::Failed(Failure::new(
                    ErrorCode::NotReady,
                    "The selected rule profile changed before the saved rules could be observed; retain or discard this draft",
                    true,
                ));
                return false;
            }
            if document.rules != definitions_from_entries(&self.draft) {
                if self
                    .base
                    .as_ref()
                    .is_some_and(|base| base.source != document.source)
                {
                    self.save = RuleListSavePhase::Failed(Failure::new(
                        ErrorCode::NotReady,
                        "The saved rules changed before they could be observed; retain or discard this draft",
                        true,
                    ));
                }
                return false;
            }
            self.save = RuleListSavePhase::Idle;
            return self.adopt(document);
        }
        if self.dirty() {
            return false;
        }
        self.adopt(document)
    }

    fn adopt(&mut self, document: RuleDocumentSnapshot) -> bool {
        if self.base.as_ref() == Some(&document) {
            return false;
        }
        self.draft = entries_from_definitions(&document.rules);
        self.reset_row_identities();
        self.interaction = RuleListInteraction::Idle;
        self.base = Some(document);
        self.save = RuleListSavePhase::Idle;
        true
    }

    pub fn discard(&mut self) -> bool {
        if self.is_pending() || self.is_awaiting_readback() {
            return false;
        }
        let Some(document) = self.latest.clone() else {
            return false;
        };
        self.draft = entries_from_definitions(&document.rules);
        self.reset_row_identities();
        self.interaction = RuleListInteraction::Idle;
        self.base = Some(document);
        self.save = RuleListSavePhase::Idle;
        true
    }

    pub fn toggle(&mut self, id: RuleRowId) -> bool {
        self.editable()
            && self
                .row_index(id)
                .is_some_and(|index| toggle_rule_enabled(&mut self.draft, index))
    }

    pub fn move_rule(&mut self, id: RuleRowId, direction: RuleMoveDirection) -> bool {
        let Some(index) = self.row_index(id) else {
            return false;
        };
        if !self.editable() || !move_rule(&mut self.draft, index, direction) {
            return false;
        }
        let other = match direction {
            RuleMoveDirection::Up => index - 1,
            RuleMoveDirection::Down => index + 1,
        };
        self.row_ids.swap(index, other);
        true
    }

    pub fn remove(&mut self, id: RuleRowId) -> bool {
        let Some(index) = self.row_index(id) else {
            return false;
        };
        if !self.editable() {
            return false;
        }
        self.draft.remove(index);
        self.row_ids.remove(index);
        true
    }

    pub fn prepend(&mut self, entries: impl IntoIterator<Item = RuleDefinition>) -> bool {
        if !self.editable() {
            return false;
        }
        let entries: Vec<_> = entries.into_iter().collect();
        let ids: Vec<_> = entries.iter().map(|_| new_row_id()).collect();
        let changed = prepend_rules(&mut self.draft, entries) > 0;
        self.row_ids.splice(0..0, ids);
        changed
    }

    pub fn add(&mut self, draft: &RuleDraft) -> Result<bool, Failure> {
        let entry = build_custom_rule(draft)
            .map_err(|message| Failure::new(ErrorCode::InvalidInput, message, false))?;
        Ok(self.prepend([entry]))
    }

    pub fn game_presets(&mut self, target: &str) -> bool {
        self.prepend(game_routing_presets(target))
    }

    pub fn begin(&mut self) -> Result<(RuleListOperationId, RuleListCommit), Failure> {
        if !self.can_save() {
            return Err(Failure::new(
                ErrorCode::NotReady,
                "The draft is unavailable, unchanged, busy or belongs to another document",
                true,
            ));
        }
        let token = NEXT_OPERATION
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |value| {
                value.checked_add(1)
            })
            .map_err(|_| {
                Failure::new(
                    ErrorCode::InvalidState,
                    "Rule edit identity exhausted",
                    false,
                )
            })?;
        let operation = RuleListOperationId(token);
        let request = RuleListCommit {
            expected_source: self.base.as_ref().expect("available base").source.clone(),
            rules: definitions_from_entries(&self.draft),
        };
        self.save = RuleListSavePhase::Submitting(operation);
        Ok((operation, request))
    }

    pub fn finish(&mut self, operation: RuleListOperationId, result: Result<(), Failure>) -> bool {
        if self.pending_operation() != Some(operation) {
            return false;
        }
        match result {
            Ok(()) => {
                self.save = RuleListSavePhase::AwaitingReadback;
                if let Some(latest) = self.latest.clone() {
                    self.observe_readback(RuleListReadback::Observed(latest));
                }
            }
            Err(failure) => self.save = RuleListSavePhase::Failed(failure),
        }
        true
    }
}

#[cfg(test)]
#[path = "rule_list_editor_test.rs"]
mod tests;
