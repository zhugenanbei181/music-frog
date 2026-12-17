//! Bind each visible proxy row to the inventory that authored it. Revisions
//! and outbound IDs can be reused when an engine is activated again.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::runtime_settings::RuntimeProbeSettingsState;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::outbound::details::{OutboundDetailsSnapshot, OutboundProbeAvailability};
use lurker_core_contract::outbound::identity::{OutboundId, SnapshotRevision};
use lurker_core_contract::outbound::inventory::{
    OutboundInventorySnapshot, OutboundInventoryState, SelectionAvailability,
};
use lurker_core_contract::outbound::preferences::{
    OutboundFavoriteState, OutboundUiPreferenceIntent, OutboundUiPreferenceRequest,
    OutboundUiPreferencesSnapshot,
};
use lurker_core_contract::outbound::probe::{
    OutboundProbeBatchScope, OutboundProbeConcurrency, OutboundSelectionRequest,
    ProbeOutboundBatchRequest, ProbeOutboundRequest,
};
use lurker_core_contract::page::PageStatus;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct InventoryFence {
    scope: CoreScope,
    revision: SnapshotRevision,
}

impl InventoryFence {
    pub(super) fn rendered(inventory: &OutboundInventorySnapshot) -> Self {
        Self {
            scope: inventory.scope().clone(),
            revision: inventory.revision(),
        }
    }

    pub(super) fn scope(&self) -> &CoreScope {
        &self.scope
    }

    pub(super) fn current<'a>(
        &self,
        snapshot: &'a SurfaceSnapshot,
    ) -> Option<&'a OutboundInventorySnapshot> {
        observed_inventory(snapshot).filter(|inventory| {
            inventory.scope() == &self.scope
                && inventory.revision() == self.revision
                && matches!(inventory.inventory(), OutboundInventoryState::Ready { .. })
        })
    }
}

/// Keep the inventory rendered at press-down even when the member's
/// keyboard target survives a fresh inventory. A release never rearms it.
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct SelectionHold(Option<InventoryFence>);

impl SelectionHold {
    pub(super) fn begin(rendered: Option<InventoryFence>) -> Self {
        Self(rendered)
    }

    pub(super) fn invalidate(&mut self, rendered: Option<&InventoryFence>) -> bool {
        if self.0.is_some() && self.0.as_ref() != rendered {
            self.0 = None;
            return true;
        }
        false
    }

    pub(super) fn release(self, rendered: Option<&InventoryFence>) -> Option<InventoryFence> {
        self.0.filter(|pressed| Some(pressed) == rendered)
    }
}

/// The member's painted inventory and favorite facts, held together at
/// press-down even when a confirmed sort moves the retained button.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FavoriteFence {
    inventory: InventoryFence,
    preferences_revision: SnapshotRevision,
    pinned: bool,
}

impl FavoriteFence {
    pub(super) fn rendered(
        inventory: &InventoryFence,
        preferences_revision: SnapshotRevision,
        pinned: bool,
    ) -> Self {
        Self {
            inventory: inventory.clone(),
            preferences_revision,
            pinned,
        }
    }

    pub(super) fn release(self, rendered: Option<&Self>) -> Option<Self> {
        (rendered == Some(&self)).then_some(self)
    }

    pub(super) fn intent(
        &self,
        snapshot: &SurfaceSnapshot,
        collection_id: &OutboundId,
        outbound_id: &OutboundId,
    ) -> Option<CommandIntent> {
        let OutboundInventoryState::Ready { collections, .. } =
            self.inventory.current(snapshot)?.inventory()
        else {
            return None;
        };
        if !collections
            .iter()
            .any(|group| &group.id == collection_id && group.member_ids.contains(outbound_id))
        {
            return None;
        }
        let preferences = observed_preferences(snapshot)?;
        if preferences.revision() != self.preferences_revision
            || preferences.favorite_outbound_ids.contains(outbound_id) != self.pinned
        {
            return None;
        }
        let state = if self.pinned {
            OutboundFavoriteState::Unpinned
        } else {
            OutboundFavoriteState::Pinned
        };
        let request = OutboundUiPreferenceRequest::new(
            self.preferences_revision,
            OutboundUiPreferenceIntent::SetFavorite {
                outbound_id: outbound_id.clone(),
                state,
            },
        )
        .ok()?;
        Some(CommandIntent::ApplyOutboundUiPreference { request })
    }
}

pub(super) fn observed_inventory(snapshot: &SurfaceSnapshot) -> Option<&OutboundInventorySnapshot> {
    let page = &snapshot.outbound_inventory;
    let scope = snapshot.core.scope()?;
    let inventory = page.data.as_ref()?;
    (matches!(page.status, PageStatus::Ready | PageStatus::Empty) && inventory.scope() == &scope)
        .then_some(inventory)
}

pub(super) fn observed_details(snapshot: &SurfaceSnapshot) -> Option<&OutboundDetailsSnapshot> {
    let page = &snapshot.outbound_details;
    let scope = snapshot.core.scope()?;
    let details = page.data.as_ref()?;
    (matches!(page.status, PageStatus::Ready) && details.scope() == &scope).then_some(details)
}

pub(super) fn observed_preferences(
    snapshot: &SurfaceSnapshot,
) -> Option<&OutboundUiPreferencesSnapshot> {
    let page = &snapshot.outbound_ui_preferences;
    let scope = snapshot.core.scope()?;
    let preferences = page.data.as_ref()?;
    (matches!(page.status, PageStatus::Ready) && preferences.scope() == &scope)
        .then_some(preferences)
}

/// Recheck the rendered activation, revision and membership at the gesture.
pub(super) fn selection_intent(
    snapshot: &SurfaceSnapshot,
    fence: &InventoryFence,
    collection_id: &OutboundId,
    outbound_id: &OutboundId,
) -> Option<CommandIntent> {
    let inventory = fence.current(snapshot)?;
    let OutboundInventoryState::Ready { collections, .. } = inventory.inventory() else {
        return None;
    };
    if snapshot.core.lifecycle != CoreLifecycle::Running
        || !collections.iter().any(|group| {
            &group.id == collection_id
                && group.availability == SelectionAvailability::Selectable
                && group.member_ids.contains(outbound_id)
        })
    {
        return None;
    }
    OutboundSelectionRequest::new(
        collection_id.clone(),
        outbound_id.clone(),
        inventory.revision(),
    )
    .ok()
    .map(|request| CommandIntent::SelectOutbound { request })
}

/// The typed batch-probe intent over the whole observed inventory,
/// fenced to its revision and using the owner's published probe
/// settings (never invented defaults). Without ready inventory or
/// observed settings there is no intent and no button.
pub(super) fn probe_all_intent(
    snapshot: &SurfaceSnapshot,
    fence: &InventoryFence,
) -> Option<CommandIntent> {
    let inventory = fence.current(snapshot)?;
    let OutboundInventoryState::Ready { entries, .. } = inventory.inventory() else {
        return None;
    };
    if snapshot.core.lifecycle != CoreLifecycle::Running
        || !entries
            .iter()
            .any(|entry| member_can_probe(snapshot, &entry.id))
    {
        return None;
    }
    let RuntimeProbeSettingsState::Available { settings } = &snapshot.probe_settings else {
        return None;
    };
    let concurrency = OutboundProbeConcurrency::new(snapshot.speedtest.concurrency.get()).ok()?;
    let request = ProbeOutboundBatchRequest::new(
        OutboundProbeBatchScope::All,
        inventory.revision(),
        settings.url().to_owned(),
        u64::from(settings.timeout_ms()),
        concurrency,
    )
    .ok()?;
    Some(CommandIntent::ProbeOutboundBatch { request })
}

fn member_can_probe(snapshot: &SurfaceSnapshot, outbound_id: &OutboundId) -> bool {
    observed_details(snapshot)
        .and_then(|details| details.detail(outbound_id))
        .is_some_and(|detail| detail.probe_availability == OutboundProbeAvailability::Supported)
}

/// Probe only a member with current published support and settings.
pub(super) fn node_probe_intent(
    snapshot: &SurfaceSnapshot,
    fence: &InventoryFence,
    outbound_id: &OutboundId,
) -> Option<CommandIntent> {
    let inventory = fence.current(snapshot)?;
    let OutboundInventoryState::Ready { entries, .. } = inventory.inventory() else {
        return None;
    };
    if snapshot.core.lifecycle != CoreLifecycle::Running
        || !entries.iter().any(|entry| &entry.id == outbound_id)
        || !member_can_probe(snapshot, outbound_id)
    {
        return None;
    }
    let RuntimeProbeSettingsState::Available { settings } = &snapshot.probe_settings else {
        return None;
    };
    let request = ProbeOutboundRequest::new(
        outbound_id.clone(),
        inventory.revision(),
        settings.url().to_owned(),
        u64::from(settings.timeout_ms()),
    )
    .ok()?;
    Some(CommandIntent::ProbeOutbound { request })
}
