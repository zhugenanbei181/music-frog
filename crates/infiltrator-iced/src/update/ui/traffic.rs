//! TEA adapter for the traffic page audit reader (TRAFFICAUDIT-001).
//!
//! The reader selection travels as one typed intent family: the range, the
//! dimension and the drilled process. The owner answers every one of them
//! with a readback; this adapter only moves the selection and never folds a
//! ranking of its own.

use crate::state::AppState;
use crate::types::message::bus::Message;
use crate::types::message::traffic_page_intent::TrafficPageIntent;
use iced::Task;

impl AppState {
    pub(crate) fn update_traffic_page(&mut self, intent: TrafficPageIntent) -> Task<Message> {
        match intent {
            TrafficPageIntent::SetWindow(window) => {
                self.diag.traffic_audit.window = window;
            }
            TrafficPageIntent::SetDimension(dimension) => {
                self.diag.traffic_audit.dimension = dimension;
            }
            TrafficPageIntent::OpenDrilldown(process) => {
                self.diag.traffic_audit.open_drilldown(process);
            }
            TrafficPageIntent::CloseDrilldown => {
                self.diag.traffic_audit.close_drilldown();
            }
        }
        Task::none()
    }
}
