//! DNS query history table readback for the DNS page.
//!
//! The rows are already filtered and formatted by
//! [`project_dns_history_page`](infiltrator_presentation::dns_query_history_projection::project_dns_history_page);
//! this module only renders the contract projection as one restampable
//! listing, so a later `DnsProjectionUpdated` never leaves stale history.

use crate::pages::dns::{DnsLine, DnsLineKind};
use bevy::ecs::component::Component;
use bevy::ecs::hierarchy::Children;
use bevy::feathers::theme::{ThemeBackgroundColor, ThemeTextColor};
use bevy::scene::{Scene, bsn};
use bevy::ui::prelude::{
    AlignItems, BorderRadius, FlexDirection, JustifyContent, Node, UiRect, percent,
};
use bevy::ui::widget::Text;
use infiltrator_bevy_widgets::feathers_theme::Token;
use infiltrator_bevy_widgets::localization::{LocalizedText, UiLocale};
use infiltrator_bevy_widgets::palette::UiPalette;
use infiltrator_bevy_widgets::palette::rem;
use infiltrator_bevy_widgets::surface::surface_scene;
use infiltrator_bevy_widgets::text::TextRole;
use infiltrator_bevy_widgets::theme::space;
use infiltrator_contract::design_resources;
use infiltrator_presentation::dns_query_history_projection::DnsQueryHistoryPageProjection;

/// Marker on the history card root.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DnsHistoryCard;

/// Marker on the restampable multi-line history listing.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DnsHistoryListing;

/// One line per query, newest first, built only from presentation facts.
pub fn dns_history_listing(history: &DnsQueryHistoryPageProjection) -> String {
    history
        .rows
        .iter()
        .map(|row| {
            format!(
                "{} · {} · {} · {} · {} · {} · {}",
                row.time_text,
                row.domain,
                row.type_label,
                row.status_label,
                row.latency_text,
                row.answer_summary,
                row.server_text,
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The history body, including the localized empty state.
pub fn dns_history_text(history: &DnsQueryHistoryPageProjection, locale: &UiLocale) -> String {
    if history.rows.is_empty() {
        LocalizedText::plain("surface_empty").render(locale)
    } else {
        dns_history_listing(history)
    }
}

/// The history card: contract summary plus the restampable listing.
pub fn dns_history_card_scene(
    history: &DnsQueryHistoryPageProjection,
    palette: &UiPalette,
) -> impl Scene + use<> {
    let summary = history.summary_text.clone();
    let listing = dns_history_text(history, &UiLocale::default());

    surface_scene(
        vec![
            Box::new(bsn! {
                Node {
                    width: percent(100),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                    padding: UiRect::bottom(rem(space::S8)),
                }
                DnsHistoryCard
                Children [
                    Text(summary)
                    DnsLine(DnsLineKind::HistorySummary)
                    TextRole(design_resources::TextRole::BodyStrong)
                ]
            }),
            Box::new(bsn! {
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Column,
                    row_gap: rem(space::S4),
                    padding: UiRect::all(rem(space::S8)),
                    border_radius: BorderRadius::all(rem(palette.control_radius_px)),
                }
                ThemeBackgroundColor({ Token::SurfaceElevated })
                Children [
                    Text(listing)
                    DnsLine(DnsLineKind::HistoryRows)
                    DnsHistoryListing
                    TextRole(design_resources::TextRole::Mono)
                    ThemeTextColor({ Token::InkDim })
                ]
            }),
        ],
        palette,
    )
}
