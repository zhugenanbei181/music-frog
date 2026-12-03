//! The Requests page (最近请求): the request tracker's own readback.
//!
//! FlClash's desktop navigation ships a Requests row whose page carries a
//! live/recent feed switch and a table of the tracker's records. The contract
//! publishes exactly those facts in [`RequestTrackerSnapshot`]: `records`,
//! `active_count`, `total_requests_observed` and `tracking_state`. This page
//! renders them through the shared presentation projection, so it owns no
//! second copy of any business fact.
//!
//! The feed selection is a typed view state with a typed toggle. The
//! reference's live feed also closes live connections and offers five faceted
//! filters (network, rule, MITM, app, proxy chain). The contract publishes the
//! typed facet vocabulary and the option lists, so this page renders those
//! choices directly and leaves matching in `RequestHistoryFilter`.

pub mod actions;
pub mod facets;
pub mod view;

use crate::route::{PageRoot, Route};
use crate::surface::LatestSurfaceSnapshot;
use actions::{
    CloseLiveFeedButton, RequestsSummaryText, on_close_live_activate, on_selection_activate,
};
use bevy::app::{App, Plugin, Update};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::event::Event;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::observer::On;
use bevy::ecs::query::{With, Without};
use bevy::ecs::system::{Commands, Query, Res, SystemParam};
use bevy::feathers::theme::{ThemeBackgroundColor, ThemeTextColor};
use bevy::scene::{CommandsSceneExt, Scene, bsn, on};
use bevy::ui::prelude::{
    AlignItems, BorderRadius, Display, FlexDirection, JustifyContent, Node, Overflow, UiRect,
    percent,
};
use bevy::ui::widget::Text;
use bevy::ui_widgets::{Button, ScrollArea};
use facets::facet_filter_bar;
use infiltrator_bevy_widgets::feathers_theme::Token;
use infiltrator_bevy_widgets::localization::LocalizedText;
use infiltrator_bevy_widgets::palette::{UiPalette, rem};
use infiltrator_bevy_widgets::text::TextRole;
use infiltrator_bevy_widgets::theme::space;
use infiltrator_contract::design_resources;
use infiltrator_contract::request_tracker::facets::{RequestFacetSelection, RequestMitmFacet};
use infiltrator_contract::request_tracker::{
    RequestHistoryFilter, RequestStatusFilter, RequestTrackerSnapshot, RequestTrackingState,
};
use infiltrator_presentation::request_tracker_projection::{
    RequestPageProjection, RequestRowProjection, project_request_page,
};
use std::collections::{HashMap, HashSet};
use view::{
    RequestSelectionControl, RequestSelectionLabel, RequestSelectionVisual, RequestsViewState,
    RequestsViewStateComponent,
};

/// Root marker on the Requests page scene.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct RequestsPageRoot;

/// The scroll container whose children are the published request rows.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RequestsRowsContainer;

/// A shared snapshot update carrying the tracker readback this page renders.
#[derive(Event, Clone, Debug, PartialEq, Eq)]
pub struct RequestsProjectionUpdated(pub RequestTrackerSnapshot);

/// Which feed the page is showing.
///
/// The live/recent surface plus its explicit "close live" outcome.
///
/// The upstream two-tab feed is joined by a typed third state: closing the
/// live view returns the page to the recent records but remembers that live
/// was closed on purpose. The page never rebuilds that stage from booleans or
/// by comparing record ids.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RequestFeed {
    /// The tracker's recorded history, newest first.
    #[default]
    Recent,
    /// Only the requests the owner reports as active.
    Live,
    /// Live was explicitly closed; the page shows the recent feed again.
    Closed,
}

/// The typed transitions the Requests feed accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestFeedEvent {
    SelectRecent,
    SelectLive,
    CloseLive,
}

impl RequestFeed {
    /// The feeds offered as tabs. `Closed` is an outcome, not a tab.
    pub const TABS: [Self; 2] = [Self::Recent, Self::Live];

    /// The locale key that names this feed on its tab.
    pub fn title_key(self) -> &'static str {
        match self {
            Self::Recent | Self::Closed => "nav_requests",
            Self::Live => "conn_state_live",
        }
    }

    /// The tab this state presents as selected.
    pub const fn selected_tab(self) -> Self {
        match self {
            Self::Recent | Self::Closed => Self::Recent,
            Self::Live => Self::Live,
        }
    }

    /// Apply one typed feed transition with an exhaustive match.
    pub const fn apply(self, event: RequestFeedEvent) -> Self {
        match (self, event) {
            (_, RequestFeedEvent::SelectRecent) => Self::Recent,
            (_, RequestFeedEvent::SelectLive) => Self::Live,
            (Self::Live, RequestFeedEvent::CloseLive) => Self::Closed,
            (Self::Recent | Self::Closed, RequestFeedEvent::CloseLive) => self,
        }
    }

    /// The owner's typed filter this feed reads.
    pub const fn filter(self) -> RequestHistoryFilter {
        match self {
            Self::Recent => RequestHistoryFilter {
                keyword: None,
                network: None,
                outbound: None,
                rule: None,
                mitm: None,
                app: None,
                status_filter: RequestStatusFilter::All,
            },
            Self::Live => RequestHistoryFilter {
                keyword: None,
                network: None,
                outbound: None,
                rule: None,
                mitm: None,
                app: None,
                status_filter: RequestStatusFilter::ActiveOnly,
            },
            Self::Closed => RequestHistoryFilter {
                keyword: None,
                network: None,
                outbound: None,
                rule: None,
                mitm: None,
                app: None,
                status_filter: RequestStatusFilter::All,
            },
        }
    }

    /// Fold contract-owned facet selections into this feed's status filter.
    ///
    /// Matching remains in the contract; the view never scans and compares
    /// rule/app/MITM strings itself.
    pub fn filter_with_facets(self, facets: RequestFacetSelection) -> RequestHistoryFilter {
        self.filter().with_facets(facets)
    }
}

/// Marker on a feed tab, carrying the typed feed it selects.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RequestFeedTab(pub RequestFeed);

/// Marker on a record row, so a test can prove the published records render.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestRecordRow(pub String);

/// One mutable text line of a request row, keyed by the row's stable identity.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestRowText(pub String, pub RequestRowTextKind);

/// The mutable copy lines on one request row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RequestRowTextKind {
    #[default]
    Host,
    Source,
    Status,
    Rule,
    Outbound,
    Traffic,
}

fn row_source_text(row: &RequestRowProjection) -> String {
    match &row.app_id {
        Some(app) => format!("{} · {} · {app}", row.time_text, row.network_label),
        None => format!("{} · {}", row.time_text, row.network_label),
    }
}

fn row_status_text(row: &RequestRowProjection) -> String {
    match row.mitm {
        Some(RequestMitmFacet::Intercepted) => format!("{} · MITM", row.status_label),
        None => row.status_label.to_owned(),
    }
}

fn row_traffic_text(row: &RequestRowProjection) -> String {
    format!(
        "{} · {} · {}",
        row.upload_text, row.download_text, row.duration_text
    )
}

fn status_token(role: &str) -> Token {
    match role {
        "success" => Token::Success,
        "warning" => Token::Warning,
        "danger" => Token::Danger,
        _ => Token::InkDim,
    }
}

fn row_text(row: &RequestRowProjection, kind: RequestRowTextKind) -> String {
    match kind {
        RequestRowTextKind::Host => row.host.clone(),
        RequestRowTextKind::Source => row_source_text(row),
        RequestRowTextKind::Status => row_status_text(row),
        RequestRowTextKind::Rule => row.rule_label.clone(),
        RequestRowTextKind::Outbound => row.outbound_label.clone(),
        RequestRowTextKind::Traffic => row_traffic_text(row),
    }
}

/// One row of the request table, as the shared projection published it.
fn request_row_scene(
    row: &RequestRowProjection,
    visible: bool,
    palette: &UiPalette,
) -> impl Scene + use<> {
    bsn! {
        Node {
            width: percent(100),
            display: { if visible { Display::Flex } else { Display::None } },
            flex_direction: FlexDirection::Column,
            row_gap: rem(space::S4),
            padding: UiRect::all(rem(space::S8)),
            border_radius: BorderRadius::all(rem(palette.control_radius_px)),
        }
        ThemeBackgroundColor({ Token::SurfaceElevated })
        RequestRecordRow({ row.id.clone() })
        Children [
            Node {
                width: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
            }
            Children [
                Node { flex_direction: FlexDirection::Column }
                Children [
                    Text({ row.host.clone() })
                    TextRole(design_resources::TextRole::BodyStrong)
                    RequestRowText({ row.id.clone() }, RequestRowTextKind::Host)
                    --
                    Text({ row_source_text(row) })
                    TextRole(design_resources::TextRole::Caption)
                    ThemeTextColor({ Token::InkDim })
                    RequestRowText({ row.id.clone() }, RequestRowTextKind::Source)
                ]
                --
                Text({ row_status_text(row) })
                TextRole(design_resources::TextRole::Caption)
                ThemeTextColor({ status_token(row.status_role) })
                RequestRowText({ row.id.clone() }, RequestRowTextKind::Status)
            ]
            --
            Node {
                width: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
            }
            Children [
                Text({ row.rule_label.clone() })
                TextRole(design_resources::TextRole::Caption)
                RequestRowText({ row.id.clone() }, RequestRowTextKind::Rule)
                --
                Text({ row.outbound_label.clone() })
                TextRole(design_resources::TextRole::Caption)
                RequestRowText({ row.id.clone() }, RequestRowTextKind::Outbound)
            ]
            --
            Text({ row_traffic_text(row) })
            TextRole(design_resources::TextRole::Caption)
            ThemeTextColor({ Token::InkDim })
            RequestRowText({ row.id.clone() }, RequestRowTextKind::Traffic)
        ]
    }
}

/// One feed tab, selected according to the page's typed feed state.
fn feed_tab_scene(feed: RequestFeed, active: RequestFeed) -> Box<dyn Scene> {
    let selected = feed == active.selected_tab();
    Box::new(bsn! {
            Node {
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                padding: UiRect::axes(rem(space::S12), rem(space::S4)),
                border_radius: BorderRadius::MAX,
            }
            ThemeBackgroundColor({ if selected { Token::AccentContainer } else { Token::SurfaceElevated } })
            Button
            RequestFeedTab(feed)
            RequestSelectionVisual({ RequestSelectionControl::Feed(feed) })
            on(on_selection_activate)
            Children [
                LocalizedText::plain(feed.title_key())
                TextRole(design_resources::TextRole::Caption)
                ThemeTextColor({ if selected { Token::Accent } else { Token::InkDim } })
                RequestSelectionLabel({ RequestSelectionControl::Feed(feed) })
            ]
    })
}

/// The explicit close-live control. `Closed` and `Recent` hide it; only the
/// live feed offers the close outcome.
fn close_live_button_scene(view: &RequestsViewState) -> Box<dyn Scene> {
    let visible = view.feed == RequestFeed::Live;
    Box::new(bsn! {
            Node {
                display: { if visible { Display::Flex } else { Display::None } },
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                column_gap: rem(space::S2),
                padding: UiRect::axes(rem(space::S12), rem(space::S4)),
                border_radius: BorderRadius::MAX,
            }
            ThemeBackgroundColor({ Token::SurfaceElevated })
            Button
            CloseLiveFeedButton
            on(on_close_live_activate)
            Children [
                LocalizedText::plain("common_close")
                TextRole(design_resources::TextRole::Caption)
                ThemeTextColor({ Token::InkDim })
                --
                LocalizedText::plain("conn_state_live")
                TextRole(design_resources::TextRole::Caption)
                ThemeTextColor({ Token::InkDim })
            ]
    })
}

/// The Requests page: the feed switch, the five facet filters, the tracker's
/// own summary, and every published record in a scrollable table. All records
/// mount once; filtering only toggles row visibility through the contract.
pub fn requests_page(
    snapshot: &RequestTrackerSnapshot,
    feed: RequestFeed,
    palette: &UiPalette,
) -> Box<dyn Scene> {
    requests_page_with_state(snapshot, RequestsViewState::new(feed), palette)
}

pub fn requests_page_with_state(
    snapshot: &RequestTrackerSnapshot,
    view: RequestsViewState,
    palette: &UiPalette,
) -> Box<dyn Scene> {
    let projection = project_request_page(snapshot, &view.filter());
    let visible: HashSet<&str> = projection.rows.iter().map(|row| row.id.as_str()).collect();
    // Every published record mounts once: the feed and facet filters only
    // toggle row visibility, so clearing a filter restores the same entities.
    let row_scenes: Vec<Box<dyn Scene>> = snapshot
        .records
        .iter()
        .rev()
        .map(RequestRowProjection::from_record)
        .map(|row| {
            let is_visible = visible.contains(row.id.as_str());
            Box::new(request_row_scene(&row, is_visible, palette)) as Box<dyn Scene>
        })
        .collect();
    let mut header_controls: Vec<Box<dyn Scene>> = RequestFeed::TABS
        .into_iter()
        .map(|item| feed_tab_scene(item, view.feed))
        .collect();
    header_controls.push(close_live_button_scene(&view));
    let facet_bar = facet_filter_bar(snapshot, &view, palette);
    // The presentation owner already publishes the localized summary from the
    // snapshot's own counts; the page does not restate those numbers in a
    // second sentence of its own.
    let summary = request_summary_text(&projection);
    let state = snapshot.tracking_state;

    Box::new(bsn! {
            Node {
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                row_gap: rem(space::S12),
            }
            PageRoot(Route::Requests)
            RequestsPageRoot
            RequestsViewStateComponent(RequestsViewState::from_parts(
                view.feed,
                view.facets.clone(),
            ))
            Children [
                Node {
                    width: percent(100),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                }
                Children [
                    LocalizedText::plain("nav_requests") TextRole(design_resources::TextRole::Heading)
                    --
                    Node { column_gap: rem(space::S4) }
                    Children [
                        { header_controls }
                    ]
                ]
                --
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Column,
                    row_gap: rem(space::S4),
                    padding: UiRect::all(rem(space::S8)),
                    border_radius: BorderRadius::all(rem(palette.control_radius_px)),
                }
                ThemeBackgroundColor({ Token::SurfaceElevated })
                Children [
                    Text(summary) TextRole(design_resources::TextRole::Body) RequestsSummaryText
                    --
                    LocalizedText::plain(tracking_state_text(state))
                    TextRole(design_resources::TextRole::Caption)
                    ThemeTextColor({ Token::InkDim })
                ]
                --
                @{ facet_bar }
                --
                Node {
                    width: percent(100),
                    flex_grow: 1.0,
                    flex_shrink: 1.0,
                    flex_basis: rem(space::S0),
                    min_height: rem(space::S0),
                    flex_direction: FlexDirection::Column,
                    row_gap: rem(space::S4),
                    overflow: Overflow::scroll_y(),
                }
                RequestsRowsContainer
                ScrollArea
                Children [ { row_scenes } ]
            ]
    })
}

fn tracking_state_text(state: RequestTrackingState) -> &'static str {
    match state {
        RequestTrackingState::Active => LocalizedText::plain("status_running").key,
        RequestTrackingState::Paused => LocalizedText::plain("status_paused").key,
    }
}

fn request_summary_text(projection: &RequestPageProjection) -> String {
    projection.summary_text.clone()
}

/// The page plugin reacts to owner snapshot updates. Rows are reconciled by
/// stable record identity; every published record stays mounted so clearing a
/// facet restores rows instead of requiring a full re-read.
pub struct RequestsPagePlugin;

impl Plugin for RequestsPagePlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(reconcile_requests_rows);
        app.add_systems(Update, sort_requests_rows);
    }
}

#[derive(SystemParam)]
struct RequestsReconcileParams<'w, 's> {
    palette: Res<'w, UiPalette>,
    roots: Query<'w, 's, &'static RequestsViewStateComponent, With<RequestsPageRoot>>,
    containers: Query<'w, 's, (Entity, Option<&'static Children>), With<RequestsRowsContainer>>,
    rows: Query<'w, 's, &'static RequestRecordRow>,
    row_nodes: Query<
        'w,
        's,
        (&'static RequestRecordRow, &'static mut Node),
        Without<RequestsRowsContainer>,
    >,
    row_texts: Query<
        'w,
        's,
        (
            Entity,
            &'static RequestRowText,
            &'static mut Text,
            Option<&'static ThemeTextColor>,
        ),
        Without<RequestsRowsContainer>,
    >,
    summaries:
        Query<'w, 's, &'static mut Text, (With<RequestsSummaryText>, Without<RequestRowText>)>,
}

fn reconcile_requests_rows(
    update: On<RequestsProjectionUpdated>,
    mut commands: Commands,
    mut queries: RequestsReconcileParams,
) {
    let Ok(view) = queries.roots.single() else {
        return;
    };
    let Ok((container, children)) = queries.containers.single() else {
        return;
    };
    let filter = view.0.filter();
    let snapshot = &update.0;
    let projection = project_request_page(snapshot, &filter);
    let visible: HashSet<&str> = projection.rows.iter().map(|row| row.id.as_str()).collect();
    let rendered: Vec<RequestRowProjection> = snapshot
        .records
        .iter()
        .rev()
        .map(RequestRowProjection::from_record)
        .collect();
    let by_id: HashMap<&str, &RequestRowProjection> =
        rendered.iter().map(|row| (row.id.as_str(), row)).collect();
    let existing: HashMap<&str, Entity> = children
        .into_iter()
        .flat_map(|children| children.iter().copied())
        .filter_map(|entity| {
            queries
                .rows
                .get(entity)
                .ok()
                .map(|row| (row.0.as_str(), entity))
        })
        .collect();

    for row in &rendered {
        if !existing.contains_key(row.id.as_str()) {
            commands
                .spawn_scene(request_row_scene(
                    row,
                    visible.contains(row.id.as_str()),
                    &queries.palette,
                ))
                .insert(ChildOf(container));
        }
    }
    for (id, entity) in existing {
        if !by_id.contains_key(id) {
            commands.entity(entity).despawn();
        }
    }
    for (row, mut node) in &mut queries.row_nodes {
        node.display = if visible.contains(row.0.as_str()) {
            Display::Flex
        } else {
            Display::None
        };
    }
    for (entity, marker, mut text, ink) in &mut queries.row_texts {
        let Some(row) = by_id.get(marker.0.as_str()) else {
            continue;
        };
        let value = row_text(row, marker.1);
        if text.0 != value {
            text.0 = value;
        }
        if marker.1 == RequestRowTextKind::Status
            && let Some(ink) = ink
        {
            let token = status_token(row.status_role).theme_token();
            if ink.0 != token {
                commands.entity(entity).insert(ThemeTextColor(token));
            }
        }
    }
    for mut summary in &mut queries.summaries {
        if summary.0 != projection.summary_text {
            summary.0.clone_from(&projection.summary_text);
        }
    }
}

/// New row entities join the container after the observer's commands flush.
/// This cheap ordering pass makes their position match the owner's newest-first
/// record order without rebuilding any row.
fn sort_requests_rows(
    latest: Option<Res<LatestSurfaceSnapshot>>,
    mut containers: Query<&mut Children, With<RequestsRowsContainer>>,
    rows: Query<&RequestRecordRow>,
) {
    let Some(latest) = latest else {
        return;
    };
    let ranks: HashMap<&str, usize> = latest
        .0
        .requests
        .records
        .iter()
        .rev()
        .enumerate()
        .map(|(rank, record)| (record.id.as_str(), rank))
        .collect();
    for mut children in &mut containers {
        children.sort_by_key(|entity| {
            rows.get(*entity)
                .ok()
                .and_then(|row| ranks.get(row.0.as_str()).copied())
                .unwrap_or(usize::MAX)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::request_tracker::facets::{
        RequestAppId, RequestMitmObservation, RequestRuleKind,
    };
    use infiltrator_contract::request_tracker::{RequestNetwork, RequestRecord, RequestStatus};

    #[test]
    fn the_feed_is_a_typed_three_state_selection() {
        assert_eq!(RequestFeed::TABS.len(), 2);
        assert_eq!(
            RequestFeed::Recent.apply(RequestFeedEvent::SelectLive),
            RequestFeed::Live
        );
        assert_eq!(
            RequestFeed::Live.apply(RequestFeedEvent::CloseLive),
            RequestFeed::Closed
        );
        assert_eq!(
            RequestFeed::Closed.apply(RequestFeedEvent::CloseLive),
            RequestFeed::Closed
        );
        assert_eq!(
            RequestFeed::Closed.apply(RequestFeedEvent::SelectLive),
            RequestFeed::Live
        );
        assert_eq!(RequestFeed::Closed.selected_tab(), RequestFeed::Recent);
        assert_eq!(RequestFeed::Closed.filter(), RequestFeed::Recent.filter());
    }

    #[test]
    fn the_live_feed_reads_the_owners_active_only_filter() {
        let snapshot = RequestTrackerSnapshot::demo_fixture();
        let live = project_request_page(&snapshot, &RequestFeed::Live.filter());
        assert_eq!(live.filtered_count, 1);
        assert_eq!(live.rows[0].id, "req-2");
        let recent = project_request_page(&snapshot, &RequestFeed::Recent.filter());
        assert_eq!(recent.filtered_count, 3);
    }

    #[test]
    fn the_summary_names_the_snapshot_counts() {
        let snapshot = RequestTrackerSnapshot::demo_fixture();
        let projection = project_request_page(&snapshot, &RequestFeed::Recent.filter());
        let text = request_summary_text(&projection);
        assert!(text.contains("3"));
        assert_eq!(
            tracking_state_text(RequestTrackingState::Paused),
            "status_paused"
        );
    }

    #[test]
    fn every_published_record_fact_reaches_a_row() {
        let record = RequestRecord::new(
            "req-42",
            1741300000000,
            "api.github.com:443",
            RequestNetwork::Tcp,
            "HongKong-01",
        )
        .with_type_name("HTTPS")
        .with_rule("DomainSuffix", "github.com")
        .with_traffic(1024, 8192, 450)
        .with_status(RequestStatus::Closed);
        let row = RequestRowProjection::from_record(&record);
        assert_eq!(row.host, "api.github.com:443");
        assert_eq!(row.network_label, "TCP · HTTPS");
        assert_eq!(row.rule_label, "DomainSuffix(github.com)");
        assert_eq!(row.outbound_label, "HongKong-01");
        assert_eq!(row.upload_text, "1.00 KB");
        assert_eq!(row.rule_kind, RequestRuleKind::DomainSuffix);
        assert_eq!(row.app_id, None);
        assert_eq!(row.mitm, None);
        assert_eq!(row.status_label, "已关闭");
    }

    #[test]
    fn the_three_new_facets_are_consumed_through_the_contract_filter() {
        let intercepted = RequestRecord::new(
            "req-mitm",
            1741300000000,
            "api.github.com:443",
            RequestNetwork::Tcp,
            "HongKong-01",
        )
        .with_rule("DomainSuffix", "github.com")
        .with_process("git", Some("/usr/bin/git".to_owned()))
        .with_mitm(RequestMitmObservation::Intercepted);
        let mut snapshot = RequestTrackerSnapshot::demo_fixture();
        snapshot.records.push(intercepted);

        let facets = RequestFacetSelection {
            rule: Some(RequestRuleKind::DomainSuffix),
            mitm: Some(RequestMitmFacet::Intercepted),
            app: RequestAppId::from_process_name("git"),
            ..Default::default()
        };
        let filter = RequestFeed::Recent.filter_with_facets(facets);
        let page = project_request_page(&snapshot, &filter);
        assert_eq!(page.filtered_count, 1);
        assert_eq!(page.rows[0].id, "req-mitm");
        assert_eq!(page.rows[0].rule_kind, RequestRuleKind::DomainSuffix);
        assert_eq!(
            page.rows[0].app_id.as_ref().map(RequestAppId::as_str),
            Some("git")
        );
        assert_eq!(page.rows[0].mitm, Some(RequestMitmFacet::Intercepted));
    }
}
