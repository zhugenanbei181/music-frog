//! One observed flow and the dimensions it attributes itself to.

use super::{AuditRejectReason, AuditRouteType, TrafficDimension, current_unix_secs};
use serde::{Deserialize, Serialize};

/// Event descriptor for a single audited network traffic flow.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct FlowEvent {
    /// Connection identity when the observer reported one. Session counts are
    /// deduplicated by this value; byte/flow counts remain observation facts.
    #[serde(default)]
    pub connection_id: Option<String>,
    pub process: Option<String>,
    pub node: Option<String>,
    pub group: Option<String>,
    pub domain: Option<String>,
    pub country_code: Option<String>,
    pub device: Option<String>,
    pub route: AuditRouteType,
    pub reject_reason: Option<AuditRejectReason>,
    pub upload_bytes: u64,
    pub download_bytes: u64,
    pub packets: u64,
    pub timestamp_secs: u64,
}

impl FlowEvent {
    /// Creates a basic flow event with given routing type and byte counts.
    pub fn new(route: AuditRouteType, upload_bytes: u64, download_bytes: u64) -> Self {
        Self {
            connection_id: None,
            process: None,
            node: None,
            group: None,
            domain: None,
            country_code: None,
            device: None,
            route,
            reject_reason: None,
            upload_bytes,
            download_bytes,
            packets: 0,
            timestamp_secs: current_unix_secs(),
        }
    }

    /// Attaches the connection identity used for session deduplication.
    pub fn with_connection_id(mut self, connection_id: impl Into<String>) -> Self {
        let connection_id = connection_id.into();
        let trimmed = connection_id.trim();
        self.connection_id = (!trimmed.is_empty()).then(|| trimmed.to_string());
        self
    }

    /// Attaches originating process name.
    pub fn with_process(mut self, process: impl Into<String>) -> Self {
        self.process = Some(process.into());
        self
    }

    /// Attaches outbound node name.
    pub fn with_node(mut self, node: impl Into<String>) -> Self {
        self.node = Some(node.into());
        self
    }

    /// Attaches rule group name.
    pub fn with_group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// Attaches target domain name.
    pub fn with_domain(mut self, domain: impl Into<String>) -> Self {
        self.domain = Some(domain.into());
        self
    }

    /// Attaches destination ISO country code (e.g. "US", "HK", "JP").
    pub fn with_country(mut self, country_code: impl Into<String>) -> Self {
        self.country_code = Some(country_code.into().to_uppercase());
        self
    }

    /// Attaches the source address the flow came from.
    ///
    /// The address is the fact; the label a reader sees for the local machine
    /// belongs to presentation, so this stores what was reported (an empty
    /// string means "not reported" and attributes nothing).
    pub fn with_device(mut self, device: impl Into<String>) -> Self {
        let device = device.into();
        let trimmed = device.trim();
        self.device = (!trimmed.is_empty()).then(|| trimmed.to_string());
        self
    }

    /// Every `(dimension, entity)` this flow is attributed to.
    ///
    /// One list, so recording a flow is one loop instead of one hand-written
    /// block per dimension, and a dimension cannot be forgotten by the next
    /// flow source.
    pub fn attributions(&self) -> Vec<(TrafficDimension, String)> {
        [
            (TrafficDimension::Process, self.process.as_ref()),
            (TrafficDimension::Node, self.node.as_ref()),
            (TrafficDimension::Group, self.group.as_ref()),
            (TrafficDimension::Domain, self.domain.as_ref()),
            (TrafficDimension::Country, self.country_code.as_ref()),
            (TrafficDimension::Device, self.device.as_ref()),
        ]
        .into_iter()
        .filter_map(|(dimension, entity)| entity.cloned().map(|entity| (dimension, entity)))
        .collect()
    }

    /// Attaches reject reason when route is Reject.
    pub fn with_reject_reason(mut self, reason: AuditRejectReason) -> Self {
        self.reject_reason = Some(reason);
        self
    }

    /// Attaches packet count.
    pub fn with_packets(mut self, packets: u64) -> Self {
        self.packets = packets;
        self
    }

    /// Overrides the event timestamp in unix epoch seconds.
    pub fn with_timestamp(mut self, timestamp_secs: u64) -> Self {
        self.timestamp_secs = timestamp_secs;
        self
    }
}
