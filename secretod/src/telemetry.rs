//! Session telemetry — aggregate per-tick metrics into a session history and
//! summary stats for the Secreto Space HUD.
//!
//! Pure, allocation-light ring buffer (VecDeque) so the 250 ms daemon tick can
//! record samples cheaply. `summary()` derives the stats the WebUI/HUD charts
//! consume (average FPS, 1% low, duration, thermal ceiling). Integration: the
//! daemon records one sample per tick while a game session is active; the HUD
//! reads `history()`/`summary()` over IPC.
//!
//! Author: nangningtung

use std::collections::VecDeque;
use std::sync::Mutex;

use serde::Serialize;

/// Live ring buffer for the active game session. Global so the daemon tick can
/// record into it and the HUD can read it over IPC without threading state
/// through every call. Complements the persistent `session` engine: this keeps
/// a short in-memory history for real-time HUD charts; `session` owns disk
/// persistence and end-of-session reports.
static LIVE: Mutex<Option<SessionTelemetry>> = Mutex::new(None);

fn with_live<R>(f: impl FnOnce(&mut SessionTelemetry) -> R) -> R {
    let mut guard = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    let t = guard.get_or_insert_with(|| SessionTelemetry::new(120));
    f(t)
}

/// Record one live sample (daemon tick, while a game is foregrounded).
pub fn record(sample: TelemetrySample) {
    with_live(|t| t.record(sample));
}

/// Recent samples for HUD sparklines (oldest first).
pub fn recent(n: usize) -> Vec<TelemetrySample> {
    with_live(|t| t.history(n))
}

/// Aggregate summary of the live session.
pub fn summary() -> Option<SessionSummary> {
    with_live(|t| t.summary())
}

/// Reset the live ring buffer (new game session).
pub fn reset() {
    with_live(|t| t.reset());
}

/// One telemetry sample (a single tick's metrics).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TelemetrySample {
    /// Milliseconds since an arbitrary epoch (daemon start).
    pub timestamp_ms: u64,
    /// Frames per second at this tick.
    pub fps: f32,
    /// CPU utilisation percent (0-100).
    pub cpu_pct: f32,
    /// GPU utilisation percent (0-100).
    pub gpu_pct: f32,
    /// SoC temperature in Celsius.
    pub temp_c: f32,
    /// Battery level percent (0-100).
    pub battery_pct: f32,
}

/// Derived session statistics (computed from recorded samples).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SessionSummary {
    pub avg_fps: f32,
    /// 1% low: average of the lowest 1% of FPS samples (smoothness metric).
    pub low_1pct_fps: f32,
    pub max_fps: f32,
    pub min_fps: f32,
    pub avg_cpu_pct: f32,
    pub avg_gpu_pct: f32,
    pub max_temp_c: f32,
    /// Session duration in whole seconds.
    pub duration_s: u64,
    pub sample_count: usize,
}

/// Ring-buffer session telemetry aggregator.
pub struct SessionTelemetry {
    samples: VecDeque<TelemetrySample>,
    capacity: usize,
    session_start_ms: u64,
}

impl SessionTelemetry {
    /// New aggregator with `capacity` samples (oldest evicted on overflow).
    pub fn new(capacity: usize) -> Self {
        SessionTelemetry {
            samples: VecDeque::with_capacity(capacity.max(1)),
            capacity: capacity.max(1),
            session_start_ms: 0,
        }
    }

    /// Record one sample. Evicts the oldest when the ring is full.
    pub fn record(&mut self, sample: TelemetrySample) {
        if self.session_start_ms == 0 {
            self.session_start_ms = sample.timestamp_ms;
        }
        if self.samples.len() == self.capacity {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    /// Last `n` samples (oldest-first), for chart rendering.
    pub fn history(&self, n: usize) -> Vec<TelemetrySample> {
        let n = n.min(self.samples.len());
        if n == 0 {
            return Vec::new();
        }
        self.samples.iter().rev().take(n).rev().cloned().collect()
    }

    /// Compute session summary stats. `None` when no samples recorded.
    pub fn summary(&self) -> Option<SessionSummary> {
        if self.samples.is_empty() {
            return None;
        }
        let n = self.samples.len() as f32;
        let mut fps_sum = 0.0;
        let mut cpu_sum = 0.0;
        let mut gpu_sum = 0.0;
        let mut max_fps = f32::MIN;
        let mut min_fps = f32::MAX;
        let mut max_temp = f32::MIN;
        let mut fps_vec: Vec<f32> = self.samples.iter().map(|s| s.fps).collect();
        for s in &self.samples {
            fps_sum += s.fps;
            cpu_sum += s.cpu_pct;
            gpu_sum += s.gpu_pct;
            max_fps = max_fps.max(s.fps);
            min_fps = min_fps.min(s.fps);
            max_temp = max_temp.max(s.temp_c);
        }
        // 1% low: average of the lowest 1% of FPS samples.
        fps_vec.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let low_count = ((fps_vec.len() as f32) * 0.01).ceil().max(1.0) as usize;
        let low_1pct = fps_vec.iter().take(low_count).sum::<f32>() / low_count as f32;

        let last_ts = self.samples.back().map(|s| s.timestamp_ms).unwrap_or(0);
        let duration_s = last_ts.saturating_sub(self.session_start_ms) / 1000;

        Some(SessionSummary {
            avg_fps: fps_sum / n,
            low_1pct_fps: low_1pct,
            max_fps,
            min_fps,
            avg_cpu_pct: cpu_sum / n,
            avg_gpu_pct: gpu_sum / n,
            max_temp_c: max_temp,
            duration_s,
            sample_count: self.samples.len(),
        })
    }

    /// Number of samples currently buffered.
    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }

    /// Reset for a new session (clears buffer + start time).
    pub fn reset(&mut self) {
        self.samples.clear();
        self.session_start_ms = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(ts: u64, fps: f32) -> TelemetrySample {
        TelemetrySample {
            timestamp_ms: ts,
            fps,
            cpu_pct: 50.0,
            gpu_pct: 60.0,
            temp_c: 38.0,
            battery_pct: 80.0,
        }
    }

    #[test]
    fn empty_summary_is_none() {
        let t = SessionTelemetry::new(10);
        assert!(t.summary().is_none());
        assert_eq!(t.sample_count(), 0);
    }

    #[test]
    fn record_sets_session_start() {
        let mut t = SessionTelemetry::new(10);
        t.record(sample(1000, 60.0));
        assert_eq!(t.summary().unwrap().duration_s, 0);
    }

    #[test]
    fn ring_buffer_evicts_oldest() {
        let mut t = SessionTelemetry::new(3);
        for i in 0..5 {
            t.record(sample(i as u64 * 1000, 60.0));
        }
        assert_eq!(t.sample_count(), 3);
        let h = t.history(10);
        assert_eq!(h.len(), 3);
        // Oldest evicted: should be samples 2,3,4
        assert_eq!(h[0].timestamp_ms, 2000);
        assert_eq!(h[2].timestamp_ms, 4000);
    }

    #[test]
    fn history_returns_oldest_first_limited() {
        let mut t = SessionTelemetry::new(10);
        for i in 0..5 {
            t.record(sample(i as u64 * 1000, 60.0));
        }
        let h = t.history(3);
        assert_eq!(h.len(), 3);
        assert_eq!(h[0].timestamp_ms, 2000); // last 3: 2000,3000,4000
    }

    #[test]
    fn summary_computes_avg_and_extremes() {
        let mut t = SessionTelemetry::new(10);
        t.record(sample(0, 60.0));
        t.record(sample(1000, 90.0));
        t.record(sample(2000, 30.0));
        let s = t.summary().unwrap();
        assert_eq!(s.sample_count, 3);
        assert!((s.avg_fps - 60.0).abs() < 0.01); // (60+90+30)/3 = 60
        assert_eq!(s.max_fps, 90.0);
        assert_eq!(s.min_fps, 30.0);
        assert_eq!(s.duration_s, 2); // 2000-0 /1000
    }

    #[test]
    fn summary_low_1pct_is_lowest_samples() {
        let mut t = SessionTelemetry::new(100);
        // 100 samples: 99 at 60fps, 1 at 20fps -> 1% low ~ 20
        for i in 0..100 {
            let fps = if i == 0 { 20.0 } else { 60.0 };
            t.record(sample(i as u64 * 1000, fps));
        }
        let s = t.summary().unwrap();
        assert!(s.low_1pct_fps <= 60.0);
        assert!(s.low_1pct_fps >= 20.0);
    }

    #[test]
    fn reset_clears_session() {
        let mut t = SessionTelemetry::new(10);
        t.record(sample(1000, 60.0));
        t.reset();
        assert_eq!(t.sample_count(), 0);
        assert!(t.summary().is_none());
    }

    #[test]
    fn max_temp_tracked() {
        let mut t = SessionTelemetry::new(10);
        let mut s1 = sample(0, 60.0);
        s1.temp_c = 42.0;
        t.record(s1);
        let mut s2 = sample(1000, 60.0);
        s2.temp_c = 39.0;
        t.record(s2);
        assert_eq!(t.summary().unwrap().max_temp_c, 42.0);
    }
}