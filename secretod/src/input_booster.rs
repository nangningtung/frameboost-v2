//! Touch boost — per-game touch optimization for Secreto Space.
//!
//! Applies touch sensitivity / sampling / palm-rejection profiles per game via
//! the Android Settings provider (`settings put system ...`). Follows the
//! daemon's apply_for/release pattern (see `bypass.rs`): throttled, idempotent,
//! restorable on game exit.
//!
//! Profile selection is genre-based (like `GameProfile::auto_bypass_for`). The
//! Settings keys below are realistic Android/Samsung settings; device-specific
//! tuning may be needed (noted per key).
//!
//! Author: nangningtung

use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Per-game touch optimization profile.
#[derive(Clone, Debug, PartialEq)]
pub struct TouchProfile {
    /// Human-readable profile name.
    pub name: &'static str,
    /// Touch report/sampling rate in Hz (higher = more responsive).
    pub sampling_rate_hz: u32,
    /// Touch sensitivity (1-10, higher = more sensitive).
    pub sensitivity: u32,
    /// Palm rejection (true = suppress accidental palm touches).
    pub palm_rejection: bool,
    /// Input report delay budget in ms (lower = less latency).
    pub report_delay_ms: u32,
}

impl Default for TouchProfile {
    fn default() -> Self {
        TouchProfile {
            name: "balanced",
            sampling_rate_hz: 120,
            sensitivity: 5,
            palm_rejection: true,
            report_delay_ms: 8,
        }
 }
}

impl TouchProfile {
    /// High-response preset (battle royale / FPS): high sampling, high sensitivity.
    pub fn responsive() -> Self {
        TouchProfile {
            name: "responsive",
            sampling_rate_hz: 240,
            sensitivity: 8,
            palm_rejection: true,
            report_delay_ms: 4,
        }
    }

    /// Precision preset (MOBA): balanced sampling, high sensitivity, palm rejection.
    pub fn precise() -> Self {
        TouchProfile {
            name: "precise",
            sampling_rate_hz: 180,
            sensitivity: 7,
            palm_rejection: true,
            report_delay_ms: 6,
        }
    }

    /// Smooth preset (racing / casual): default sampling, moderate sensitivity.
    pub fn smooth() -> Self {
        TouchProfile {
            name: "smooth",
            sampling_rate_hz: 120,
            sensitivity: 6,
            palm_rejection: false,
            report_delay_ms: 8,
        }
    }
}

/// Select a touch profile per game (genre-based, like GameProfile::auto_bypass_for).
pub fn profile_for(pkg: &str) -> TouchProfile {
    let p = pkg.to_lowercase();
    if p.contains("pubg")
        || p.contains("bgmi")
        || p.contains("battle")
        || p.contains("freefire")
        || p.contains("cod")
        || p.contains("call of duty")
        || p.contains("callofduty")
    {
        TouchProfile::responsive()
    } else if p.contains("moba")
        || p.contains("legend")
        || p.contains("wildrift")
        || p.contains("dota")
        || p.contains("arena")
    {
        TouchProfile::precise()
    } else if p.contains("racing")
        || p.contains("car")
        || p.contains("drift")
        || p.contains("asphalt")
        || p.contains("need")
        || p.contains("r3_")
    {
        TouchProfile::smooth()
    } else {
        TouchProfile::default()
    }
}

/// Android Settings keys used for touch boost (device-tunable; documented).
pub const KEY_SENSITIVITY: &str = "touch_sensitivity";
pub const KEY_SAMPLING: &str = "touch_sampling_rate";
pub const KEY_PALM: &str = "palm_rejection";
pub const KEY_REPORT_DELAY: &str = "input_report_delay_ms";

/// Generate the `settings put` commands to apply a touch profile (pure, testable).
pub fn settings_commands(profile: &TouchProfile) -> Vec<String> {
    vec![
        format!("settings put system {} {}", KEY_SENSITIVITY, profile.sensitivity),
        format!("settings put system {} {}", KEY_SAMPLING, profile.sampling_rate_hz),
        format!(
            "settings put system {} {}",
            KEY_PALM,
            if profile.palm_rejection { 1 } else { 0 }
        ),
        format!("settings put system {} {}", KEY_REPORT_DELAY, profile.report_delay_ms),
    ]
}

/// Throttle + last-applied tracking (like bypass.rs) so apply_for stays cheap on
/// the 250 ms tick.
static LAST_APPLY: Mutex<Option<(String, Instant)>> = Mutex::new(None);
const RECHECK: Duration = Duration::from_secs(3);

/// Apply the touch boost profile for a foreground game (throttled, idempotent).
pub fn apply_for(pkg: &str) {
    if pkg.is_empty() {
        return;
    }
    {
        let mut last = LAST_APPLY.lock().unwrap();
        if let Some((prev_pkg, t)) = &*last {
            if prev_pkg == pkg && t.elapsed() < RECHECK {
                return;
            }
        }
        *last = Some((pkg.to_string(), Instant::now()));
    }
    let profile = profile_for(pkg);
    for cmd in settings_commands(&profile) {
        let _ = Command::new("sh").arg("-c").arg(cmd).output();
    }
    crate::log_line(&format!(
        "touchboost: applied '{}' profile ({}) for {}",
        profile.name, pkg, pkg
    ));
}

/// Release touch boost (restore defaults) — called on game exit.
pub fn release() -> bool {
    let default = TouchProfile::default();
    for cmd in settings_commands(&default) {
        let _ = Command::new("sh").arg("-c").arg(cmd).output();
    }
    *LAST_APPLY.lock().unwrap() = None;
    crate::log_line("touchboost: released (restored defaults)");
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_profile_is_balanced() {
        let p = TouchProfile::default();
        assert_eq!(p.name, "balanced");
        assert_eq!(p.sampling_rate_hz, 120);
        assert_eq!(p.sensitivity, 5);
        assert!(p.palm_rejection);
    }

    #[test]
    fn responsive_preset_high_sampling() {
        let p = TouchProfile::responsive();
        assert!(p.sampling_rate_hz >= 240);
        assert!(p.sensitivity >= 7);
        assert!(p.palm_rejection);
    }

    #[test]
    fn precise_preset_balanced_sampling() {
        let p = TouchProfile::precise();
        assert_eq!(p.sampling_rate_hz, 180);
        assert!(p.sensitivity >= 7);
    }

    #[test]
    fn profile_for_battle_royale_is_responsive() {
        assert_eq!(profile_for("com.pubg.krmobile").name, "responsive");
        assert_eq!(profile_for("com.dts.freefireth").name, "responsive");
        assert_eq!(profile_for("com.activision.callofduty.shooter").name, "responsive");
    }

    #[test]
    fn profile_for_moba_is_precise() {
        assert_eq!(profile_for("com.mobile.legends").name, "precise");
        assert_eq!(profile_for("com.riotgames.league.wildrift").name, "precise");
    }

    #[test]
    fn profile_for_racing_is_smooth() {
        assert_eq!(profile_for("com.ea.games.r3_row").name, "smooth");
    }

    #[test]
    fn profile_for_unknown_is_default() {
        assert_eq!(profile_for("com.example.casualgame").name, "balanced");
    }

    #[test]
    fn settings_commands_generates_four_keys() {
        let cmds = settings_commands(&TouchProfile::default());
        assert_eq!(cmds.len(), 4);
        assert!(cmds[0].contains("touch_sensitivity"));
        assert!(cmds[1].contains("touch_sampling_rate"));
        assert!(cmds[2].contains("palm_rejection"));
        assert!(cmds[3].contains("input_report_delay_ms"));
    }

    #[test]
    fn settings_commands_palm_rejection_bool_to_int() {
        let p = TouchProfile {
            palm_rejection: false,
            ..Default::default()
        };
        let cmds = settings_commands(&p);
        assert!(cmds[2].ends_with(" 0"));
    }

    #[test]
    fn settings_commands_values_match_profile() {
        let p = TouchProfile::responsive();
        let cmds = settings_commands(&p);
        assert!(cmds[0].ends_with(&p.sensitivity.to_string()));
        assert!(cmds[1].ends_with(&p.sampling_rate_hz.to_string()));
    }
}