use serde::{Deserialize, Serialize};
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::sysfs::{read_file, read_u32};

const STOCK_PATH: &str = "/data/adb/secreto_space/stock_snapshot.json";

/// Captured stock values before any modification.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct StockSnapshot {
    pub gpu_governor: String,
    pub gpu_min_clock: u32,
    pub cpu0_gov: String,
    pub cpu0_min: u32,
    pub cpu0_max: u32,
    pub cpu4_gov: String,
    pub cpu4_min: u32,
    pub cpu4_max: u32,
    pub net_cc: String,
    pub net_fastopen: String,
    pub net_tw_reuse: String,
    pub vm_swappiness: String,
    pub vm_vfs_cache_pressure: String,
    pub heads_up_enabled: String,
    pub screen_brightness_mode: String,
    pub timestamp: u64,
}

impl StockSnapshot {
    /// Hardware floor/ceiling for a cluster, falling back to the live value if
    /// the driver does not expose cpuinfo_*_freq.
    ///
    /// Stock capture must not read scaling_*_freq directly: if it runs while the
    /// platform is thermally clamped, or while a profile is still applied, that
    /// transient value gets recorded as "stock" and later restored, stranding
    /// the device at the clamped clocks.
    fn hw_bound(cpu: &str, bound: &str) -> u32 {
        let base = format!("/sys/devices/system/cpu/{}/cpufreq/", cpu);
        let hw = read_u32(&format!("{}cpuinfo_{}_freq", base, bound));
        if hw > 0 {
            hw
        } else {
            read_u32(&format!("{}scaling_{}_freq", base, bound))
        }
    }

    /// Read current device values into a snapshot.
    pub fn capture() -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let swp = read_file("/proc/sys/vm/swappiness");
        let vfs = read_file("/proc/sys/vm/vfs_cache_pressure");
        let heads = crate::sysfs::run_cmd("settings", &["get", "global", "heads_up_notifications_enabled"]).trim().to_string();
        let bright = crate::sysfs::run_cmd("settings", &["get", "system", "screen_brightness_mode"]).trim().to_string();

        Self {
            gpu_governor: read_file("/sys/kernel/gpu/gpu_governor"),
            gpu_min_clock: read_u32("/sys/kernel/gpu/gpu_min_clock"),
            cpu0_gov: read_file("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor"),
            cpu0_min: Self::hw_bound("cpu0", "min"),
            cpu0_max: Self::hw_bound("cpu0", "max"),
            cpu4_gov: read_file("/sys/devices/system/cpu/cpu4/cpufreq/scaling_governor"),
            cpu4_min: Self::hw_bound("cpu4", "min"),
            cpu4_max: Self::hw_bound("cpu4", "max"),
            net_cc: read_file("/proc/sys/net/ipv4/tcp_congestion_control"),
            net_fastopen: read_file("/proc/sys/net/ipv4/tcp_fastopen"),
            net_tw_reuse: read_file("/proc/sys/net/ipv4/tcp_tw_reuse"),
            vm_swappiness: if swp.is_empty() { "130".to_string() } else { swp },
            vm_vfs_cache_pressure: if vfs.is_empty() { "100".to_string() } else { vfs },
            heads_up_enabled: if heads.is_empty() { "1".to_string() } else { heads },
            screen_brightness_mode: if bright.is_empty() { "0".to_string() } else { bright },
            timestamp: now,
        }
    }

    /// Save to persistent file. Overwrites only if none exists (first capture wins).
    pub fn save_if_new(&self) -> Result<(), String> {
        if fs::metadata(STOCK_PATH).is_ok() {
            // Already have a snapshot, so do not overwrite it.
            return Ok(());
        }
        // Ensure parent dir exists
        if let Some(parent) = std::path::Path::new(STOCK_PATH).parent() {
            let _ = fs::create_dir_all(parent);
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("serialize: {}", e))?;
        fs::write(STOCK_PATH, &json).map_err(|e| format!("write {}: {}", STOCK_PATH, e))
    }

    /// Force-save (overwrite existing). Used by restore_all to clear stale snapshot.
    pub fn clear() {
        let _ = fs::remove_file(STOCK_PATH);
    }

    /// Load saved snapshot.
    pub fn load() -> Option<Self> {
        let data = fs::read_to_string(STOCK_PATH).ok()?;
        serde_json::from_str(&data).ok()
    }

    /// True if a saved snapshot exists (meaning we have modified device state).
    pub fn exists() -> bool {
        fs::metadata(STOCK_PATH).is_ok()
    }
}
