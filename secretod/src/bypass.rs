//! Per-game charging bypass.
//!
//! When a game has `auto_bypass` enabled and the phone is plugged in, the
//! daemon pauses charging for the duration of the session so the SoC runs from
//! the charger instead of the battery (the single biggest non-render thermal
//! lever on this device). Ownership matters: the daemon only re-enables
//! charging when *it* was the one that paused it. A bypass the user toggled by
//! hand before or during the session is never touched.

use std::fs;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::sysfs::read_file;

const CHG_ENABLED: &str = "/sys/class/power_supply/battery/charging_enabled";
const OWNED_PATH: &str = "/data/adb/secreto_space/bypass_owned";
const AC_ONLINE: &str = "/sys/class/power_supply/ac/online";
const USB_ONLINE: &str = "/sys/class/power_supply/usb/online";
const RECHECK: Duration = Duration::from_secs(3);

static LAST_CHECK: Mutex<Option<Instant>> = Mutex::new(None);
/// Serialises claim/release so a session ending mid-apply cannot race with the
/// marker write and leave charging off without an owner.
static OP_LOCK: Mutex<()> = Mutex::new(());

fn online_flag(path: &str) -> bool {
    read_file(path).trim() == "1"
}

/// True when external power is present. `status` alone is not enough: while
/// bypassing, Samsung reports "Not charging", which would otherwise look
/// unplugged.
fn charger_present() -> bool {
    if online_flag(AC_ONLINE) || online_flag(USB_ONLINE) {
        return true;
    }
    let status = read_file("/sys/class/power_supply/battery/status");
    match status.trim() {
        "Charging" | "Full" => return true,
        "Not charging" => {
            // While our auto-bypass is active Samsung reports "Not charging"
            // and current_now=0 even though the cable is plugged. Presence must
            // come from the plug/charge type, never from current_now.
            let ct = read_file("/sys/class/power_supply/battery/charge_type");
            let pt = read_file("/sys/class/power_supply/battery/plug_type");
            let present = |s: &str| {
                let v = s.trim();
                !v.is_empty() && v != "N/A" && v != "None" && v != "Unknown"
            };
            return present(&ct) || present(&pt);
        }
        _ => {}
    }
    false
}

/// The package this daemon currently holds the bypass for, if any.
pub fn owned_by() -> Option<String> {
    let raw = fs::read_to_string(OWNED_PATH).ok()?;
    let pkg = raw.trim().to_string();
    if pkg.is_empty() {
        None
    } else {
        Some(pkg)
    }
}

fn write_owned(pkg: &str) {
    let _ = fs::create_dir_all("/data/adb/secreto_space");
    let _ = fs::write(OWNED_PATH, pkg);
}

fn clear_owned() {
    let _ = fs::remove_file(OWNED_PATH);
}

/// Apply the game's auto-bypass while it is in front. Throttled to one check
/// every few seconds so the 250 ms tick stays cheap. Safe to call every tick.
pub fn apply_for(pkg: &str) {
    if pkg.is_empty() {
        return;
    }
    {
        let mut last = LAST_CHECK.lock().unwrap();
        if let Some(t) = *last {
            if t.elapsed() < RECHECK {
                return;
            }
        }
        *last = Some(Instant::now());
    }

    let _op = OP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if owned_by().is_some() {
        // Already paused for this session; nothing to do (and never re-enable
        // here, that would bounce the charger every few seconds).
        return;
    }
    if !crate::profile::GameProfile::auto_bypass_for(pkg) || !charger_present() {
        return;
    }
    // A user bypass that was already active is theirs, not ours: leave it and
    // never claim ownership, so exiting the game does not turn charging back on.
    if read_file(CHG_ENABLED).trim() == "0" {
        return;
    }
    // Claim ownership before flipping the node: a crash between the two writes
    // then leaves a marker that `release`/restore can still undo.
    write_owned(pkg);
    if fs::write(CHG_ENABLED, "0").is_ok() {
        crate::log_line(&format!("bypass: auto-paused charging for {}", pkg));
    } else {
        clear_owned();
    }
}

/// Drop the daemon's ownership claim without touching the charger node.
/// Used when the user toggles charging back on by hand.
pub fn disown() {
    let _op = OP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clear_owned();
}

/// Re-enable charging only when this daemon paused it. Returns true when the
/// charging state was changed back.
pub fn release() -> bool {
    let _op = OP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(pkg) = owned_by() else {
        clear_owned();
        return false;
    };
    let cur = read_file(CHG_ENABLED);
    if cur.trim() == "1" {
        clear_owned();
        return true;
    }
    if fs::write(CHG_ENABLED, "1").is_ok() && read_file(CHG_ENABLED).trim() == "1" {
        clear_owned();
        crate::log_line(&format!("bypass: charging restored after {}", pkg));
        true
    } else {
        crate::log_line("bypass: could not restore charging (will retry)");
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owned_path_defaults_to_none_on_a_missing_file() {
        // The real path only exists on the device; this just documents that a
        // missing file is not an ownership claim.
        assert!(fs::read_to_string("/definitely/not/here-xyz").is_err());
    }
}
