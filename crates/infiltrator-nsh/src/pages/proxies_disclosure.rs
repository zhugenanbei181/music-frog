//! Which local inspection is open, and whether its first fact is yet to be revealed.
//! Opening, consuming the one permitted scroll and closing never issue an owner command.

use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::outbound::identity::OutboundId;

/// A member can appear in several groups. The disclosure belongs to the
/// rendered group and owner, not every row with the same outbound ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DetailTarget {
    pub(super) scope: CoreScope,
    pub(super) collection: OutboundId,
    pub(super) member: OutboundId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Disclosure {
    Closed,
    AwaitingFirstLayout(DetailTarget),
    Revealed(DetailTarget),
}
impl Disclosure {
    pub(super) fn target(&self) -> Option<&DetailTarget> {
        match self {
            Self::Closed => None,
            Self::AwaitingFirstLayout(target) | Self::Revealed(target) => Some(target),
        }
    }

    pub(super) fn toggle(&mut self, target: DetailTarget) {
        *self = if self.target() == Some(&target) {
            Self::Closed
        } else {
            Self::AwaitingFirstLayout(target)
        };
    }

    /// Owner refresh, viewport resize and a later remount from filtering
    /// must not re-arm a scroll that the user has already seen.
    pub(super) fn take_reveal(&mut self, laid_out: &DetailTarget) -> bool {
        match self {
            Self::AwaitingFirstLayout(wanted) if wanted == laid_out => {
                *self = Self::Revealed(laid_out.clone());
                true
            }
            Self::Closed | Self::AwaitingFirstLayout(_) | Self::Revealed(_) => false,
        }
    }
}
