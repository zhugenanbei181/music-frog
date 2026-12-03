//! Transport adapter selection; all rate and peak semantics are folded by application.
use crate::state::AppState;
use infiltrator_application::traffic_audit_application::TrafficAuditApplication;
use infiltrator_contract::shell_readout::ShellReadoutSnapshot;
use infiltrator_contract::traffic_waveform::{TrafficSample, TrafficWaveformSnapshot};
use infiltrator_domain::connection_rate::ConnectionRates;
use infiltrator_domain::connection_view::ConnectionView;
use infiltrator_domain::traffic_audit::{TrafficDimension, TrafficWindow};
use infiltrator_domain::traffic_audit_readback::{TrafficAuditReadback, TrafficDrilldownReadback};
use infiltrator_presentation::shell_readout::observed_rate;
use infiltrator_presentation::traffic_readout::{TrafficReadout, project_traffic_readout};
use infiltrator_shared::locales::Lang;

/// The traffic audit's surface half (TRAFFICAUDIT-001).
///
/// The owner records every bucket and reduces every window; the surface holds
/// the shared handle plus the reader's own selection, and asks for a readback.
/// It folds nothing, and the selected window is a query, not a second model of
/// the traffic.
pub struct TrafficAuditState {
    audit: Option<TrafficAuditApplication>,
    /// The range the reader is looking at. Defaults to the reference product's
    /// own default (`24h`).
    pub window: TrafficWindow,
    /// The dimension the ranking list is grouped by. Defaults to the reference
    /// product's own default (`host`).
    pub dimension: TrafficDimension,
    /// The instant of the last observation, which is what a readback cuts its
    /// window against. A surface never reads the wall clock to ask for a
    /// window: it asks on the data's own clock.
    pub observed_at_secs: Option<u64>,
    /// Which process the reader drilled into.
    pub drilldown: TrafficDrilldownSelection,
}

/// The reader's drilldown selection.
///
/// The owner answers the whole cross-dimensional tree at once, so the reader
/// only names the process it wants to see expanded. "No process" and "this
/// process" are two states of one thing, not a flag plus an optional name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TrafficDrilldownSelection {
    /// No process is expanded.
    #[default]
    Closed,
    /// One process is expanded.
    Process(String),
}

impl Default for TrafficAuditState {
    fn default() -> Self {
        Self {
            audit: None,
            window: TrafficWindow::LastDay,
            dimension: TrafficDimension::Domain,
            observed_at_secs: None,
            drilldown: TrafficDrilldownSelection::Closed,
        }
    }
}

impl TrafficAuditState {
    /// Bind the surface to the Core owner's shared audit handle.
    pub fn attach_shared_audit(&mut self, audit: TrafficAuditApplication) {
        self.audit = Some(audit);
    }

    /// Drop the handle when the product session or Core owner disappears.
    pub fn detach_shared_audit(&mut self) {
        self.audit = None;
        self.observed_at_secs = None;
        self.drilldown = TrafficDrilldownSelection::Closed;
    }

    /// Feed one observation into the owner and remember its instant.
    pub fn observe<C: ConnectionView>(
        &mut self,
        observed_at_secs: u64,
        conns: &[C],
        rates: &ConnectionRates,
    ) {
        if let Some(audit) = &self.audit {
            audit.observe(observed_at_secs, conns, rates);
        }
        // The window is cut against the newest observation, not the last one
        // written: a sample that arrives late must not move every window back
        // in time and hide the traffic that came after it.
        self.observed_at_secs = Some(
            self.observed_at_secs
                .map_or(observed_at_secs, |previous| previous.max(observed_at_secs)),
        );
    }

    /// The readback for the current selection, when an observation has been
    /// seen. Before the first observation there is no instant to cut a window
    /// against, so there is nothing honest to show.
    pub fn readback(&self, limit: usize) -> Option<TrafficAuditReadback> {
        let audit = self.audit.as_ref()?;
        self.observed_at_secs
            .map(|now| audit.readback(self.dimension, self.window, now, limit))
    }

    /// The owner's cross-dimensional answer for the reader's window.
    ///
    /// The owner reduces the whole process → domain/device → outbound tree;
    /// the surface only names the process it wants expanded.
    pub fn drilldown_readback(&self, limit: usize) -> Option<TrafficDrilldownReadback> {
        let audit = self.audit.as_ref()?;
        self.observed_at_secs
            .map(|now| audit.drilldown(self.window, now, limit))
    }

    /// Expand one process' drilldown.
    pub fn open_drilldown(&mut self, process: String) {
        self.drilldown = TrafficDrilldownSelection::Process(process);
    }

    /// Collapse the drilldown.
    pub fn close_drilldown(&mut self) {
        self.drilldown = TrafficDrilldownSelection::Closed;
    }

    /// Clear the shared owner and forget the observation instant.
    pub fn clear(&mut self) {
        if let Some(audit) = &self.audit {
            audit.clear();
        }
        self.observed_at_secs = None;
        self.drilldown = TrafficDrilldownSelection::Closed;
    }
}

impl AppState {
    pub(crate) fn traffic_readout(&self) -> TrafficReadout {
        if self.commands.is_some() || self.surface.latest().is_some() {
            return project_traffic_readout(
                &self.shell.readout,
                &self.runtime.traffic_waveform,
                &Lang(&self.shell.lang),
            );
        }
        let rates = ShellReadoutSnapshot {
            upload_bps: observed_rate(self.diag.traffic.as_ref().map(|data| data.up as f64)),
            download_bps: observed_rate(self.diag.traffic.as_ref().map(|data| data.down as f64)),
            ..Default::default()
        };
        let waveform = TrafficWaveformSnapshot {
            samples: self
                .diag
                .traffic_history
                .iter()
                .map(|(up, down)| TrafficSample {
                    upload_bps: *up as f64,
                    download_bps: *down as f64,
                    sampled_at_epoch_ms: None,
                })
                .collect(),
            ..Default::default()
        };
        project_traffic_readout(&rates, &waveform, &Lang(&self.shell.lang))
    }
}
