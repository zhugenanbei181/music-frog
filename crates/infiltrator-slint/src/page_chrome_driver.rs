//! Host projection of the shared typed page chrome into the Slint tree.
//!
//! Which control bands a page mounts, and which of them ride the title band,
//! is published once by `infiltrator_presentation::page_chrome`. This module
//! is the only place this surface reads that answer: it names the page in the
//! contract's own navigation vocabulary, resolves the viewport tier from the
//! window's observed size, and hands the placement to the tree as one typed
//! variant. The `.slint` files never compare a width or name a tier to decide
//! a band row, and no folding rule is restated here.

use crate::{AppWindow, PageChromeBand, PageFilterBand};
use infiltrator_contract::responsive_viewport::ViewportTier;
use infiltrator_contract::shell_navigation::{NavigationTarget, destination_for_route};
use infiltrator_contract::surface_snapshot::PageId;
use infiltrator_presentation::page_chrome::{
    BandMount, BandPlacement, ChromeBandKind, standard_page_chrome,
};
use slint::ComponentHandle;

/// The shared page identity of one route string, when the route names one.
///
/// Route spelling is a surface detail, so the contract's navigation owner
/// resolves it; a destination that is surface-local (the traffic page) owns no
/// shared page identity and therefore no published chrome of its own.
pub(crate) fn page_id_for_route(page: &str) -> Option<PageId> {
    let NavigationTarget::Shared(shell_page) = destination_for_route(page)? else {
        return None;
    };
    PageId::ALL
        .into_iter()
        .find(|candidate| candidate.nav_target() == shell_page)
}

/// The tier of the window, in the design units the tree resolves its own tier in.
///
/// The tree compares `root.width` against boundaries written in design units
/// (`ViewportLadder.compact-max` and friends), where one design unit is
/// `1px * LumenUiScale.unit` and the scale is the page zoom. The host asks the
/// same question of the same window property, so the two can never name a
/// different tier for one window: the width is divided by the published zoom.
pub(crate) fn tier_of(window: &AppWindow) -> ViewportTier {
    let scale_percent = window.get_page_scale_percent().max(1) as f32;
    ViewportTier::from_width(window.get_viewport_width() * 100.0 / scale_percent)
}

/// The variant the tree reads for one page at one tier.
///
/// The mount is translated, never re-decided: a filter the owner places in the
/// title band reads as `title-band`, and anything else (its own row, or a page
/// with no published chrome) keeps the filter on the row under the title,
/// which is the reading the wide desktop page already drew.
pub(crate) fn filter_band_for_page(page: &str, tier: ViewportTier) -> PageFilterBand {
    let Some(page_id) = page_id_for_route(page) else {
        return PageFilterBand::OwnRow;
    };
    match standard_page_chrome(page_id, tier).mount_of(ChromeBandKind::Filter) {
        BandMount::Mounted(BandPlacement::TitleBand) => PageFilterBand::TitleBand,
        BandMount::Mounted(BandPlacement::OwnRow { .. }) | BandMount::Absent => {
            PageFilterBand::OwnRow
        }
    }
}

/// Publish the current page's filter-band placement into the tree's global.
///
/// The global is the one place a page reads the placement from, and the host
/// is its only writer, so the mounting rule has a single source. Called on
/// every page, size and zoom change.
pub(crate) fn project(window: &AppWindow) {
    let band = filter_band_for_page(window.get_page().as_str(), tier_of(window));
    let published = window.global::<PageChromeBand>();
    if published.get_filter_band() != band {
        published.set_filter_band(band);
    }
}

/// Publish the placement before the first owner snapshot is observed.
pub(crate) fn install(window: &AppWindow) {
    project(window);
}

#[cfg(test)]
mod tests {
    use super::{filter_band_for_page, page_id_for_route};
    use crate::PageFilterBand;
    use infiltrator_contract::responsive_viewport::{TIERS, ViewportTier};
    use infiltrator_contract::surface_snapshot::PageId;
    use infiltrator_presentation::page_chrome::{
        BandMount, BandPlacement, ChromeBandKind, standard_page_chrome,
    };

    #[test]
    fn a_shared_route_names_one_page_identity() {
        assert_eq!(page_id_for_route("Proxy"), Some(PageId::Proxies));
        assert_eq!(page_id_for_route("Proxies"), Some(PageId::Proxies));
        assert_eq!(page_id_for_route("Logs"), Some(PageId::Logs));
        assert_eq!(page_id_for_route("Connections"), Some(PageId::Connections));
        // The traffic destination is surface-local, so it owns no chrome.
        assert_eq!(page_id_for_route("Traffic"), None);
        assert_eq!(page_id_for_route(""), None);
    }

    #[test]
    fn the_projected_variant_is_the_owners_placement_verbatim() {
        // No rule is copied: for every tier the projected variant equals the
        // owner's mount, and the route spelling cannot change the verdict.
        for tier in TIERS {
            for route in ["Proxy", "Proxies", "ProxiesWorkbench"] {
                let expected = match standard_page_chrome(PageId::Proxies, tier)
                    .mount_of(ChromeBandKind::Filter)
                {
                    BandMount::Mounted(BandPlacement::TitleBand) => PageFilterBand::TitleBand,
                    BandMount::Mounted(BandPlacement::OwnRow { .. }) | BandMount::Absent => {
                        PageFilterBand::OwnRow
                    }
                };
                assert_eq!(filter_band_for_page(route, tier), expected, "{tier:?}");
            }
        }
    }

    #[test]
    fn a_narrow_page_folds_its_filter_and_a_wide_one_does_not() {
        assert_eq!(
            filter_band_for_page("Proxy", ViewportTier::Compact),
            PageFilterBand::TitleBand
        );
        assert_eq!(
            filter_band_for_page("Proxy", ViewportTier::Medium),
            PageFilterBand::TitleBand
        );
        for tier in [ViewportTier::Expanded, ViewportTier::Ultra] {
            assert_eq!(
                filter_band_for_page("Proxy", tier),
                PageFilterBand::OwnRow,
                "{tier:?}"
            );
        }
        // A route with no shared page identity keeps the ordinary row rather
        // than inventing a placement the owner never published.
        assert_eq!(
            filter_band_for_page("Traffic", ViewportTier::Compact),
            PageFilterBand::OwnRow
        );
    }

    #[test]
    fn every_route_this_surface_draws_resolves_to_a_chrome() {
        // The routes are the spellings the `.slint` router actually uses. A
        // route that stopped resolving would quietly drop the page out of the
        // shared chrome, which is the drift this projection exists to prevent.
        for route in [
            "Home",
            "Proxy",
            "Config",
            "Settings",
            "Connections",
            "Logs",
            "Rules",
        ] {
            assert!(page_id_for_route(route).is_some(), "{route} lost its page");
        }
        assert_eq!(
            page_id_for_route("Home"),
            page_id_for_route("Overview"),
            "one page, two spellings, one identity"
        );
    }
}
