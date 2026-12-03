//! Rate and latency estimators used by the traffic audit.
//!
//! These are pure measurement helpers. The audit accumulator owns the
//! aggregation facts; keeping the estimators separate keeps both files under
//! the repository's line budget without inventing a second traffic owner.

use serde::{Deserialize, Serialize};

/// Exponentially Weighted Moving Average (EWMA) and differential rate estimator.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct EwmaRateEstimator {
    pub alpha: f64,
    pub last_update_ts: f64,
    pub last_bytes: u64,
    pub instant_rate_bps: f64,
    pub ewma_rate_bps: f64,
    pub peak_rate_bps: f64,
}

impl Default for EwmaRateEstimator {
    fn default() -> Self {
        Self::new(0.3)
    }
}

impl EwmaRateEstimator {
    /// Creates a new EWMA estimator with given smoothing factor `alpha` in `(0.0, 1.0]`.
    pub fn new(alpha: f64) -> Self {
        let alpha = alpha.clamp(0.01, 1.0);
        Self {
            alpha,
            last_update_ts: 0.0,
            last_bytes: 0,
            instant_rate_bps: 0.0,
            ewma_rate_bps: 0.0,
            peak_rate_bps: 0.0,
        }
    }

    /// Updates the rate estimator with current timestamp (seconds) and cumulative byte count.
    /// Returns the updated EWMA rate in bytes per second (Bps).
    pub fn update(&mut self, now_secs: f64, total_bytes: u64) -> f64 {
        if self.last_update_ts <= 0.0 {
            self.last_update_ts = now_secs;
            self.last_bytes = total_bytes;
            return 0.0;
        }

        let dt = now_secs - self.last_update_ts;
        if dt <= 0.0 {
            return self.ewma_rate_bps;
        }

        let delta_bytes = total_bytes.saturating_sub(self.last_bytes) as f64;
        let instant_bps = delta_bytes / dt;

        self.instant_rate_bps = instant_bps;
        if instant_bps > self.peak_rate_bps {
            self.peak_rate_bps = instant_bps;
        }

        if self.ewma_rate_bps == 0.0 {
            self.ewma_rate_bps = instant_bps;
        } else {
            self.ewma_rate_bps = self.alpha * instant_bps + (1.0 - self.alpha) * self.ewma_rate_bps;
        }

        self.last_update_ts = now_secs;
        self.last_bytes = total_bytes;
        self.ewma_rate_bps
    }

    /// Current rate in Megabits per second (Mbps).
    pub fn mbps(&self) -> f64 {
        (self.ewma_rate_bps * 8.0) / 1_000_000.0
    }

    /// Peak rate observed in Megabits per second (Mbps).
    pub fn peak_mbps(&self) -> f64 {
        (self.peak_rate_bps * 8.0) / 1_000_000.0
    }

    /// Resets the estimator state.
    pub fn reset(&mut self) {
        self.last_update_ts = 0.0;
        self.last_bytes = 0;
        self.instant_rate_bps = 0.0;
        self.ewma_rate_bps = 0.0;
        self.peak_rate_bps = 0.0;
    }
}

/// Comprehensive RTT latency percentile and RFC 3550 Jitter tracker.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct LatencyDistributionTracker {
    samples: Vec<u32>,
    rfc3550_jitter: f64,
    last_sample_rtt: Option<f64>,
}

impl LatencyDistributionTracker {
    /// Creates an empty latency distribution tracker.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records an RTT latency sample in milliseconds.
    pub fn record_sample(&mut self, rtt_ms: u32) {
        let rtt_f64 = rtt_ms as f64;
        if let Some(prev) = self.last_sample_rtt {
            let diff = (rtt_f64 - prev).abs();
            // RFC 3550: J(i) = J(i-1) + (|D(i-1,i)| - J(i-1)) / 16
            self.rfc3550_jitter += (diff - self.rfc3550_jitter) / 16.0;
        }
        self.last_sample_rtt = Some(rtt_f64);
        self.samples.push(rtt_ms);
    }

    /// Computes summary statistics including min, max, average, median (P50), P90, P99, and jitter.
    pub fn compute_summary(&self) -> Option<LatencySummary> {
        if self.samples.is_empty() {
            return None;
        }

        let mut sorted = self.samples.clone();
        sorted.sort_unstable();

        let count = sorted.len();
        let min_ms = sorted[0];
        let max_ms = sorted[count - 1];
        let sum: u64 = sorted.iter().map(|&value| value as u64).sum();
        let avg_ms = sum as f64 / count as f64;

        let p50_ms = percentile_sorted(&sorted, 0.50);
        let p90_ms = percentile_sorted(&sorted, 0.90);
        let p95_ms = percentile_sorted(&sorted, 0.95);
        let p99_ms = percentile_sorted(&sorted, 0.99);

        let variance = sorted
            .iter()
            .map(|&value| {
                let diff = value as f64 - avg_ms;
                diff * diff
            })
            .sum::<f64>()
            / count as f64;
        let std_dev_ms = variance.sqrt();

        Some(LatencySummary {
            sample_count: count,
            min_ms,
            max_ms,
            avg_ms,
            p50_ms,
            p90_ms,
            p95_ms,
            p99_ms,
            std_dev_ms,
            jitter_ms: self.rfc3550_jitter,
        })
    }

    /// Clears all recorded samples.
    pub fn clear(&mut self) {
        self.samples.clear();
        self.rfc3550_jitter = 0.0;
        self.last_sample_rtt = None;
    }
}

fn percentile_sorted(sorted: &[u32], percentile: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0] as f64;
    }
    let rank = percentile * (sorted.len() - 1) as f64;
    let lower_idx = rank.floor() as usize;
    let upper_idx = rank.ceil() as usize;
    if lower_idx == upper_idx {
        sorted[lower_idx] as f64
    } else {
        let fraction = rank - lower_idx as f64;
        (sorted[lower_idx] as f64) * (1.0 - fraction) + (sorted[upper_idx] as f64) * fraction
    }
}

/// Latency statistics summary for a monitored node or network path.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct LatencySummary {
    pub sample_count: usize,
    pub min_ms: u32,
    pub max_ms: u32,
    pub avg_ms: f64,
    pub p50_ms: f64,
    pub p90_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub std_dev_ms: f64,
    pub jitter_ms: f64,
}
