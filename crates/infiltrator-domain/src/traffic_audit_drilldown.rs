//! Cross-dimensional drilldown storage.
//!
//! A flow can name a process, a domain and/or source address, and an outbound.
//! The audit records those combinations as one typed key so the application can
//! answer process → domain/device → outbound without a surface re-aggregating.

use super::{
    FlowEvent, RECENT_BUCKET_SECS, TrafficStats, TrafficWindow, UNATTRIBUTED_OUTBOUND_ENTITY,
    UNATTRIBUTED_PROCESS_ENTITY,
};
use crate::traffic_audit_readback::{
    TrafficDrilldownBranch, TrafficDrilldownBranchRow, TrafficDrilldownEntity,
    TrafficDrilldownProcess, TrafficDrilldownReadback,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// The two child families the product drills through from a process.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum DrilldownBranch {
    Domain,
    Device,
}

impl From<DrilldownBranch> for TrafficDrilldownBranch {
    fn from(branch: DrilldownBranch) -> Self {
        match branch {
            DrilldownBranch::Domain => TrafficDrilldownBranch::Domain,
            DrilldownBranch::Device => TrafficDrilldownBranch::Device,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Hash)]
struct DrilldownKey {
    process: String,
    branch: DrilldownBranch,
    child: String,
    outbound: String,
    bucket_secs: u64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Hash)]
struct ProcessKey {
    process: String,
    bucket_secs: u64,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub(super) struct TrafficDrilldownStore {
    #[serde(default)]
    process_recent: HashMap<ProcessKey, TrafficStats>,
    process_hourly: HashMap<ProcessKey, TrafficStats>,
    process_daily: HashMap<ProcessKey, TrafficStats>,
    #[serde(default)]
    recent: HashMap<DrilldownKey, TrafficStats>,
    hourly: HashMap<DrilldownKey, TrafficStats>,
    daily: HashMap<DrilldownKey, TrafficStats>,
}

impl TrafficDrilldownStore {
    pub(super) fn record_flow(&mut self, event: &FlowEvent) {
        let process = event
            .process
            .as_deref()
            .unwrap_or(UNATTRIBUTED_PROCESS_ENTITY);
        let outbound = event
            .node
            .as_deref()
            .unwrap_or(UNATTRIBUTED_OUTBOUND_ENTITY);
        let mut children = Vec::with_capacity(2);
        if let Some(domain) = event.domain.as_deref() {
            children.push((DrilldownBranch::Domain, domain));
        }
        if let Some(device) = event.device.as_deref() {
            children.push((DrilldownBranch::Device, device));
        }

        let ts = event.timestamp_secs;
        let buckets = [
            (ts - (ts % RECENT_BUCKET_SECS), DrilldownTier::Recent),
            (ts - (ts % 3_600), DrilldownTier::Hourly),
            (ts - (ts % 86_400), DrilldownTier::Daily),
        ];
        for (bucket_secs, tier) in buckets {
            self.process_tier_mut(tier)
                .entry(ProcessKey {
                    process: process.to_string(),
                    bucket_secs,
                })
                .or_default()
                .record(event.upload_bytes, event.download_bytes, event.packets);
        }
        if children.is_empty() {
            return;
        }
        for (branch, child) in children {
            for (bucket_secs, tier) in buckets {
                let key = DrilldownKey {
                    process: process.to_string(),
                    branch,
                    child: child.to_string(),
                    outbound: outbound.to_string(),
                    bucket_secs,
                };
                self.tier_mut(tier).entry(key).or_default().record(
                    event.upload_bytes,
                    event.download_bytes,
                    event.packets,
                );
            }
        }
    }

    pub(super) fn read(
        &self,
        window: TrafficWindow,
        now_secs: u64,
        limit: usize,
    ) -> TrafficDrilldownReadback {
        let start = window.start_secs(now_secs);
        let mut processes: HashMap<String, ProcessReduction> = HashMap::new();
        for (key, stats) in self.process_tier_for_window(window) {
            if key.bucket_secs < start || key.bucket_secs > now_secs {
                continue;
            }
            processes
                .entry(key.process.clone())
                .or_default()
                .stats
                .accumulate_counts(stats);
        }
        for (key, stats) in self.tier_for_window(window) {
            if key.bucket_secs < start || key.bucket_secs > now_secs {
                continue;
            }
            let process = processes.entry(key.process.clone()).or_default();

            let branch = process
                .branches
                .entry((key.branch, key.child.clone()))
                .or_default();
            branch.stats.accumulate_counts(stats);

            branch
                .outbounds
                .entry(key.outbound.clone())
                .or_default()
                .accumulate_counts(stats);
        }

        let mut totals = TrafficStats::default();
        let mut rows: Vec<TrafficDrilldownProcess> = processes
            .into_iter()
            .map(|(process, reduction)| {
                totals.accumulate_counts(&reduction.stats);
                let mut branches: Vec<TrafficDrilldownBranchRow> = reduction
                    .branches
                    .into_iter()
                    .map(|((branch, entity), branch_reduction)| {
                        let mut outbounds: Vec<TrafficDrilldownEntity> = branch_reduction
                            .outbounds
                            .into_iter()
                            .map(|(entity, stats)| TrafficDrilldownEntity { entity, stats })
                            .collect();
                        sort_entities(&mut outbounds);
                        outbounds.truncate(limit);
                        TrafficDrilldownBranchRow {
                            branch: branch.into(),
                            entity,
                            stats: branch_reduction.stats,
                            outbounds,
                        }
                    })
                    .collect();
                branches.sort_by(|left, right| {
                    right
                        .stats
                        .total_bytes()
                        .cmp(&left.stats.total_bytes())
                        .then_with(|| left.branch.cmp(&right.branch))
                        .then_with(|| left.entity.cmp(&right.entity))
                });
                branches.truncate(limit);
                TrafficDrilldownProcess {
                    process,
                    stats: reduction.stats,
                    branches,
                }
            })
            .collect();
        rows.sort_by(|left, right| {
            right
                .stats
                .total_bytes()
                .cmp(&left.stats.total_bytes())
                .then_with(|| left.process.cmp(&right.process))
        });
        rows.truncate(limit);
        TrafficDrilldownReadback {
            window,
            processes: rows,
            totals,
        }
    }

    pub(super) fn prune_older_than(&mut self, cutoff_secs: u64) {
        self.process_hourly
            .retain(|key, _| key.bucket_secs >= cutoff_secs);
        self.process_daily
            .retain(|key, _| key.bucket_secs >= cutoff_secs);
        self.hourly.retain(|key, _| key.bucket_secs >= cutoff_secs);
        self.daily.retain(|key, _| key.bucket_secs >= cutoff_secs);
    }

    pub(super) fn prune_recent_before(&mut self, cutoff_secs: u64) {
        let bucket_cutoff = cutoff_secs - (cutoff_secs % RECENT_BUCKET_SECS);
        self.process_recent
            .retain(|key, _| key.bucket_secs >= bucket_cutoff);
        self.recent
            .retain(|key, _| key.bucket_secs >= bucket_cutoff);
    }

    pub(super) fn clear(&mut self) {
        self.process_recent.clear();
        self.process_hourly.clear();
        self.process_daily.clear();
        self.recent.clear();
        self.hourly.clear();
        self.daily.clear();
    }

    fn tier_mut(&mut self, tier: DrilldownTier) -> &mut HashMap<DrilldownKey, TrafficStats> {
        match tier {
            DrilldownTier::Recent => &mut self.recent,
            DrilldownTier::Hourly => &mut self.hourly,
            DrilldownTier::Daily => &mut self.daily,
        }
    }

    fn process_tier_mut(&mut self, tier: DrilldownTier) -> &mut HashMap<ProcessKey, TrafficStats> {
        match tier {
            DrilldownTier::Recent => &mut self.process_recent,
            DrilldownTier::Hourly => &mut self.process_hourly,
            DrilldownTier::Daily => &mut self.process_daily,
        }
    }

    fn process_tier_for_window(&self, window: TrafficWindow) -> &HashMap<ProcessKey, TrafficStats> {
        match window {
            TrafficWindow::LastHour => &self.process_recent,
            TrafficWindow::LastDay | TrafficWindow::LastWeek => &self.process_hourly,
            TrafficWindow::LastMonth => &self.process_daily,
        }
    }

    fn tier_for_window(&self, window: TrafficWindow) -> &HashMap<DrilldownKey, TrafficStats> {
        match window {
            TrafficWindow::LastHour => &self.recent,
            TrafficWindow::LastDay | TrafficWindow::LastWeek => &self.hourly,
            TrafficWindow::LastMonth => &self.daily,
        }
    }
}

#[derive(Clone, Copy)]
enum DrilldownTier {
    Recent,
    Hourly,
    Daily,
}

#[derive(Default)]
struct ProcessReduction {
    stats: TrafficStats,
    branches: HashMap<(DrilldownBranch, String), BranchReduction>,
}

#[derive(Default)]
struct BranchReduction {
    stats: TrafficStats,
    outbounds: HashMap<String, TrafficStats>,
}

fn sort_entities(entities: &mut [TrafficDrilldownEntity]) {
    entities.sort_by(|left, right| {
        right
            .stats
            .total_bytes()
            .cmp(&left.stats.total_bytes())
            .then_with(|| left.entity.cmp(&right.entity))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traffic_audit::AuditRouteType;

    fn event(process: &str, domain: &str, device: &str, outbound: &str, at: u64) -> FlowEvent {
        FlowEvent::new(AuditRouteType::Proxied, 100, 200)
            .with_connection_id(format!("{process}:{domain}:{device}:{outbound}"))
            .with_process(process)
            .with_domain(domain)
            .with_device(device)
            .with_node(outbound)
            .with_timestamp(at)
    }

    #[test]
    fn a_flow_reaches_both_child_families_and_its_outbound() {
        let mut store = TrafficDrilldownStore::default();
        let now = 86_400 * 20_000;
        store.record_flow(&event(
            "chrome",
            "a.example",
            "192.168.1.2",
            "HK-01",
            now - 30,
        ));

        let readback = store.read(TrafficWindow::LastHour, now, 8);
        assert_eq!(readback.processes.len(), 1);
        let process = &readback.processes[0];
        assert_eq!(process.process, "chrome");
        assert_eq!(process.stats.total_bytes(), 300);
        assert_eq!(process.branches.len(), 2);
        assert!(
            process
                .branches
                .iter()
                .all(|branch| branch.outbounds[0].entity == "HK-01")
        );
    }

    #[test]
    fn the_window_and_retention_filter_cross_dimensional_rows() {
        let mut store = TrafficDrilldownStore::default();
        let now = 86_400 * 20_000;
        store.record_flow(&event(
            "chrome",
            "a.example",
            "192.168.1.2",
            "HK-01",
            now - 30,
        ));
        store.record_flow(&event(
            "curl",
            "old.example",
            "192.168.1.3",
            "HK-02",
            now - 40 * 86_400,
        ));

        assert_eq!(
            store.read(TrafficWindow::LastHour, now, 8).processes.len(),
            1
        );
        store.prune_older_than(now - 31 * 86_400);
        assert!(
            store
                .read(TrafficWindow::LastMonth, now, 8)
                .processes
                .iter()
                .all(|process| process.process != "curl")
        );
    }
}
