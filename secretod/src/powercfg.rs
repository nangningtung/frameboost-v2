//! Powercfg contract (Scene/uperf-style external UI integration).
//!
//! Uperf and fas-rs both ship a `powercfg.json` + entry script so ecosystem
//! UIs (Scene) can switch performance modes without knowing the engine. This
//! module implements the same contract: the entry script writes a request
//! file, the daemon tick consumes it and maps the mode to a global preset
//! override. Per-game custom configs still win over the global override.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::profile::GLOBAL_PRESET_PATH;
use crate::sysfs::log_line;

const REQUEST_PATH: &str = "/data/adb/secreto_space/powercfg.request";
pub const STATE_PATH: &str = "/data/adb/modules/secreto_space/cur_powermode.txt";
const ENTRY_PATH: &str = "/data/powercfg.sh";
/// `/data/powercfg.sh` is a shared convention: uperf, fas-rs and Scene all
/// install their own copy. A previous build overwrote it on every daemon start,
/// deleting the other module's handler, so a foreign script is backed up here
/// and chained instead of replaced.
const ENTRY_BACKUP_PREFIX: &str = "/data/powercfg.secreto.bak";

/// Suffix order of a Secreto backup file name: legacy `.bak` is 0, timestamped
/// `.bak.<epoch>` is the parsed epoch. Anything else is not our backup.
fn backup_suffix(file_name: &str) -> Option<u64> {
    let rest = file_name.strip_prefix("powercfg.secreto.bak")?;
    if rest.is_empty() {
        return Some(0);
    }
    let digits = rest.strip_prefix('.')?;
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u64>().ok()
}

/// Newest Secreto backup path: highest timestamp suffix, or the legacy `.bak`
/// when no timestamped backup exists.
fn latest_backup() -> Option<String> {
    let dir = Path::new(ENTRY_BACKUP_PREFIX).parent()?;
    let entries = fs::read_dir(dir).ok()?;
    let mut best: Option<(u64, String)> = None;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Some(score) = backup_suffix(&name) else {
            continue;
        };
        if !entry.path().is_file() {
            continue;
        }
        let replace = match best.as_ref() {
            Some((best_score, _)) => score > *best_score,
            None => true,
        };
        if replace {
            best = Some((score, entry.path().to_string_lossy().into_owned()));
        }
    }
    best.map(|(_, path)| path)
}

/// Write a new backup with a timestamp suffix, never overwriting an existing
/// backup. Returns the path written.
fn write_unique_backup(content: &str) -> Option<String> {
    let mut stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    loop {
        let path = format!("{}.{}", ENTRY_BACKUP_PREFIX, stamp);
        if Path::new(&path).exists() {
            stamp = stamp.saturating_add(1);
            continue;
        }
        if fs::write(&path, content).is_err() {
            return None;
        }
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o755));
        return Some(path);
    }
}

/// Cached screen state for the standby hint; one `dumpsys display` spawn per
/// 5 s instead of per tick.
static SCREEN_CACHE: Mutex<Option<(bool, Instant)>> = Mutex::new(None);

pub fn setup() {
    // Entry script: any ecosystem UI calls `sh /data/powercfg.sh <mode>`.
    // The request file is staged in a temp file and moved into place, so the
    // daemon can never read a half-written mode.
    let body = "# Secreto Space powercfg entry (Scene/uperf contract).\n\
                MODE=\"$1\"\n\
                [ -z \"$MODE\" ] && MODE=status\n\
                mkdir -p /data/adb/secreto_space 2>/dev/null\n\
                TMP=/data/adb/secreto_space/powercfg.request.tmp\n\
                printf '%s\\n' \"$MODE\" > \"$TMP\" && mv -f \"$TMP\" /data/adb/secreto_space/powercfg.request\n";

    let existing = fs::read_to_string(ENTRY_PATH).unwrap_or_default();
    let ours = existing.contains("Secreto Space powercfg entry");
    let mut script = String::from("#!/system/bin/sh\n");
    script.push_str(body);
    let chain_backup: Option<String> = if !existing.trim().is_empty() && !ours {
        // Preserve the previous owner of the path in a fresh timestamped
        // backup (never overwriting older ones), then chain that latest
        // backup with quoting so its modes keep working alongside ours.
        match write_unique_backup(&existing) {
            Some(path) => Some(path),
            None => {
                log_line("powercfg: could not back up existing /data/powercfg.sh; leaving it untouched");
                return;
            }
        }
    } else {
        latest_backup()
    };
    if let Some(bak) = chain_backup {
        script.push_str(&format!(
            "\n# Chained script that owned this path before Secreto Space.\n[ -x '{0}' ] && '{0}' \"$@\"\n",
            bak
        ));
        if !existing.trim().is_empty() && !ours {
            log_line("powercfg: existing /data/powercfg.sh preserved and chained");
        }
    }

    if fs::write(ENTRY_PATH, script).is_ok() {
        let _ = fs::set_permissions(ENTRY_PATH, fs::Permissions::from_mode(0o755));
        log_line("powercfg: entry script installed at /data/powercfg.sh");
    }
    // Sync the external mode file with the persisted global override instead
    // of always claiming "auto" after a daemon restart.
    let mode = fs::read_to_string(GLOBAL_PRESET_PATH)
        .map(|s| s.trim().to_lowercase())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "auto".to_string());
    update_state(&mode);
}

/// Map a powercfg mode to a global preset name. `None` = unknown mode;
/// `Some(None)` = auto (clear the override); `Some(Some(name))` = preset.
fn mode_to_preset(mode: &str) -> Option<Option<&'static str>> {
    match mode.trim().to_ascii_lowercase().as_str() {
        "auto" | "default" => Some(None),
        "balance" | "balanced" => Some(Some("BALANCED")),
        "powersave" | "eco" => Some(Some("ECO")),
        "performance" => Some(Some("PERFORMANCE")),
        "fast" | "esports" => Some(Some("ESPORTS")),
        _ => None,
    }
}

/// External setter used by the IPC handler (`set_global_preset <mode>`).
pub fn set_global(mode: &str) -> String {
    match mode_to_preset(mode) {
        Some(None) => {
            let _ = fs::remove_file(GLOBAL_PRESET_PATH);
            update_state("auto");
            log_line("powercfg: global preset -> auto (per-game defaults)");
            format!(
                "{{\"status\":\"ok\",\"mode\":\"auto\"}}"
            )
        }
        Some(Some(name)) => {
            let _ = fs::write(GLOBAL_PRESET_PATH, name);
            update_state(&name.to_lowercase());
            log_line(&format!("powercfg: global preset -> {}", name));
            format!("{{\"status\":\"ok\",\"mode\":\"{}\",\"preset\":\"{}\"}}", mode.trim(), name)
        }
        None => format!(
            "{{\"status\":\"error\",\"message\":\"unknown mode: {}\"}}",
            mode.trim()
        ),
    }
}

/// Called once per daemon tick: consumes a pending request from the entry
/// script. Returns the resulting preset name (or "auto") when a request was
/// consumed.
pub fn consume() -> Option<String> {
    // The writer moves a temp file into place, so a successful read is always
    // a complete mode. If the read fails but the file exists, leave it for the
    // next tick instead of deleting a request we never saw.
    let req = match fs::read_to_string(REQUEST_PATH) {
        Ok(s) => s,
        Err(_) => return None,
    };
    let _ = fs::remove_file(REQUEST_PATH);
    let mode = req.trim().to_string();
    if mode == "status" || mode.is_empty() {
        return None;
    }
    match mode_to_preset(&mode) {
        Some(None) => {
            let _ = fs::remove_file(GLOBAL_PRESET_PATH);
            update_state("auto");
            log_line("powercfg: global preset -> auto (per-game defaults)");
            Some("auto".to_string())
        }
        Some(Some(name)) => {
            let _ = fs::write(GLOBAL_PRESET_PATH, name);
            update_state(&mode.to_lowercase());
            log_line(&format!("powercfg: global preset -> {}", name));
            Some(name.to_string())
        }
        None => {
            log_line(&format!("powercfg: unknown mode requested: {}", mode));
            None
        }
    }
}

pub fn update_state(mode: &str) {
    let _ = fs::write(STATE_PATH, format!("{}\n", mode));
}

/// Screen state, cached 5 s. Used by the daemon standby hint.
pub fn screen_on() -> bool {
    if let Ok(guard) = SCREEN_CACHE.lock() {
        if let Some((on, at)) = guard.as_ref() {
            if at.elapsed() < Duration::from_secs(5) {
                return *on;
            }
        }
    }
    let out = crate::sysfs::run_cmd("dumpsys", &["display"]);
    let on = out.contains("mScreenState=ON");
    if let Ok(mut guard) = SCREEN_CACHE.lock() {
        *guard = Some((on, Instant::now()));
    }
    on
}
