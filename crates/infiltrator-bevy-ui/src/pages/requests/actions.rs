//! Interaction reducers for the Requests page.
//!
//! The scene-local observers are attached with `bsn!`'s `on(...)`, so the
//! page needs no global plugin wiring. They read the shared
//! `LatestSurfaceSnapshot` render cache, apply one typed selection change to
//! [`RequestsViewState`], then restamp the mounted rows, summary and chip
//! selection in place. No record list is copied into the view.

use super::view::{
    RequestSelectionControl, RequestSelectionLabel, RequestSelectionVisual, RequestsViewState,
    RequestsViewStateComponent,
};
use super::{RequestFeed, RequestFeedEvent, RequestRecordRow, RequestsPageRoot};
use crate::surface::LatestSurfaceSnapshot;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::observer::On;
use bevy::ecs::query::{With, Without};
use bevy::ecs::system::{Commands, Query, Res, SystemParam};
use bevy::feathers::theme::{ThemeBackgroundColor, ThemeTextColor};
use bevy::ui::prelude::{Display, Node};
use bevy::ui::widget::Text;
use bevy::ui_widgets::Activate;
use infiltrator_bevy_widgets::feathers_theme::Token;
use infiltrator_presentation::request_tracker_projection::project_request_page;
use std::collections::HashSet;

/// Marker on the summary line the page re-projects after a filter change.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RequestsSummaryText;

/// The explicit "close live" outcome control. It is only mounted visible
/// while the typed feed is `Live`.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CloseLiveFeedButton;

#[derive(SystemParam)]
pub(super) struct RequestsSurface<'w, 's> {
    readback: Option<Res<'w, LatestSurfaceSnapshot>>,
    commands: Commands<'w, 's>,
    roots: Query<'w, 's, &'static mut RequestsViewStateComponent, With<RequestsPageRoot>>,
    rows:
        Query<'w, 's, (&'static RequestRecordRow, &'static mut Node), Without<CloseLiveFeedButton>>,
    summaries: Query<'w, 's, &'static mut Text, With<RequestsSummaryText>>,
    visuals: Query<'w, 's, (Entity, &'static RequestSelectionVisual)>,
    labels: Query<'w, 's, (Entity, &'static RequestSelectionLabel)>,
    close_buttons:
        Query<'w, 's, &'static mut Node, (With<CloseLiveFeedButton>, Without<RequestRecordRow>)>,
}

impl RequestsSurface<'_, '_> {
    /// Re-project the mounted page from the readback and the typed view state.
    pub(super) fn refresh(&mut self) {
        let RequestsSurface {
            readback,
            commands,
            roots,
            rows,
            summaries,
            visuals,
            labels,
            close_buttons,
        } = self;
        let Some(readback) = readback.as_deref() else {
            return;
        };
        let view = {
            let Ok(state) = roots.single_mut() else {
                return;
            };
            state.0.clone()
        };
        let projection = project_request_page(&readback.0.requests, &view.filter());
        let visible: HashSet<&str> = projection.rows.iter().map(|row| row.id.as_str()).collect();

        for (row, mut node) in rows.iter_mut() {
            node.display = if visible.contains(row.0.as_str()) {
                Display::Flex
            } else {
                Display::None
            };
        }
        for mut summary in summaries.iter_mut() {
            summary.0 = projection.summary_text.clone();
        }
        for (entity, visual) in visuals.iter() {
            let token = if selection_is_active(&view, &visual.0) {
                Token::AccentContainer
            } else {
                Token::SurfaceElevated
            };
            commands
                .entity(entity)
                .insert(ThemeBackgroundColor(token.theme_token()));
        }
        for (entity, label) in labels.iter() {
            let token = if selection_is_active(&view, &label.0) {
                Token::Accent
            } else {
                Token::InkDim
            };
            commands
                .entity(entity)
                .insert(ThemeTextColor(token.theme_token()));
        }
        for mut node in close_buttons.iter_mut() {
            node.display = if view.feed == RequestFeed::Live {
                Display::Flex
            } else {
                Display::None
            };
        }
    }
}

fn selection_is_active(state: &RequestsViewState, control: &RequestSelectionControl) -> bool {
    match control {
        RequestSelectionControl::Feed(feed) => *feed == state.feed.selected_tab(),
        RequestSelectionControl::Facet(choice) => state.facet_selected(choice),
        RequestSelectionControl::Clear(kind) => state.facet_is_empty(*kind),
    }
}

/// One observer routes every feed tab and every facet chip through the same
/// typed selection owner.
pub(super) fn on_selection_activate(
    activate: On<Activate>,
    controls: Query<&RequestSelectionVisual>,
    mut surface: RequestsSurface,
) {
    let Ok(visual) = controls.get(activate.entity) else {
        return;
    };
    let control = visual.0.clone();
    {
        let RequestsSurface { roots, .. } = &mut surface;
        let Ok(mut state) = roots.single_mut() else {
            return;
        };
        match &control {
            RequestSelectionControl::Feed(feed) => {
                let event = match feed {
                    RequestFeed::Live => RequestFeedEvent::SelectLive,
                    RequestFeed::Recent | RequestFeed::Closed => RequestFeedEvent::SelectRecent,
                };
                state.0.apply_feed(event);
            }
            RequestSelectionControl::Facet(choice) => state.0.toggle_facet(choice),
            RequestSelectionControl::Clear(kind) => state.0.clear_facet(*kind),
        }
    }
    surface.refresh();
}

/// Closing the live feed is an explicit typed transition; it shows the
/// recent records again while remembering the live session was closed.
pub(super) fn on_close_live_activate(_activate: On<Activate>, mut surface: RequestsSurface) {
    {
        let RequestsSurface { roots, .. } = &mut surface;
        let Ok(mut state) = roots.single_mut() else {
            return;
        };
        state.0.apply_feed(RequestFeedEvent::CloseLive);
    }
    surface.refresh();
}
