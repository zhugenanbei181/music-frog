//! Iced's reading of the shared typed page chrome.
//!
//! Where a control band rides is published once by
//! `infiltrator_presentation::page_chrome`. This module is the only site in the
//! surface that turns a published mount into widget rows, so no page can keep a
//! folding rule, a width comparison or a mount flag of its own.

use iced::widget::{Space, column};
use iced::{Element, Length};
use infiltrator_contract::responsive_viewport::ViewportTier;
use infiltrator_contract::surface_snapshot::PageId;
use infiltrator_presentation::page_chrome::{
    BandMount, BandPlacement, ChromeBandKind, standard_page_chrome,
};

use crate::types::message::bus::Message;
use crate::view::theme;

/// The row the shared chrome mounts one page's filter band in.
///
/// Two variants and no flags: the filter rides in the page's title band, or it
/// keeps the row under it. A band the chrome does not mount keeps its own row,
/// because a page that still draws the control has to answer for it, and
/// dropping it quietly would be a second rule written in the widget tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FilterBandMount {
    /// The filter rides with the page title.
    TitleBand,
    /// The filter keeps the row under the page title.
    OwnRow,
}

/// The mount the shared chrome publishes for one page's filter band.
pub(crate) fn filter_band_mount(page: PageId, tier: ViewportTier) -> FilterBandMount {
    match standard_page_chrome(page, tier).mount_of(ChromeBandKind::Filter) {
        BandMount::Mounted(BandPlacement::TitleBand) => FilterBandMount::TitleBand,
        BandMount::Mounted(BandPlacement::OwnRow { .. }) | BandMount::Absent => {
            FilterBandMount::OwnRow
        }
    }
}

/// Mount the header cluster and the filter band at the published mount.
///
/// A folded filter joins the cluster inside the title band; a filter that owns a
/// row keeps the cluster where it is and pays the page's own seam under it. The
/// filter is mounted exactly once either way, so the two readings differ in the
/// row the band sits in and never in the controls the page shows.
pub(crate) fn mount_filter_band<'a>(
    mount: FilterBandMount,
    cluster: Element<'a, Message>,
    filter: Element<'a, Message>,
) -> Vec<Element<'a, Message>> {
    match mount {
        FilterBandMount::TitleBand => vec![
            column![cluster, filter]
                .spacing(theme::SP_XS)
                .width(Length::Fill)
                .into(),
        ],
        FilterBandMount::OwnRow => {
            vec![cluster, Space::new().height(theme::SP_XS).into(), filter]
        }
    }
}

#[cfg(test)]
#[path = "../../tests/gui/page_chrome_tests.rs"]
mod tests;
