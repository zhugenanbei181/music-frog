//! One group order for the rendered list, move affordances and the owner's
//! full-order request. Hidden groups retain their places when not shown.

use infiltrator_presentation::proxies_page_model::ProxiesPageModel;
use lurker_core_contract::outbound::identity::OutboundId;
use lurker_core_contract::outbound::inventory::{OutboundGroupVisibility, OutboundSelectionSet};

pub(super) struct GroupOrder<'a> {
    all: Vec<&'a OutboundSelectionSet>,
    visible: Vec<usize>,
}

impl<'a> GroupOrder<'a> {
    pub(super) fn new(
        collections: &'a [OutboundSelectionSet],
        model: &ProxiesPageModel,
        show_hidden: bool,
    ) -> Self {
        let mut all: Vec<_> = collections.iter().collect();
        // Stable sort gives newly discovered groups their authored order after
        // ranked groups, exactly as the peer surface's shared projection does.
        all.sort_by_key(|group| model.group_rank(&group.id));
        let visible = all
            .iter()
            .enumerate()
            .filter(|(_, group)| show_hidden || group.hidden != OutboundGroupVisibility::Hidden)
            .map(|(index, _)| index)
            .collect();
        Self { all, visible }
    }

    pub(super) fn visible(&self) -> impl ExactSizeIterator<Item = &'a OutboundSelectionSet> + '_ {
        self.visible.iter().map(|&index| self.all[index])
    }

    pub(super) fn moved(&self, group_id: &OutboundId, up: bool) -> Option<Vec<OutboundId>> {
        let index = self
            .visible
            .iter()
            .position(|&at| &self.all[at].id == group_id)?;
        let next = if up { index.checked_sub(1)? } else { index + 1 };
        let mut full_order: Vec<_> = self.all.iter().map(|group| group.id.clone()).collect();
        // Swap visible neighbors, not a neighboring hidden row: one press
        // always moves the clicked group by one visible position.
        full_order.swap(self.visible[index], *self.visible.get(next)?);
        Some(full_order)
    }
}
