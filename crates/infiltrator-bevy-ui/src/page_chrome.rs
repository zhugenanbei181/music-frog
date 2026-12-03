//! Bevy's passive consumer of the shared typed page chrome.
//!
//! Which control bands a page mounts, and which of them share a row, is a
//! presentation fact: `infiltrator_presentation::page_chrome` publishes it as a
//! [`PageChrome`], and the connections page keeps its own owner
//! (`infiltrator_presentation::connection_page_chrome`) that the shared module
//! delegates to. This file is the only place the Bevy surface reads that answer.
//!
//! [`BandRow`] translates the owner's typed placement into this surface's row
//! vocabulary, state for state, and [`tag_band`] stamps the chosen row onto the
//! widget the page already paints. A page therefore never compares window
//! widths, never names a viewport tier, and never keeps a boolean for "folded":
//! it branches on the owner's answer, so no page can stack the reader's
//! controls a second way.

use crate::route::Route;
use crate::route::page_id_for_route;
use bevy::ecs::component::Component;
use bevy::scene::Scene;
use infiltrator_contract::connection_view_preference::ConnectionViewMode;
use infiltrator_contract::responsive_viewport::ResponsiveViewportSnapshot;
use infiltrator_contract::surface_snapshot::{PageId, SurfaceSnapshot};
use infiltrator_presentation::page_chrome::{
    BandMount, BandPlacement, ChromeBandKind, PageChrome, connection_page_chrome_projection,
    row_index, standard_page_chrome,
};

/// The chrome the mounted route published, stamped on the mounted page root.
///
/// [`crate::route::mount`] writes it from the snapshot it already consumed and
/// hands the same value to the assembly that builds the subtree, so it records
/// what was actually assembled rather than becoming a second source of truth.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct MountedPageChrome(pub PageChrome);

/// Where a band rides, as this surface mounts it.
///
/// The three states are the owner's three states translated one-for-one, so a
/// page branches on the placement without naming a tier: [`Self::HeaderRow`]
/// means the band is one control inside the header row the page already paints,
/// and [`Self::ColumnRow`] means it is a child of the page column under that
/// header. There is no fourth reading — the pair a `bool` plus an `Option` would
/// need has a combination the owner cannot even name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BandRow {
    /// The owner does not mount this band at this tier.
    NotMounted,
    /// The band shares the header row, beside the page title and actions.
    HeaderRow,
    /// The band owns row `row` of the page column, counting the header as zero.
    ColumnRow {
        /// One for the first row under the header row.
        row: usize,
    },
}

impl BandRow {
    /// The row the owner publishes for one band of one chrome.
    pub fn of(chrome: &PageChrome, band: ChromeBandKind) -> Self {
        match chrome.mount_of(band) {
            BandMount::Absent => Self::NotMounted,
            BandMount::Mounted(BandPlacement::TitleBand) => Self::HeaderRow,
            BandMount::Mounted(placement) => Self::ColumnRow {
                row: row_index(placement),
            },
        }
    }

    /// Whether the band shares the header row instead of paying for its own.
    pub const fn shares_header_row(self) -> bool {
        matches!(self, Self::HeaderRow)
    }

    /// The row this band was placed in, or `None` when it is not mounted.
    pub const fn row(self) -> Option<usize> {
        match self {
            Self::NotMounted => None,
            Self::HeaderRow => Some(0),
            Self::ColumnRow { row } => Some(row),
        }
    }
}

/// Tag one band's widget with the band and the row the owner publishes for it.
///
/// The page mounts the result wherever the tag's row says; the widget itself is
/// untouched, so its copy, its metrics and its intents stay identical and only
/// the stacking changes with the tier.
pub fn tag_band(
    chrome: &PageChrome,
    band: ChromeBandKind,
    scene: impl Scene + 'static,
) -> TaggedBand {
    let row = BandRow::of(chrome, band).row().unwrap_or(0);
    TaggedBand {
        row,
        scene: Box::new(scene),
    }
}

/// A band widget paired with the row it was tagged for.
pub struct TaggedBand {
    pub row: usize,
    pub scene: Box<dyn Scene>,
}

/// The chrome of a mounted route, as the component the page root carries.
///
/// Assembly consumes the [`PageChrome`]; the mount stamps this wrapper so a
/// mounted scene can be read back against the bands it was assembled with.
impl MountedPageChrome {
    /// The row the mounted chrome publishes for one band.
    pub fn band_row(&self, band: ChromeBandKind) -> BandRow {
        BandRow::of(&self.0, band)
    }
}

/// The chrome the shared owner publishes for one page at one viewport.
pub fn page_chrome(page: PageId, viewport: &ResponsiveViewportSnapshot) -> PageChrome {
    standard_page_chrome(page, viewport.tier)
}

/// The connections chrome, published by the existing connections owner.
pub fn connection_chrome(
    viewport: &ResponsiveViewportSnapshot,
    mode: ConnectionViewMode,
) -> PageChrome {
    connection_page_chrome_projection(viewport.tier, mode)
}

/// The chrome one mounted route publishes, chosen by its page identity.
///
/// Connections delegates to the connection owner because that owner already
/// answers which of its five bands mount and how they group; every other page
/// — including the surface-local Requests destination, which shares the
/// connections page identity but has no connection bands — uses the standard
/// title/actions/filter projection. The morphology is the persisted readback, so
/// no surface guesses it.
pub fn chrome_for_route(
    route: Route,
    viewport: &ResponsiveViewportSnapshot,
    snapshot: &SurfaceSnapshot,
) -> PageChrome {
    if route == Route::Connections {
        connection_chrome(
            viewport,
            snapshot
                .pages
                .settings
                .data
                .as_ref()
                .map_or_else(Default::default, |settings| settings.connection_view.mode),
        )
    } else {
        page_chrome(page_id_for_route(route), viewport)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::scene::bsn;
    use bevy::ui::prelude::Node;
    use infiltrator_contract::connection_view_preference::{
        ConnectionColumn, ConnectionColumnSet, ConnectionViewPreference,
    };
    use infiltrator_contract::responsive_viewport::{TIERS, ViewportTier};
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use lurker_core_contract::error::{ErrorCode, Failure};

    fn viewport(tier: ViewportTier) -> ResponsiveViewportSnapshot {
        ResponsiveViewportSnapshot::from_dimensions(
            match tier {
                ViewportTier::Compact => 500.0,
                ViewportTier::Medium => 700.0,
                ViewportTier::Expanded => 1000.0,
                ViewportTier::Ultra => 1400.0,
            },
            760.0,
        )
    }

    fn chrome(page: PageId, tier: ViewportTier) -> PageChrome {
        page_chrome(page, &viewport(tier))
    }

    fn snapshot_for_mode(mode: ConnectionViewMode) -> SurfaceSnapshot {
        let columns = ConnectionColumnSet::new(ConnectionColumn::DEFAULT_VISIBLE.to_vec())
            .expect("the shared default column set is valid");
        let preference =
            ConnectionViewPreference::new(mode, columns).expect("the default set is non-empty");
        let mut snapshot = SurfaceSnapshot::unavailable(
            SurfaceKind::BevyDesktop,
            HostKind::Desktop,
            Failure::new(ErrorCode::NotReady, "chrome projection test", true),
        );
        if let Some(settings) = snapshot.pages.settings.data.as_mut() {
            settings.connection_view = preference;
        }
        snapshot
    }

    #[test]
    fn the_filter_band_shares_the_header_only_when_the_owner_folds_it() {
        let folded = BandRow::of(
            &chrome(PageId::Logs, ViewportTier::Medium),
            ChromeBandKind::Filter,
        );
        assert!(
            folded.shares_header_row(),
            "a narrow window folds the filter into the header row"
        );
        let stacked = BandRow::of(
            &chrome(PageId::Logs, ViewportTier::Expanded),
            ChromeBandKind::Filter,
        );
        assert_eq!(stacked, BandRow::ColumnRow { row: 1 });
        for tier in TIERS {
            let mounted = chrome(PageId::Logs, tier);
            let row = BandRow::of(&mounted, ChromeBandKind::Filter);
            assert_eq!(
                row.shares_header_row(),
                tier.is_narrow(),
                "{tier:?} must fold exactly when the owner folds"
            );
        }
    }

    #[test]
    fn every_standard_band_lands_in_the_published_row() {
        for tier in TIERS {
            for page in [PageId::Logs, PageId::Proxies, PageId::Rules] {
                let mounted = chrome(page, tier);
                for band in [
                    ChromeBandKind::Title,
                    ChromeBandKind::Actions,
                    ChromeBandKind::Filter,
                ] {
                    assert_eq!(
                        BandRow::of(&mounted, band).row(),
                        mounted.row_of(band),
                        "{tier:?} {page:?} {band:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_band_the_owner_does_not_mount_reports_not_mounted() {
        let mounted =
            connection_chrome(&viewport(ViewportTier::Expanded), ConnectionViewMode::Table);
        assert_eq!(
            BandRow::of(&mounted, ChromeBandKind::ConnectionGrouping),
            BandRow::NotMounted,
            "the table morphology mounts no grouping control"
        );
    }

    #[test]
    fn tagging_a_band_pairs_the_owner_row_with_the_page_widget() {
        let mounted = chrome(PageId::Logs, ViewportTier::Expanded);
        let tagged = tag_band(&mounted, ChromeBandKind::Filter, bsn! { Node });
        assert_eq!(tagged.row, mounted.row_of(ChromeBandKind::Filter).unwrap());
    }

    #[test]
    fn the_route_chooses_the_connection_owner_only_for_connections() {
        let snapshot = snapshot_for_mode(ConnectionViewMode::Table);
        let connections = chrome_for_route(
            Route::Connections,
            &viewport(ViewportTier::Compact),
            &snapshot,
        );
        assert_eq!(
            connections.row_of(ChromeBandKind::Filter),
            Some(3),
            "the narrow table keeps the search field on a row of its own"
        );
        assert_eq!(connections.row_of(ChromeBandKind::TrafficSummary), Some(0));
        let logs = chrome_for_route(Route::Logs, &viewport(ViewportTier::Compact), &snapshot);
        assert_eq!(logs.row_of(ChromeBandKind::Filter), Some(0));
    }

    #[test]
    fn the_connection_list_morphology_mounts_grouping_below_the_header() {
        for tier in TIERS {
            let mounted = connection_chrome(&viewport(tier), ConnectionViewMode::List);
            let row = BandRow::of(&mounted, ChromeBandKind::ConnectionGrouping);
            assert_eq!(
                row.row(),
                mounted.row_of(ChromeBandKind::ConnectionGrouping),
                "{tier:?} list must mount grouping on the published row"
            );
            assert!(
                row.row().is_some_and(|row| row > 0),
                "{tier:?} list must not fold grouping into the header row"
            );
        }
    }
}
