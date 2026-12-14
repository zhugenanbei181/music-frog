//! Read the sidebar and the first active connection table row in one native
//! traversal. Never scroll the table to make a clipped row pass the gate.
use crate::sidebar_chrome::{
    SIDEBAR_DOCK_ID, SIDEBAR_STACK_END_ID, SIDEBAR_TOGGLE_ID, SidebarChromeReceipt,
};
use crate::state::AppState;
use crate::state::runtime::ConnectionTab;
use crate::types::app::Route;
use crate::view::runtime::connection_search::row_id;
use iced::advanced::widget::operation::{Outcome, Scrollable};
use iced::advanced::widget::{Id, Operation};
use iced::{Rectangle, Size, Vector};
use infiltrator_contract::connection_view_preference::ConnectionViewMode;
use infiltrator_contract::shell_receipt::primary_content::PrimaryContent;

pub(super) struct FrameBoxes {
    receipt: SidebarChromeReceipt,
    clip: Rectangle,
    offset: Vector,
    pending: Option<(Rectangle, Vector)>,
    row: RowProbe,
}

enum RowProbe {
    NotRequested,
    Seeking(Id),
    Observed(Id, PrimaryContent),
    Ambiguous,
}

impl AppState {
    /// The plain active-table fixture promises data, never a blank viewport.
    pub(crate) fn capture_needs_primary_row(&self) -> bool {
        self.shell.current_route == Route::Connections
            && self.shell.capture_scenario.is_none()
            && self.diag.connection_view.mode == ConnectionViewMode::Table
            && self.runtime.connection_tab == ConnectionTab::Active
    }
}

impl FrameBoxes {
    pub(super) fn for_state(state: &AppState) -> Self {
        let viewport = &state.shell.viewport;
        let target =
            if state.capture_needs_primary_row() && state.diag.connections_model.source_current() {
                // Use the same sorted rows and native widget IDs as connection_table.
                state
                    .diag
                    .connections_model
                    .ordered_rated_rows(&state.diag.connection_rate_book)
                    .first()
                    .map(|rated| row_id(&rated.row.id))
            } else {
                None
            };
        Self::new(Size::new(viewport.width_px, viewport.height_px), target)
    }

    pub(super) fn new(viewport: Size, target: Option<Id>) -> Self {
        Self {
            receipt: SidebarChromeReceipt::default(),
            clip: Rectangle::with_size(viewport),
            offset: Vector::ZERO,
            pending: None,
            row: target.map_or(RowProbe::NotRequested, RowProbe::Seeking),
        }
    }

    fn visual(&self, mut bounds: Rectangle) -> Rectangle {
        bounds.x -= self.offset.x;
        bounds.y -= self.offset.y;
        bounds
    }

    fn measure(&self, bounds: Rectangle) -> PrimaryContent {
        let row = self.visual(bounds);
        if ![row.x, row.y, row.width, row.height]
            .into_iter()
            .all(f32::is_finite)
            || row.width <= 0.0
            || row.height <= 0.0
        {
            return PrimaryContent::Unmeasured;
        }
        // A table can be wider than its horizontal scrollport. Require actual
        // horizontal overlap, but the entire height of the row must fit.
        if row.y < self.clip.y
            || row.y + row.height > self.clip.y + self.clip.height
            || self.clip.intersection(&row).is_none()
        {
            return PrimaryContent::Hidden;
        }
        PrimaryContent::Visible {
            first_row_y_px: row.y.round() as u32,
        }
    }
}

impl Operation<SidebarChromeReceipt> for FrameBoxes {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation<SidebarChromeReceipt>)) {
        let previous = (self.clip, self.offset);
        if let Some((bounds, offset)) = self.pending.take() {
            self.clip = self
                .clip
                .intersection(&self.visual(bounds))
                .unwrap_or_default();
            self.offset += offset;
        }
        visit(self);
        (self.clip, self.offset) = previous;
    }

    fn scrollable(
        &mut self,
        _: Option<&Id>,
        bounds: Rectangle,
        _: Rectangle,
        translation: Vector,
        _: &mut dyn Scrollable,
    ) {
        self.pending = Some((bounds, translation));
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        match id {
            Some(id) if id == &Id::new(SIDEBAR_STACK_END_ID) => {
                self.receipt.stack_end = Some(bounds)
            }
            Some(id) if id == &Id::new(SIDEBAR_TOGGLE_ID) => self.receipt.toggle = Some(bounds),
            Some(id) if id == &Id::new(SIDEBAR_DOCK_ID) => self.receipt.dock = Some(bounds),
            _ => {}
        }
        match &self.row {
            RowProbe::Seeking(target) if Some(target) == id => {
                self.row = RowProbe::Observed(target.clone(), self.measure(bounds));
            }
            RowProbe::Observed(target, _) if Some(target) == id => self.row = RowProbe::Ambiguous,
            _ => {}
        }
    }

    fn finish(&self) -> Outcome<SidebarChromeReceipt> {
        let primary_content = match &self.row {
            RowProbe::NotRequested => PrimaryContent::NotRequested,
            RowProbe::Seeking(_) | RowProbe::Ambiguous => PrimaryContent::Unmeasured,
            RowProbe::Observed(_, content) => *content,
        };
        Outcome::Some(SidebarChromeReceipt {
            primary_content,
            ..self.receipt
        })
    }
}
