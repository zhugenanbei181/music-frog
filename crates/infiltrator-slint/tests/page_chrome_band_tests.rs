//! REL-0774: this surface consumes the shared typed page chrome, and no page
//! keeps a second copy of the band rule.
//!
//! Two claims are pinned here. The first is behaviour: the host publishes the
//! owner's placement, so the value the tree reads is the owner's answer rather
//! than a rule restated in this crate, and the projection agrees with the
//! owner's mount at every tier. The second is structure: a page may not decide
//! a band row by comparing a width or naming a viewport tier, because that
//! comparison would be a second copy of the rule the owner publishes for all
//! three desktop surfaces.

use infiltrator_contract::responsive_viewport::{TIERS, ViewportTier};
use infiltrator_contract::surface_snapshot::PageId;
use infiltrator_presentation::page_chrome::{
    BandMount, BandPlacement, ChromeBandKind, standard_page_chrome,
};
use infiltrator_slint::PageFilterBand;
use infiltrator_slint::surface::harness;

/// The variant the owner publishes for one page at one tier.
fn owner_variant(page: PageId, tier: ViewportTier) -> PageFilterBand {
    match standard_page_chrome(page, tier).mount_of(ChromeBandKind::Filter) {
        BandMount::Mounted(BandPlacement::TitleBand) => PageFilterBand::TitleBand,
        BandMount::Mounted(BandPlacement::OwnRow { .. }) | BandMount::Absent => {
            PageFilterBand::OwnRow
        }
    }
}

/// The proxies page, driven as the navigation opens it.
fn proxies_surface() -> harness::SurfaceHarness {
    let surface = harness::SurfaceHarness::new(None).expect("headless surface");
    surface.open_page("Proxy");
    surface
}

#[test]
fn the_host_publishes_the_owners_placement_for_the_proxies_page() {
    // The surface publishes the owner's answer for the window it is actually
    // showing: the value the pages read is the owner's mount, resolved for the
    // window's own tier.
    let surface = proxies_surface();
    let tier = surface.viewport_tier();
    assert_eq!(
        surface.page_filter_band(),
        owner_variant(PageId::Proxies, tier),
        "the published band is not the owner's mount at {tier:?}"
    );
}

#[test]
fn the_published_variant_equals_the_owners_mount_for_every_route_spelling() {
    // The projection translates the owner's mount; it never re-decides it, so
    // the route spelling cannot change the verdict for the same page.
    for route in ["Proxy", "Proxies", "ProxiesWorkbench"] {
        let surface = harness::SurfaceHarness::new(None).expect("headless surface");
        surface.open_page(route);
        let resolved = surface.viewport_tier();
        assert_eq!(
            surface.page_filter_band(),
            owner_variant(PageId::Proxies, resolved),
            "{route} at {resolved:?}"
        );
    }
}

#[test]
fn the_owner_folds_the_filter_of_a_narrow_page_and_not_of_a_wide_one() {
    // The owner's own rule, spelled once: this is the answer the host
    // publishes, so a surface that disagreed with it would be a second rule.
    for tier in TIERS {
        let expected = match tier {
            ViewportTier::Compact | ViewportTier::Medium => PageFilterBand::TitleBand,
            ViewportTier::Expanded | ViewportTier::Ultra => PageFilterBand::OwnRow,
        };
        assert_eq!(owner_variant(PageId::Proxies, tier), expected, "{tier:?}");
    }
}

/// The pages that mount a filter band, and the rule they must not restate.
fn band_pages() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "page_proxies.slint",
            include_str!("../ui/pages/page_proxies.slint"),
        ),
        (
            "page_observe.slint",
            include_str!("../ui/pages/page_observe.slint"),
        ),
        (
            "page_profiles.slint",
            include_str!("../ui/pages/page_profiles.slint"),
        ),
        (
            "page_about.slint",
            include_str!("../ui/pages/page_about.slint"),
        ),
    ]
}

/// Drops `//` line comments so a rule cannot hide in prose.
fn code(source: &str) -> String {
    source
        .lines()
        .map(|line| match line.find("//") {
            Some(at) => &line[..at],
            None => line,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn no_page_folds_a_band_with_a_private_viewport_rule() {
    for (name, source) in band_pages() {
        let page = code(source);
        for forbidden in [
            "ViewportTier.compact ?",
            "ViewportTier.medium ?",
            "root.width <",
            "root.width >",
        ] {
            assert!(
                !page.contains(forbidden),
                "{name} decides a band row with a private viewport rule: {forbidden}"
            );
        }
    }
}

#[test]
fn the_proxies_page_reads_the_projected_band() {
    let page = code(include_str!("../ui/pages/page_proxies.slint"));
    assert!(
        page.contains("PageChromeBand.filter-owns-row"),
        "the proxies page no longer reads the projected band"
    );
    assert!(
        !page.contains("show-search: !root.compact-layout"),
        "the proxies page still folds its filter with the surface's own density fact"
    );
}
