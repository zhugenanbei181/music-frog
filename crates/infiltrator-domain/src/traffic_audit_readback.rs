//! The shared traffic-audit read model.
//!
//! The accumulator answers one `(dimension, window)` ask with these facts;
//! every surface consumes the same typed answer instead of importing an
//! application-private DTO or folding a second ranking.

use crate::traffic_audit::{TrafficDimension, TrafficStats, TrafficWindow};

/// Monotonic identity of one audit mutation.
///
/// The command owner publishes this alongside a clear receipt, and readbacks
/// carry the same value so a delayed surface frame cannot overwrite a newer
/// owner answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TrafficAuditRevision(u64);

impl TrafficAuditRevision {
    /// The first revision an empty owner starts at.
    pub const INITIAL: Self = Self(0);

    /// Numeric revision, useful at a persistence / wire boundary.
    pub const fn get(self) -> u64 {
        self.0
    }

    /// Next revision, saturating instead of wrapping an owner-visible token.
    pub const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

/// One ranked entity of a window.
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficAuditRow {
    pub entity: String,
    pub upload_bytes: u64,
    pub download_bytes: u64,
    pub total_bytes: u64,
    /// Unique connection ids observed for this entity in the window.
    pub session_count: u64,
    /// Share of the window's whole traffic, in percent.
    pub share_percent: f64,
}

/// One bucket of the whole-traffic trend a window is drawn from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrafficAuditPoint {
    pub bucket_secs: u64,
    pub upload_bytes: u64,
    pub download_bytes: u64,
}

impl TrafficAuditPoint {
    pub fn total_bytes(self) -> u64 {
        self.upload_bytes.saturating_add(self.download_bytes)
    }
}

/// Everything one `(dimension, window)` ask answers with.
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficAuditReadback {
    /// The ask this readback answers, so a reader cannot mistake one window's
    /// rows for another's.
    pub dimension: TrafficDimension,
    pub window: TrafficWindow,
    pub revision: TrafficAuditRevision,
    pub rows: Vec<TrafficAuditRow>,
    pub trend: Vec<TrafficAuditPoint>,
    pub totals: TrafficStats,
}

impl TrafficAuditReadback {
    /// The largest total across the rows, used to scale a row's bar.
    pub fn peak_row_total(&self) -> u64 {
        self.rows.first().map(|row| row.total_bytes).unwrap_or(0)
    }
}

/// The child family beneath a process in a drilldown tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TrafficDrilldownBranch {
    Domain,
    Device,
}

/// One entity and its owner-reduced traffic facts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrafficDrilldownEntity {
    pub entity: String,
    pub stats: TrafficStats,
}

/// One domain or source-address branch beneath a process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrafficDrilldownBranchRow {
    pub branch: TrafficDrilldownBranch,
    pub entity: String,
    pub stats: TrafficStats,
    /// Outbound nodes this child used, descending by total traffic.
    pub outbounds: Vec<TrafficDrilldownEntity>,
}

/// Process → domain/device → outbound subtree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrafficDrilldownProcess {
    pub process: String,
    pub stats: TrafficStats,
    pub branches: Vec<TrafficDrilldownBranchRow>,
}

/// The owner's cross-dimensional answer for one window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrafficDrilldownReadback {
    pub window: TrafficWindow,
    pub processes: Vec<TrafficDrilldownProcess>,
    pub totals: TrafficStats,
}

impl TrafficDrilldownReadback {
    pub fn is_empty(&self) -> bool {
        self.processes.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trend_point_sums_both_directions() {
        let point = TrafficAuditPoint {
            bucket_secs: 300,
            upload_bytes: 7,
            download_bytes: 11,
        };
        assert_eq!(point.total_bytes(), 18);
    }

    #[test]
    fn an_empty_readback_has_no_peak() {
        let readback = TrafficAuditReadback {
            dimension: TrafficDimension::Domain,
            window: TrafficWindow::LastDay,
            revision: TrafficAuditRevision::INITIAL,
            rows: Vec::new(),
            trend: Vec::new(),
            totals: TrafficStats::default(),
        };
        assert_eq!(readback.peak_row_total(), 0);
    }

    #[test]
    fn revisions_saturate_instead_of_wrapping() {
        assert_eq!(TrafficAuditRevision(u64::MAX).next().get(), u64::MAX);
    }
}
