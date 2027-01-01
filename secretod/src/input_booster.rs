//! Touch boost — per-game touch optimization for Secreto Space.
//!
//! Applies touch sensitivity / sampling / palm-rejection profiles per game via
//! the Android Settings provider (`settings put system ...`). Follows the
//! daemon's apply_for/release pattern (see `bypass.rs`): idempotent and
//! restorable on game exit.
//!
//! The pre-boost values are captured once per session into
//! `/data/adb/secreto_space/touch_original.json` before the first write, so
//! release restores the user's real settings (including "unset" keys) instead
//! of overwriting them with hardcoded defaults. `recover()` repairs a crash
//! that left boosted values behind.
//!
//! Profile selection is genre-based (like `GameProfile::auto_bypass_for`). The
//! Settings keys below are realistic Android/Samsung settings; device-specific
//! tuning may be needed (noted per key).
//!
//! Author: nangningtung

use std::collections::BTreeMap;
use std::fs;
use std::process::Command;
use std::sync::Mutex;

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

/// All touch keys in a stable order.
pub const TOUCH_KEYS: [&str; 4] = [
    KEY_SENSITIVITY,
    KEY_SAMPLING,
    KEY_PALM,
    KEY_REPORT_DELAY,
];

const SNAPSHOT_PATH: &str = "/data/adb/secreto_space/touch_original.json";
const SETTINGS_BIN: &str = "/system/bin/settings";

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

/// Arguments for restoring one key: put the captured value, or delete the key
/// when it did not exist before Secreto Space touched it (pure, testable).
pub fn restore_args(key: &str, original: Option<&str>) -> Vec<String> {
    match original {
        Some(value) => vec![
            "put".to_string(),
            "system".to_string(),
            key.to_string(),
            value.to_string(),
        ],
        None => vec!["delete".to_string(), "system".to_string(), key.to_string()],
    }
}

/// Last profile written in this process. A profile is only written when it
/// differs from this, so the game tick never churns `settings put` every few
/// seconds. `release()` clears it.
static LAST_PROFILE: Mutex<Option<TouchProfile>> = Mutex::new(None);

/// Original touch values captured before the first boost of a session.
static ORIGINAL: Mutex<Option<BTreeMap<String, Option<String>>>> = Mutex::new(None);

fn read_setting(key: &str) -> Option<String> {
    let out = Command::new(SETTINGS_BIN)
        .args(["get", "system", key])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed == "null" {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn load_snapshot_file() -> Option<BTreeMap<String, Option<String>>> {
    let text = fs::read_to_string(SNAPSHOT_PATH).ok()?;
    serde_json::from_str::<BTreeMap<String, Option<String>>>(&text).ok()
}

/// Ensure the pre-boost snapshot exists before the first profile write.
fn capture_original_if_needed() {
    let mut guard = ORIGINAL.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        if let Some(map) = load_snapshot_file() {
            *guard = Some(map);
        }
    }
    if guard.is_some() {
        return;
    }
    let mut map = BTreeMap::new();
    for key in TOUCH_KEYS {
        map.insert(key.to_string(), read_setting(key));
    }
    let _ = fs::create_dir_all("/data/adb/secreto_space");
    if let Ok(json) = serde_json::to_string(&map) {
        let _ = fs::write(SNAPSHOT_PATH, json);
    }
    *guard = Some(map);
}

/// Apply the touch boost profile for a foreground game. Writes only when the
/// profile actually changes; repeated ticks for the same game are free.
pub fn apply_for(pkg: &str) {
    if pkg.is_empty() {
        return;
    }
    let profile = profile_for(pkg);
    {
        let guard = LAST_PROFILE.lock().unwrap_or_else(|e| e.into_inner());
        if guard.as_ref() == Some(&profile) {
            return;
        }
    }
    capture_original_if_needed();
    for cmd in settings_commands(&profile) {
        let _ = Command::new("sh").arg("-c").arg(cmd).output();
    }
    {
        let mut last = LAST_PROFILE.lock().unwrap_or_else(|e| e.into_inner());
        *last = Some(profile.clone());
    }
    crate::log_line(&format!(
        "touchboost: applied '{}' profile for {}",
        profile.name, pkg
    ));
}

/// Restore the captured original touch settings. No-op when neither a live
/// profile nor a saved snapshot exists. Returns true when values were written.
fn restore_saved(announce: &str) -> bool {
    let last = {
        let mut guard = LAST_PROFILE.lock().unwrap_or_else(|e| e.into_inner());
        guard.take()
    };
    let mut orig = ORIGINAL.lock().unwrap_or_else(|e| e.into_inner());
    let map = orig.take().or_else(load_snapshot_file);
    let Some(map) = map else {
        if last.is_some() {
            crate::log_line("touchboost: no original snapshot, skipped restore");
        }
        return false;
    };
    for (key, value) in &map {
        let args = restore_args(key, value.as_deref());
        let _ = Command::new(SETTINGS_BIN).args(&args).output();
    }
    let _ = fs::remove_file(SNAPSHOT_PATH);
    crate::log_line(announce);
    true
}

/// Release touch boost and restore the captured original settings — called on
/// game exit / idle / emergency / daemon stop. Safe to call repeatedly.
pub fn release() -> bool {
    restore_saved("touchboost: released (restored original settings)")
}

/// Crash recovery: if a snapshot file survived a daemon kill, restore it.
pub fn recover() -> Option<String> {
    if !fs::metadata(SNAPSHOT_PATH).is_ok() {
        return None;
    }
    if restore_saved("touchboost: restored original settings after crash") {
        Some("touchboost: restored original settings after crash".to_string())
    } else {
        None
    }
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

    #[test]
    fn restore_args_put_when_original_existed() {
        let args = restore_args(KEY_SENSITIVITY, Some("4"));
        assert_eq!(args, vec!["put", "system", KEY_SENSITIVITY, "4"]);
    }

    #[test]
    fn restore_args_delete_when_key_was_unset() {
        let args = restore_args(KEY_SAMPLING, None);
        assert_eq!(args, vec!["delete", "system", KEY_SAMPLING]);
    }

    #[test]
    fn original_snapshot_roundtrips_json() {
        let mut map: BTreeMap<String, Option<String>> = BTreeMap::new();
        map.insert(KEY_SENSITIVITY.to_string(), Some("4".to_string()));
        map.insert(KEY_PALM.to_string(), None);
        let json = serde_json::to_string(&map).unwrap();
        let back: BTreeMap<String, Option<String>> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, map);
    }
}
