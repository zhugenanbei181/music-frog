//! Bounded, per-app memory for unsent YAML. Never store a write authorization.

use crate::store::NshHost;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::profile_document_identity::ProfileWorkspaceIdentity;
use nsh_core::prelude::*;
use std::cell::RefCell;
use std::sync::Weak;

const MAX_DRAFTS: usize = 8;
const MAX_DRAFT_SIZE: usize = 1024 * 1024;

#[derive(Clone)]
pub(super) struct Key {
    pub(super) host: Weak<dyn NshHost>,
    pub(super) scope: CoreScope,
    pub(super) workspace: ProfileWorkspaceIdentity,
}

impl PartialEq for Key {
    fn eq(&self, other: &Self) -> bool {
        self.same_document(other)
    }
}

impl Eq for Key {}

impl Key {
    fn same_origin(&self, other: &Self) -> bool {
        self.scope == other.scope && Weak::ptr_eq(&self.host, &other.host)
    }

    pub(super) fn same_document(&self, other: &Self) -> bool {
        self.same_origin(other) && self.workspace == other.workspace
    }
}

// The raw draft lives only in this UI's memory, never in a derived Debug or
// persisted structure. Do not evict a different, still unsent document.
#[derive(Default)]
struct Drafts {
    entries: Vec<(Key, String)>,
}

pub(super) fn restore(key: &Key) -> Option<String> {
    let mut draft = None;
    global::<RefCell<Drafts>>().with_untracked(|drafts| {
        let mut drafts = drafts.borrow_mut();
        drafts.entries.retain(|(old, _)| old.same_origin(key));
        draft = drafts
            .entries
            .iter()
            .find(|(old, _)| old.same_document(key))
            .map(|(_, text)| text.clone());
    });
    draft
}

pub(super) fn retain(key: &Key, text: &str) -> bool {
    let mut kept = false;
    global::<RefCell<Drafts>>().with_untracked(|drafts| {
        let mut drafts = drafts.borrow_mut();
        drafts
            .entries
            .retain(|(old, _)| !old.same_document(key) && old.same_origin(key));
        if text.len() <= MAX_DRAFT_SIZE && drafts.entries.len() < MAX_DRAFTS {
            drafts.entries.push((key.clone(), text.to_owned()));
            kept = true;
        }
    });
    kept
}

pub(super) fn forget(key: &Key) {
    global::<RefCell<Drafts>>().with_untracked(|drafts| {
        let mut drafts = drafts.borrow_mut();
        drafts.entries.retain(|(old, _)| !old.same_document(key));
    });
}
