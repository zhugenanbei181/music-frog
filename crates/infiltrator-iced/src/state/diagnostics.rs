//! Diagnostics owner.

use infiltrator_application::dns_leak_application::DnsLeakApplication;
use infiltrator_contract::connection_view_preference::{
    ConnectionColumnSet, ConnectionViewPreference,
};
use infiltrator_presentation::connection_view_projection::{
    ConnectionViewProjection, project_connection_view,
};
use infiltrator_presentation::dns_cache_actions::DnsCacheActions;
use infiltrator_presentation::dns_query_actions::DnsQueryActions;
use infiltrator_presentation::log_export_actions::LogExportActions;
use infiltrator_presentation::log_projection::page_from_log_records;
use lurker_ui_presentation::dns_leak_actions::DnsLeakActionState;

use crate::state::traffic::TrafficAuditState;
use crate::types::app::Route;
use crate::types::doctor::{CrashWatchdogState, DoctorPanelState};
use crate::types::perf::PerfSnapshot;
use crate::types::runtime::{PcapCaptureState, RuntimeStreamState};
use infiltrator_application::connection_rate_application::ConnectionRateApplication;
use infiltrator_contract::dns_cache::DnsCacheFlushReport;
use infiltrator_contract::ip_quality::IpQualitySnapshot;
use infiltrator_contract::overview_layout::OverviewLayoutSnapshot;
use infiltrator_contract::speedtest::SpeedtestSnapshot;
use infiltrator_contract::traffic_history::ClosedConnectionSnapshot;
use infiltrator_domain::connection_activity::ConnectionActivityTracker;
use infiltrator_domain::connection_observation::ObservedConnections;
use infiltrator_domain::connection_rate::ConnectionRates;
use infiltrator_domain::runtime::Connection;
use infiltrator_domain::runtime::TrafficData;
use infiltrator_presentation::connection_page_model::ConnectionsPageModel;
use infiltrator_presentation::log_page_model::LogsPageModel;
use lurker_core_contract::error::Failure;
use std::collections::VecDeque;
use std::mem::take;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StunProbeState {
    #[default]
    Idle,
    InFlight,
}

/// Whether the connections surface follows the live stream or holds the last
/// accepted frame while the Core keeps observing.
#[derive(Clone, Debug, Default)]
pub enum ConnectionFeedState {
    /// Accepted observations replace the displayed frame immediately.
    #[default]
    Live,
    /// The displayed frame is frozen; the newest accepted observation waits
    /// here so resuming shows the owner's latest fact instead of an old one.
    Paused {
        pending: Option<ObservedConnections>,
    },
}

impl ConnectionFeedState {
    /// Feed one accepted observation to the surface.
    ///
    /// A live feed returns it for immediate application; a paused feed keeps
    /// only the newest observation and returns `None`.
    pub fn accept(&mut self, observation: ObservedConnections) -> Option<ObservedConnections> {
        match self {
            Self::Live => Some(observation),
            Self::Paused { pending } => {
                *pending = Some(observation);
                None
            }
        }
    }

    /// Switch between live and paused, returning the observation that must be
    /// applied when the feed resumes.
    pub fn toggle(&mut self) -> Option<ObservedConnections> {
        match self {
            Self::Live => {
                *self = Self::Paused { pending: None };
                None
            }
            Self::Paused { .. } => {
                let Self::Paused { pending } = take(self) else {
                    unreachable!("the match arm identified a paused feed");
                };
                pending
            }
        }
    }

    pub const fn is_paused(&self) -> bool {
        matches!(self, Self::Paused { .. })
    }

    /// Drop frozen data when the Core stops or the surface changes owner.
    pub fn reset(&mut self) {
        *self = Self::Live;
    }
}

/// 诊断域:流量/内存/连接/日志运行态快照与性能 HUD 测量(UI-002)。
pub struct DiagnosticsState {
    pub traffic: Option<TrafficData>,
    pub traffic_history: VecDeque<(u64, u64)>,
    pub public_ip: Option<String>,
    pub public_ip_provider: Option<String>,
    pub public_ip_checked_at: Option<String>,
    pub public_ip_error: Option<String>,
    pub ip_quality: IpQualitySnapshot,
    /// The last accepted connection list and the instant the Core accepted
    /// it. The two travel together: a list without its instant would let the
    /// page answer "how long has this been alive" from a clock of its own.
    pub connections: Option<ObservedConnections>,
    /// Connections list pagination (mirrors the rules page pattern): the
    /// view renders only the current window so multi-thousand-connection
    /// snapshots never build thousands of widgets at once.
    pub connections_page: usize,
    pub connections_page_size: usize,
    pub logs: VecDeque<String>,
    pub log_level: String,
    pub fps: u32,
    pub last_frame_time: Instant,
    /// Adapter-local phase for the Overview topology flow strip. The shared
    /// snapshot remains the only source of whether a flow exists.
    pub topology_flow_phase: f32,
    pub perf_snapshot: PerfSnapshot,
    pub perf_panel_visible: bool,
    pub perf_nav_started_at: Option<Instant>,
    pub perf_nav_route: Option<Route>,
    pub logs_stream_state: RuntimeStreamState,
    pub log_command_failure: Option<Failure>,
    /// The one page model of the logs page: the page availability, the level
    /// filter and the search fold are derived once, in the shared owner.
    pub logs_page: LogsPageModel,
    pub log_export: LogExportActions,
    pub traffic_stream_state: RuntimeStreamState,
    pub connections_stream_state: RuntimeStreamState,
    /// The typed pause phase of the connections feed.
    pub connections_feed: ConnectionFeedState,
    pub doctor: DoctorPanelState,
    pub inspecting_connection_id: Option<String>,
    pub dns_leak_action: DnsLeakActionState,
    pub dns_leak_capture: Option<DnsLeakApplication>,
    /// DUAL-14-09 (re-scoped): a STUN egress probe started from this surface
    /// is in flight.
    pub stun_probe: StunProbeState,
    /// Honest per-target report of the last Fake-IP / OS DNS cache flush,
    /// consumed from the shared DNS page read model (DUAL-14-07).
    pub dns_cache_flush: DnsCacheFlushReport,
    pub dns_cache_actions: DnsCacheActions,
    pub dns_query: DnsQueryActions,
    pub pcap_state: PcapCaptureState,
    /// Canonical speedtest read model published by the shared application
    /// engine. This replaces the former UI-local fabricated metrics: the view
    /// renders this snapshot, and typed `StartSpeedtest` intents drive it.
    pub speedtest: SpeedtestSnapshot,
    /// Whether the outbound speedtest detail modal is open. Pure
    /// view state; the modal reads the shared `speedtest` snapshot above.
    pub speedtest_detail_open: bool,
    /// The one shared `OverviewLayoutSnapshot` this surface renders: order,
    /// customization and reorder lock all come from the same owner readback.
    pub overview_card_layout: OverviewLayoutSnapshot,
    pub crash_watchdog: CrashWatchdogState,
    /// The one page model of the connections page: the sort key, the grouping
    /// dimension, the query and the row order are derived once, in the shared
    /// owner.
    pub connections_model: ConnectionsPageModel<Connection>,
    /// Read-only projection of the settings owner's persisted Connections view
    /// preference. Cold start uses the contract product default; the surface
    /// only replaces it when the next accepted snapshot publishes a readback.
    pub connection_view: ConnectionViewProjection,
    /// The closed destination of the same page, reduced by the shared page
    /// model from the authoritative SurfaceSnapshot history.
    pub closed_connections_model: ConnectionsPageModel<ClosedConnectionSnapshot>,
    /// DUAL-13-11: byte-change tracking that backs idle detection.
    pub connection_activity: ConnectionActivityTracker,
    /// DUAL-13-10/12: the shared rate window fed by successive live snapshots.
    pub connection_rates: ConnectionRateApplication,
    /// DUAL-13-10/12: the instantaneous rates derived from the last snapshot.
    pub connection_rate_book: ConnectionRates,
    /// TRAFFICAUDIT-001: the shared traffic buckets plus the reader's own
    /// window and dimension selection.
    pub traffic_audit: TrafficAuditState,
    /// DUAL-13-10: breathing phase of the high-throughput pulse (0.0..1.0).
    pub connection_pulse_phase: f32,
    /// Configured idle timeout in seconds (one of the shared choices).
    pub connection_idle_timeout_secs: u64,
    /// Idle connections identified by the last sweep, if one has run.
    pub last_idle_sweep: Option<usize>,
}

pub fn default_connection_view_projection() -> ConnectionViewProjection {
    project_connection_view(
        &ConnectionColumnSet::all(),
        &ConnectionViewPreference::default(),
    )
}

impl DiagnosticsState {
    pub fn observe_log_records(&mut self) {
        self.logs_page.observe(
            0,
            None,
            &page_from_log_records(self.logs.iter().map(String::as_str)),
        );
    }

    /// Whether the last observed snapshot contains a connection above the
    /// shared high-throughput threshold, i.e. whether the pulse needs frames.
    pub fn connection_pulse_active(&self) -> bool {
        self.connection_rate_book.has_high_throughput()
    }
}
