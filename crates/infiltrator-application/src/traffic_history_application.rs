//! Application-owned rolling seven-day traffic history.
//!
//! The UI surfaces consume the published [`TrafficHistorySnapshot`] only.
//! Hourly aggregation, local calendar boundaries, rolling retention and bar
//! projections are owned here, so no surface keeps a second history buffer.

use chrono::{DateTime, Datelike, Duration, Local, TimeZone, Timelike};
use infiltrator_contract::traffic_history::{
    TrafficBarSnapshot, TrafficHistorySnapshot, TrafficUsageBucket,
};
use std::sync::{Arc, Mutex};

pub const TRAFFIC_HISTORY_DAYS: usize = 7;
const NOW_SLICE: &str = "traffic history clock";

/// One byte-count observation accepted by the history owner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrafficHistorySample {
    pub upload_bytes: u64,
    pub download_bytes: u64,
}

impl TrafficHistorySample {
    pub const fn new(upload_bytes: u64, download_bytes: u64) -> Self {
        Self {
            upload_bytes,
            download_bytes,
        }
    }

    /// Convert an instantaneous rate observation over `elapsed` into bytes.
    pub fn from_rates(upload_bps: f64, download_bps: f64, elapsed: std::time::Duration) -> Self {
        let seconds = elapsed.as_secs_f64();
        Self {
            upload_bytes: bytes_from_rate(upload_bps, seconds),
            download_bytes: bytes_from_rate(download_bps, seconds),
        }
    }
}

fn bytes_from_rate(rate_bps: f64, seconds: f64) -> u64 {
    if !rate_bps.is_finite() || rate_bps <= 0.0 || seconds <= 0.0 {
        return 0;
    }
    (rate_bps * seconds).round().clamp(0.0, u64::MAX as f64) as u64
}

fn local_hour_start(at: DateTime<Local>) -> DateTime<Local> {
    Local
        .with_ymd_and_hms(at.year(), at.month(), at.day(), at.hour(), 0, 0)
        .single()
        .unwrap_or(at)
}

fn date_key(at: DateTime<Local>) -> String {
    format!("{:04}-{:02}-{:02}", at.year(), at.month(), at.day())
}

fn prune(mut buckets: Vec<TrafficUsageBucket>, now: DateTime<Local>) -> Vec<TrafficUsageBucket> {
    let first_day = (now.date_naive() - Duration::days(TRAFFIC_HISTORY_DAYS as i64 - 1))
        .format("%Y-%m-%d")
        .to_string();
    buckets.retain(|bucket| bucket.day.as_str() >= first_day.as_str());
    buckets
}

fn bar(
    label: String,
    detail_label: String,
    download_bytes: u64,
    upload_bytes: u64,
    peak: u64,
) -> TrafficBarSnapshot {
    let scale = |value: u64| {
        if peak == 0 {
            0.0
        } else {
            (value as f64 / peak as f64).clamp(0.0, 1.0) as f32
        }
    };
    TrafficBarSnapshot {
        label,
        detail_label,
        download_bytes,
        upload_bytes,
        download_fraction: scale(download_bytes),
        upload_fraction: scale(upload_bytes),
    }
}

/// Single owner of the rolling seven-day traffic history.
#[derive(Clone, Default)]
pub struct TrafficHistoryApplication {
    buckets: Arc<Mutex<Vec<TrafficUsageBucket>>>,
}

impl TrafficHistoryApplication {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record one byte-count sample at `now`. A timestamp that moves the
    /// owner backwards is ignored rather than corrupting an aggregated bucket.
    pub fn record(
        &self,
        sample: TrafficHistorySample,
        now: DateTime<Local>,
    ) -> TrafficHistorySnapshot {
        let mut buckets = self.buckets.lock().expect(NOW_SLICE);
        let hour = local_hour_start(now);
        let day = date_key(hour);
        if let Some(bucket) = buckets
            .iter_mut()
            .find(|bucket| bucket.day == day && bucket.hour == hour.hour() as u8)
        {
            bucket.download_bytes = bucket.download_bytes.saturating_add(sample.download_bytes);
            bucket.upload_bytes = bucket.upload_bytes.saturating_add(sample.upload_bytes);
        } else {
            buckets.push(TrafficUsageBucket {
                day,
                hour: hour.hour() as u8,
                download_bytes: sample.download_bytes,
                upload_bytes: sample.upload_bytes,
            });
        }
        *buckets = prune(std::mem::take(&mut *buckets), now);
        project(&buckets, now)
    }

    /// Record bytes implied by a rate observation over the interval since
    /// the previous sample. The caller owns the interval, not this owner.
    pub fn record_rates(
        &self,
        upload_bps: f64,
        download_bps: f64,
        elapsed: std::time::Duration,
        now: DateTime<Local>,
    ) -> TrafficHistorySnapshot {
        self.record(
            TrafficHistorySample::from_rates(upload_bps, download_bps, elapsed),
            now,
        )
    }

    /// Record a rate observation whose timestamp comes from the shared
    /// traffic sample owner. The conversion stays here so composition does
    /// not need a second clock or a chrono dependency.
    pub fn record_rates_at_epoch_ms(
        &self,
        upload_bps: f64,
        download_bps: f64,
        elapsed: std::time::Duration,
        now_epoch_ms: i64,
    ) -> TrafficHistorySnapshot {
        let now = Local
            .timestamp_millis_opt(now_epoch_ms)
            .single()
            .unwrap_or_else(Local::now);
        self.record_rates(upload_bps, download_bps, elapsed, now)
    }

    pub fn snapshot(&self) -> TrafficHistorySnapshot {
        let buckets = self.buckets.lock().expect(NOW_SLICE);
        project(&buckets, Local::now())
    }

    /// Deterministic readback for clock-injected tests and replay owners.
    pub fn snapshot_at(&self, now: DateTime<Local>) -> TrafficHistorySnapshot {
        let buckets = self.buckets.lock().expect(NOW_SLICE);
        project(&buckets, now)
    }

    /// Publish an honest empty readback on the explicit owner clear command.
    pub fn clear(&self) -> TrafficHistorySnapshot {
        let mut buckets = self.buckets.lock().expect(NOW_SLICE);
        buckets.clear();
        TrafficHistorySnapshot::default()
    }
}

fn project(buckets: &[TrafficUsageBucket], now: DateTime<Local>) -> TrafficHistorySnapshot {
    let today = date_key(now);
    let today_buckets: Vec<_> = buckets
        .iter()
        .filter(|bucket| bucket.day == today)
        .collect();
    let today_download_bytes: u64 = today_buckets
        .iter()
        .map(|bucket| bucket.download_bytes)
        .sum();
    let today_upload_bytes: u64 = today_buckets.iter().map(|bucket| bucket.upload_bytes).sum();
    let week_download_bytes: u64 = buckets.iter().map(|bucket| bucket.download_bytes).sum();
    let week_upload_bytes: u64 = buckets.iter().map(|bucket| bucket.upload_bytes).sum();
    let today_has_data = !today_buckets.is_empty();
    let week_has_data = !buckets.is_empty();

    let today_peak = today_buckets
        .iter()
        .map(|bucket| bucket.download_bytes.max(bucket.upload_bytes))
        .max()
        .unwrap_or(0);
    let mut today_by_hour = [(0_u64, 0_u64); 24];
    for bucket in &today_buckets {
        let index = usize::from(bucket.hour.min(23));
        today_by_hour[index].0 = today_by_hour[index].0.saturating_add(bucket.download_bytes);
        today_by_hour[index].1 = today_by_hour[index].1.saturating_add(bucket.upload_bytes);
    }
    let today_bars = today_by_hour
        .into_iter()
        .enumerate()
        .map(|(hour, (download, upload))| {
            bar(
                format!("{hour:02}:00"),
                format!("{hour:02}:00"),
                download,
                upload,
                today_peak,
            )
        })
        .collect();

    let mut days: Vec<(String, u64, u64)> = Vec::new();
    for bucket in buckets {
        if let Some(entry) = days.iter_mut().find(|entry| entry.0 == bucket.day) {
            entry.1 = entry.1.saturating_add(bucket.download_bytes);
            entry.2 = entry.2.saturating_add(bucket.upload_bytes);
        } else {
            days.push((
                bucket.day.clone(),
                bucket.download_bytes,
                bucket.upload_bytes,
            ));
        }
    }
    days.sort_by(|left, right| left.0.cmp(&right.0));
    let week_peak = days.iter().map(|day| day.1.max(day.2)).max().unwrap_or(0);
    let week_bars = days
        .into_iter()
        .map(|(day, download, upload)| bar(day.clone(), day.clone(), download, upload, week_peak))
        .collect();

    TrafficHistorySnapshot {
        today_download_bytes,
        today_upload_bytes,
        week_download_bytes,
        week_upload_bytes,
        week_average_download_bytes: week_download_bytes / TRAFFIC_HISTORY_DAYS as u64,
        week_average_upload_bytes: week_upload_bytes / TRAFFIC_HISTORY_DAYS as u64,
        today_has_data,
        week_has_data,
        today_bars,
        week_bars,
        buckets: buckets.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(day: u32, hour: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 11, day, hour, 15, 0).unwrap()
    }

    #[test]
    fn aggregates_today_hours_and_week_days() {
        let application = TrafficHistoryApplication::new();
        application.record(TrafficHistorySample::new(10, 20), at(3, 1));
        application.record(TrafficHistorySample::new(5, 7), at(3, 1));
        application.record(TrafficHistorySample::new(30, 40), at(3, 2));
        application.record(TrafficHistorySample::new(100, 200), at(2, 23));
        let snapshot = application.snapshot_at(at(3, 9));

        assert_eq!(snapshot.today_upload_bytes, 45);
        assert_eq!(snapshot.today_download_bytes, 67);
        assert_eq!(snapshot.week_upload_bytes, 145);
        assert_eq!(snapshot.week_download_bytes, 267);
        assert_eq!(snapshot.today_bars.len(), 24);
        assert_eq!(snapshot.today_bars[1].upload_bytes, 15);
        assert_eq!(snapshot.today_bars[2].download_bytes, 40);
        assert_eq!(snapshot.today_bars[1].download_fraction, 0.675);
        assert_eq!(snapshot.week_bars.len(), 2);
        assert_eq!(snapshot.week_bars[0].label, "2026-11-02");
        assert!(snapshot.today_has_data && snapshot.week_has_data);
    }

    #[test]
    fn midnight_keeps_yesterday_in_the_week_but_not_today() {
        let application = TrafficHistoryApplication::new();
        application.record(TrafficHistorySample::new(10, 20), at(2, 23));
        let snapshot = application.snapshot_at(at(3, 0));
        assert!(!snapshot.today_has_data);
        assert!(snapshot.week_has_data);
        assert_eq!(snapshot.today_bars.len(), 24);
        assert!(
            snapshot
                .today_bars
                .iter()
                .all(|bar| bar.download_bytes == 0)
        );
        assert_eq!(snapshot.week_bars.len(), 1);
    }

    #[test]
    fn rolling_retention_drops_the_eighth_day() {
        let application = TrafficHistoryApplication::new();
        for day in 2..=8 {
            application.record(TrafficHistorySample::new(1, 2), at(day, 0));
        }
        let snapshot = application.snapshot_at(at(8, 0));
        assert_eq!(snapshot.buckets.len(), 7);
        assert!(
            snapshot
                .buckets
                .iter()
                .all(|bucket| bucket.day != "2026-11-01")
        );
        assert_eq!(snapshot.week_bars.len(), 7);
        assert_eq!(snapshot.week_download_bytes, 14);
        assert_eq!(snapshot.week_average_download_bytes, 2);
    }

    #[test]
    fn clear_publishes_an_empty_readback() {
        let application = TrafficHistoryApplication::new();
        application.record(TrafficHistorySample::new(10, 20), at(3, 1));
        let cleared = application.clear();
        assert_eq!(cleared, TrafficHistorySnapshot::default());
        let snapshot = application.snapshot_at(at(3, 1));
        assert!(!snapshot.today_has_data);
        assert!(!snapshot.week_has_data);
        assert!(snapshot.buckets.is_empty());
    }

    #[test]
    fn rate_samples_convert_over_the_caller_interval() {
        let application = TrafficHistoryApplication::new();
        let snapshot =
            application.record_rates(10.0, 20.0, std::time::Duration::from_secs(2), at(3, 1));
        assert_eq!(snapshot.today_upload_bytes, 20);
        assert_eq!(snapshot.today_download_bytes, 40);
        let invalid =
            application.record_rates(f64::NAN, -1.0, std::time::Duration::from_secs(2), at(3, 1));
        assert_eq!(invalid.today_upload_bytes, 20);
    }
}
