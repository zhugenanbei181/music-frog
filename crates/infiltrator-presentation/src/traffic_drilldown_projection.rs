//! Presentation projection for the traffic audit's cross-dimensional
//! drilldown (TRAFFICAUDIT-001).
//!
//! The owner answers one window with the whole process → domain/device →
//! outbound tree, already reduced and ranked. This module turns that typed
//! answer into the rows a surface draws: it formats the owner's byte counts
//! and divides them by the owner's own window total. It computes no ranking,
//! derives no entity name and matches no traffic string — every fact in the
//! projection is the owner's.

use infiltrator_domain::traffic_audit_readback::{
    TrafficDrilldownBranch, TrafficDrilldownReadback,
};
use infiltrator_shared::byte_units::format_bytes;

/// One outbound a branch's traffic left through.
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficDrilldownOutboundProjection {
    /// The outbound node the owner attributed the traffic to.
    pub entity: String,
    /// The owner's byte total for this outbound, formatted.
    pub total_label: String,
    /// Share of the window's whole traffic, in percent.
    pub share_percent: f64,
}

/// One domain or device branch beneath a process.
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficDrilldownBranchProjection {
    /// Which child family this row is.
    pub branch: TrafficDrilldownBranch,
    /// The copy key naming the family.
    pub branch_label_key: &'static str,
    /// The domain or source address the owner attributed the traffic to.
    pub entity: String,
    /// The owner's byte total for this branch, formatted.
    pub total_label: String,
    /// Share of the window's whole traffic, in percent.
    pub share_percent: f64,
    /// The outbound nodes this child used, in the owner's order.
    pub outbounds: Vec<TrafficDrilldownOutboundProjection>,
}

/// One process of the drilldown's process list.
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficDrilldownProcessProjection {
    /// The process the owner attributed the traffic to.
    pub process: String,
    /// The owner's byte total for this process, formatted.
    pub total_label: String,
    /// Share of the window's whole traffic, in percent.
    pub share_percent: f64,
}

/// The selected process' whole subtree.
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficDrilldownProjection {
    /// The process the reader opened.
    pub process: String,
    /// The owner's byte total for this process, formatted.
    pub total_label: String,
    /// Share of the window's whole traffic, in percent.
    pub share_percent: f64,
    /// The domain and device branches, in the owner's order.
    pub branches: Vec<TrafficDrilldownBranchProjection>,
}

/// The copy key naming a branch family.
pub fn traffic_drilldown_branch_label_key(branch: TrafficDrilldownBranch) -> &'static str {
    match branch {
        TrafficDrilldownBranch::Domain => "traffic_dim_domains",
        TrafficDrilldownBranch::Device => "traffic_dim_devices",
    }
}

/// The drilldown's process list, in the owner's own order.
pub fn project_traffic_drilldown_processes(
    readback: &TrafficDrilldownReadback,
) -> Vec<TrafficDrilldownProcessProjection> {
    let total = readback.totals.total_bytes();
    readback
        .processes
        .iter()
        .map(|process| TrafficDrilldownProcessProjection {
            process: process.process.clone(),
            total_label: format_bytes(process.stats.total_bytes()),
            share_percent: share_of(process.stats.total_bytes(), total),
        })
        .collect()
}

/// The selected process' subtree, when the owner still knows that process.
///
/// A selection the current window does not contain has no honest answer: the
/// projection answers `None` instead of an empty tree that reads like a
/// process without traffic.
pub fn project_traffic_drilldown(
    readback: &TrafficDrilldownReadback,
    process: &str,
) -> Option<TrafficDrilldownProjection> {
    let selected = readback
        .processes
        .iter()
        .find(|candidate| candidate.process == process)?;
    let total = readback.totals.total_bytes();
    let branches = selected
        .branches
        .iter()
        .map(|branch| TrafficDrilldownBranchProjection {
            branch: branch.branch,
            branch_label_key: traffic_drilldown_branch_label_key(branch.branch),
            entity: branch.entity.clone(),
            total_label: format_bytes(branch.stats.total_bytes()),
            share_percent: share_of(branch.stats.total_bytes(), total),
            outbounds: branch
                .outbounds
                .iter()
                .map(|outbound| TrafficDrilldownOutboundProjection {
                    entity: outbound.entity.clone(),
                    total_label: format_bytes(outbound.stats.total_bytes()),
                    share_percent: share_of(outbound.stats.total_bytes(), total),
                })
                .collect(),
        })
        .collect();
    Some(TrafficDrilldownProjection {
        process: selected.process.clone(),
        total_label: format_bytes(selected.stats.total_bytes()),
        share_percent: share_of(selected.stats.total_bytes(), total),
        branches,
    })
}

/// One row's share of the window's whole traffic, in percent.
fn share_of(bytes: u64, total: u64) -> f64 {
    if total > 0 {
        bytes as f64 * 100.0 / total as f64
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_domain::traffic_audit::{TrafficStats, TrafficWindow};
    use infiltrator_domain::traffic_audit_readback::{
        TrafficDrilldownBranchRow, TrafficDrilldownEntity, TrafficDrilldownProcess,
    };

    fn stats(bytes: u64) -> TrafficStats {
        TrafficStats {
            upload_bytes: bytes / 2,
            download_bytes: bytes - bytes / 2,
            ..TrafficStats::default()
        }
    }

    fn readback() -> TrafficDrilldownReadback {
        TrafficDrilldownReadback {
            window: TrafficWindow::LastDay,
            processes: vec![TrafficDrilldownProcess {
                process: "chrome".to_string(),
                stats: stats(1_000),
                branches: vec![TrafficDrilldownBranchRow {
                    branch: TrafficDrilldownBranch::Domain,
                    entity: "a.example".to_string(),
                    stats: stats(1_000),
                    outbounds: vec![TrafficDrilldownEntity {
                        entity: "HK-01".to_string(),
                        stats: stats(1_000),
                    }],
                }],
            }],
            totals: stats(2_000),
        }
    }

    #[test]
    fn the_process_list_is_the_owners_own_order_and_share() {
        let readback = readback();
        let processes = project_traffic_drilldown_processes(&readback);
        assert_eq!(processes.len(), 1);
        assert_eq!(processes[0].process, "chrome");
        assert_eq!(processes[0].share_percent, 50.0);
        assert_eq!(processes[0].total_label, format_bytes(1_000));
    }

    #[test]
    fn the_selected_process_carries_its_branches_and_outbounds() {
        let readback = readback();
        let tree = project_traffic_drilldown(&readback, "chrome").expect("known process");
        assert_eq!(tree.branches.len(), 1);
        assert_eq!(tree.branches[0].branch_label_key, "traffic_dim_domains");
        assert_eq!(tree.branches[0].entity, "a.example");
        assert_eq!(tree.branches[0].outbounds[0].entity, "HK-01");
        assert_eq!(tree.branches[0].outbounds[0].share_percent, 50.0);
    }

    #[test]
    fn an_unknown_process_has_no_honest_subtree() {
        assert!(project_traffic_drilldown(&readback(), "curl").is_none());
    }

    #[test]
    fn an_empty_window_has_no_share() {
        let empty = TrafficDrilldownReadback {
            window: TrafficWindow::LastDay,
            processes: Vec::new(),
            totals: TrafficStats::default(),
        };
        assert!(project_traffic_drilldown_processes(&empty).is_empty());
        assert!(project_traffic_drilldown(&empty, "chrome").is_none());
    }
}
