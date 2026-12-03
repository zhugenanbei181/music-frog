//! The one typed owner of the control bands shared shell pages publish.
//!
//! [`crate::connection_page_chrome`] already answers "which controls mount,
//! and which of them share a row" for the connections page. This module lifts
//! that answer to a page-independent vocabulary so the other pages stop
//! answering it on their own: a page is named by the contract's [`PageId`], a
//! band by [`ChromeBandKind`], and where a band rides by [`BandPlacement`]. A
//! surface maps the published bands to widgets and dispatches typed intents
//! back; it never keeps a second copy of the folding rule.
//!
//! Mounting is one typed fact ([`BandMount`]) rather than a `bool` paired with
//! an `Option`: "mounted in the title band", "mounted on its own row" and "not
//! mounted" are three states, and the pair a `bool` plus `Option` would need
//! has four combinations, one of which the owner cannot even name.

use crate::connection_page_chrome::{
    ConnectionChooserPlacement, ConnectionControlBand, ConnectionTrafficPlacement,
    connection_control_stack, connection_page_chrome,
};
use infiltrator_contract::connection_view_preference::ConnectionViewMode;
use infiltrator_contract::responsive_viewport::ViewportTier;
use infiltrator_contract::surface_snapshot::PageId;

/// The page whose chrome is projected.
///
/// The contract's page identity is reused rather than mirrored, so a page can
/// only join this vocabulary by gaining the contract variant first.
pub type ChromePageId = PageId;

/// The kind of a control band a page can mount.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChromeBandKind {
    /// The page title.
    Title,
    /// The actions that act on the page as a whole.
    Actions,
    /// The page's filter / search control.
    Filter,
    /// The live traffic summary, where the page carries one.
    TrafficSummary,
    /// The connections page's Active / Closed sub-tabs.
    ConnectionTabs,
    /// The connections page's grouping control.
    ConnectionGrouping,
    /// The connections page's List / Table morphology control.
    ConnectionMorphology,
    /// The connections page's close-filtered action.
    ConnectionCloseFiltered,
}

impl ChromeBandKind {
    /// Every band kind, in the order a page reads them top-down.
    pub const ALL: [Self; 8] = [
        Self::Title,
        Self::Actions,
        Self::Filter,
        Self::TrafficSummary,
        Self::ConnectionTabs,
        Self::ConnectionGrouping,
        Self::ConnectionMorphology,
        Self::ConnectionCloseFiltered,
    ];
}

/// Where a mounted band rides in the page chrome.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BandPlacement {
    /// The band rides in the title band, beside the page title.
    TitleBand,
    /// The band owns a row, `offset` rows below the title band.
    OwnRow {
        /// Zero for the first row under the title band.
        offset: usize,
    },
}

/// The mount state of one band of one page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BandMount {
    /// The band is not mounted at this tier.
    Absent,
    /// The band is mounted at the given placement.
    Mounted(BandPlacement),
}

impl BandMount {
    /// The placement of a mounted band, and `None` only for an absent band.
    pub const fn placement(self) -> Option<BandPlacement> {
        match self {
            Self::Absent => None,
            Self::Mounted(placement) => Some(placement),
        }
    }
}

/// An invalid attempt to mount one band in two places at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DuplicateBand {
    pub page: ChromePageId,
    pub band: ChromeBandKind,
}

/// One accepted band of a page chrome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MountedBand {
    pub band: ChromeBandKind,
    pub placement: BandPlacement,
    /// The position in the page's reading order, so no surface re-sorts bands.
    pub order: usize,
}

/// The typed chrome projection of one page at one viewport tier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageChrome {
    pub page: ChromePageId,
    pub tier: ViewportTier,
    bands: Vec<MountedBand>,
}

impl PageChrome {
    /// Assemble a chrome from bands that are each mounted at most once.
    ///
    /// A repeated band would give one widget two homes, so the owner rejects
    /// it instead of quietly dropping the later entry.
    pub fn new(
        page: ChromePageId,
        tier: ViewportTier,
        bands: impl IntoIterator<Item = (ChromeBandKind, BandPlacement)>,
    ) -> Result<Self, DuplicateBand> {
        let mut mounted: Vec<MountedBand> = Vec::new();
        for (band, placement) in bands {
            if mounted.iter().any(|entry| entry.band == band) {
                return Err(DuplicateBand { page, band });
            }
            let order = mounted.len();
            mounted.push(MountedBand {
                band,
                placement,
                order,
            });
        }
        Ok(Self {
            page,
            tier,
            bands: mounted,
        })
    }

    /// The mounted bands, in publishing order.
    pub fn bands(&self) -> &[MountedBand] {
        &self.bands
    }

    /// The mount state of a band.
    pub fn mount_of(&self, band: ChromeBandKind) -> BandMount {
        match self.bands.iter().find(|entry| entry.band == band) {
            Some(entry) => BandMount::Mounted(entry.placement),
            None => BandMount::Absent,
        }
    }

    /// The row a band rides in, or `None` when the band is not mounted.
    pub fn row_of(&self, band: ChromeBandKind) -> Option<usize> {
        self.mount_of(band).placement().map(row_index)
    }

    /// How many rows the chrome spends on the page's vertical budget.
    pub fn row_count(&self) -> usize {
        let mut rows: Vec<usize> = Vec::new();
        for entry in &self.bands {
            let row = row_index(entry.placement);
            if !rows.contains(&row) {
                rows.push(row);
            }
        }
        rows.len()
    }
}

/// The row a placement puts a band in: the title band is row zero.
pub const fn row_index(placement: BandPlacement) -> usize {
    match placement {
        BandPlacement::TitleBand => 0,
        BandPlacement::OwnRow { offset } => offset + 1,
    }
}

/// Whether the page actions ride the title band or a row of their own.
///
/// A narrow window cannot pay for a row per fact, so the actions fold beside
/// the title and the filter follows them. This is a projection of the shared
/// tier ladder, not a stored flag.
const fn filter_shares_the_title_band(tier: ViewportTier) -> bool {
    tier.is_narrow()
}

/// The chrome of a page whose control bands are the general title, actions and
/// filter.
///
/// The page actions ride the title band at every tier: a title and the actions
/// that act on the page are one row of reading, and a window narrow enough to
/// fold the filter too is the window that would otherwise lose a row of rows.
pub fn standard_page_chrome(page: ChromePageId, tier: ViewportTier) -> PageChrome {
    let filter_placement = if filter_shares_the_title_band(tier) {
        BandPlacement::TitleBand
    } else {
        BandPlacement::OwnRow { offset: 0 }
    };
    PageChrome::new(
        page,
        tier,
        [
            (ChromeBandKind::Title, BandPlacement::TitleBand),
            (ChromeBandKind::Actions, BandPlacement::TitleBand),
            (ChromeBandKind::Filter, filter_placement),
        ],
    )
    .expect("the standard chrome mounts every band once")
}

/// How many rows the page chrome spends above the first control row.
///
/// Row zero is the title band. A wide connections page gives the traffic
/// summary a row of its own, which pushes every control band one row down; a
/// narrow page folds the summary into the title band and keeps the control
/// rows where they are. The offset is derived from the existing owner so no
/// consumer has to guess how many rows the chrome already spent.
pub fn control_row_offset(tier: ViewportTier) -> usize {
    match connection_page_chrome(tier).traffic {
        ConnectionTrafficPlacement::OwnRow => 2,
        ConnectionTrafficPlacement::HeaderBand => 1,
    }
}

/// Map one connections control band into the shared vocabulary.
const fn shared_connection_band(band: ConnectionControlBand) -> ChromeBandKind {
    match band {
        ConnectionControlBand::Tabs => ChromeBandKind::ConnectionTabs,
        ConnectionControlBand::Grouping => ChromeBandKind::ConnectionGrouping,
        ConnectionControlBand::Search => ChromeBandKind::Filter,
        ConnectionControlBand::Morphology => ChromeBandKind::ConnectionMorphology,
        ConnectionControlBand::CloseFiltered => ChromeBandKind::ConnectionCloseFiltered,
    }
}

/// The connections page chrome, stated in the shared vocabulary.
///
/// Both halves are read from the existing owner: [`connection_control_stack`]
/// for which control bands mount and how they group into rows, and
/// [`connection_page_chrome`] for where the traffic summary rides. The
/// translation adds no threshold and no row of its own, so the two views of
/// the page can never drift.
pub fn connection_page_chrome_projection(
    tier: ViewportTier,
    mode: ConnectionViewMode,
) -> PageChrome {
    let chrome = connection_page_chrome(tier);
    let stack = connection_control_stack(tier, mode);
    let traffic_placement = match chrome.traffic {
        ConnectionTrafficPlacement::OwnRow => BandPlacement::OwnRow { offset: 0 },
        ConnectionTrafficPlacement::HeaderBand => BandPlacement::TitleBand,
    };
    let first_control_offset = control_row_offset(tier) - 1;
    let mut shared = vec![(ChromeBandKind::Title, BandPlacement::TitleBand)];
    for (stack_row, row) in stack.rows().iter().enumerate() {
        let placement = BandPlacement::OwnRow {
            offset: stack_row + first_control_offset,
        };
        for band in row {
            shared.push((shared_connection_band(*band), placement));
        }
    }
    shared.push((ChromeBandKind::TrafficSummary, traffic_placement));
    PageChrome::new(PageId::Connections, tier, shared)
        .expect("the connection control stack mounts every band once")
}

/// How many rows the column chooser takes, delegated to the existing owner.
pub const fn connection_chooser_placement(tier: ViewportTier) -> ConnectionChooserPlacement {
    connection_page_chrome(tier).chooser
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::responsive_viewport::TIERS;

    #[test]
    fn a_wide_standard_page_spends_two_rows_and_a_narrow_one_spends_one() {
        for tier in [ViewportTier::Expanded, ViewportTier::Ultra] {
            let chrome = standard_page_chrome(PageId::Proxies, tier);
            assert_eq!(
                chrome.mount_of(ChromeBandKind::Filter),
                BandMount::Mounted(BandPlacement::OwnRow { offset: 0 })
            );
            assert_eq!(chrome.row_count(), 2);
        }
        for tier in [ViewportTier::Compact, ViewportTier::Medium] {
            let chrome = standard_page_chrome(PageId::Logs, tier);
            assert_eq!(
                chrome.mount_of(ChromeBandKind::Filter),
                BandMount::Mounted(BandPlacement::TitleBand)
            );
            assert_eq!(chrome.row_count(), 1);
        }
    }

    #[test]
    fn the_title_and_the_page_actions_always_share_the_top_row() {
        for tier in TIERS {
            let chrome = standard_page_chrome(PageId::Rules, tier);
            assert_eq!(chrome.row_of(ChromeBandKind::Title), Some(0));
            assert_eq!(chrome.row_of(ChromeBandKind::Actions), Some(0));
        }
    }

    #[test]
    fn bands_are_published_in_reading_order() {
        let chrome = standard_page_chrome(PageId::Dns, ViewportTier::Expanded);
        let orders: Vec<_> = chrome.bands().iter().map(|entry| entry.order).collect();
        assert_eq!(orders, vec![0, 1, 2]);
        let bands: Vec<_> = chrome.bands().iter().map(|entry| entry.band).collect();
        assert_eq!(
            bands,
            vec![
                ChromeBandKind::Title,
                ChromeBandKind::Actions,
                ChromeBandKind::Filter,
            ]
        );
    }

    #[test]
    fn a_band_mounted_twice_is_rejected_instead_of_silently_dropped() {
        let result = PageChrome::new(
            PageId::Dns,
            ViewportTier::Expanded,
            [
                (ChromeBandKind::Title, BandPlacement::TitleBand),
                (ChromeBandKind::Filter, BandPlacement::OwnRow { offset: 0 }),
                (ChromeBandKind::Filter, BandPlacement::TitleBand),
            ],
        );
        assert_eq!(
            result,
            Err(DuplicateBand {
                page: PageId::Dns,
                band: ChromeBandKind::Filter,
            })
        );
    }

    #[test]
    fn an_unmounted_band_is_absent_and_has_no_row() {
        let chrome = standard_page_chrome(PageId::Settings, ViewportTier::Compact);
        assert_eq!(
            chrome.mount_of(ChromeBandKind::ConnectionTabs),
            BandMount::Absent
        );
        assert_eq!(
            chrome.mount_of(ChromeBandKind::ConnectionTabs).placement(),
            None
        );
        assert_eq!(chrome.row_of(ChromeBandKind::ConnectionTabs), None);
    }

    #[test]
    fn the_connection_page_reuses_the_existing_control_stack_rows() {
        for tier in TIERS {
            for mode in [ConnectionViewMode::List, ConnectionViewMode::Table] {
                let chrome = connection_page_chrome_projection(tier, mode);
                let stack = connection_control_stack(tier, mode);
                let offset = control_row_offset(tier);
                for band in ConnectionControlBand::ALL {
                    let shared = shared_connection_band(band);
                    match stack.row_of(band) {
                        Some(row) => {
                            assert_eq!(
                                chrome.row_of(shared),
                                Some(row + offset),
                                "{tier:?} {mode:?} {band:?}"
                            )
                        }
                        None => assert_eq!(chrome.mount_of(shared), BandMount::Absent),
                    }
                }
            }
        }
    }

    #[test]
    fn the_connection_page_folds_the_summary_into_the_title_when_narrow() {
        let narrow =
            connection_page_chrome_projection(ViewportTier::Compact, ConnectionViewMode::Table);
        assert_eq!(
            narrow.mount_of(ChromeBandKind::TrafficSummary),
            BandMount::Mounted(BandPlacement::TitleBand)
        );
        assert_eq!(narrow.row_count(), 3);
        let wide =
            connection_page_chrome_projection(ViewportTier::Expanded, ConnectionViewMode::Table);
        assert_eq!(
            wide.mount_of(ChromeBandKind::TrafficSummary),
            BandMount::Mounted(BandPlacement::OwnRow { offset: 0 })
        );
        assert_eq!(wide.row_count(), 3);
    }

    #[test]
    fn the_grouping_band_mounts_only_for_the_list_morphology() {
        let list =
            connection_page_chrome_projection(ViewportTier::Expanded, ConnectionViewMode::List);
        let table =
            connection_page_chrome_projection(ViewportTier::Expanded, ConnectionViewMode::Table);
        assert_eq!(
            list.mount_of(ChromeBandKind::ConnectionGrouping),
            BandMount::Mounted(BandPlacement::OwnRow { offset: 1 })
        );
        assert_eq!(
            table.mount_of(ChromeBandKind::ConnectionGrouping),
            BandMount::Absent
        );
    }

    #[test]
    fn the_chooser_and_the_page_identity_delegate_to_the_existing_owner() {
        for tier in TIERS {
            assert_eq!(
                connection_chooser_placement(tier),
                connection_page_chrome(tier).chooser
            );
        }
        assert_eq!(
            connection_page_chrome_projection(ViewportTier::Compact, ConnectionViewMode::List).page,
            PageId::Connections
        );
    }
}
