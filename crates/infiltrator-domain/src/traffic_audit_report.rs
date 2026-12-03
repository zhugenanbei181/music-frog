//! Point-in-time and Prometheus projections of the audit accumulator.

use super::TrafficAuditAccumulator;
use serde::{Deserialize, Serialize};

impl TrafficAuditAccumulator {
    /// Generates standard Prometheus metrics string for telemetry monitoring.
    pub fn export_prometheus_metrics(&self) -> String {
        let mut out = String::new();
        out.push_str("# HELP infiltrator_traffic_bytes_total Total bytes transferred by route\n");
        out.push_str("# TYPE infiltrator_traffic_bytes_total counter\n");
        for (route, stats) in &self.route_totals {
            let label = match route {
                super::AuditRouteType::Proxied => "proxied",
                super::AuditRouteType::DirectBypass => "direct",
                super::AuditRouteType::Reject => "reject",
                super::AuditRouteType::Other => "other",
            };
            out.push_str(&format!(
                "infiltrator_traffic_bytes_total{{route=\"{}\",direction=\"upload\"}} {}\n",
                label, stats.upload_bytes
            ));
            out.push_str(&format!(
                "infiltrator_traffic_bytes_total{{route=\"{}\",direction=\"download\"}} {}\n",
                label, stats.download_bytes
            ));
            out.push_str(&format!(
                "infiltrator_traffic_flows_total{{route=\"{}\"}} {}\n",
                label, stats.flow_count
            ));
        }

        out.push_str("# HELP infiltrator_bandwidth_rate_mbps Instantaneous bandwidth estimate\n");
        out.push_str("# TYPE infiltrator_bandwidth_rate_mbps gauge\n");
        out.push_str(&format!(
            "infiltrator_bandwidth_rate_mbps {:.4}\n",
            self.current_mbps()
        ));
        out.push_str(&format!(
            "infiltrator_bandwidth_peak_mbps {:.4}\n",
            self.peak_mbps()
        ));

        out
    }

    /// Captures a point-in-time snapshot of the audit accumulator state.
    pub fn snapshot(&self) -> TrafficAuditSnapshot {
        TrafficAuditSnapshot {
            timestamp_secs: super::current_unix_secs(),
            total_traffic_bytes: self.total_traffic_bytes(),
            total_proxied_bytes: self.total_proxied_bytes(),
            total_direct_bytes: self.total_direct_bytes(),
            total_reject_bytes: self.total_reject_bytes(),
            top_processes: self.top_processes_by_traffic(10),
            top_nodes: self.top_nodes_by_traffic(10),
            top_domains: self.top_domains_by_traffic(10),
            top_countries: self.top_countries_by_traffic(10),
            top_devices: self.top_devices_by_traffic(10),
        }
    }
}

/// Point-in-time summary snapshot for client / API consumers.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct TrafficAuditSnapshot {
    pub timestamp_secs: u64,
    pub total_traffic_bytes: u64,
    pub total_proxied_bytes: u64,
    pub total_direct_bytes: u64,
    pub total_reject_bytes: u64,
    pub top_processes: Vec<(String, u64)>,
    pub top_nodes: Vec<(String, u64)>,
    pub top_domains: Vec<(String, u64)>,
    pub top_countries: Vec<(String, u64)>,
    pub top_devices: Vec<(String, u64)>,
}
