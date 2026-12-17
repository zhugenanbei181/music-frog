//! A cross-page review still belongs to one opening, surface host and Core.

use crate::pages::workspace_status::ready;
use crate::store::{self, NshHost};
use infiltrator_contract::snapshot_restore::SnapshotRestoreTarget;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::snapshot_restore_workbench::{
    RestorePending, SnapshotRestoreWorkbench,
};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::page::PageStatus;
use nsh_core::prelude::*;
use std::sync::Weak;

#[derive(Clone, Copy)]
pub(in crate::pages) enum HistorySource {
    Editor,
    Sync,
}

impl HistorySource {
    fn contains(self, snapshot: &SurfaceSnapshot, target: &SnapshotRestoreTarget) -> bool {
        match self {
            Self::Editor => {
                ready(&snapshot.pages.profiles).is_some()
                    && snapshot
                        .profile_editor
                        .verified_snapshot_history()
                        .is_some_and(|history| {
                            history.profile == target.profile
                                && history
                                    .entries
                                    .iter()
                                    .any(|entry| entry.id == target.snapshot_id)
                        })
            }
            Self::Sync => ready(&snapshot.pages.sync).is_some_and(|page| {
                page.history_status == PageStatus::Ready
                    && page.snapshots.iter().any(|entry| {
                        entry.profile == target.profile && entry.id == target.snapshot_id
                    })
            }),
        }
    }

    fn viewing_context(self, snapshot: &SurfaceSnapshot, target: &SnapshotRestoreTarget) -> bool {
        match self {
            Self::Editor => {
                ready(&snapshot.pages.profiles).is_some()
                    && selected_profile(snapshot) == Some(target.profile.as_str())
            }
            // Sync lists the active profile, not necessarily the inactive
            // profile reviewed in Editor. The original history still has
            // to verify the item; the second page need not duplicate it.
            Self::Sync => ready(&snapshot.pages.sync).is_some_and(|page| {
                matches!(page.history_status, PageStatus::Ready | PageStatus::Empty)
            }),
        }
    }

    pub(super) fn bind(self, target: &SnapshotRestoreTarget) -> Option<Origin> {
        let (host, scope) = store::observed_host_scope()?;
        let scope = scope?;
        store::read(|snapshot| snapshot.is_some_and(|s| self.contains(s, target)))
            .then_some(Origin { host, scope })
    }
}

fn selected_profile(snapshot: &SurfaceSnapshot) -> Option<&str> {
    snapshot
        .profile_editor
        .read
        .verified_workspace()
        .map(|workspace| workspace.document.profile_id.as_str())
}

#[derive(Clone)]
pub(super) struct Origin {
    host: Weak<dyn NshHost>,
    scope: CoreScope,
}

impl PartialEq for Origin {
    fn eq(&self, other: &Self) -> bool {
        self.scope == other.scope && Weak::ptr_eq(&self.host, &other.host)
    }
}

impl Eq for Origin {}

#[derive(Clone)]
struct OpenReview {
    opening: u64,
    origin: Origin,
    source: HistorySource,
    retired: bool,
    model: SnapshotRestoreWorkbench,
}

#[derive(Clone, Default)]
struct Reviews {
    last_opening: u64,
    open: Option<OpenReview>,
}

fn state() -> Signal<Reviews> {
    global::<Reviews>()
}

// Runs in the surface root, including while neither review page is mounted.
pub(crate) fn observe_review_origin() {
    effect(|| {
        let current = store::observed_host_scope();
        let reviews = state();
        let Some((keep, retire)) = reviews.with_untracked(|state| {
            let review = state.open.as_ref()?;
            let same_host = current
                .as_ref()
                .is_some_and(|(host, _)| Weak::ptr_eq(host, &review.origin.host));
            let scope = current.as_ref().and_then(|(_, scope)| scope.as_ref());
            Some((
                same_host,
                !review.retired && scope != Some(&review.origin.scope),
            ))
        }) else {
            return;
        };
        if !keep || retire {
            reviews.update(|state| {
                if !keep {
                    state.open = None;
                } else if let Some(review) = state.open.as_mut() {
                    review.retired = true;
                }
            });
        }
    });
}

#[derive(Clone, Copy)]
pub(super) enum Visibility {
    Verified,
    Committed,
    AwaitingHistory,
    EditorWorkspaceChanged,
    Retired,
}

#[derive(Clone, Copy)]
pub(super) enum Action {
    Confirm,
    Retry,
    Cancel,
}

pub(super) fn current_opening() -> Option<u64> {
    state().with(|state| state.open.as_ref().map(|review| review.opening))
}

fn same_opening(review: &OpenReview, opening: u64) -> bool {
    review.opening == opening
}

pub(super) fn with_model<T>(
    opening: u64,
    f: impl FnOnce(&SnapshotRestoreWorkbench) -> T,
) -> Option<T> {
    state().with(|state| {
        let review = state.open.as_ref().filter(|r| same_opening(r, opening))?;
        Some(f(&review.model))
    })
}

impl OpenReview {
    fn visibility(&self, current_scope: Option<&CoreScope>, viewing: HistorySource) -> Visibility {
        // A command already authorized by this opening can legitimately
        // advance the Core while committing. Show its matching terminal,
        // but never its old preview or an old write affordance.
        if self.model.restored().is_some() {
            return Visibility::Committed;
        }
        if self.retired || current_scope != Some(&self.origin.scope) {
            return Visibility::Retired;
        }
        let Some(target) = self.model.target() else {
            return Visibility::AwaitingHistory;
        };
        store::read(|snapshot| {
            let Some(snapshot) = snapshot else {
                return Visibility::AwaitingHistory;
            };
            // The prepared receipt is bound to the exact document and its
            // options, not just the profile ID. Keep checking the Editor
            // source even when Sync is showing a different active profile.
            if matches!(self.source, HistorySource::Editor)
                && let Some(review) = self.model.review()
            {
                let Some(workspace) = snapshot.profile_editor.read.verified_workspace() else {
                    return Visibility::AwaitingHistory;
                };
                if workspace != &review.identity.workspace_identity {
                    return Visibility::EditorWorkspaceChanged;
                }
            }
            if self.source.contains(snapshot, target) && viewing.viewing_context(snapshot, target) {
                Visibility::Verified
            } else {
                Visibility::AwaitingHistory
            }
        })
    }

    fn allows(&self, action: Action, scope: &CoreScope, viewing: HistorySource) -> bool {
        match action {
            Action::Cancel => self.model.can_cancel(),
            Action::Confirm | Action::Retry => {
                matches!(self.visibility(Some(scope), viewing), Visibility::Verified)
                    && match action {
                        Action::Confirm => self.model.can_confirm(),
                        Action::Retry => self.model.can_retry(),
                        Action::Cancel => unreachable!(),
                    }
            }
        }
    }
}

pub(super) fn visibility(opening: u64, viewing: HistorySource) -> Option<Visibility> {
    let (host, scope) = store::observed_host_scope()?;
    state().with(|state| {
        let review = state
            .open
            .as_ref()
            .filter(|r| same_opening(r, opening) && Weak::ptr_eq(&r.origin.host, &host))?;
        Some(review.visibility(scope.as_ref(), viewing))
    })
}

pub(super) fn allows(opening: u64, viewing: HistorySource, action: Action) -> bool {
    let Some((host, Some(scope))) = store::observed_host_scope() else {
        return false;
    };
    state().with(|state| {
        state.open.as_ref().is_some_and(|review| {
            same_opening(review, opening)
                && Weak::ptr_eq(&review.origin.host, &host)
                && review.allows(action, &scope, viewing)
        })
    })
}

pub(super) fn open(source: HistorySource, target: SnapshotRestoreTarget, origin: Origin) {
    if source.bind(&target).as_ref() != Some(&origin) {
        return;
    }
    let mut pending = None;
    state().update(|state| {
        if state.open.is_some() {
            return;
        }
        let Some(opening) = state.last_opening.checked_add(1) else {
            return;
        };
        let mut model = SnapshotRestoreWorkbench::default();
        if let Some(request) = model.open(target) {
            state.last_opening = opening;
            state.open = Some(OpenReview {
                opening,
                origin: origin.clone(),
                source,
                retired: false,
                model,
            });
            pending = Some((opening, request));
        }
    });
    if let Some((opening, pending)) = pending {
        run(opening, origin.scope, Some(source), pending);
    }
}

pub(super) fn act(opening: u64, viewing: HistorySource, action: Action) {
    let Some((host, Some(scope))) = store::observed_host_scope() else {
        return;
    };
    let mut pending = None;
    state().update(|state| {
        let Some(review) = state
            .open
            .as_mut()
            .filter(|r| same_opening(r, opening) && Weak::ptr_eq(&r.origin.host, &host))
        else {
            return;
        };
        if !review.allows(action, &scope, viewing) {
            return;
        }
        pending = match action {
            Action::Confirm => review.model.confirm(),
            Action::Retry => review.model.retry(),
            // Cancel only releases this opaque review. It can never restore
            // profile bytes. The same host may keep the review across a Core
            // restart; only an explicit Cancel may ask it to release that ID.
            Action::Cancel => review.model.cancel(),
        };
        if !review.model.is_visible() {
            state.open = None;
        }
    });
    if let Some(pending) = pending {
        let requires_history = (!matches!(action, Action::Cancel)).then_some(viewing);
        run(opening, scope, requires_history, pending);
    }
}

fn run(
    opening: u64,
    scope: CoreScope,
    requires_history: Option<HistorySource>,
    pending: RestorePending,
) {
    // Capture host and authorized scope before the async task can observe a
    // different activation. The workbench survives navigation, not ownership.
    let command = store::dispatch_local_output(scope.clone(), pending.intent);
    Owner::detached().run(|| {
        spawn(async move {
            let current = || {
                let (host, live_scope) = store::observed_host_scope()?;
                state().with_untracked(|state| {
                    let review = state.open.as_ref().filter(|r| {
                        same_opening(r, opening) && Weak::ptr_eq(&r.origin.host, &host)
                    })?;
                    Some((
                        live_scope.as_ref() == Some(&scope),
                        requires_history.is_none_or(|viewing| {
                            matches!(
                                review.visibility(live_scope.as_ref(), viewing),
                                Visibility::Verified
                            )
                        }),
                    ))
                })
            };
            let result = match current() {
                Some((true, true)) => command.await,
                Some(_) => Err(Failure::new(
                    ErrorCode::NotReady,
                    "The reviewed history or activation is no longer current",
                    false,
                )),
                None => return,
            };
            if current().is_some_and(|(same_scope, _)| same_scope) {
                let _ = store::refresh().await;
            }
            state().update(|state| {
                if let Some(review) = state.open.as_mut().filter(|r| same_opening(r, opening)) {
                    review.model.finish(pending.operation, result);
                    if !review.model.is_visible() {
                        state.open = None;
                    }
                }
            });
        })
    });
}
