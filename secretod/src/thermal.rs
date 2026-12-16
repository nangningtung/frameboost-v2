//! Predictive thermal gradient + FPS-aware floor control.
//!
//! A lightweight, dependency-free port of AZenith's prediction.rs idea:
//! instead of a 6-feature online-learning regressor, we keep an EMA of the
//! recent temperature gradient and project it `HORIZON_SECS` ahead. When the
//! forecast crosses the early threshold before the raw temperature does, we
//! switch the daemon to WARN early so the platform's own 80-84°C HAL clamp is
//! never the first throttle.
//!
//! FPS-aware floor control complements the thermal model: when the running
//! game is dropping below ~90% of the panel refresh rate, the GPU/CPU floor is
//! raised one step so a brief thermal dip does not yank clocks down and cause
//! a stutter cascade. This is not a full PID loop — it is a small, deterministic
//! nudge that only ever raises floors, never lowers them, so it cannot fight
//! the thermal state machine.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::sysfs::log_line;

/// Thermal zone used for prediction. The A50 exposes the SoC skin temp on
/// thermal_zone0; that is the same node the daemon already polls.
#[allow(dead_code)]
const TEMP_PATH: &str = "/sys/class/thermal/thermal_zone0/temp";

/// How many recent samples to keep. At the daemon's 250ms tick this is 2.5s
/// of history; enough to see a real gradient without reacting to a single
/// noisy reading.
const HISTORY: usize = 10;

/// Project this many milliseconds ahead. 30s is long enough that a sustained
/// climb is caught well before Samsung's ~85°C HAL clamp, but short enough
/// that a one-off spike does not trigger a false WARN.
const HORIZON_MS: u32 = 30_000;

/// Early WARN trigger. The reactive state machine waits until 87°C; the
/// predictor pulls it down to 80°C *only when the forecast says we are
/// heading there*. A flat or falling gradient never triggers this.
pub const TEMP_PREDICT_WARN: u32 = 80_000;

/// Above this gradient (mC per second) the forecast is trusted. A noisy 1-2
/// mC/s wiggle should not trigger pre-emption.
const GRADIENT_TRUST: f64 = 200.0;

/// Minimum samples before the predictor is allowed to act.
const MIN_SAMPLES: usize = 4;

/// EMA smoothing factor for the gradient. 0.3 matches AZenith's
/// SMOOTHING_ALPHA: responsive but not twitchy.
const SMOOTH_ALPHA: f64 = 0.3;

/// Once the forecast crosses the early-WARN threshold it must fall this far
/// below before the latch clears. Without it a forecast hovering around 80A0C
/// flips the daemon Game -> Warn -> Game on consecutive ticks, and every flip
/// re-applies a profile.
const PREDICT_HYSTERESIS: u32 = 3_000;

/// Raw temperature below which a forecast is too speculative to act on.
///
/// The reactive path fires at 87°C and Samsung's HAL clamps at 80-84°C; at
/// 68-72°C a 30 s forecast that crosses 80°C is usually a transient load
/// spike. Acting on it dropped the GPU floor, which cooled the SoC, cleared the
/// forecast, and re-armed it: the log showed 195 Game<->Warn pairs in a day.
const PREDICT_ARM_TEMP: u32 = 74_000;

/// Minimum time the early latch stays engaged once it fires. Dropping clocks
/// is what invalidates the forecast, so without a dwell the pair flaps every
/// 2-3 s. 20 s is long enough for one real heat ramp to either materialise or
/// stall, and short enough that a false trigger costs little.
const PREDICT_DWELL_MS: u64 = 20_000;

/// Physics sanity ceiling. The decision only needs ">= 80A0C"; projecting a
/// noisy gradient to 159A0C is mathematically valid but destroys trust in the
/// signal and produces alarming log lines.
const FORECAST_CEILING: u32 = TEMP_PREDICT_WARN + 15_000;

struct Predictor {
    samples: VecDeque<(Instant, u32)>,
    /// Smoothed gradient in mC/s. Updated incrementally.
    gradient_ema: f64,
    /// Hysteretic early-WARN latch, see [`PREDICT_HYSTERESIS`].
    warn_latched: bool,
    /// Dwell deadline for the latch, see [`PREDICT_DWELL_MS`].
    hold_until: Option<Instant>,
}

impl Predictor {
    fn new() -> Self {
        let mut s = VecDeque::new();
        s.reserve(HISTORY);
        Predictor {
            samples: s,
            gradient_ema: 0.0,
            warn_latched: false,
            hold_until: None,
        }
    }

    /// Feed a new temperature reading (mC). Returns the predicted temperature
    /// `HORIZON_MS` ahead, or None if there is not enough history yet.
    fn observe(&mut self, temp_mc: u32) -> Option<u32> {
        let now = Instant::now();
        self.samples.push_back((now, temp_mc));
        while self.samples.len() > HISTORY {
            self.samples.pop_front();
        }
        if self.samples.len() < MIN_SAMPLES {
            return None;
        }

        // Compute the instantaneous gradient from the full window, then EMA it.
        let (t0, temp0) = *self.samples.front()?;
        let (t1, temp1) = *self.samples.back()?;
        let dt_ms = t1.duration_since(t0).as_millis() as f64;
        if dt_ms < 1.0 {
            return None;
        }
        let raw_grad = (temp1 as f64 - temp0 as f64) / (dt_ms / 1000.0);
        self.gradient_ema = SMOOTH_ALPHA * raw_grad + (1.0 - SMOOTH_ALPHA) * self.gradient_ema;

        // Only trust a positive, sustained gradient.
        if self.gradient_ema < GRADIENT_TRUST {
            return None;
        }

        let horizon_s = HORIZON_MS as f64 / 1000.0;
        // Dampen long-horizon extrapolation so we don't over-react.
        let damp = 1.0 / (1.0 + horizon_s * 0.01);
        let predicted = temp1 as f64 + self.gradient_ema * horizon_s * damp;
        Some((predicted.max(0.0) as u32).min(FORECAST_CEILING))
    }

    /// Schmitt trigger for the forecast. Returns true only on the rising edge
    /// (for one-shot logging); the caller returns the latched value itself so
    /// the daemon's state machine sees a stable signal.
    fn update_latch(&mut self, predicted: u32) -> bool {
        let was = self.warn_latched;
        if predicted >= TEMP_PREDICT_WARN {
            if !self.warn_latched {
                self.warn_latched = true;
                self.hold_until =
                    Some(Instant::now() + Duration::from_millis(PREDICT_DWELL_MS));
            }
        } else if predicted.saturating_add(PREDICT_HYSTERESIS) <= TEMP_PREDICT_WARN {
            let held = self
                .hold_until
                .map(|deadline| Instant::now() < deadline)
                .unwrap_or(false);
            if !held {
                self.warn_latched = false;
                self.hold_until = None;
            }
        }
        !was && self.warn_latched
    }

    fn reset(&mut self) {
        self.samples.clear();
        self.gradient_ema = 0.0;
        self.warn_latched = false;
        self.hold_until = None;
    }
}

static PREDICTOR: Mutex<Option<Predictor>> = Mutex::new(None);

/// Feed a tick's temperature to the predictor and return the early-WARN
/// decision.
///
/// Returns `true` while the forecast is above `TEMP_PREDICT_WARN` (with
/// hysteresis) and the raw temperature is still below the reactive
/// `TEMP_WARN_ON` threshold. The daemon latches WARN on this signal and must
/// wait for it to clear before returning to Game; a continuous `true` while
/// latched is what keeps that state stable.
pub fn predict_early_warn(temp_mc: u32, reactive_warn_on: u32) -> bool {
    let mut guard = PREDICTOR.lock().unwrap();
    let p = guard.get_or_insert_with(Predictor::new);
    let Some(predicted) = p.observe(temp_mc) else {
        // Not enough history yet. Keep the latch as-is rather than silently
        // dropping an active early-WARN on a single gap in readings.
        return p.warn_latched;
    };
    // Do not start a pre-emptive throttle while the SoC is still far below the
    // reactive threshold; an engaged latch keeps running so its dwell and
    // release path are unaffected.
    if temp_mc < PREDICT_ARM_TEMP && !p.warn_latched {
        return false;
    }
    if temp_mc >= reactive_warn_on {
        // The reactive path already covers this; no need to duplicate the log.
        return false;
    }
    if p.update_latch(predicted) {
        log_line(&format!(
            "thermal: predict early WARN (now={}mC forecast={}mC grad={:.0}mC/s)",
            temp_mc, predicted, p.gradient_ema
        ));
    }
    p.warn_latched
}

/// Drop the predictor history. Called when a session ends so the next game
/// starts from a clean thermal baseline instead of inheriting the previous
/// game's climb.
pub fn reset() {
    if let Ok(mut g) = PREDICTOR.lock() {
        if let Some(p) = g.as_mut() {
            p.reset();
        }
    }
}

// ---------------------------------------------------------------------------
// FPS-aware floor control
// ---------------------------------------------------------------------------
//
// When a game is running but its measured FPS is well below the panel refresh
// rate, the thermal state machine's instinct is to lower floors. That is the
// right call for heat, but a floor drop mid-frame causes a clock ramp-down
// that reads as a stutter. The FPS floor is a *minimum* floor that the WARN
// profile must not go below while the game is clearly frame-starved.

/// Panel refresh rate in Hz, read once.
fn panel_hz() -> f64 {
    static V: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *V.get_or_init(|| {
        // Reuse the fps module's vsync detection if available; otherwise the
        // dumpsys display output is parsed directly here.
        let out = crate::sysfs::run_cmd("dumpsys", &["display"]);
        for line in out.lines() {
            if let Some(idx) = line.find("renderFrameRate ") {
                let rest = &line[idx + "renderFrameRate ".len()..];
                let num: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                    .collect();
                if let Ok(hz) = num.parse::<f64>() {
                    if (30.0..=240.0).contains(&hz) {
                        return hz;
                    }
                }
            }
        }
        60.0
    })
}

/// The effective GPU floor for the WARN state, raised when the game is
/// frame-starved.
///
/// `warn_min` is the profile's stock WARN floor. `avg_fps` is the session's
/// running average. When the average is below 90% of the panel rate, the floor
/// is bumped to `warn_min + STEP`, capped at the profile's full-game floor so
/// it never exceeds the non-throttled value.
pub fn warn_floor_aware(warn_min: u32, game_gpu_min: u32, avg_fps: Option<f64>) -> u32 {
    let Some(fps) = avg_fps else {
        return warn_min;
    };
    if fps <= 0.0 {
        return warn_min;
    }
    let target = panel_hz() * 0.9;
    if fps >= target {
        return warn_min;
    }
    // ECO keeps its game floor below the WARN floor (260 vs 338 MHz). In that
    // configuration a frame-starved raise must not pull the floor down, so the
    // WARN floor wins and no bump is applied.
    if game_gpu_min <= warn_min {
        return warn_min;
    }
    // Frame-starved: raise the floor one step. The step is 20 MHz (20_000 Hz
    // in the Samsung clock units), enough to hold off a ramp-down without
    // fighting the thermal clamp. Snap it to a real hardware step: the GPU
    // node rounds unsupported values up, and an unsnapped 475 MHz broke
    // readback verification on every keep-alive tick.
    const STEP: u32 = 20_000;
    let raised = warn_min.saturating_add(STEP);
    crate::sysfs::snap_gpu_freq(raised, game_gpu_min).clamp(warn_min, game_gpu_min)
}

// ---------------------------------------------------------------------------
// Multi-zone temperature reads
// ---------------------------------------------------------------------------
//
// The A50 exposes six thermal zones. The governor only ever needed zone0, but
// the controller wants the full picture: the big core, the little cluster, the
// GPU (g3d), the ISP and the ambient/battery curves all climb at different
// rates, and a single zone can lag a real heat ramp by several seconds.

/// Temperatures in milli-degrees Celsius, read from the A50 thermal zones.
#[derive(Clone, Copy, Debug, Default)]
pub struct Temps {
    pub big: u32,     // thermal_zone0
    pub little: u32,  // thermal_zone1
    pub g3d: u32,     // thermal_zone2
    pub isp: u32,     // thermal_zone3
    pub ac: u32,      // thermal_zone4
    pub battery: u32, // thermal_zone5
}

impl Temps {
    /// Read all six zones. A zone that cannot be read yields 0.
    pub fn read_all() -> Self {
        let read_zone = |idx: u32| -> u32 {
            let path = format!("/sys/class/thermal/thermal_zone{}/temp", idx);
            crate::sysfs::read_u32(&path)
        };
        Temps {
            big: read_zone(0),
            little: read_zone(1),
            g3d: read_zone(2),
            isp: read_zone(3),
            ac: read_zone(4),
            battery: read_zone(5),
        }
    }

    /// Highest core temperature (big/little/g3d/isp), 0 if all unreadable.
    pub fn hottest_core(&self) -> u32 {
        self.big.max(self.little).max(self.g3d).max(self.isp)
    }

    /// True when the primary cores (big/little/g3d) all returned a reading.
    pub fn cores_ok(&self) -> bool {
        self.big > 0 && self.little > 0 && self.g3d > 0
    }
}

// ---------------------------------------------------------------------------
// Per-preset thermal bands
// ---------------------------------------------------------------------------

/// Thermal band for one preset.
#[derive(Clone, Copy, Debug)]
pub struct Thresholds {
    pub warn_on: u32,  // milli-degree
    pub warn_off: u32,
    pub crit_on: u32,
    pub crit_off: u32,
    pub predictive: bool, // enable the predictive early WARN
    pub fps_floor: bool,  // enable fps_floor_aware in WARN
}

impl Thresholds {
    /// Map "BATTERY" | "BALANCED" | "PERFORMANCE" | "ESPORTS" (case-insensitive,
    /// "ECO" == BATTERY) to the band below. Unknown -> BALANCED.
    pub fn for_preset(preset: &str) -> Self {
        if preset.eq_ignore_ascii_case("BATTERY") || preset.eq_ignore_ascii_case("ECO") {
            Thresholds {
                warn_on: 75_000,
                warn_off: 70_000,
                crit_on: 82_000,
                crit_off: 78_000,
                predictive: true,
                fps_floor: false,
            }
        } else if preset.eq_ignore_ascii_case("PERFORMANCE") {
            Thresholds {
                warn_on: 82_000,
                warn_off: 77_000,
                crit_on: 90_000,
                crit_off: 84_000,
                predictive: false,
                fps_floor: true,
            }
        } else if preset.eq_ignore_ascii_case("ESPORTS") {
            // The controller owns the ladder; 90C is the emergency exit.
            Thresholds {
                warn_on: 99_000,
                warn_off: 94_000,
                crit_on: 90_000,
                crit_off: 84_000,
                predictive: false,
                fps_floor: false,
            }
        } else {
            // BALANCED, and the fallback for anything unrecognised.
            Thresholds {
                warn_on: 78_000,
                warn_off: 73_000,
                crit_on: 86_000,
                crit_off: 80_000,
                predictive: true,
                fps_floor: true,
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Vendor cooling devices (IPA)
// ---------------------------------------------------------------------------

/// Cooling device nodes whose `cur_state` shows the vendor IPA throttling.
const IPA_DEVICES: [u32; 3] = [0, 2, 3];

/// True when any vendor cooling device is actively throttling (IPA engaged).
pub fn ipa_active() -> bool {
    ipa_engaged_count() > 0
}

/// Number of vendor cooling devices currently engaged (0..=3).
pub fn ipa_engaged_count() -> u8 {
    IPA_DEVICES
        .iter()
        .filter(|&&idx| {
            let path = format!("/sys/class/thermal/cooling_device{}/cur_state", idx);
            crate::sysfs::read_u32(&path) > 0
        })
        .count() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warn_floor_raises_when_frame_starved() {
        // 45 FPS on a 60 Hz panel: 45 < 54 (90%), floor is raised by STEP.
        let raised = warn_floor_aware(338_000, 455_000, Some(45.0));
        assert!(raised > 338_000);
        assert!(raised <= 455_000);
    }

    #[test]
    fn warn_floor_unchanged_when_meeting_target() {
        // 58 FPS on a 60 Hz panel: 58 > 54, floor stays.
        assert_eq!(warn_floor_aware(338_000, 455_000, Some(58.0)), 338_000);
    }

    #[test]
    fn warn_floor_unchanged_without_fps() {
        assert_eq!(warn_floor_aware(338_000, 455_000, None), 338_000);
    }

    #[test]
    fn warn_floor_never_exceeds_game_floor() {
        // Even a very starved game does not go above the non-WARN floor.
        let raised = warn_floor_aware(440_000, 455_000, Some(10.0));
        assert!(raised <= 455_000);
    }

    #[test]
    fn warn_floor_never_drops_below_warn_floor() {
        // ECO: game floor (260 MHz) sits below its 338 MHz WARN floor.
        assert_eq!(warn_floor_aware(338_000, 260_000, Some(20.0)), 338_000);
    }

    #[test]
    fn predict_early_warn_does_not_panic_on_cold_start() {
        // A fresh predictor with one sample must not warn.
        assert!(!predict_early_warn(40_000, 87_000));
    }

    #[test]
    fn predict_early_warn_resets() {
        reset();
        assert!(!predict_early_warn(40_000, 87_000));
    }

    #[test]
    fn forecast_latch_has_hysteresis_and_fires_once() {
        let mut p = Predictor::new();
        assert!(!p.update_latch(79_000));
        assert!(p.update_latch(80_000), "rising edge fires once");
        assert!(!p.update_latch(80_500), "still latched, no repeat log");
        assert!(!p.update_latch(78_000), "inside the hysteresis band, still latched");
        assert!(p.warn_latched, "a cool forecast inside the dwell must not release");
        p.hold_until = None; // simulate the dwell elapsing
        assert!(!p.update_latch(77_000), "falling edge clears silently");
        assert!(!p.warn_latched);
        assert!(p.update_latch(80_000), "can fire again after clearing");
    }

    #[test]
    fn forecast_latch_dwell_blocks_flapping() {
        let mut p = Predictor::new();
        assert!(p.update_latch(85_000));
        // A cold forecast one tick later (the cooling the throttle caused)
        // must not bounce the state machine straight back to Game.
        assert!(!p.update_latch(60_000));
        assert!(p.warn_latched, "dwell keeps WARN engaged");
        assert!(p.hold_until.is_some());
    }

    #[test]
    fn forecast_ceiling_is_physically_plausible() {
        assert!(FORECAST_CEILING > TEMP_PREDICT_WARN);
        assert!(FORECAST_CEILING <= 100_000, "a 159C forecast is nonsense");
    }

    #[test]
    fn thresholds_map_each_preset() {
        let battery = Thresholds::for_preset("BATTERY");
        assert_eq!(
            (battery.warn_on, battery.warn_off, battery.crit_on, battery.crit_off),
            (75_000, 70_000, 82_000, 78_000)
        );
        assert!(battery.predictive);
        assert!(!battery.fps_floor);

        let balanced = Thresholds::for_preset("BALANCED");
        assert_eq!(
            (balanced.warn_on, balanced.warn_off, balanced.crit_on, balanced.crit_off),
            (78_000, 73_000, 86_000, 80_000)
        );
        assert!(balanced.predictive);
        assert!(balanced.fps_floor);

        let perf = Thresholds::for_preset("PERFORMANCE");
        assert_eq!(
            (perf.warn_on, perf.warn_off, perf.crit_on, perf.crit_off),
            (82_000, 77_000, 90_000, 84_000)
        );
        assert!(!perf.predictive);
        assert!(perf.fps_floor);

        let esports = Thresholds::for_preset("ESPORTS");
        assert_eq!(
            (esports.warn_on, esports.warn_off, esports.crit_on, esports.crit_off),
            (99_000, 94_000, 90_000, 84_000)
        );
        assert!(!esports.predictive);
        assert!(!esports.fps_floor);
    }

    #[test]
    fn thresholds_eco_matches_battery() {
        let eco = Thresholds::for_preset("eco");
        let battery = Thresholds::for_preset("battery");
        assert_eq!(
            (eco.warn_on, eco.warn_off, eco.crit_on, eco.crit_off, eco.predictive, eco.fps_floor),
            (
                battery.warn_on,
                battery.warn_off,
                battery.crit_on,
                battery.crit_off,
                battery.predictive,
                battery.fps_floor
            )
        );
    }

    #[test]
    fn thresholds_unknown_falls_back_to_balanced() {
        let unknown = Thresholds::for_preset("SOMETHING_ELSE");
        let balanced = Thresholds::for_preset("BALANCED");
        assert_eq!(
            (unknown.warn_on, unknown.warn_off, unknown.crit_on, unknown.crit_off,
             unknown.predictive, unknown.fps_floor),
            (balanced.warn_on, balanced.warn_off, balanced.crit_on, balanced.crit_off,
             balanced.predictive, balanced.fps_floor)
        );
    }

    #[test]
    fn hottest_core_with_zeros() {
        let t = Temps {
            big: 0,
            little: 0,
            g3d: 0,
            isp: 0,
            ac: 0,
            battery: 0,
        };
        assert_eq!(t.hottest_core(), 0);
        let t = Temps {
            big: 61_000,
            little: 58_000,
            g3d: 64_000,
            isp: 52_000,
            ac: 40_000,
            battery: 37_000,
        };
        assert_eq!(t.hottest_core(), 64_000);
    }

    #[test]
    fn cores_ok_false_when_one_core_missing() {
        let t = Temps {
            big: 60_000,
            little: 58_000,
            g3d: 0,
            isp: 52_000,
            ac: 40_000,
            battery: 37_000,
        };
        assert!(!t.cores_ok());
        let t = Temps {
            big: 60_000,
            little: 58_000,
            g3d: 64_000,
            ..Temps::default()
        };
        assert!(t.cores_ok());
    }
}
