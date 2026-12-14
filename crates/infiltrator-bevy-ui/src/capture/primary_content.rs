//! First connection row in the settled, unscrolled demo. Read the whole
//! row, not the inset hit target used by interactive capture.
use crate::pages::connections::{ConnectionsScrollArea, LastConnectionsProjection};
use crate::pages::connections_view::{ConnectionRow, ConnectionsViewState};
use crate::pages::connections_virtual::sorted_connection_order;
use bevy::camera::visibility::InheritedVisibility;
use bevy::ecs::query::{QueryData, With};
use bevy::ecs::system::{Query, Res, SystemParam};
use bevy::math::{Mat2, Rect, Vec2};
use bevy::ui::{CalculatedClip, ComputedNode, Display, Node, UiGlobalTransform};
use bevy::window::Window;
use infiltrator_contract::connection::ConnectionStreamPhase;
use infiltrator_contract::shell_receipt::primary_content::PrimaryContent;

#[derive(QueryData)]
pub(super) struct RowBox {
    index: &'static ConnectionRow,
    node: &'static Node,
    visible: &'static InheritedVisibility,
    computed: &'static ComputedNode,
    transform: &'static UiGlobalTransform,
    clip: Option<&'static CalculatedClip>,
}

#[derive(SystemParam)]
pub(super) struct ConnectionRows<'w, 's> {
    view: Option<Res<'w, ConnectionsViewState>>,
    last: Option<Res<'w, LastConnectionsProjection>>,
    scroll: Query<'w, 's, &'static ComputedNode, With<ConnectionsScrollArea>>,
    rows: Query<'w, 's, RowBox>,
}

impl ConnectionRows<'_, '_> {
    pub(super) fn measure(&self, window: &Window) -> PrimaryContent {
        let (Some(view), Some(source), Ok(scroll)) = (
            self.view.as_deref(),
            self.last.as_ref().and_then(|state| state.0.as_ref()),
            self.scroll.single(),
        ) else {
            return PrimaryContent::Unmeasured;
        };
        if !view.page.mode().is_flat()
            || !view.page.query().is_empty()
            || source.stream_phase != ConnectionStreamPhase::Live
            || scroll.scroll_position.y != 0.0
            || window.scale_factor() != 1.0
        {
            return PrimaryContent::Unmeasured;
        }
        let order = sorted_connection_order(source, view.page.sort_key());
        let Some(&first) = order.first() else {
            return PrimaryContent::Unmeasured;
        };
        let mut matches = self.rows.iter().filter(|row| row.index.0 == first);
        let (Some(row), None) = (matches.next(), matches.next()) else {
            return PrimaryContent::Unmeasured;
        };
        if row.node.display == Display::None || !row.visible.get() {
            return PrimaryContent::Hidden;
        }
        let Some(clip) = row.clip else {
            return PrimaryContent::Unmeasured;
        };
        measure_row(window.size(), row.computed.size(), row.transform, clip)
    }
}

fn measure_row(
    window: Vec2,
    size: Vec2,
    transform: &UiGlobalTransform,
    clip: &CalculatedClip,
) -> PrimaryContent {
    let world = transform.affine();
    // These native table boxes only translate. Never guess a bounding box
    // for a scaled or rotated view.
    if !window.is_finite()
        || window.min_element() <= 0.0
        || !size.is_finite()
        || size.min_element() <= 0.0
        || !world.translation.is_finite()
        || world.matrix2 != Mat2::IDENTITY
    {
        return PrimaryContent::Unmeasured;
    }
    let row = Rect::from_center_size(world.translation, size);
    let mut viewport = Rect::from_corners(Vec2::ZERO, window);
    let Some(clips) = clip.rects() else {
        return PrimaryContent::Hidden;
    };
    for inherited in clips {
        let local = inherited.world_to_clip_local;
        if local.matrix2 != Mat2::IDENTITY
            || !local.translation.is_finite()
            || inherited.rect.min.is_nan()
            || inherited.rect.max.is_nan()
        {
            return PrimaryContent::Unmeasured;
        }
        viewport.min = viewport.min.max(inherited.rect.min - local.translation);
        viewport.max = viewport.max.min(inherited.rect.max - local.translation);
    }
    if row.min.y < viewport.min.y
        || row.max.y > viewport.max.y
        || row.min.x.max(viewport.min.x) >= row.max.x.min(viewport.max.x)
    {
        return PrimaryContent::Hidden;
    }
    PrimaryContent::Visible {
        first_row_y_px: row.min.y.round() as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::Affine2;

    #[test]
    fn first_row_needs_full_height_but_not_full_width() {
        let window = Vec2::new(720.0, 480.0);
        let size = Vec2::new(800.0, 60.0);
        let clip = CalculatedClip::default().with_rect(
            Rect::new(-100.0, -50.0, 100.0, 50.0),
            &UiGlobalTransform::from(Affine2::from_translation(Vec2::new(240.0, 300.0))),
        );
        let measure = |x, y| {
            measure_row(
                window,
                size,
                &UiGlobalTransform::from(Affine2::from_translation(Vec2::new(x, y))),
                &clip,
            )
        };
        assert_eq!(
            measure(400.0, 280.0),
            PrimaryContent::Visible {
                first_row_y_px: 250
            }
        );
        assert_eq!(measure(400.0, 279.0), PrimaryContent::Hidden);
        assert_eq!(measure(400.0, 321.0), PrimaryContent::Hidden);
        assert_eq!(measure(740.0, 280.0), PrimaryContent::Hidden);
        assert_eq!(measure(400.0, f32::NAN), PrimaryContent::Unmeasured);
    }
}
