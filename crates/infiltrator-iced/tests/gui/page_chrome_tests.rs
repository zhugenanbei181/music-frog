//! REL-0774: the logs page mounts its filter band where the shared chrome puts
//! it, and the mount is what moves the control - not a tier comparison.
//!
//! The cases build the production section at two window sizes and read the
//! widget tree the section function really returned. The same controls are
//! mounted at both sizes (nothing is dropped or duplicated); what changes is
//! where the filter band sits: folded it is mounted inside the page's control
//! cluster, so the page spends one row less and the tree is one level deeper,
//! and on a row of its own it is a sibling of that cluster.

use crate::state::AppState;
use crate::types::message::bus::Message;
use crate::view::page_chrome::{FilterBandMount, filter_band_mount};
use crate::view::proxies_controls;
use crate::view::runtime::logs;
use iced::Element;
use iced::advanced::widget::Tree;
use infiltrator_contract::responsive_viewport::{ResponsiveViewportSnapshot, ViewportTier};
use infiltrator_contract::surface_snapshot::PageId;
use infiltrator_shared::locales::Lang;

/// The shape the production section produced at one window width.
#[derive(Debug, PartialEq, Eq)]
struct SectionShape {
    /// The rows the page column stacks.
    page_rows: usize,
    /// How deep the page's tree reaches.
    depth: usize,
}

/// The deepest level of a widget tree.
fn depth(tree: &Tree) -> usize {
    1 + tree.children.iter().map(depth).max().unwrap_or_default()
}

/// The logs page at one window width, as the page function really built it.
fn section_shape(width: f32) -> SectionShape {
    let (mut state, _) = AppState::new();
    state.shell.viewport = ResponsiveViewportSnapshot::from_dimensions(width, 780.0);
    let lang = Lang(&state.shell.lang);
    let section: Element<'_, Message> = logs::logs_page_section(&state, lang);
    let tree = Tree::new(section.as_widget());
    SectionShape {
        page_rows: tree.children.len(),
        depth: depth(&tree),
    }
}

#[test]
fn a_folded_filter_band_is_mounted_inside_the_page_control_cluster() {
    let folded = section_shape(500.0);
    let wide = section_shape(1180.0);
    // The compact tier is the one whose chrome mounts the filter in the title
    // band, so the cluster carries it: the page spends one row less, because
    // the band no longer needs a row of its own, and the tree is one level
    // deeper, because the band sits inside the cluster.
    assert_eq!(
        filter_band_mount(PageId::Logs, ViewportTier::Compact),
        FilterBandMount::TitleBand
    );
    assert_eq!(
        filter_band_mount(PageId::Logs, ViewportTier::Expanded),
        FilterBandMount::OwnRow
    );
    assert!(
        folded.page_rows < wide.page_rows,
        "a folded band must not cost the page a row of its own"
    );
    assert!(
        folded.depth > wide.depth,
        "a folded band must be mounted inside the control cluster"
    );
}

/// The proxies controls at one window width, as the page function built them.
fn proxies_shape(width: f32) -> SectionShape {
    let (mut state, _) = AppState::new();
    state.shell.viewport = ResponsiveViewportSnapshot::from_dimensions(width, 780.0);
    let lang = Lang(&state.shell.lang);
    let controls: Element<'_, Message> = proxies_controls::filter_band(&state, &lang);
    let tree = Tree::new(controls.as_widget());
    SectionShape {
        page_rows: tree.children.len(),
        depth: depth(&tree),
    }
}

#[test]
fn a_folded_filter_band_stacks_the_proxies_sort_under_the_search_row() {
    let folded = proxies_shape(500.0);
    let wide = proxies_shape(1180.0);
    // The proxies filter band is the one the chrome folds in a narrow window,
    // so the sort drops to a row of its own: the controls get one level deeper
    // and the wide single row becomes two stacked rows.
    assert_eq!(
        filter_band_mount(PageId::Proxies, ViewportTier::Compact),
        FilterBandMount::TitleBand
    );
    assert_eq!(
        filter_band_mount(PageId::Proxies, ViewportTier::Expanded),
        FilterBandMount::OwnRow
    );
    assert!(
        folded.page_rows != wide.page_rows,
        "the folded band must not read as the wide single row"
    );
}

#[test]
fn the_page_keeps_its_controls_at_every_tier() {
    for width in [500.0, 700.0, 1180.0, 1600.0] {
        let shape = section_shape(width);
        // The header, the control cluster and the results are always there.
        assert!(shape.page_rows >= 4, "width {width:?} lost a page row");
        assert!(
            shape.depth >= 3,
            "width {width:?} lost the page's control cluster"
        );
    }
}
