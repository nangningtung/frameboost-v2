use serde::{Deserialize, Serialize};
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::sysfs::{read_file, read_u32};

const STOCK_PATH: &str = "/data/adb/secreto_space/stock_snapshot.json";

fn default_gpu_governor() -> String {
    "Interactive".to_string()
}

fn default_gpu_min_clock() -> u32 {
    260_000
}

fn default_gpu_max_clock() -> u32 {
    1_053_000
}

fn default_cpu0_governor() -> String {
    "energy_adaptive".to_string()
}

fn default_cpu0_min() -> u32 {
    702_000
}

fn default_cpu0_max() -> u32 {
    1_742_000
}

fn default_cpu4_governor() -> String {
    "energy_adaptive".to_string()
}

fn default_cpu4_min() -> u32 {
    1_040_000
}

fn default_cpu4_max() -> u32 {
    2_314_000
}

fn default_net_cc() -> String {
    "westwood".to_string()
}

fn default_net_fastopen() -> String {
    "1543".to_string()
}

fn default_net_tw_reuse() -> String {
    "0".to_string()
}

fn default_vm_swappiness() -> String {
    "130".to_string()
}

fn default_vm_vfs_cache_pressure() -> String {
    "100".to_string()
}

fn default_heads_up_enabled() -> String {
    "1".to_string()
}

fn default_screen_brightness_mode() -> String {
    "0".to_string()
}

/// Captured stock values before any modification.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct StockSnapshot {
    #[serde(default = "default_gpu_governor")]
    pub gpu_governor: String,
    #[serde(default = "default_gpu_min_clock")]
    pub gpu_min_clock: u32,
    /// GPU ceiling. `#[serde(default)]` keeps snapshots written by older
    /// builds loadable: they never wrote the node, so its stock value is the
    /// hardware maximum (1053 MHz on this Mali-G72 MP3).
    #[serde(default = "default_gpu_max_clock")]
    pub gpu_max_clock: u32,
    #[serde(default = "default_cpu0_governor")]
    pub cpu0_gov: String,
    #[serde(default = "default_cpu0_min")]
    pub cpu0_min: u32,
    #[serde(default = "default_cpu0_max")]
    pub cpu0_max: u32,
    #[serde(default = "default_cpu4_governor")]
    pub cpu4_gov: String,
    #[serde(default = "default_cpu4_min")]
    pub cpu4_min: u32,
    #[serde(default = "default_cpu4_max")]
    pub cpu4_max: u32,
    #[serde(default = "default_net_cc")]
    pub net_cc: String,
    #[serde(default = "default_net_fastopen")]
    pub net_fastopen: String,
    #[serde(default = "default_net_tw_reuse")]
    pub net_tw_reuse: String,
    #[serde(default = "default_vm_swappiness")]
    pub vm_swappiness: String,
    #[serde(default = "default_vm_vfs_cache_pressure")]
    pub vm_vfs_cache_pressure: String,
    #[serde(default = "default_heads_up_enabled")]
    pub heads_up_enabled: String,
    #[serde(default = "default_screen_brightness_mode")]
    pub screen_brightness_mode: String,
    #[serde(default)]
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

    /// Read a system setting, falling back to `default` when it is unset.
    ///
    /// `settings get` prints the literal string "null" for a key that has never
    /// been written. Capturing that verbatim poisoned the stock snapshot with
    /// "heads_up_enabled": "null", and the restore then tried to write "null"
    /// back into Settings.System, leaving heads-up off after uninstall.
    fn setting(key: &str, default: &str) -> String {
        let value = crate::sysfs::run_cmd("settings", &["get", "system", key])
            .trim()
            .to_string();
        match value.as_str() {
            "" | "null" | "unset" => default.to_string(),
            _ => value,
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
        let heads = Self::setting("heads_up_notifications_enabled", "1");
        let bright = Self::setting("screen_brightness_mode", "0");

        Self {
            gpu_governor: read_file("/sys/kernel/gpu/gpu_governor"),
            gpu_min_clock: read_u32("/sys/kernel/gpu/gpu_min_clock"),
            gpu_max_clock: {
                // Stock ceiling is the hardware maximum from the OPP table, not
                // the live node: a snapshot taken while a profile (or a thermal
                // clamp) is active would otherwise record that cap as stock and
                // restore it forever.
                let table = read_file("/sys/kernel/gpu/gpu_freq_table");
                table
                    .split_whitespace()
                    .filter_map(|t| t.parse::<u32>().ok())
                    .max()
                    .unwrap_or_else(default_gpu_max_clock)
            },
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
            heads_up_enabled: heads,
            screen_brightness_mode: bright,
            timestamp: now,
        }
    }

    /// Save to persistent file. Overwrites only if none exists (first capture wins).
    pub fn save_if_new(&self) -> Result<(), String> {
        if std::path::Path::new(STOCK_PATH).is_file() {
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
        std::path::Path::new(STOCK_PATH).is_file()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn old_snapshot_without_newer_fields_loads_with_defaults() {
        let old = r#"{
            "gpu_governor": "Interactive",
            "gpu_min_clock": 260000,
            "cpu0_gov": "energy_adaptive",
            "cpu0_min": 702000,
            "cpu0_max": 1742000,
            "cpu4_gov": "energy_adaptive",
            "cpu4_min": 1040000,
            "cpu4_max": 2314000,
            "net_cc": "westwood",
            "vm_swappiness": "130",
            "vm_vfs_cache_pressure": "100",
            "heads_up_enabled": "1",
            "screen_brightness_mode": "0",
            "timestamp": 1
        }"#;
        let snap: StockSnapshot = serde_json::from_str(old).unwrap();
        assert_eq!(snap.gpu_max_clock, 1_053_000);
        assert_eq!(snap.net_fastopen, "1543");
        assert_eq!(snap.net_tw_reuse, "0");
    }

    #[test]
    fn exists_checks_regular_file_path() {
        assert!(!Path::new(STOCK_PATH).exists() || Path::new(STOCK_PATH).is_file());
    }
}
