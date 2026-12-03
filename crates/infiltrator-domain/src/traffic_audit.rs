#[path = "traffic_audit_drilldown.rs"]
mod traffic_audit_drilldown;
#[path = "traffic_audit_event.rs"]
pub mod traffic_audit_event;
#[path = "traffic_audit_report.rs"]
pub mod traffic_audit_report;
#[path = "traffic_metrics.rs"]
pub mod traffic_metrics;

use crate::traffic_audit_readback::{TrafficDrilldownBranch, TrafficDrilldownReadback};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::time::{SystemTime, UNIX_EPOCH};
use traffic_audit_drilldown::TrafficDrilldownStore;
use traffic_audit_event::FlowEvent;
use traffic_metrics::EwmaRateEstimator;

/// Entity key for traffic whose process the core never named.
pub const UNATTRIBUTED_PROCESS_ENTITY: &str = "[System / Unknown]";

/// Entity key for traffic whose outbound the core never named.
pub const UNATTRIBUTED_OUTBOUND_ENTITY: &str = "[Unattributed outbound]";

/// Route classification for audited traffic flows.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuditRouteType {
    Proxied,
    DirectBypass,
    Reject,
    Other,
}

impl AuditRouteType {
    /// Classify a connection by the outbound it left through.
    ///
    /// The engine names its direct and rejecting outbounds in the chain
    /// itself (`DIRECT` / `REJECT`), so the route is a fact the connection
    /// already carries - it is read, not inferred from traffic shapes.
    pub fn from_outbound_name(name: &str) -> Self {
        match name.trim().to_ascii_uppercase().as_str() {
            "DIRECT" => AuditRouteType::DirectBypass,
            "REJECT" | "REJECT-DROP" => AuditRouteType::Reject,
            "" => AuditRouteType::Other,
            _ => AuditRouteType::Proxied,
        }
    }
}

/// Detailed reject/block reason for traffic audit attribution.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuditRejectReason {
    RuleMatch,
    DnsBlock,
    GeoBlock,
    AclDeny,
    QuotaExceeded,
    LoopDetected,
    Other,
}

/// Cumulative byte, packet, flow, and unique-session metrics.
///
/// `flow_count` counts observations. `session_count` counts unique
/// `FlowEvent::connection_id` values and is never incremented per observation.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TrafficStats {
    pub upload_bytes: u64,
    pub download_bytes: u64,
    pub packets_count: u64,
    pub flow_count: u64,
    #[serde(default)]
    pub session_count: u64,
}

impl TrafficStats {
    /// Returns the sum of upload and download bytes.
    pub fn total_bytes(&self) -> u64 {
        self.upload_bytes.saturating_add(self.download_bytes)
    }

    /// Records one observation into these metrics.
    pub fn record(&mut self, up: u64, down: u64, packets: u64) {
        self.upload_bytes = self.upload_bytes.saturating_add(up);
        self.download_bytes = self.download_bytes.saturating_add(down);
        self.packets_count = self.packets_count.saturating_add(packets);
        self.flow_count = self.flow_count.saturating_add(1);
    }

    /// Adds another stat block's counters into these metrics.
    ///
    /// Session identities cannot be added because one session may span
    /// multiple buckets. Window owners reduce counters with
    /// [`Self::accumulate_counts`] and then publish their deduplicated count.
    pub fn accumulate(&mut self, other: &Self) {
        self.accumulate_counts(other);
        self.session_count = self.session_count.saturating_add(other.session_count);
    }

    fn accumulate_counts(&mut self, other: &Self) {
        self.upload_bytes = self.upload_bytes.saturating_add(other.upload_bytes);
        self.download_bytes = self.download_bytes.saturating_add(other.download_bytes);
        self.packets_count = self.packets_count.saturating_add(other.packets_count);
        self.flow_count = self.flow_count.saturating_add(other.flow_count);
    }

    /// Computes delta between two stat points (`self - previous`).
    pub fn delta_from(&self, previous: &Self) -> Self {
        Self {
            upload_bytes: self.upload_bytes.saturating_sub(previous.upload_bytes),
            download_bytes: self.download_bytes.saturating_sub(previous.download_bytes),
            packets_count: self.packets_count.saturating_sub(previous.packets_count),
            flow_count: self.flow_count.saturating_sub(previous.flow_count),
            session_count: self.session_count.saturating_sub(previous.session_count),
        }
    }
}

/// The entity family a flow is attributed to.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrafficDimension {
    /// Originating process (display name).
    Process,
    /// Outbound node the traffic left through.
    Node,
    /// Policy group that selected the node.
    Group,
    /// Target host.
    Domain,
    /// Destination ISO country code.
    Country,
    /// Source address the connection came from (`127.0.0.1` for this machine).
    Device,
}

/// Bucket size of the fine tier that serves the last-hour window.
pub const RECENT_BUCKET_SECS: u64 = 300;

/// The window a reader asks the audit for, with the bucket size the reference
/// product draws that window at (5 min / 1 h / 6 h / 1 d).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrafficWindow {
    /// The last hour, at 5-minute resolution.
    LastHour,
    /// The last 24 hours, at 1-hour resolution.
    LastDay,
    /// The last 7 days, drawn at 6-hour resolution.
    LastWeek,
    /// The last 30 days, at 1-day resolution.
    LastMonth,
}

impl TrafficWindow {
    /// Every window, in the reference product's order.
    pub const ALL: [TrafficWindow; 4] = [
        TrafficWindow::LastHour,
        TrafficWindow::LastDay,
        TrafficWindow::LastWeek,
        TrafficWindow::LastMonth,
    ];

    /// Window length in seconds.
    pub const fn seconds(self) -> u64 {
        match self {
            TrafficWindow::LastHour => 3_600,
            TrafficWindow::LastDay => 86_400,
            TrafficWindow::LastWeek => 604_800,
            TrafficWindow::LastMonth => 2_592_000,
        }
    }

    /// Bucket size the window is drawn at.
    pub const fn bucket_seconds(self) -> u64 {
        match self {
            TrafficWindow::LastHour => RECENT_BUCKET_SECS,
            TrafficWindow::LastDay => 3_600,
            TrafficWindow::LastWeek => 21_600,
            TrafficWindow::LastMonth => 86_400,
        }
    }

    /// First bucket that belongs to this window at `now_secs`.
    pub fn start_secs(self, now_secs: u64) -> u64 {
        let bucket = self.bucket_seconds();
        let raw = now_secs.saturating_sub(self.seconds());
        raw - (raw % bucket)
    }

    fn grouped(self, bucket_secs: u64) -> u64 {
        let group = self.bucket_seconds();
        bucket_secs - (bucket_secs % group)
    }
}

/// A timeseries traffic accumulator recording per-dimension hourly and daily
/// statistics with comprehensive reporting.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct TrafficAuditAccumulator {
    #[serde(default)]
    recent: HashMap<(TrafficDimension, String, u64), TrafficStats>,
    hourly: HashMap<(TrafficDimension, String, u64), TrafficStats>,
    daily: HashMap<(TrafficDimension, String, u64), TrafficStats>,
    totals: HashMap<(TrafficDimension, String), TrafficStats>,
    #[serde(default)]
    overall_recent: HashMap<u64, TrafficStats>,
    #[serde(default)]
    overall_hourly: HashMap<u64, TrafficStats>,
    #[serde(default)]
    overall_daily: HashMap<u64, TrafficStats>,
    route_totals: HashMap<AuditRouteType, TrafficStats>,
    reject_reason_totals: HashMap<AuditRejectReason, TrafficStats>,
    #[serde(default)]
    session_last_seen: HashMap<String, u64>,
    #[serde(default)]
    entity_session_last_seen: HashMap<(TrafficDimension, String), HashMap<String, u64>>,
    #[serde(default)]
    route_session_last_seen: HashMap<AuditRouteType, HashMap<String, u64>>,
    #[serde(default)]
    drilldown: TrafficDrilldownStore,
    #[serde(skip)]
    rate_estimator: EwmaRateEstimator,
}

impl TrafficAuditAccumulator {
    /// Creates a new, empty traffic audit accumulator.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a traffic flow event across all relevant entity and timeseries dimensions.
    pub fn record_flow(&mut self, event: &FlowEvent) {
        let ts = event.timestamp_secs;
        let recent_bucket = ts - (ts % RECENT_BUCKET_SECS);
        let hour_bucket = ts - (ts % 3600);
        let day_bucket = ts - (ts % 86400);
        let up = event.upload_bytes;
        let down = event.download_bytes;
        let pkts = event.packets;
        let attributions = event.attributions();

        self.route_totals
            .entry(event.route)
            .or_default()
            .record(up, down, pkts);

        if let Some(reason) = event.reject_reason {
            self.reject_reason_totals
                .entry(reason)
                .or_default()
                .record(up, down, pkts);
        }

        for (dimension, entity) in &attributions {
            self.recent
                .entry((*dimension, entity.clone(), recent_bucket))
                .or_default()
                .record(up, down, pkts);
            self.hourly
                .entry((*dimension, entity.clone(), hour_bucket))
                .or_default()
                .record(up, down, pkts);
            self.daily
                .entry((*dimension, entity.clone(), day_bucket))
                .or_default()
                .record(up, down, pkts);
            self.totals
                .entry((*dimension, entity.clone()))
                .or_default()
                .record(up, down, pkts);
        }

        self.overall_recent
            .entry(recent_bucket)
            .or_default()
            .record(up, down, pkts);
        self.overall_hourly
            .entry(hour_bucket)
            .or_default()
            .record(up, down, pkts);
        self.overall_daily
            .entry(day_bucket)
            .or_default()
            .record(up, down, pkts);

        if let Some(session_id) = event.connection_id.as_deref() {
            self.record_session(event, session_id, &attributions);
        }
        self.drilldown.record_flow(event);

        let total_traffic = self.total_traffic_bytes();
        self.rate_estimator.update(ts as f64, total_traffic);
    }

    fn record_session(
        &mut self,
        event: &FlowEvent,
        session_id: &str,
        attributions: &[(TrafficDimension, String)],
    ) {
        let timestamp = event.timestamp_secs;
        let global_seen = self
            .session_last_seen
            .entry(session_id.to_string())
            .or_insert(timestamp);
        *global_seen = (*global_seen).max(timestamp);

        for (dimension, entity) in attributions {
            let sessions = self
                .entity_session_last_seen
                .entry((*dimension, entity.clone()))
                .or_default();
            let seen = sessions.entry(session_id.to_string()).or_insert(timestamp);
            *seen = (*seen).max(timestamp);
            let session_count = sessions.len() as u64;
            if let Some(stats) = self.totals.get_mut(&(*dimension, entity.clone())) {
                stats.session_count = session_count;
            }
        }

        let route_sessions = self.route_session_last_seen.entry(event.route).or_default();
        let seen = route_sessions
            .entry(session_id.to_string())
            .or_insert(timestamp);
        *seen = (*seen).max(timestamp);
        let session_count = route_sessions.len() as u64;
        if let Some(stats) = self.route_totals.get_mut(&event.route) {
            stats.session_count = session_count;
        }
    }

    /// Convenience method to record simple process-level traffic.
    pub fn record_process_flow(
        &mut self,
        process: &str,
        up_bytes: u64,
        down_bytes: u64,
        packets: u64,
        route: AuditRouteType,
    ) {
        self.record_flow(
            &FlowEvent::new(route, up_bytes, down_bytes)
                .with_process(process)
                .with_packets(packets),
        );
    }

    /// The top entities of one dimension by total traffic, descending.
    pub fn top(&self, dimension: TrafficDimension, limit: usize) -> Vec<(String, u64)> {
        let mut list: Vec<(String, u64)> = self
            .totals
            .iter()
            .filter(|((entry_dimension, _), _)| *entry_dimension == dimension)
            .map(|((_, entity), stats)| (entity.clone(), stats.total_bytes()))
            .collect();
        list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        list.truncate(limit);
        list
    }

    pub fn top_processes_by_traffic(&self, limit: usize) -> Vec<(String, u64)> {
        self.top(TrafficDimension::Process, limit)
    }

    pub fn top_nodes_by_traffic(&self, limit: usize) -> Vec<(String, u64)> {
        self.top(TrafficDimension::Node, limit)
    }

    pub fn top_groups_by_traffic(&self, limit: usize) -> Vec<(String, u64)> {
        self.top(TrafficDimension::Group, limit)
    }

    pub fn top_domains_by_traffic(&self, limit: usize) -> Vec<(String, u64)> {
        self.top(TrafficDimension::Domain, limit)
    }

    pub fn top_countries_by_traffic(&self, limit: usize) -> Vec<(String, u64)> {
        self.top(TrafficDimension::Country, limit)
    }

    pub fn top_devices_by_traffic(&self, limit: usize) -> Vec<(String, u64)> {
        self.top(TrafficDimension::Device, limit)
    }

    /// Computes `(bypass_ratio, proxied_ratio)`.
    pub fn bypass_vs_proxied_ratio(&self) -> (f64, f64) {
        let bypass_bytes = self.total_direct_bytes() as f64;
        let proxied_bytes = self.total_proxied_bytes() as f64;
        let total = bypass_bytes + proxied_bytes;
        if total <= 0.0 {
            (0.0, 0.0)
        } else {
            (bypass_bytes / total, proxied_bytes / total)
        }
    }

    /// Returns the fraction of direct bypass traffic relative to proxied + direct traffic.
    pub fn direct_bypass_ratio(&self) -> f64 {
        self.bypass_vs_proxied_ratio().0
    }

    /// Returns total bytes transferred through proxied outbound connections.
    pub fn total_proxied_bytes(&self) -> u64 {
        self.route_totals
            .get(&AuditRouteType::Proxied)
            .map(TrafficStats::total_bytes)
            .unwrap_or(0)
    }

    /// Returns total bytes transferred directly bypassing proxy routing.
    pub fn total_direct_bytes(&self) -> u64 {
        self.route_totals
            .get(&AuditRouteType::DirectBypass)
            .map(TrafficStats::total_bytes)
            .unwrap_or(0)
    }

    /// Returns total bytes blocked or rejected.
    pub fn total_reject_bytes(&self) -> u64 {
        self.route_totals
            .get(&AuditRouteType::Reject)
            .map(TrafficStats::total_bytes)
            .unwrap_or(0)
    }

    /// Returns total recorded traffic across all routes.
    pub fn total_traffic_bytes(&self) -> u64 {
        self.route_totals
            .values()
            .map(TrafficStats::total_bytes)
            .sum()
    }

    /// Current real-time transfer rate in Megabits per second (Mbps).
    pub fn current_mbps(&self) -> f64 {
        self.rate_estimator.mbps()
    }

    /// Peak transfer rate observed in Megabits per second (Mbps).
    pub fn peak_mbps(&self) -> f64 {
        self.rate_estimator.peak_mbps()
    }

    /// The lifetime stats of one entity of one dimension, when it was seen.
    pub fn stats_of(&self, dimension: TrafficDimension, entity: &str) -> Option<TrafficStats> {
        self.totals.get(&(dimension, entity.to_string())).copied()
    }

    /// Retrieves lifetime traffic metrics for a specific process.
    pub fn get_process_traffic(&self, process: &str) -> Option<TrafficStats> {
        self.stats_of(TrafficDimension::Process, process)
    }

    /// Retrieves lifetime traffic metrics for a specific outbound node.
    pub fn get_node_traffic(&self, node: &str) -> Option<TrafficStats> {
        self.stats_of(TrafficDimension::Node, node)
    }

    /// Retrieves lifetime traffic metrics for a specific rule group.
    pub fn get_group_traffic(&self, group: &str) -> Option<TrafficStats> {
        self.stats_of(TrafficDimension::Group, group)
    }

    /// Retrieves lifetime traffic metrics for a specific domain.
    pub fn get_domain_traffic(&self, domain: &str) -> Option<TrafficStats> {
        self.stats_of(TrafficDimension::Domain, domain)
    }

    /// Retrieves lifetime traffic metrics for a specific country code.
    pub fn get_country_traffic(&self, country: &str) -> Option<TrafficStats> {
        self.stats_of(TrafficDimension::Country, country)
    }

    /// Retrieves lifetime traffic metrics for a specific source address.
    pub fn get_device_traffic(&self, device: &str) -> Option<TrafficStats> {
        self.stats_of(TrafficDimension::Device, device)
    }

    fn entity_tier(
        &self,
        window: TrafficWindow,
    ) -> &HashMap<(TrafficDimension, String, u64), TrafficStats> {
        match window {
            TrafficWindow::LastHour => &self.recent,
            TrafficWindow::LastDay | TrafficWindow::LastWeek => &self.hourly,
            TrafficWindow::LastMonth => &self.daily,
        }
    }

    fn overall_tier(&self, window: TrafficWindow) -> &HashMap<u64, TrafficStats> {
        match window {
            TrafficWindow::LastHour => &self.overall_recent,
            TrafficWindow::LastDay | TrafficWindow::LastWeek => &self.overall_hourly,
            TrafficWindow::LastMonth => &self.overall_daily,
        }
    }

    /// Entities of one dimension ranked inside `window`, descending.
    pub fn window_rankings(
        &self,
        dimension: TrafficDimension,
        window: TrafficWindow,
        now_secs: u64,
        limit: usize,
    ) -> Vec<(String, TrafficStats)> {
        let start = window.start_secs(now_secs);
        let mut totals: HashMap<String, TrafficStats> = HashMap::new();
        for ((entry_dimension, entity, bucket), stats) in self.entity_tier(window) {
            if *entry_dimension != dimension || *bucket < start || *bucket > now_secs {
                continue;
            }
            totals
                .entry(entity.clone())
                .or_default()
                .accumulate_counts(stats);
        }
        let mut list: Vec<(String, TrafficStats)> = totals.into_iter().collect();
        for (entity, stats) in &mut list {
            stats.session_count = self.entity_session_count(dimension, entity, start, now_secs);
        }
        list.sort_by(|a, b| {
            b.1.total_bytes()
                .cmp(&a.1.total_bytes())
                .then_with(|| a.0.cmp(&b.0))
        });
        list.truncate(limit);
        list
    }

    /// Whole-traffic buckets inside `window`, on the window's own grid.
    pub fn window_series(&self, window: TrafficWindow, now_secs: u64) -> Vec<(u64, TrafficStats)> {
        let start = window.start_secs(now_secs);
        let mut buckets: BTreeMap<u64, TrafficStats> = BTreeMap::new();
        for (bucket, stats) in self.overall_tier(window) {
            if *bucket < start || *bucket > now_secs {
                continue;
            }
            buckets
                .entry(window.grouped(*bucket))
                .or_default()
                .accumulate_counts(stats);
        }
        let group_seconds = window.bucket_seconds();
        for (bucket, stats) in &mut buckets {
            stats.session_count = self.session_count_in_range(
                *bucket,
                bucket.saturating_add(group_seconds).saturating_sub(1),
            );
        }
        buckets.into_iter().collect()
    }

    /// Whole traffic inside `window`.
    pub fn window_totals(&self, window: TrafficWindow, now_secs: u64) -> TrafficStats {
        let start = window.start_secs(now_secs);
        let mut total = self.window_series(window, now_secs).into_iter().fold(
            TrafficStats::default(),
            |mut total, (_, stats)| {
                total.accumulate_counts(&stats);
                total
            },
        );
        total.session_count = self.session_count_in_range(start, now_secs);
        total
    }

    /// Hourly buckets of one entity inside `[start, end]`, ordered by bucket.
    pub fn hourly_series(
        &self,
        dimension: TrafficDimension,
        entity: &str,
        start: u64,
        end: u64,
    ) -> Vec<(u64, TrafficStats)> {
        Self::filter_series(&self.hourly, dimension, entity, start, end)
    }

    /// Daily buckets of one entity inside `[start, end]`, ordered by bucket.
    pub fn daily_series(
        &self,
        dimension: TrafficDimension,
        entity: &str,
        start: u64,
        end: u64,
    ) -> Vec<(u64, TrafficStats)> {
        Self::filter_series(&self.daily, dimension, entity, start, end)
    }

    /// Returns hourly timeseries metrics for a process within `[start_hour, end_hour]`.
    pub fn get_process_hourly_series(
        &self,
        process: &str,
        start_hour: u64,
        end_hour: u64,
    ) -> Vec<(u64, TrafficStats)> {
        self.hourly_series(TrafficDimension::Process, process, start_hour, end_hour)
    }

    /// Returns daily timeseries metrics for an outbound node within `[start_day, end_day]`.
    pub fn get_node_daily_series(
        &self,
        node: &str,
        start_day: u64,
        end_day: u64,
    ) -> Vec<(u64, TrafficStats)> {
        self.daily_series(TrafficDimension::Node, node, start_day, end_day)
    }

    /// Returns hourly timeseries metrics for a domain within `[start_hour, end_hour]`.
    pub fn get_domain_hourly_series(
        &self,
        domain: &str,
        start_hour: u64,
        end_hour: u64,
    ) -> Vec<(u64, TrafficStats)> {
        self.hourly_series(TrafficDimension::Domain, domain, start_hour, end_hour)
    }

    fn filter_series(
        buckets: &HashMap<(TrafficDimension, String, u64), TrafficStats>,
        dimension: TrafficDimension,
        entity: &str,
        start: u64,
        end: u64,
    ) -> Vec<(u64, TrafficStats)> {
        let mut series: Vec<_> = buckets
            .iter()
            .filter(|((bucket_dimension, bucket_entity, ts), _)| {
                *bucket_dimension == dimension
                    && bucket_entity == entity
                    && *ts >= start
                    && *ts <= end
            })
            .map(|((_, _, ts), stats)| (*ts, *stats))
            .collect();
        series.sort_by_key(|(ts, _)| *ts);
        series
    }

    /// Prunes timeseries buckets older than the specified timestamp cutoff.
    ///
    /// Session identities follow the longest window's retention. Shorter
    /// windows filter the owner's session index by their own start, so this
    /// prune only drops identities that no offered window can answer for.
    pub fn prune_older_than(&mut self, cutoff_secs: u64) -> usize {
        let hour_cutoff = cutoff_secs - (cutoff_secs % 3600);
        let day_cutoff = cutoff_secs - (cutoff_secs % 86400);

        let initial = self.hourly.len() + self.daily.len();
        self.hourly.retain(|(_, _, hour), _| *hour >= hour_cutoff);
        self.daily.retain(|(_, _, day), _| *day >= day_cutoff);
        self.overall_hourly.retain(|hour, _| *hour >= hour_cutoff);
        self.overall_daily.retain(|day, _| *day >= day_cutoff);

        self.session_last_seen
            .retain(|_, seen| *seen >= cutoff_secs);
        self.entity_session_last_seen.retain(|_, sessions| {
            sessions.retain(|_, seen| *seen >= cutoff_secs);
            !sessions.is_empty()
        });
        for ((dimension, entity), stats) in &mut self.totals {
            stats.session_count = self
                .entity_session_last_seen
                .get(&(*dimension, entity.clone()))
                .map_or(0, |sessions| sessions.len() as u64);
        }
        self.route_session_last_seen.retain(|_, sessions| {
            sessions.retain(|_, seen| *seen >= cutoff_secs);
            !sessions.is_empty()
        });
        for (route, stats) in &mut self.route_totals {
            stats.session_count = self
                .route_session_last_seen
                .get(route)
                .map_or(0, |sessions| sessions.len() as u64);
        }
        self.drilldown.prune_older_than(cutoff_secs);

        initial.saturating_sub(self.hourly.len() + self.daily.len())
    }

    /// Drop fine buckets older than `cutoff_secs`, reporting how many went.
    pub fn prune_recent_before(&mut self, cutoff_secs: u64) -> usize {
        let bucket_cutoff = cutoff_secs - (cutoff_secs % RECENT_BUCKET_SECS);
        let initial = self.recent.len() + self.overall_recent.len();
        self.recent
            .retain(|(_, _, bucket), _| *bucket >= bucket_cutoff);
        self.overall_recent
            .retain(|bucket, _| *bucket >= bucket_cutoff);
        self.drilldown.prune_recent_before(cutoff_secs);
        initial.saturating_sub(self.recent.len() + self.overall_recent.len())
    }

    /// Process → domain/device → outbound drilldown for one window.
    pub fn drilldown(
        &self,
        window: TrafficWindow,
        now_secs: u64,
        limit: usize,
    ) -> TrafficDrilldownReadback {
        let start = window.start_secs(now_secs);
        let mut readback = self.drilldown.read(window, now_secs, limit);
        readback.totals.session_count = self.session_count_in_range(start, now_secs);
        for process in &mut readback.processes {
            process.stats.session_count = self.entity_session_count(
                TrafficDimension::Process,
                &process.process,
                start,
                now_secs,
            );
            for branch in &mut process.branches {
                let dimension = match branch.branch {
                    TrafficDrilldownBranch::Domain => TrafficDimension::Domain,
                    TrafficDrilldownBranch::Device => TrafficDimension::Device,
                };
                branch.stats.session_count =
                    self.entity_session_count(dimension, &branch.entity, start, now_secs);
                for outbound in &mut branch.outbounds {
                    outbound.stats.session_count = self.entity_session_count(
                        TrafficDimension::Node,
                        &outbound.entity,
                        start,
                        now_secs,
                    );
                }
            }
        }
        readback
    }

    fn session_count_in_range(&self, start: u64, end: u64) -> u64 {
        self.session_last_seen
            .values()
            .filter(|seen| **seen >= start && **seen <= end)
            .count() as u64
    }

    fn entity_session_count(
        &self,
        dimension: TrafficDimension,
        entity: &str,
        start: u64,
        end: u64,
    ) -> u64 {
        self.entity_session_last_seen
            .get(&(dimension, entity.to_string()))
            .map_or(0, |sessions| {
                sessions
                    .values()
                    .filter(|seen| **seen >= start && **seen <= end)
                    .count() as u64
            })
    }

    /// Clears all recorded statistics.
    pub fn clear(&mut self) {
        self.recent.clear();
        self.hourly.clear();
        self.daily.clear();
        self.totals.clear();
        self.overall_recent.clear();
        self.overall_hourly.clear();
        self.overall_daily.clear();
        self.route_totals.clear();
        self.reject_reason_totals.clear();
        self.session_last_seen.clear();
        self.entity_session_last_seen.clear();
        self.route_session_last_seen.clear();
        self.drilldown.clear();
        self.rate_estimator.reset();
    }
}

pub(crate) fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
#[path = "traffic_audit_test.rs"]
mod traffic_audit_test;
