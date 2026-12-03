//! Typed intents of the traffic page's audit reader (TRAFFICAUDIT-001).
//!
//! The reader's own selection - the range, the dimension and the process it
//! drilled into - travels as one typed intent family instead of loose bus
//! variants, so the page's vocabulary stays in one place and the bus only
//! carries a single typed step.

use infiltrator_domain::traffic_audit::{TrafficDimension, TrafficWindow};

/// One typed step of the traffic page's audit reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrafficPageIntent {
    /// The range the reader looks at.
    SetWindow(TrafficWindow),
    /// The dimension the ranking list is grouped by.
    SetDimension(TrafficDimension),
    /// Open the cross-dimensional drilldown of one process.
    OpenDrilldown(String),
    /// Close the cross-dimensional drilldown.
    CloseDrilldown,
}
