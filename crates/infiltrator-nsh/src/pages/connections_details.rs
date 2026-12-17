//! A read-only detail selection belongs to one observed live connection.
//! Sorting, filtering and transport failures are not removal evidence.

use super::close::{observed_rows, same_activation};
use crate::store;
use infiltrator_contract::surface_snapshot::{ConnectionSnapshot, SurfaceSnapshot};
use lurker_core_contract::identity::CoreScope;
use nsh_core::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DetailKey {
    scope: Option<CoreScope>,
    id: String,
    start: String,
}

impl DetailKey {
    pub(super) fn rendered(scope: Option<&CoreScope>, row: &ConnectionSnapshot) -> Self {
        // Details remain readable without a Close capability (or without
        // an actionable start). Use what the owner actually observed.
        Self {
            scope: scope.cloned(),
            id: row.id.clone(),
            start: row.start.clone(),
        }
    }

    fn same_scope(&self, current: Option<&CoreScope>) -> bool {
        match (self.scope.as_ref(), current) {
            (Some(selected), Some(current)) => same_activation(selected, current),
            (None, None) => true,
            _ => false,
        }
    }

    fn matches_row(&self, row: &ConnectionSnapshot) -> bool {
        self.id == row.id && self.start == row.start
    }

    pub(super) fn matches(&self, other: &Self) -> bool {
        self.same_scope(other.scope.as_ref()) && self.id == other.id && self.start == other.start
    }

    fn retain(&self, snapshot: Option<&SurfaceSnapshot>) -> bool {
        let Some(snapshot) = snapshot else {
            return true;
        };
        let scope = snapshot.core.scope();
        let rows = observed_rows(snapshot);
        if scope.is_none() && rows.is_none() {
            // An observation with neither an owner nor live rows cannot
            // establish that the selected connection disappeared.
            return true;
        }
        self.same_scope(scope.as_ref())
            && rows.is_none_or(|rows| rows.iter().any(|row| self.matches_row(row)))
    }

    pub(super) fn observed(&self, snapshot: Option<&SurfaceSnapshot>) -> bool {
        snapshot.is_some_and(|snapshot| {
            self.same_scope(snapshot.core.scope().as_ref())
                && observed_rows(snapshot)
                    .is_some_and(|rows| rows.iter().any(|row| self.matches_row(row)))
        })
    }
}

/// Reconcile against the raw observed list, even when the view is filtered
/// or its presentation is paused. Frozen rows themselves never change.
pub(super) fn selection() -> Signal<Option<DetailKey>> {
    let selected = signal(None::<DetailKey>);
    effect(move || {
        let retire = store::read(|snapshot| {
            selected.with_untracked(|selection| {
                selection.as_ref().is_some_and(|key| !key.retain(snapshot))
            })
        });
        if retire {
            selected.set(None);
        }
    });
    selected
}
