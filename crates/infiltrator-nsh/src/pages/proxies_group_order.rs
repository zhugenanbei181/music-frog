//! The Proxies group-order review on the shared typed draft editor.
//!
//! `ProxyGroupOrderEditor` owns the draft, the inventory fence and the
//! correlated receipt reducer. This module only adapts the published owner
//! snapshot onto it and dispatches the revision-fenced `ReorderGroups`
//! intent once the user confirms the draft.

use super::fence::{observed_inventory, observed_preferences};
use super::order::GroupOrder;
use crate::store;
use crate::store::local;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::proxies_page_model::ProxiesPageModel;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::outbound::identity::{OutboundId, SnapshotRevision};
use lurker_core_contract::outbound::inventory::OutboundInventoryState;
use lurker_core_contract::outbound::preferences::{
    OutboundUiPreferenceIntent, OutboundUiPreferenceRequest,
};
use lurker_core_contract::redact::redact_line;
use lurker_ui_presentation::proxy_group_order_editor::{
    GroupMove, PendingGroupOrder, ProxyGroupOrderEditor,
};
use nsh_base::{button, theme};
use nsh_core::prelude::*;
use std::collections::HashMap;

/// One owner observation the editor needs to open and refresh its fence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Observation {
    pub(super) scope: CoreScope,
    pub(super) baseline: Vec<OutboundId>,
    pub(super) engine: Vec<OutboundId>,
    pub(super) visible: Vec<OutboundId>,
    pub(super) inventory_revision: SnapshotRevision,
    pub(super) preferences_revision: SnapshotRevision,
}

impl Observation {
    pub(super) fn from_snapshot(snapshot: &SurfaceSnapshot) -> Option<Self> {
        let preferences = observed_preferences(snapshot)?;
        let inventory = observed_inventory(snapshot)?;
        let OutboundInventoryState::Ready { collections, .. } = inventory.inventory() else {
            return None;
        };
        let mut model = ProxiesPageModel::default();
        model.observe_preferences(preferences);
        let groups = GroupOrder::new(collections, &model, preferences.show_hidden_groups);
        Some(Self {
            scope: snapshot.core.scope()?,
            baseline: groups.all_ids(),
            engine: GroupOrder::engine_order(collections),
            visible: groups.visible().map(|group| group.id.clone()).collect(),
            inventory_revision: inventory.revision(),
            preferences_revision: preferences.revision(),
        })
    }
}

/// One confirmed group-order write ready to dispatch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Outgoing {
    pub(super) token: u64,
    pub(super) scope: CoreScope,
    pub(super) request: OutboundUiPreferenceRequest,
}

/// The local review session around the shared draft editor.
///
/// `active` is the only local view fact; the draft, its inventory fence,
/// pending receipt token and failure are owned by `ProxyGroupOrderEditor`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Review {
    active: bool,
    expected: Option<SnapshotRevision>,
    editor: ProxyGroupOrderEditor,
}

impl Review {
    pub(super) fn ensure_open(&mut self, observation: &Observation) {
        if self.active {
            return;
        }
        self.active = true;
        self.expected = Some(observation.preferences_revision);
        if let Err(failure) = self.editor.open(
            observation.baseline.clone(),
            observation.engine.clone(),
            observation.inventory_revision,
        ) {
            self.editor.reject(failure);
        }
    }

    pub(super) fn observe(&mut self, observation: Option<&Observation>) {
        if !self.active || self.editor.is_pending() {
            return;
        }
        match observation {
            Some(observation) => {
                self.expected = Some(observation.preferences_revision);
                self.editor.observe(Ok((
                    observation.baseline.clone(),
                    observation.inventory_revision,
                )));
            }
            None => self.editor.observe(Err(Failure::new(
                ErrorCode::NotReady,
                "outbound inventory is not ready",
                true,
            ))),
        }
    }

    pub(super) fn move_group(&mut self, group_id: &OutboundId, up: bool, visible: &[OutboundId]) {
        if !self.active || self.editor.is_pending() {
            return;
        }
        self.editor.move_group_within(
            group_id,
            if up { GroupMove::Up } else { GroupMove::Down },
            visible,
        );
    }

    pub(super) fn begin_apply(&mut self, observation: &Observation) -> Option<Outgoing> {
        if !self.active {
            return None;
        }
        if self.expected != Some(observation.preferences_revision) {
            self.editor.reject(Failure::new(
                ErrorCode::InvalidState,
                "outbound preferences changed; reopen the order editor",
                true,
            ));
            return None;
        }
        let pending: PendingGroupOrder = match self.editor.begin() {
            Ok(pending) => pending,
            Err(_) => return None,
        };
        let request = OutboundUiPreferenceRequest::new(
            observation.preferences_revision,
            OutboundUiPreferenceIntent::ReorderGroups {
                group_ids: pending.groups.clone(),
                inventory_revision: pending.inventory_revision,
            },
        );
        match request {
            Ok(request) => Some(Outgoing {
                token: pending.token,
                scope: observation.scope.clone(),
                request,
            }),
            Err(error) => {
                self.editor.finish(
                    pending.token,
                    Err(Failure::new(
                        ErrorCode::InvalidInput,
                        error.to_string(),
                        false,
                    )),
                );
                None
            }
        }
    }

    fn finish(&mut self, token: u64, outcome: Result<(), Failure>) {
        self.editor.finish(token, outcome);
    }

    pub(super) fn cancel(&mut self) {
        self.editor.cancel();
        self.active = false;
        self.expected = None;
    }

    pub(super) fn failure_message(&self) -> Option<String> {
        self.editor
            .failure()
            .or_else(|| self.editor.observation_failure())
            .map(|failure| redact_line(&failure.message, &[]))
    }

    fn draft_lines(&self, snapshot: Option<&SurfaceSnapshot>) -> Vec<String> {
        let names = snapshot.map(|snapshot| {
            let mut names = HashMap::new();
            if let Some(inventory) = observed_inventory(snapshot) {
                if let OutboundInventoryState::Ready { entries, .. } = inventory.inventory() {
                    for entry in entries {
                        if let Some(name) = entry.display_name.clone() {
                            names.insert(entry.id.clone(), name);
                        }
                    }
                }
            }
            names
        });
        self.editor
            .draft()
            .iter()
            .map(|id| {
                names
                    .as_ref()
                    .and_then(|names| names.get(id).cloned())
                    .unwrap_or_else(|| id.value().to_owned())
            })
            .collect()
    }
}

/// Copyable page handle for the group-order review.
#[derive(Clone, Copy)]
pub(super) struct GroupOrderReview {
    state: Signal<Review>,
}

impl GroupOrderReview {
    pub(super) fn new() -> Self {
        let state = signal(Review::default());
        let observed =
            computed(|| store::read(|snapshot| snapshot.and_then(Observation::from_snapshot)));
        effect(move || {
            let observation = observed.get();
            state.update(|review| review.observe(observation.as_ref()));
        });
        Self { state }
    }

    pub(super) fn move_group(self, group_id: &OutboundId, up: bool) {
        let Some(snapshot) = store::snapshot() else {
            return;
        };
        let Some(observation) = Observation::from_snapshot(&snapshot) else {
            return;
        };
        self.state.update(|review| {
            review.ensure_open(&observation);
            review.move_group(group_id, up, &observation.visible);
        });
    }

    pub(super) fn cancel(self) {
        self.state.update(Review::cancel);
    }

    fn reset_draft(self) {
        self.state.update(|review| {
            if review.active && !review.editor.is_pending() {
                review.editor.reset_draft();
            }
        });
    }

    fn apply(self) {
        let Some(snapshot) = store::snapshot() else {
            return;
        };
        let Some(observation) = Observation::from_snapshot(&snapshot) else {
            return;
        };
        let mut outgoing = None;
        self.state.update(|review| {
            outgoing = review.begin_apply(&observation);
        });
        let Some(outgoing) = outgoing else {
            return;
        };
        let Outgoing {
            token,
            scope,
            request,
        } = outgoing;
        let command = local::dispatch_local(
            scope,
            CommandIntent::ApplyOutboundUiPreference {
                request: request.clone(),
            },
        );
        spawn(async move {
            let outcome = match command.await {
                Ok(CommandResult::Produced { output, .. }) => match output.as_ref() {
                    CommandOutput::OutboundUiPreferencesApplied(receipt) => {
                        if request.is_confirmed_by(receipt) {
                            Ok(())
                        } else {
                            Err(Failure::new(
                                ErrorCode::InvalidState,
                                "group order receipt does not confirm the requested order",
                                true,
                            ))
                        }
                    }
                    _ => Err(Failure::new(
                        ErrorCode::InvalidState,
                        "group order command returned an unrelated output",
                        true,
                    )),
                },
                Ok(CommandResult::Rejected { failure, .. }) => Err(failure),
                Ok(_) => Err(Failure::new(
                    ErrorCode::InvalidState,
                    "group order command returned no confirmation",
                    true,
                )),
                Err(failure) => Err(failure),
            };
            self.state.update(|review| review.finish(token, outcome));
            let _ = store::refresh().await;
        });
    }

    pub(super) fn view(self) -> impl IntoElement {
        let draft = computed(move || {
            let review = self.state.get();
            if !review.active {
                return String::new();
            }
            let snapshot = store::snapshot();
            review.draft_lines(snapshot.as_ref()).join(" -> ")
        });
        when(
            move || self.state.with(|review| review.active),
            move || {
                view()
                    .test_id("proxies-order-review")
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded(move || theme().radius)
                    .bg(move || theme().card)
                    .border_1()
                    .border_color(move || theme().border)
                    .child(
                        text(|| store::tr("proxies_reorder_title"))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || theme().foreground),
                    )
                    .child(
                        text(|| store::tr("proxies_reorder_description"))
                            .text_color(move || theme().muted_foreground),
                    )
                    .child(
                        text(move || draft.get())
                            .test_id("proxies-order-draft")
                            .text_color(move || theme().foreground),
                    )
                    .child(
                        when(
                            move || self.state.with(|review| review.failure_message().is_some()),
                            move || {
                                text(move || {
                                    self.state
                                        .with(|review| review.failure_message())
                                        .unwrap_or_default()
                                })
                                .test_id("proxies-order-failure")
                                .text_color(move || theme().destructive)
                            },
                        )
                        .otherwise(view),
                    )
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(
                                button()
                                    .test_id("proxies-order-apply")
                                    .disabled(move || {
                                        self.state.with(|review| {
                                            !review.active || !review.editor.can_apply()
                                        })
                                    })
                                    .on_press(move || self.apply())
                                    .px_3()
                                    .py_2()
                                    .rounded(move || theme().radius)
                                    .bg(move || theme().sidebar_accent)
                                    .child(
                                        text(move || {
                                            if self
                                                .state
                                                .with(|review| review.editor.failure().is_some())
                                            {
                                                store::tr("common_retry")
                                            } else {
                                                store::tr("proxies_reorder_apply")
                                            }
                                        })
                                        .text_color(move || theme().foreground),
                                    ),
                            )
                            .child(
                                button()
                                    .test_id("proxies-order-reset")
                                    .disabled(move || {
                                        self.state.with(|review| {
                                            !review.active || review.editor.is_pending()
                                        })
                                    })
                                    .on_press(move || self.reset_draft())
                                    .px_3()
                                    .py_2()
                                    .rounded(move || theme().radius)
                                    .bg(move || theme().sidebar_accent)
                                    .child(
                                        text(|| store::tr("proxies_reorder_reset"))
                                            .text_color(move || theme().foreground),
                                    ),
                            )
                            .child(
                                button()
                                    .test_id("proxies-order-cancel")
                                    .disabled(move || {
                                        self.state.with(|review| {
                                            !review.active || review.editor.is_pending()
                                        })
                                    })
                                    .on_press(move || self.cancel())
                                    .px_3()
                                    .py_2()
                                    .rounded(move || theme().radius)
                                    .bg(move || theme().sidebar_accent)
                                    .child(
                                        text(|| store::tr("btn_cancel"))
                                            .text_color(move || theme().foreground),
                                    ),
                            ),
                    )
            },
        )
        .otherwise(view)
    }
}
