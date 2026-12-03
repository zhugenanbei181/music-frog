//! REL-0774: Iced's page bands are read from the shared typed `PageChrome`.
//!
//! Where a control band mounts and which bands share a row is published once
//! by `infiltrator_presentation::page_chrome`. A page that reaches past that
//! projection - reading the connection-specific placement struct, comparing a
//! viewport tier, or keeping a mount flag of its own - shows the reader a
//! different page for the same window, which is exactly the drift REL-0774
//! closes. These cases read the page's own source so the rule cannot come
//! back quietly in prose or a renamed local.

use infiltrator_contract::connection_view_preference::ConnectionViewMode;
use infiltrator_contract::responsive_viewport::TIERS;
use infiltrator_presentation::page_chrome::{
    BandPlacement, ChromeBandKind, connection_page_chrome_projection,
};

const CONNECTIONS_PAGE: &str = include_str!("../../src/view/runtime/connections.rs");

/// Strips `//` line comments so a rule cannot hide in prose.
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
fn the_page_reads_the_traffic_band_from_the_typed_chrome() {
    let page = code(CONNECTIONS_PAGE);
    assert!(
        page.contains("connection_page_chrome_projection("),
        "the connections page no longer projects its bands through page_chrome"
    );
    assert!(
        page.contains("ChromeBandKind::TrafficSummary"),
        "the traffic band is no longer addressed by its shared band identity"
    );
    assert!(
        !page.contains("chrome.traffic"),
        "the traffic band reads the connection placement struct instead of the typed chrome"
    );
}

#[test]
fn the_page_keeps_no_private_band_rule() {
    let page = code(CONNECTIONS_PAGE);
    for forbidden in [".is_narrow()", ".is_compact()", "ViewportTier::"] {
        assert!(
            !page.contains(forbidden),
            "the connections page states a band rule of its own: {forbidden}"
        );
    }
}

#[test]
fn the_traffic_mount_matches_the_published_placement_at_every_tier() {
    for tier in TIERS {
        for mode in [ConnectionViewMode::List, ConnectionViewMode::Table] {
            let chrome = connection_page_chrome_projection(tier, mode);
            let folded = matches!(
                chrome.mount_of(ChromeBandKind::TrafficSummary).placement(),
                Some(BandPlacement::TitleBand)
            );
            // The page folds the summary into the title band exactly when the
            // owner places it there, so the row the summary spends is one
            // fact with one source.
            assert_eq!(folded, tier.is_narrow(), "{tier:?} {mode:?}");
        }
    }
}
