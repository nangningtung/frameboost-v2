//! Module Harmony (Phase 1): read-only inventory, health, ownership, and
//! conflict detection for the root modules installed under /data/adb/modules.
//!
//! Nothing in this module writes to sysfs, settings, or another module's
//! config. Phase 1 only reports what is installed, what is running, which
//! domains overlap, and where Secreto Space should yield.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MODULES_DIR: &str = "/data/adb/modules";
const PROC_DIR: &str = "/proc";
const CONFIG_ROOT: &str = "/data/adb/.config";
const HARMONY_MODE_FILE: &str = "/data/adb/secreto_space/harmony.json";
const JOURNAL_PATH: &str = "/data/adb/secreto_space/harmony_journal.jsonl";
const JOURNAL_MAX_LINES: usize = 500;
const RSS_OVERHEAD_KB: u64 = 100 * 1024;
pub const CACHE_TTL: Duration = Duration::from_secs(30);
/// Harmony tick runs every 250 ms while a game is active. Rewriting the
/// journal four times per second for the same condition caused avoidable
/// flash churn; one marker per 30 s is enough for drift visibility.
const TICK_JOURNAL_COOLDOWN: Duration = Duration::from_secs(30);

#[derive(Serialize, Clone, Debug, Default)]
pub struct ModuleInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub version_code: String,
    pub author: String,
    pub role: String,
    pub known: bool,
    pub enabled: bool,
    pub remove_pending: bool,
    pub path: String,
    pub has_service: bool,
    pub processes: Vec<String>,
    pub pids: Vec<i32>,
    pub rss_kb: u64,
    pub config_dir: String,
    pub domains: Vec<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct ModuleHealth {
    pub id: String,
    pub state: String,
    pub process_alive: bool,
    pub pid: i32,
    pub rss_kb: u64,
    pub cpu_pct: f64,
    pub log_errors_24h: u32,
    pub log_last_write_age_s: u64,
    pub flags: Vec<String>,
    pub detail: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Ownership {
    pub domain: String,
    pub owner: String,
    pub secreto_policy: String,
    pub reason: String,
    pub knobs: Vec<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Conflict {
    pub id: String,
    pub severity: String,
    pub kind: String,
    pub modules: Vec<String>,
    pub domain: String,
    pub action: String,
    pub message: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct HealthSummary {
    pub healthy: u32,
    pub degraded: u32,
    pub stopped: u32,
    pub error: u32,
    pub unknown: u32,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct HarmonyReport {
    pub mode: String,
    pub scanned_at: u64,
    pub modules: Vec<ModuleInfo>,
    pub health: Vec<ModuleHealth>,
    pub ownership: Vec<Ownership>,
    pub conflicts: Vec<Conflict>,
    pub health_summary: HealthSummary,
    pub pending_actions: Vec<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct PlanDomain {
    pub domain: String,
    pub policy: String,
    pub owner: String,
    pub reason: String,
    pub knobs: Vec<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct PlanAction {
    pub domain: String,
    pub action: String,
    pub reason: String,
    pub knobs: Vec<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct HarmonyPlan {
    pub mode: String,
    pub generated_at: u64,
    pub domains: Vec<PlanDomain>,
    pub actions: Vec<PlanAction>,
    pub conflicts: Vec<Conflict>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct DriftEvent {
    pub ts: u64,
    pub domain: String,
    pub path: String,
    pub expected: String,
    pub actual: String,
    pub detail: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct HarmonyApplyResult {
    pub status: String,
    pub mode: String,
    pub applied: Vec<String>,
    pub skipped: Vec<String>,
    pub drift: Vec<DriftEvent>,
    pub message: String,
}

/// One journal line. `Deserialize` is only used to scan our own journal.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct JournalEntry {
    ts: u64,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    domain: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    value: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    expected: String,
    #[serde(default)]
    actual: String,
    #[serde(default)]
    detail: String,
}

#[derive(Clone, Copy)]
struct RegistryEntry {
    id: &'static str,
    role: &'static str,
    domains: &'static [&'static str],
    process_patterns: &'static [&'static str],
    expects_process: bool,
}

const REGISTRY: &[RegistryEntry] = &[
    RegistryEntry {
        id: "encore",
        role: "performance tuner",
        domains: &["cpu_freq", "cpu_gov", "gpu_freq", "gpu_gov", "thermal"],
        process_patterns: &["encore", "encored"],
        expects_process: false,
    },
    RegistryEntry {
        id: "AstralOpt",
        role: "scheduler tuner",
        domains: &["sched_rt"],
        process_patterns: &["AstralOpt"],
        expects_process: true,
    },
    RegistryEntry {
        id: "touchheal_a50",
        role: "touch heal watchdog",
        domains: &["touch"],
        process_patterns: &["touchheal_a50"],
        expects_process: true,
    },
    RegistryEntry {
        id: "rawtouchinput",
        role: "touch input filter",
        domains: &["touch"],
        process_patterns: &["rawtouchinput"],
        expects_process: false,
    },
    RegistryEntry {
        id: "integrity-box",
        role: "Play Integrity / key attestation",
        domains: &["attestation"],
        process_patterns: &["integrity-box", "integrity_box"],
        expects_process: true,
    },
    RegistryEntry {
        id: "teesim",
        role: "TEE key attestation simulator",
        domains: &["attestation"],
        process_patterns: &["teesim"],
        expects_process: true,
    },
    RegistryEntry {
        id: "rezygisk",
        role: "Zygisk implementation",
        domains: &["zygisk_hook"],
        process_patterns: &["zygisk-ptrace64", "meow-wheel", "zygiskd64", "zygiskd32"],
        expects_process: true,
    },
    RegistryEntry {
        id: "zygisk_vector",
        role: "Xposed-compatible hook framework",
        domains: &["zygisk_hook"],
        process_patterns: &["vectord", "zygisk_vector"],
        expects_process: true,
    },
    RegistryEntry {
        id: "hma_oss_zygisk",
        role: "HMA Zygisk module",
        domains: &["zygisk_hook"],
        process_patterns: &["hma_oss_zygisk", "hmaoss"],
        expects_process: false,
    },
    RegistryEntry {
        id: "hybrid_mount",
        role: "overlay/mount backend",
        domains: &["mount"],
        process_patterns: &["hybrid-mount", "hybrid_mount"],
        expects_process: false,
    },
    RegistryEntry {
        id: "busybox-ndk",
        role: "shell utilities",
        domains: &[],
        process_patterns: &["busybox-ndk"],
        expects_process: false,
    },
    RegistryEntry {
        id: "flagsecurepatcher",
        role: "framework screenshot patch",
        domains: &["framework_patch"],
        process_patterns: &["flagsecurepatcher"],
        expects_process: false,
    },
    RegistryEntry {
        id: "secreto_space",
        role: "game space / tuning",
        domains: &[
            "cpu_freq",
            "gpu_freq",
            "thermal",
            "net",
            "vm",
            "render_scale",
            "dnd_brightness",
            "app_sleep",
        ],
        process_patterns: &["secretod"],
        expects_process: true,
    },
];

/// Domains Secreto Space itself may write in later phases.
const SECRETO_DOMAINS: &[&str] = &[
    "cpu_freq",
    "gpu_freq",
    "thermal",
    "net",
    "vm",
    "render_scale",
    "dnd_brightness",
    "app_sleep",
];

const DOMAIN_ORDER: &[&str] = &[
    "cpu_freq",
    "cpu_gov",
    "gpu_freq",
    "gpu_gov",
    "thermal",
    "sched_rt",
    "net",
    "vm",
    "touch",
    "attestation",
    "zygisk_hook",
    "mount",
    "render_scale",
    "dnd_brightness",
    "app_sleep",
    "framework_patch",
];

fn domain_knobs(domain: &str) -> Vec<String> {
    let knobs: &[&str] = match domain {
        "cpu_freq" => &[
            "cpu0/scaling_min_freq",
            "cpu4/scaling_min_freq",
            "cpu4/scaling_max_freq",
        ],
        "cpu_gov" => &["cpu0/scaling_governor", "cpu4/scaling_governor"],
        "gpu_freq" => &["gpu_min_clock", "gpu_max_clock"],
        "gpu_gov" => &["gpu_governor"],
        "thermal" => &["thermal_guard", "thermal_hysteresis"],
        "sched_rt" => &["cpuset", "affinity", "sched_rt", "uclamp", "walt", "fpsgo"],
        "net" => &["tcp_congestion_control", "qdisc"],
        "vm" => &["swappiness", "vfs_cache_pressure"],
        "touch" => &["idc", "touch_filtering", "touch_ic_heal"],
        "attestation" => &["key_attestation", "play_integrity"],
        "zygisk_hook" => &["zygisk", "xposed_hook"],
        "mount" => &["overlay_mount"],
        "render_scale" => &["wm_size"],
        "dnd_brightness" => &["heads_up_notifications", "brightness_mode"],
        "app_sleep" => &["appops_run_in_background", "force_stop"],
        "framework_patch" => &["services.jar"],
        _ => &[],
    };
    knobs.iter().map(|s| s.to_string()).collect()
}

fn registry_for(id: &str) -> Option<&'static RegistryEntry> {
    REGISTRY.iter().find(|e| e.id == id)
}

fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn parse_module_prop(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for raw in text.lines() {
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    map
}

fn read_trim(path: &Path) -> String {
    fs::read_to_string(path)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

#[derive(Debug, Default, Clone)]
struct ProcEntry {
    pid: i32,
    comm: String,
    cmdline: String,
    rss_kb: u64,
    ticks: u64,
}

fn read_proc_entry(proc_root: &Path, pid: i32) -> Option<ProcEntry> {
    let dir = proc_root.join(pid.to_string());
    let comm = read_trim(&dir.join("comm"));
    let raw_cmd = fs::read(dir.join("cmdline")).unwrap_or_default();
    let cmdline = String::from_utf8_lossy(&raw_cmd)
        .replace('\0', " ")
        .trim()
        .to_string();
    if comm.is_empty() && cmdline.is_empty() {
        return None;
    }
    // Android service processes often rename the kernel comm to a binder
    // thread (e.g. "binder:7506_2") while cmdline still names the real binary.
    // Prefer the cmdline program token for readable module process lists.
    let label = if cmdline.is_empty() {
        comm.clone()
    } else {
        cmdline
            .split_whitespace()
            .next()
            .unwrap_or(&comm)
            .rsplit('/')
            .next()
            .unwrap_or(&comm)
            .trim_start_matches('@')
            .to_string()
    };
    let label = if label.is_empty() { comm.clone() } else { label };
    let status = fs::read_to_string(dir.join("status")).unwrap_or_default();
    let mut rss_kb = 0u64;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            rss_kb = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            break;
        }
    }
    let stat = fs::read_to_string(dir.join("stat")).unwrap_or_default();
    // Field 2 is (comm) which may contain spaces; split after the last ')'.
    let ticks = if let Some(pos) = stat.rfind(')') {
        let rest: Vec<&str> = stat[pos + 1..].split_whitespace().collect();
        // rest[0] is field 3 (state); utime is field 14 -> index 11, stime 15 -> 12
        let utime = rest.get(11).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        let stime = rest.get(12).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        utime + stime
    } else {
        0
    };
    Some(ProcEntry {
        pid,
        comm: label,
        cmdline,
        rss_kb,
        ticks,
    })
}

fn scan_procs(proc_root: &Path) -> Vec<ProcEntry> {
    let mut out = Vec::new();
    let rd = match fs::read_dir(proc_root) {
        Ok(r) => r,
        Err(_) => return out,
    };
    for ent in rd.flatten() {
        let name = ent.file_name();
        let name = name.to_string_lossy();
        if !name.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if let Ok(pid) = name.parse::<i32>() {
            if let Some(e) = read_proc_entry(proc_root, pid) {
                out.push(e);
            }
        }
    }
    out
}

/// Match a process to at most one module. Path matches beat name patterns.
fn match_proc(proc: &ProcEntry, modules: &[(String, PathBuf, Option<&'static RegistryEntry>)]) -> Option<usize> {
    let cmd_l = proc.cmdline.to_ascii_lowercase();
    let comm_l = proc.comm.to_ascii_lowercase();
    let mut best: Option<(u8, usize)> = None;
    for (idx, (id, path, reg)) in modules.iter().enumerate() {
        let path_str = path.to_string_lossy().to_ascii_lowercase();
        let mut priority = 0u8;
        if !cmd_l.is_empty() && cmd_l.contains(&path_str) {
            priority = 2;
        } else if let Some(r) = reg {
            for pat in r.process_patterns {
                let p = pat.to_ascii_lowercase();
                if comm_l == p || cmd_l.contains(&p) {
                    priority = 1;
                    break;
                }
            }
        } else if comm_l == id.to_ascii_lowercase() || cmd_l.contains(&id.to_ascii_lowercase()) {
            priority = 1;
        }
        if priority > 0 {
            match best {
                Some((bp, _)) if bp >= priority => {}
                _ => best = Some((priority, idx)),
            }
        }
    }
    best.map(|(_, i)| i)
}

fn is_error_line(line: &str) -> bool {
    let l = line.trim();
    if l.is_empty() {
        return false;
    }
    let low = l.to_ascii_lowercase();
    // Ignore benign zero-failure summaries and explicit "no error" lines.
    if low.contains("0 failed") || low.contains("0 error") || low.contains("no error") || low.contains("errors=0") {
        return false;
    }
    low.contains("error")
        || low.contains("fatal")
        || low.contains("panic")
        || low.contains("crash")
        || low.contains("denied")
        || low.contains("failed")
}

fn scan_logs(module_dir: &Path, config_dir: &Path, now: SystemTime) -> (u32, u64) {
    let mut errors = 0u32;
    let mut newest_age = 0u64;
    let mut found = false;
    let mut dirs: Vec<PathBuf> = vec![module_dir.to_path_buf()];
    if config_dir.exists() {
        dirs.push(config_dir.to_path_buf());
    }
    for dir in dirs {
        let rd = match fs::read_dir(&dir) {
            Ok(r) => r,
            Err(_) => continue,
        };
        for ent in rd.flatten() {
            let p = ent.path();
            if !p.is_file() {
                continue;
            }
            let name = ent.file_name().to_string_lossy().to_ascii_lowercase();
            if !name.ends_with(".log") {
                continue;
            }
            let meta = match fs::metadata(&p) {
                Ok(m) => m,
                Err(_) => continue,
            };
            if let Ok(modified) = meta.modified() {
                let age = now.duration_since(modified).map(|d| d.as_secs()).unwrap_or(0);
                if !found || age < newest_age {
                    newest_age = age;
                    found = true;
                }
            }
            // Read at most the tail of the file (64 KiB) to bound cost, without
            // loading a potentially huge log into memory first.
            let mut tail = Vec::new();
            if let Ok(mut f) = fs::File::open(&p) {
                let len = meta.len();
                let start = len.saturating_sub(64 * 1024);
                if start > 0 && f.seek(SeekFrom::Start(start)).is_err() {
                    continue;
                }
                let _ = f.take(64 * 1024).read_to_end(&mut tail);
            }
            let text = String::from_utf8_lossy(&tail);
            for line in text.lines() {
                if is_error_line(line) {
                    errors += 1;
                }
            }
        }
    }
    (errors, if found { newest_age } else { 0 })
}

fn cpu_percent(pid: i32, ticks: u64, prev: &mut HashMap<i32, (u64, Instant)>, now: Instant) -> f64 {
    let pct = if let Some((old_ticks, old_at)) = prev.get(&pid) {
        let elapsed = now.duration_since(*old_at).as_secs_f64();
        if elapsed > 0.05 {
            let delta = ticks.saturating_sub(*old_ticks) as f64;
            // Linux USER_HZ is 100 on Android.
            (delta / 100.0 / elapsed * 100.0).clamp(0.0, 100.0 * 16.0)
        } else {
            0.0
        }
    } else {
        0.0
    };
    prev.insert(pid, (ticks, now));
    pct
}

fn read_mode_file(path: &Path) -> String {
    let text = fs::read_to_string(path).unwrap_or_default();
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
        if let Some(m) = v.get("mode").and_then(|m| m.as_str()) {
            if matches!(m, "coexist" | "secreto_first" | "read_only") {
                return m.to_string();
            }
        }
    }
    "coexist".to_string()
}

/// Previous per-pid CPU tick counters shared between harmony scans.
static CPU_PREV: Mutex<Option<HashMap<i32, (u64, Instant)>>> = Mutex::new(None);

fn scan_roots(modules_dir: &Path, proc_root: &Path, config_root: &Path, mode: &str) -> HarmonyReport {
    let now_sys = SystemTime::now();
    let procs = scan_procs(proc_root);
    let now_inst = Instant::now();

    let mut module_dirs: Vec<(String, PathBuf, Option<&'static RegistryEntry>)> = Vec::new();
    if let Ok(rd) = fs::read_dir(modules_dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if !p.is_dir() {
                continue;
            }
            let id = ent.file_name().to_string_lossy().to_string();
            let reg = registry_for(&id);
            module_dirs.push((id, p, reg));
        }
    }
    module_dirs.sort_by(|a, b| a.0.cmp(&b.0));

    let mut infos: Vec<ModuleInfo> = Vec::new();
    let mut module_pids: Vec<Vec<(i32, String, u64, u64)>> = Vec::new(); // pid, comm, rss, ticks
    for (id, path, reg) in &module_dirs {
        let prop_path = path.join("module.prop");
        let prop = parse_module_prop(&fs::read_to_string(&prop_path).unwrap_or_default());
        let enabled = !path.join("disable").exists() && !path.join("remove").exists();
        let remove_pending = path.join("remove").exists();
        let has_service = path.join("service.sh").exists();
        let config_dir = config_root.join(id);
        let domains: Vec<String> = reg
            .map(|r| r.domains.iter().map(|d| d.to_string()).collect())
            .unwrap_or_default();
        let name = prop.get("name").cloned().unwrap_or_else(|| id.clone());
        let version = prop.get("version").cloned().unwrap_or_default();
        let version_code = prop.get("versionCode").cloned().unwrap_or_default();
        let author = prop.get("author").cloned().unwrap_or_default();
        let path_str = path.to_string_lossy().to_string();
        infos.push(ModuleInfo {
            id: id.clone(),
            name,
            version,
            version_code,
            author,
            role: reg.map(|r| r.role.to_string()).unwrap_or_else(|| "unknown".to_string()),
            known: reg.is_some(),
            enabled,
            remove_pending,
            path: path_str,
            has_service,
            processes: Vec::new(),
            pids: Vec::new(),
            rss_kb: 0,
            config_dir: if config_dir.exists() {
                config_dir.to_string_lossy().to_string()
            } else {
                String::new()
            },
            domains,
        });
        module_pids.push(Vec::new());
    }

    // Assign processes to modules.
    for proc in &procs {
        if let Some(idx) = match_proc(proc, &module_dirs) {
            let (_, _, reg) = &module_dirs[idx];
            // Unknown modules only count if the process really references their path.
            if reg.is_none() {
                let path_str = module_dirs[idx].1.to_string_lossy().to_ascii_lowercase();
                if !proc.cmdline.to_ascii_lowercase().contains(&path_str) {
                    continue;
                }
            }
            module_pids[idx].push((proc.pid, proc.comm.clone(), proc.rss_kb, proc.ticks));
        }
    }

    // Persist previous CPU tick counters across scans so cpu_pct is meaningful;
    // a per-scan map would always take the "first sighting" branch and report 0.
    let mut cpu_prev: HashMap<i32, (u64, Instant)> = {
        let mut guard = CPU_PREV.lock().unwrap();
        guard.take().unwrap_or_default()
    };
    let mut seen_pids: HashSet<i32> = HashSet::new();
    let mut healths: Vec<ModuleHealth> = Vec::new();
    for (idx, info) in infos.iter_mut().enumerate() {
        let reg = module_dirs[idx].2;
        let procs_for_mod = &module_pids[idx];
        let mut pids = Vec::new();
        let mut names = Vec::new();
        let mut rss_total = 0u64;
        let mut cpu_total = 0.0f64;
        let mut seen_names = HashSet::new();
        for (pid, comm, rss, ticks) in procs_for_mod {
            pids.push(*pid);
            rss_total += *rss;
            seen_pids.insert(*pid);
            cpu_total += cpu_percent(*pid, *ticks, &mut cpu_prev, now_inst);
            if seen_names.insert(comm.clone()) {
                names.push(comm.clone());
            }
        }
        pids.sort_unstable();
        info.pids = pids.clone();
        info.processes = names;
        info.rss_kb = rss_total;

        let (log_errors, log_age) = scan_logs(&module_dirs[idx].1, &config_root.join(&info.id), now_sys);
        let expects_process = reg.map(|r| r.expects_process).unwrap_or(false);
        let alive = !pids.is_empty();
        let flags: Vec<String> = {
            let mut f = Vec::new();
            if !info.enabled {
                f.push("disabled".to_string());
            }
            if info.remove_pending {
                f.push("remove_pending".to_string());
            }
            f
        };

        let (state, detail) = if !info.enabled || info.remove_pending {
            (
                "stopped".to_string(),
                if info.remove_pending {
                    "remove pending; waiting for reboot".to_string()
                } else {
                    "module disabled".to_string()
                },
            )
        } else if expects_process && !alive {
            ("stopped".to_string(), "expected process not running".to_string())
        } else if log_errors > 0 {
            (
                "degraded".to_string(),
                format!("{} error-like log line(s) in module/config log", log_errors),
            )
        } else if expects_process && alive {
            (
                "healthy".to_string(),
                format!("running pid {}", pids[0]),
            )
        } else if alive {
            ("healthy".to_string(), format!("running pid {}", pids[0]))
        } else {
            ("healthy".to_string(), "no persistent daemon expected".to_string())
        };

        healths.push(ModuleHealth {
            id: info.id.clone(),
            state,
            process_alive: alive,
            pid: pids.first().copied().unwrap_or(0),
            rss_kb: rss_total,
            cpu_pct: (cpu_total * 100.0).round() / 100.0,
            log_errors_24h: log_errors,
            log_last_write_age_s: log_age,
            flags,
            detail,
        });
    }

    // Ownership matrix.
    let mut ownership = Vec::new();
    let enabled_modules: Vec<&ModuleInfo> = infos.iter().filter(|m| m.enabled && !m.remove_pending).collect();
    for domain in DOMAIN_ORDER {
        let owners: Vec<&ModuleInfo> = enabled_modules
            .iter()
            .filter(|m| m.id != "secreto_space" && m.domains.iter().any(|d| d == domain))
            .copied()
            .collect();
        let secreto_owns = SECRETO_DOMAINS.contains(domain);
        if !secreto_owns && owners.is_empty() {
            continue;
        }
        let owner_names: Vec<String> = owners.iter().map(|m| m.id.clone()).collect();
        let (owner, policy, reason) = if secreto_owns {
            if !owners.is_empty() {
                (
                    owner_names.join("+"),
                    "yield".to_string(),
                    format!("overlap with {}; Secreto Space yields this domain", owner_names.join(", ")),
                )
            } else {
                (
                    "secreto_space".to_string(),
                    "own".to_string(),
                    "no other enabled module claims this domain".to_string(),
                )
            }
        } else {
            (
                owner_names.join("+"),
                "yield".to_string(),
                format!("owned by {}; Secreto Space does not write this domain", owner_names.join(", ")),
            )
        };
        ownership.push(Ownership {
            domain: domain.to_string(),
            owner,
            secreto_policy: policy,
            reason,
            knobs: domain_knobs(domain),
        });
    }

    // Conflicts.
    let mut conflicts = Vec::new();
    // 1. Secreto Space domain overlap.
    for own in &ownership {
        if own.secreto_policy == "yield" && SECRETO_DOMAINS.contains(&own.domain.as_str()) {
            let mods: Vec<String> = own
                .owner
                .split('+')
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .collect();
            let mut list = mods.clone();
            list.push("secreto_space".to_string());
            conflicts.push(Conflict {
                id: format!("overlap-{}-{}", own.domain, mods.join("-")),
                severity: "warning".to_string(),
                kind: "domain_overlap".to_string(),
                modules: list,
                domain: own.domain.clone(),
                action: "yield".to_string(),
                message: format!(
                    "{} is also claimed by {}; Secreto Space will not write overlapping knobs.",
                    own.domain,
                    mods.join(", ")
                ),
            });
        }
    }
    // 2. Duplicate roles across enabled modules.
    let dup_checks: &[(&str, &str, &str)] = &[
        ("attestation", "duplicate-attestation", "Multiple attestation modules are active (integrity-box/teesim); do not auto-uninstall, check manually if banking/Play Integrity fails."),
        ("zygisk_hook", "duplicate-zygisk", "Multiple Zygisk/hook layers are active (rezygisk/Vector/HMA); overhead is expected, review if not needed."),
        ("touch", "duplicate-touch", "Multiple touch modules are active (TouchHeal/RTI); if touch issues appear, diagnose with RTI removed first."),
    ];
    for (domain, cid, msg) in dup_checks {
        let owners: Vec<&ModuleInfo> = enabled_modules
            .iter()
            .filter(|m| m.id != "secreto_space" && m.domains.iter().any(|d| d == domain))
            .copied()
            .collect();
        if owners.len() > 1 {
            conflicts.push(Conflict {
                id: cid.to_string(),
                severity: "warning".to_string(),
                kind: "duplicate_role".to_string(),
                modules: owners.iter().map(|m| m.id.clone()).collect(),
                domain: domain.to_string(),
                action: "advisory".to_string(),
                message: msg.to_string(),
            });
        }
    }
    // 3. Health-derived conflicts.
    for h in &healths {
        if h.state == "stopped" || h.state == "error" {
            conflicts.push(Conflict {
                id: format!("down-{}", h.id),
                severity: "error".to_string(),
                kind: "module_down".to_string(),
                modules: vec![h.id.clone()],
                domain: String::new(),
                action: "advisory".to_string(),
                message: format!("Module {} is {}: {}", h.id, h.state, h.detail),
            });
        } else if h.state == "degraded" {
            conflicts.push(Conflict {
                id: format!("log-{}", h.id),
                severity: "warning".to_string(),
                kind: "log_error".to_string(),
                modules: vec![h.id.clone()],
                domain: String::new(),
                action: "advisory".to_string(),
                message: format!("Module {} has {} error-like log line(s).", h.id, h.log_errors_24h),
            });
        }
        if h.rss_kb >= RSS_OVERHEAD_KB {
            conflicts.push(Conflict {
                id: format!("rss-{}", h.id),
                severity: "info".to_string(),
                kind: "resource_overhead".to_string(),
                modules: vec![h.id.clone()],
                domain: String::new(),
                action: "advisory".to_string(),
                message: format!("Module {} uses ~{} MB RSS across its processes.", h.id, h.rss_kb / 1024),
            });
        }
    }

    // Summary.
    let mut summary = HealthSummary::default();
    for h in &healths {
        match h.state.as_str() {
            "healthy" => summary.healthy += 1,
            "degraded" => summary.degraded += 1,
            "stopped" => summary.stopped += 1,
            "error" => summary.error += 1,
            _ => summary.unknown += 1,
        }
    }

    // Drop tick counters for processes that exited, then publish this scan's
    // counters for the next one.
    cpu_prev.retain(|pid, _| seen_pids.contains(pid));
    *CPU_PREV.lock().unwrap() = Some(cpu_prev);

    HarmonyReport {
        mode: mode.to_string(),
        scanned_at: now_epoch(),
        modules: infos,
        health: healths,
        ownership,
        conflicts,
        health_summary: summary,
        pending_actions: Vec::new(),
    }
}

fn scan_live_with_mode(mode: &str) -> HarmonyReport {
    scan_roots(
        Path::new(MODULES_DIR),
        Path::new(PROC_DIR),
        Path::new(CONFIG_ROOT),
        mode,
    )
}

static CACHE: Mutex<Option<(HarmonyReport, Instant)>> = Mutex::new(None);

/// Cached report for snapshot/IPC. Rescans when older than `max_age`.
pub fn cached(max_age: Duration) -> HarmonyReport {
    if let Ok(guard) = CACHE.lock() {
        if let Some((rep, at)) = guard.as_ref() {
            if at.elapsed() < max_age {
                return rep.clone();
            }
        }
    }
    scan_fresh()
}

/// Force a fresh scan and update the cache.
pub fn scan_fresh() -> HarmonyReport {
    let mode = read_mode_file(Path::new(HARMONY_MODE_FILE));
    let rep = scan_live_with_mode(&mode);
    if let Ok(mut guard) = CACHE.lock() {
        *guard = Some((rep.clone(), Instant::now()));
    }
    rep
}

// ---------------------------------------------------------------------------
// Phase 2: policy modes, planning, journal and drift.
// ---------------------------------------------------------------------------

fn valid_mode(mode: &str) -> bool {
    matches!(mode, "coexist" | "secreto_first" | "read_only")
}

/// Current harmony mode, defaulting to `coexist`.
pub fn get_mode() -> String {
    read_mode_file(Path::new(HARMONY_MODE_FILE))
}

/// Persist a validated mode and drop the stale cached report.
pub fn set_mode(mode: &str) -> Result<(), String> {
    if !valid_mode(mode) {
        return Err(format!("invalid harmony mode: {}", mode));
    }
    let path = Path::new(HARMONY_MODE_FILE);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {}", parent.display(), e))?;
    }
    let body = format!("{{\"mode\":\"{}\"}}", mode);
    fs::write(path, body).map_err(|e| format!("write {}: {}", path.display(), e))?;
    if let Ok(mut guard) = CACHE.lock() {
        *guard = None;
    }
    Ok(())
}

/// Convert an ownership matrix into a deterministic plan.
fn plan_from(report: &HarmonyReport) -> HarmonyPlan {
    let read_only = report.mode == "read_only";
    let mut domains = Vec::new();
    let mut actions = Vec::new();
    for o in &report.ownership {
        domains.push(PlanDomain {
            domain: o.domain.clone(),
            policy: o.secreto_policy.clone(),
            owner: o.owner.clone(),
            reason: o.reason.clone(),
            knobs: o.knobs.clone(),
        });
        // A yield (any owner) or read-only mode means Secreto must not write.
        let skip = read_only || o.secreto_policy == "yield";
        actions.push(PlanAction {
            domain: o.domain.clone(),
            action: if skip { "skip" } else { "apply" }.to_string(),
            reason: o.reason.clone(),
            knobs: o.knobs.clone(),
        });
    }
    HarmonyPlan {
        mode: report.mode.clone(),
        generated_at: now_epoch(),
        domains,
        actions,
        conflicts: report.conflicts.clone(),
    }
}

/// Plan derived from the cached report snapshot.
pub fn plan() -> HarmonyPlan {
    plan_from(&cached(CACHE_TTL))
}

/// Pure policy decision for one domain. Kept separate so it can be unit tested
/// with a synthetic report and without touching the device.
fn policy_allows_in(mode: &str, report: &HarmonyReport, domain: &str) -> bool {
    if mode == "read_only" {
        return false;
    }
    // secreto_first: Secreto writes all of its own domains even when another
    // module also claims them; it never touches non-Secreto domains.
    if mode == "secreto_first" {
        return SECRETO_DOMAINS.contains(&domain);
    }
    // coexist: yield to whoever owns the domain.
    report.ownership.iter().any(|o| {
        o.domain == domain && (o.secreto_policy == "own" || o.secreto_policy == "shared")
    })
}

/// Whether Secreto may write `domain` under the current mode.
pub fn policy_allows(domain: &str) -> bool {
    let report = cached(CACHE_TTL);
    policy_allows_in(&report.mode, &report, domain)
}

/// Keep only the newest `JOURNAL_MAX_LINES` lines.
fn prune_lines(mut lines: Vec<String>) -> Vec<String> {
    if lines.len() <= JOURNAL_MAX_LINES {
        lines
    } else {
        lines.split_off(lines.len() - JOURNAL_MAX_LINES)
    }
}

fn append_journal(entry: &JournalEntry) {
    let mut lines: Vec<String> = fs::read_to_string(JOURNAL_PATH)
        .map(|s| s.lines().filter(|l| !l.is_empty()).map(str::to_string).collect())
        .unwrap_or_default();
    lines.push(serde_json::to_string(entry).unwrap_or_default());
    let kept = prune_lines(lines);
    let mut body = String::new();
    for line in kept {
        body.push_str(&line);
        body.push('\n');
    }
    // Best effort: a journal failure must never affect the caller.
    let _ = fs::write(JOURNAL_PATH, body);
}

fn read_journal_entries() -> Vec<JournalEntry> {
    fs::read_to_string(JOURNAL_PATH)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.is_empty())
        .filter_map(|l| serde_json::from_str::<JournalEntry>(l).ok())
        .collect()
}

fn last_write_entry(
    domain: &str,
    path: &str,
    value: &str,
) -> Option<JournalEntry> {
    read_journal_entries()
        .into_iter()
        .rev()
        .find(|e| e.kind == "write" && e.domain == domain && e.path == path)
        .filter(|e| e.value == value)
}

/// Record a (potential) knob write. Journal failures are silently ignored.
/// Repeated identical writes are collapsed: a keep-alive re-apply must not
/// grow the journal at every 250 ms game tick.
pub fn note_write(domain: &str, path: &str, value: &str) {
    if let Some(last) = last_write_entry(domain, path, value) {
        if now_epoch().saturating_sub(last.ts) < CACHE_TTL.as_secs() {
            return;
        }
    }
    append_journal(&JournalEntry {
        ts: now_epoch(),
        kind: "write".to_string(),
        domain: domain.to_string(),
        path: path.to_string(),
        value: value.to_string(),
        mode: get_mode(),
        ..Default::default()
    });
}

/// True when a previously written value no longer matches the live node.
/// An empty `actual` means the node is gone, which is not drift.
fn is_drift(expected: &str, actual: &str) -> bool {
    !actual.is_empty() && actual != expected
}

// A path is logged as drift at most once per 30 s. `Instant` is monotonic,
// so wall-clock jumps cannot re-enable repeated writes unexpectedly.
static DRIFT_LOGGED: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
/// Last tick-journal marker, throttled so repeated drift detection does not
/// rewrite the 500-line journal at the daemon's 250 ms tick cadence.
static LAST_TICK_MARKER: Mutex<Option<Instant>> = Mutex::new(None);
static LAST_TICK_RUN: Mutex<Option<Instant>> = Mutex::new(None);
/// The daemon ticks at 250 ms in-game; parsing the journal and reading every
/// journalled sysfs node four times a second is pure overhead. Once per 5 s
/// is plenty for advisory drift visibility.
const TICK_MIN_GAP: Duration = Duration::from_secs(5);

/// Compare journalled writes against live node values; never writes sysfs.
pub fn check_drift() -> Vec<DriftEvent> {
    let mut events = Vec::new();
    for entry in read_journal_entries().iter().filter(|e| e.kind == "write") {
        let actual = fs::read_to_string(&entry.path)
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        if !is_drift(&entry.value, &actual) {
            continue;
        }
        if let Ok(mut guard) = DRIFT_LOGGED.lock() {
            let seen = guard.get_or_insert_with(HashMap::new);
            let now = Instant::now();
            let due = match seen.get(&entry.path) {
                Some(at) if now.duration_since(*at) < TICK_JOURNAL_COOLDOWN => false,
                _ => true,
            };
            if due {
                seen.insert(entry.path.clone(), now);
                append_journal(&JournalEntry {
                    ts: now_epoch(),
                    kind: "drift".to_string(),
                    domain: entry.domain.clone(),
                    path: entry.path.clone(),
                    expected: entry.value.clone(),
                    actual: actual.clone(),
                    detail: format!("{} drifted from journalled value", entry.domain),
                    value: String::new(),
                    mode: String::new(),
                });
            }
        }
        events.push(DriftEvent {
            ts: now_epoch(),
            domain: entry.domain.clone(),
            path: entry.path.clone(),
            expected: entry.value.clone(),
            actual,
            detail: format!("{} drifted from journalled value", entry.domain),
        });
    }
    events
}

/// Periodic hook: report drift and refresh a stale cache. No sysfs writes.
pub fn tick() {
    if let Ok(mut last) = LAST_TICK_RUN.lock() {
        let now = Instant::now();
        if last
            .map(|at| now.duration_since(at) < TICK_MIN_GAP)
            .unwrap_or(false)
        {
            return;
        }
        *last = Some(now);
    }
    let has_drift = !check_drift().is_empty();
    let write_marker = if has_drift {
        match LAST_TICK_MARKER.lock() {
            Ok(mut guard) => {
                let now = Instant::now();
                let due = guard
                    .map(|at| now.duration_since(at) >= TICK_JOURNAL_COOLDOWN)
                    .unwrap_or(true);
                if due {
                    *guard = Some(now);
                    true
                } else {
                    false
                }
            }
            Err(_) => false,
        }
    } else {
        false
    };
    if write_marker {
        append_journal(&JournalEntry {
            ts: now_epoch(),
            kind: "tick".to_string(),
            detail: "drift detected".to_string(),
            ..Default::default()
        });
    }
    let stale = match CACHE.lock() {
        Ok(guard) => guard.as_ref().map(|(_, at)| at.elapsed() >= CACHE_TTL).unwrap_or(true),
        Err(_) => true,
    };
    if stale {
        scan_fresh();
    }
}

/// Deterministic, report-only apply summary. Actual knob writes are performed
/// by the daemon's existing apply path after `policy_allows` checks.
pub fn apply_summary() -> HarmonyApplyResult {
    let p = plan();
    let applied = p
        .actions
        .iter()
        .filter(|a| a.action == "apply")
        .map(|a| a.domain.clone())
        .collect();
    let skipped = p
        .actions
        .iter()
        .filter(|a| a.action == "skip")
        .map(|a| a.domain.clone())
        .collect();
    HarmonyApplyResult {
        status: "ok".to_string(),
        mode: p.mode.clone(),
        applied,
        skipped,
        drift: check_drift(),
        message: "Report-only: actual knob writes are performed by the daemon's existing apply path with policy checks (policy_allows).".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Phase 3: preset synchronization adapters and recommendations (read-only).
// ---------------------------------------------------------------------------

const POWERCFG_SCRIPT: &str = "/data/powercfg.sh";
const GLOBAL_PRESET: &str = "/data/adb/secreto_space/global_preset";

/// A read-only view of an external preset synchronization adapter.
#[derive(Serialize, Clone, Debug, Default)]
pub struct SyncAdapter {
    pub name: String,
    pub state: String,
    pub detail: String,
    pub last_sync: u64,
    pub writable: bool,
}

/// A read-only, advisory recommendation derived from the harmony report.
#[derive(Serialize, Clone, Debug, Default)]
pub struct Recommendation {
    pub id: String,
    pub severity: String,
    pub title: String,
    pub detail: String,
    pub action: String,
    pub modules: Vec<String>,
}

fn mtime_secs(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// True when a process matching `id`/`module_path` exists under `proc_root`.
/// Reuses the Phase 1 process scan and registry pattern matching.
fn has_matching_process(proc_root: &Path, id: &str, module_path: &Path) -> bool {
    let reg = registry_for(id);
    let modules = vec![(id.to_string(), module_path.to_path_buf(), reg)];
    for proc in scan_procs(proc_root) {
        if match_proc(&proc, &modules).is_some() {
            return true;
        }
    }
    false
}

/// Path-injectable version of [`sync_status`] so the adapter logic can be
/// unit tested without touching the device. Reads only; performs no writes.
fn sync_status_from(
    modules_dir: &Path,
    config_root: &Path,
    proc_root: &Path,
    powercfg_script: &Path,
    global_preset: &Path,
    modules: &[ModuleInfo],
) -> Vec<SyncAdapter> {
    let mut out: Vec<SyncAdapter> = Vec::new();
    let mut emitted: HashSet<String> = HashSet::new();

    // 1. Encore: read-only monitor of its module and config directory.
    {
        let module = modules_dir.join("encore");
        let config = config_root.join("encore");
        let adapter = if !module.exists() {
            SyncAdapter {
                name: "encore".to_string(),
                state: "not_installed".to_string(),
                detail: "Encore not installed".to_string(),
                last_sync: 0,
                writable: false,
            }
        } else {
            let state = if has_matching_process(proc_root, "encore", &module) {
                "active"
            } else {
                "ready"
            };
            let config_note = if config.exists() {
                "config dir present"
            } else {
                "config dir absent"
            };
            SyncAdapter {
                name: "encore".to_string(),
                state: state.to_string(),
                detail: format!(
                    "Encore module installed ({}); write adapter pending verification (Phase 3 is read-only).",
                    config_note
                ),
                last_sync: 0,
                writable: false,
            }
        };
        emitted.insert(adapter.name.clone());
        out.push(adapter);
    }

    // 2. powercfg: Scene/uperf global preset contract (informational only).
    {
        let supported = powercfg_script.exists();
        let adapter = SyncAdapter {
            name: "powercfg".to_string(),
            state: if supported { "ready" } else { "unsupported" }.to_string(),
            detail: if supported {
                "Scene/uperf contract: /data/powercfg.sh is the powercfg entry point; Secreto Space exposes global_preset as an informational preset (no writes in Phase 3).".to_string()
            } else {
                "Scene/uperf powercfg script not found; global preset unsupported.".to_string()
            },
            last_sync: if global_preset.exists() { mtime_secs(global_preset) } else { 0 },
            writable: false,
        };
        emitted.insert(adapter.name.clone());
        out.push(adapter);
    }

    // 3. AstralOpt: read-only monitor; owns sched_rt with no knob overlap.
    {
        let module = modules_dir.join("AstralOpt");
        let config = config_root.join("AstralOpt");
        let tune = config.join("tune.conf");
        let adapter = if !module.exists() {
            SyncAdapter {
                name: "AstralOpt".to_string(),
                state: "not_installed".to_string(),
                detail: "AstralOpt not installed".to_string(),
                last_sync: 0,
                writable: false,
            }
        } else {
            let state = if has_matching_process(proc_root, "AstralOpt", &module) {
                "active"
            } else {
                "ready"
            };
            SyncAdapter {
                name: "AstralOpt".to_string(),
                state: state.to_string(),
                detail: "AstralOpt owns sched_rt; Secreto Space has no overlapping knobs and only monitors (read-only).".to_string(),
                last_sync: if tune.exists() { mtime_secs(&tune) } else { 0 },
                writable: false,
            }
        };
        emitted.insert(adapter.name.clone());
        out.push(adapter);
    }

    // 4. Any other enabled module claiming a Secreto domain is an overlapping
    // tuner with no verified write adapter. Emitted names are deduplicated.
    let mut others: Vec<&ModuleInfo> = modules
        .iter()
        .filter(|m| {
            m.enabled
                && m.id != "secreto_space"
                && !emitted.contains(&m.id)
                && m.domains.iter().any(|d| SECRETO_DOMAINS.contains(&d.as_str()))
        })
        .collect();
    others.sort_by(|a, b| a.id.cmp(&b.id));
    let mut seen: HashSet<String> = HashSet::new();
    for m in others {
        if !seen.insert(m.id.clone()) {
            continue;
        }
        out.push(SyncAdapter {
            name: m.id.clone(),
            state: "unsupported".to_string(),
            detail: "overlapping tuner; no verified write adapter".to_string(),
            last_sync: 0,
            writable: false,
        });
    }

    out
}

/// Read-only preset synchronization adapter status from the live filesystem
/// and the cached harmony report. No sysfs or config writes.
pub fn sync_status() -> Vec<SyncAdapter> {
    let report = cached(CACHE_TTL);
    sync_status_from(
        Path::new(MODULES_DIR),
        Path::new(CONFIG_ROOT),
        Path::new(PROC_DIR),
        Path::new(POWERCFG_SCRIPT),
        Path::new(GLOBAL_PRESET),
        &report.modules,
    )
}

fn duplicate_role_title(c: &Conflict) -> String {
    match c.domain.as_str() {
        "attestation" => "Duplicate attestation modules".to_string(),
        "zygisk_hook" => "Duplicate Zygisk layers".to_string(),
        "touch" => "Duplicate touch modules".to_string(),
        _ => "Duplicate role modules".to_string(),
    }
}

/// Pure recommendation derivation from a report. Deterministic and deduped by id.
fn recommend_from(report: &HarmonyReport) -> Vec<Recommendation> {
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for c in &report.conflicts {
        let rec = match c.kind.as_str() {
            "duplicate_role" => Some(Recommendation {
                id: c.id.clone(),
                severity: c.severity.clone(),
                title: duplicate_role_title(c),
                detail: c.message.clone(),
                action: "advisory".to_string(),
                modules: c.modules.clone(),
            }),
            "resource_overhead" => Some(Recommendation {
                id: c.id.clone(),
                severity: c.severity.clone(),
                title: "High memory overhead".to_string(),
                detail: c.message.clone(),
                action: "advisory".to_string(),
                modules: c.modules.clone(),
            }),
            "module_down" => Some(Recommendation {
                id: c.id.clone(),
                severity: c.severity.clone(),
                title: "Module stopped".to_string(),
                detail: c.message.clone(),
                action: "advisory".to_string(),
                modules: c.modules.clone(),
            }),
            "log_error" => Some(Recommendation {
                id: c.id.clone(),
                severity: c.severity.clone(),
                title: "Module log errors".to_string(),
                detail: c.message.clone(),
                action: "advisory".to_string(),
                modules: c.modules.clone(),
            }),
            "domain_overlap" => Some(Recommendation {
                id: c.id.clone(),
                severity: c.severity.clone(),
                title: "Tuning domain overlap".to_string(),
                detail: format!(
                    "{} Secreto Space yields overlapping knobs to the owning module(s).",
                    c.message
                ),
                action: "yield".to_string(),
                modules: c.modules.clone(),
            }),
            _ => None,
        };
        if let Some(rec) = rec {
            if seen.insert(rec.id.clone()) {
                out.push(rec);
            }
        }
    }
    out
}

/// Read-only, advisory recommendations derived from the cached report.
pub fn recommend() -> Vec<Recommendation> {
    recommend_from(&cached(CACHE_TTL))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static TMP_SEQ: AtomicU32 = AtomicU32::new(0);

    struct TmpTree {
        root: PathBuf,
        modules: PathBuf,
        proc_dir: PathBuf,
        config: PathBuf,
    }

    impl TmpTree {
        fn new(tag: &str) -> Self {
            let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "harmony-test-{}-{}-{}",
                tag,
                std::process::id(),
                seq
            ));
            let _ = fs::remove_dir_all(&root);
            let modules = root.join("modules");
            let proc_dir = root.join("proc");
            let config = root.join("config");
            fs::create_dir_all(&modules).unwrap();
            fs::create_dir_all(&proc_dir).unwrap();
            fs::create_dir_all(&config).unwrap();
            Self { root, modules, proc_dir, config }
        }

        fn add_module(&self, id: &str, version: &str) -> PathBuf {
            let dir = self.modules.join(id);
            fs::create_dir_all(&dir).unwrap();
            fs::write(
                dir.join("module.prop"),
                format!("id={}\nname={} Display\nversion={}\nversionCode=7\nauthor=Tester\n", id, id, version),
            )
            .unwrap();
            dir
        }

        fn add_proc(&self, pid: i32, comm: &str, cmdline: &str, rss_kb: u64) {
            let dir = self.proc_dir.join(pid.to_string());
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("comm"), format!("{}\n", comm)).unwrap();
            fs::write(dir.join("cmdline"), format!("{}\0", cmdline)).unwrap();
            fs::write(dir.join("status"), format!("Name:\t{}\nVmRSS:\t{} kB\n", comm, rss_kb)).unwrap();
            // fields: pid (comm) state ppid ... utime at index 11, stime at 12
            let mut fields = vec!["0"; 13];
            fields[11] = "10";
            fields[12] = "5";
            fs::write(dir.join("stat"), format!("{} ({}) S {}\n", pid, comm, fields.join(" "))).unwrap();
        }
    }

    impl Drop for TmpTree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn parses_module_prop_with_crlf_and_bom() {
        let map = parse_module_prop("\u{feff}id=foo\r\nname=Foo Bar\r\n# comment\r\nversion=1.2.3\r\n");
        assert_eq!(map.get("id").map(String::as_str), Some("foo"));
        assert_eq!(map.get("name").map(String::as_str), Some("Foo Bar"));
        assert_eq!(map.get("version").map(String::as_str), Some("1.2.3"));
        assert_eq!(map.len(), 3);
    }

    #[test]
    fn inventory_lists_known_and_unknown_modules_with_flags() {
        let t = TmpTree::new("inventory");
        t.add_module("AstralOpt", "4.0.1");
        let unknown = t.add_module("weird-mod", "1.0");
        fs::write(unknown.join("disable"), "").unwrap();
        let rep = scan_roots(&t.modules, &t.proc_dir, &t.config, "coexist");
        assert_eq!(rep.mode, "coexist");
        let astral = rep.modules.iter().find(|m| m.id == "AstralOpt").unwrap();
        assert!(astral.known);
        assert!(astral.enabled);
        assert_eq!(astral.domains, vec!["sched_rt"]);
        let weird = rep.modules.iter().find(|m| m.id == "weird-mod").unwrap();
        assert!(!weird.known);
        assert!(!weird.enabled);
        assert!(weird.domains.is_empty());
    }

    #[test]
    fn health_detects_running_and_stopped_daemons() {
        let t = TmpTree::new("health");
        t.add_module("AstralOpt", "4.0.1");
        t.add_module("touchheal_a50", "0.1");
        t.add_proc(100, "AstralOpt", "AstralOpt", 2048);
        let rep = scan_roots(&t.modules, &t.proc_dir, &t.config, "coexist");
        let astral = rep.health.iter().find(|h| h.id == "AstralOpt").unwrap();
        assert_eq!(astral.state, "healthy");
        assert!(astral.process_alive);
        assert_eq!(astral.pid, 100);
        assert_eq!(astral.rss_kb, 2048);
        let touch = rep.health.iter().find(|h| h.id == "touchheal_a50").unwrap();
        assert_eq!(touch.state, "stopped");
        assert!(!touch.process_alive);
    }

    #[test]
    fn ownership_yields_overlap_with_encore() {
        let t = TmpTree::new("overlap");
        t.add_module("secreto_space", "0.1.7");
        t.add_module("encore", "5.2.2");
        t.add_module("AstralOpt", "4.0.1");
        let rep = scan_roots(&t.modules, &t.proc_dir, &t.config, "coexist");
        let cpu = rep.ownership.iter().find(|o| o.domain == "cpu_freq").unwrap();
        assert_eq!(cpu.secreto_policy, "yield");
        assert_eq!(cpu.owner, "encore");
        let net = rep.ownership.iter().find(|o| o.domain == "net").unwrap();
        assert_eq!(net.secreto_policy, "own");
        assert_eq!(net.owner, "secreto_space");
        let sched = rep.ownership.iter().find(|o| o.domain == "sched_rt").unwrap();
        assert_eq!(sched.secreto_policy, "yield");
        assert_eq!(sched.owner, "AstralOpt");
        assert!(rep.conflicts.iter().any(|c| c.kind == "domain_overlap" && c.domain == "cpu_freq"));
    }

    #[test]
    fn ownership_owns_all_secreto_domains_when_no_peer_tuner() {
        let t = TmpTree::new("own");
        t.add_module("secreto_space", "0.1.7");
        t.add_module("AstralOpt", "4.0.1");
        let rep = scan_roots(&t.modules, &t.proc_dir, &t.config, "read_only");
        assert_eq!(rep.mode, "read_only");
        for d in SECRETO_DOMAINS {
            let o = rep.ownership.iter().find(|o| o.domain == *d).unwrap();
            assert_eq!(o.secreto_policy, "own", "domain {}", d);
        }
    }

    #[test]
    fn duplicate_roles_and_overhead_are_reported() {
        let t = TmpTree::new("dups");
        t.add_module("integrity-box", "v53");
        t.add_module("teesim", "v4.0");
        t.add_module("rezygisk", "v4");
        t.add_module("zygisk_vector", "v2.2");
        t.add_module("touchheal_a50", "0.1");
        t.add_module("rawtouchinput", "v2.8.2");
        t.add_proc(10, "teesim", "teesim", 150 * 1024);
        t.add_proc(11, "vectord", "vectord", 140 * 1024);
        t.add_proc(12, "busybox", "busybox sh /data/adb/modules/touchheal_a50/service.sh", 1024);
        let rep = scan_roots(&t.modules, &t.proc_dir, &t.config, "coexist");
        assert!(rep.conflicts.iter().any(|c| c.kind == "duplicate_role" && c.domain == "attestation"));
        assert!(rep.conflicts.iter().any(|c| c.kind == "duplicate_role" && c.domain == "zygisk_hook"));
        assert!(rep.conflicts.iter().any(|c| c.kind == "duplicate_role" && c.domain == "touch"));
        assert!(rep.conflicts.iter().any(|c| c.kind == "resource_overhead" && c.modules == vec!["teesim".to_string()]));
        assert!(rep.health.iter().any(|h| h.id == "touchheal_a50" && h.process_alive));
    }

    #[test]
    fn log_errors_mark_module_degraded_but_zero_failed_is_ignored() {
        let t = TmpTree::new("logs");
        let dir = t.add_module("AstralOpt", "4.0.1");
        t.add_proc(100, "AstralOpt", "AstralOpt", 2048);
        fs::create_dir_all(t.config.join("AstralOpt")).unwrap();
        fs::write(t.config.join("AstralOpt").join("daemon.log"), "startup ok\n0 failed\nassign done\n").unwrap();
        let rep = scan_roots(&t.modules, &t.proc_dir, &t.config, "coexist");
        let h = rep.health.iter().find(|h| h.id == "AstralOpt").unwrap();
        assert_eq!(h.log_errors_24h, 0);
        fs::write(t.config.join("AstralOpt").join("daemon.log"), "error: permission denied\n").unwrap();
        let rep2 = scan_roots(&t.modules, &t.proc_dir, &t.config, "coexist");
        let h2 = rep2.health.iter().find(|h| h.id == "AstralOpt").unwrap();
        assert_eq!(h2.log_errors_24h, 1);
        assert_eq!(h2.state, "degraded");
        let _ = dir;
    }

    #[test]
    fn read_mode_defaults_and_accepts_valid_modes() {
        let t = TmpTree::new("mode");
        let f = t.root.join("harmony.json");
        assert_eq!(read_mode_file(&f), "coexist");
        fs::write(&f, r#"{"mode":"secreto_first"}"#).unwrap();
        assert_eq!(read_mode_file(&f), "secreto_first");
        fs::write(&f, r#"{"mode":"bogus"}"#).unwrap();
        assert_eq!(read_mode_file(&f), "coexist");
    }

    // ---- Phase 2 tests -----------------------------------------------------

    fn report_with_extra(domain: &str, owner: &str, policy: &str) -> HarmonyReport {
        let mut rep = HarmonyReport {
            mode: "coexist".to_string(),
            ..Default::default()
        };
        rep.ownership.push(Ownership {
            domain: domain.to_string(),
            owner: owner.to_string(),
            secreto_policy: policy.to_string(),
            reason: String::new(),
            knobs: Vec::new(),
        });
        rep
    }

    #[test]
    fn valid_mode_rejects_bogus_and_accepts_three() {
        assert!(valid_mode("coexist"));
        assert!(valid_mode("secreto_first"));
        assert!(valid_mode("read_only"));
        assert!(!valid_mode("bogus"));
        assert!(!valid_mode(""));
        assert!(!valid_mode("Coexist"));
        assert!(set_mode("bogus").is_err());
        assert!(set_mode("").is_err());
    }

    #[test]
    fn policy_allows_coexist_yields_to_encore_for_cpu_freq() {
        let rep = report_with_extra("cpu_freq", "encore", "yield");
        assert!(!policy_allows_in("coexist", &rep, "cpu_freq"));
    }

    #[test]
    fn policy_allows_coexist_owns_cpu_freq_without_encore() {
        let rep = report_with_extra("cpu_freq", "secreto_space", "own");
        assert!(policy_allows_in("coexist", &rep, "cpu_freq"));
    }

    #[test]
    fn policy_allows_read_only_never_writes() {
        let rep = report_with_extra("cpu_freq", "secreto_space", "own");
        assert!(!policy_allows_in("read_only", &rep, "cpu_freq"));
        assert!(!policy_allows_in("read_only", &rep, "render_scale"));
    }

    #[test]
    fn policy_allows_secreto_first_writes_only_secreto_domains() {
        let rep = report_with_extra("cpu_freq", "encore", "yield");
        // Even though another module claims cpu_freq, secreto_first wins.
        assert!(policy_allows_in("secreto_first", &rep, "cpu_freq"));
        assert!(!policy_allows_in("secreto_first", &rep, "sched_rt"));
        assert!(policy_allows_in("secreto_first", &rep, "render_scale"));
    }

    #[test]
    fn plan_from_read_only_marks_all_actions_skip() {
        let t = TmpTree::new("plan-ro");
        t.add_module("secreto_space", "0.1.7");
        let rep = scan_roots(&t.modules, &t.proc_dir, &t.config, "read_only");
        let p = plan_from(&rep);
        assert_eq!(p.mode, "read_only");
        assert!(!p.actions.is_empty());
        assert!(p.actions.iter().all(|a| a.action == "skip"));
        assert_eq!(p.domains.len(), p.actions.len());
    }

    #[test]
    fn plan_from_coexist_no_peer_applies_secreto_skips_others() {
        let t = TmpTree::new("plan-coexist");
        t.add_module("secreto_space", "0.1.7");
        t.add_module("AstralOpt", "4.0.1");
        t.add_module("rawtouchinput", "2.8.2");
        let rep = scan_roots(&t.modules, &t.proc_dir, &t.config, "coexist");
        let p = plan_from(&rep);
        for d in SECRETO_DOMAINS {
            let a = p.actions.iter().find(|a| a.domain == *d).unwrap();
            assert_eq!(a.action, "apply", "domain {}", d);
        }
        for d in &["sched_rt", "touch"] {
            let a = p.actions.iter().find(|a| a.domain == *d).unwrap();
            assert_eq!(a.action, "skip", "domain {}", d);
        }
    }

    #[test]
    fn prune_lines_keeps_only_newest_tail() {
        let lines: Vec<String> = (0..(JOURNAL_MAX_LINES + 7))
            .map(|i| format!("line-{}", i))
            .collect();
        let kept = prune_lines(lines);
        assert_eq!(kept.len(), JOURNAL_MAX_LINES);
        assert_eq!(kept[0], format!("line-{}", 7));
        assert_eq!(kept[JOURNAL_MAX_LINES - 1], format!("line-{}", JOURNAL_MAX_LINES + 6));
        let short = prune_lines(vec!["a".to_string(), "b".to_string()]);
        assert_eq!(short, vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn journal_roundtrip_and_append_rotation() {
        let t = TmpTree::new("journal");
        let f = t.root.join("journal.jsonl");
        let entry = JournalEntry {
            ts: 42,
            kind: "write".to_string(),
            domain: "cpu_freq".to_string(),
            path: "/x".to_string(),
            value: "1".to_string(),
            mode: "coexist".to_string(),
            ..Default::default()
        };
        let line = serde_json::to_string(&entry).unwrap();
        fs::write(&f, format!("{}\n", line)).unwrap();
        let read: Vec<JournalEntry> = fs::read_to_string(&f)
            .unwrap()
            .lines()
            .filter(|l| !l.is_empty())
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].domain, "cpu_freq");
        assert_eq!(read[0].value, "1");
        assert_eq!(read[0].kind, "write");
    }

    #[test]
    fn is_drift_ignores_empty_and_equal_values() {
        assert!(!is_drift("1", ""));
        assert!(!is_drift("1", "1"));
        assert!(is_drift("1", "2"));
        assert!(is_drift("1", " 2 "));
    }

    #[test]
    fn is_drift_against_a_temp_node() {
        let t = TmpTree::new("drift");
        let node = t.root.join("value");
        fs::write(&node, "1200000\n").unwrap();
        let actual = fs::read_to_string(&node).map(|s| s.trim().to_string()).unwrap_or_default();
        assert!(!is_drift("1200000", &actual));
        assert!(is_drift("1400000", &actual));
        fs::remove_file(&node).unwrap();
        let gone = fs::read_to_string(&node).map(|s| s.trim().to_string()).unwrap_or_default();
        assert!(!is_drift("1400000", &gone));
    }

    // ---- Phase 3 tests -----------------------------------------------------

    #[test]
    fn sync_status_from_reports_not_installed_ready_and_active() {
        let t = TmpTree::new("sync");
        let script = t.root.join("powercfg.sh");
        let preset = t.root.join("global_preset");

        // Nothing present: all three adapters are in their fallback states.
        let v = sync_status_from(&t.modules, &t.config, &t.proc_dir, &script, &preset, &[]);
        assert_eq!(v.len(), 3);
        assert_eq!(v[0].name, "encore");
        assert_eq!(v[0].state, "not_installed");
        assert_eq!(v[0].detail, "Encore not installed");
        assert_eq!(v[1].name, "powercfg");
        assert_eq!(v[1].state, "unsupported");
        assert_eq!(v[2].name, "AstralOpt");
        assert_eq!(v[2].state, "not_installed");
        assert!(v.iter().all(|a| !a.writable && a.last_sync == 0));

        // Install modules, config, script and preset.
        fs::create_dir_all(t.modules.join("encore")).unwrap();
        fs::create_dir_all(t.config.join("encore")).unwrap();
        fs::create_dir_all(t.modules.join("AstralOpt")).unwrap();
        let tune = t.config.join("AstralOpt").join("tune.conf");
        fs::create_dir_all(tune.parent().unwrap()).unwrap();
        fs::write(&tune, "policy=none\n").unwrap();
        fs::write(&script, "#!/system/bin/sh\n").unwrap();
        fs::write(&preset, "preset=perf\n").unwrap();

        let v = sync_status_from(&t.modules, &t.config, &t.proc_dir, &script, &preset, &[]);
        assert_eq!(v[0].state, "ready");
        assert!(v[0].detail.contains("config dir present"));
        assert!(v[0].detail.contains("read-only"));
        assert_eq!(v[1].state, "ready");
        assert!(v[1].last_sync > 0);
        assert_eq!(v[2].state, "ready");
        assert!(v[2].last_sync > 0);
        assert!(v[2].detail.contains("sched_rt"));
        assert!(v.iter().all(|a| !a.writable));

        // Matching fake processes flip both module adapters to active.
        t.add_proc(100, "encore", "encore", 1024);
        t.add_proc(101, "AstralOpt", "AstralOpt", 1024);
        let v = sync_status_from(&t.modules, &t.config, &t.proc_dir, &script, &preset, &[]);
        assert_eq!(v[0].state, "active");
        assert_eq!(v[2].state, "active");
    }

    #[test]
    fn sync_status_from_flags_overlapping_tuners_without_duplicate_encore() {
        let t = TmpTree::new("sync-overlap");
        fs::create_dir_all(t.modules.join("encore")).unwrap();
        let mods = vec![
            ModuleInfo {
                id: "encore".to_string(),
                enabled: true,
                domains: vec!["cpu_freq".to_string(), "gpu_freq".to_string()],
                ..Default::default()
            },
            ModuleInfo {
                id: "secreto_space".to_string(),
                enabled: true,
                domains: vec!["cpu_freq".to_string()],
                ..Default::default()
            },
            ModuleInfo {
                id: "peer_tuner".to_string(),
                enabled: true,
                domains: vec!["thermal".to_string()],
                ..Default::default()
            },
            ModuleInfo {
                id: "disabled_tuner".to_string(),
                enabled: false,
                domains: vec!["net".to_string()],
                ..Default::default()
            },
        ];
        let v = sync_status_from(&t.modules, &t.config, &t.proc_dir, &t.root.join("no-script"), &t.root.join("no-preset"), &mods);
        let names: Vec<&str> = v.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, vec!["encore", "powercfg", "AstralOpt", "peer_tuner"]);
        let peer = v.iter().find(|a| a.name == "peer_tuner").unwrap();
        assert_eq!(peer.state, "unsupported");
        assert_eq!(peer.detail, "overlapping tuner; no verified write adapter");
        assert!(!peer.writable);
        assert_eq!(peer.last_sync, 0);
        assert_eq!(names.iter().filter(|n| **n == "encore").count(), 1);
    }

    #[test]
    fn recommend_from_is_deterministic_and_deduped_by_id() {
        let mut rep = HarmonyReport::default();
        rep.conflicts.push(Conflict {
            id: "duplicate-attestation".to_string(),
            severity: "warning".to_string(),
            kind: "duplicate_role".to_string(),
            modules: vec!["integrity-box".to_string(), "teesim".to_string()],
            domain: "attestation".to_string(),
            action: "advisory".to_string(),
            message: "Multiple attestation modules are active".to_string(),
        });
        // Same id repeated: must be emitted only once.
        rep.conflicts.push(Conflict {
            id: "duplicate-attestation".to_string(),
            severity: "warning".to_string(),
            kind: "duplicate_role".to_string(),
            modules: vec!["integrity-box".to_string(), "teesim".to_string()],
            domain: "attestation".to_string(),
            action: "advisory".to_string(),
            message: "Multiple attestation modules are active".to_string(),
        });
        rep.conflicts.push(Conflict {
            id: "overlap-cpu_freq-encore".to_string(),
            severity: "warning".to_string(),
            kind: "domain_overlap".to_string(),
            modules: vec!["encore".to_string(), "secreto_space".to_string()],
            domain: "cpu_freq".to_string(),
            action: "yield".to_string(),
            message: "cpu_freq is also claimed by encore".to_string(),
        });
        rep.conflicts.push(Conflict {
            id: "rss-teesim".to_string(),
            severity: "info".to_string(),
            kind: "resource_overhead".to_string(),
            modules: vec!["teesim".to_string()],
            domain: String::new(),
            action: "advisory".to_string(),
            message: "Module teesim uses ~150 MB RSS".to_string(),
        });
        rep.conflicts.push(Conflict {
            id: "ignored".to_string(),
            kind: "something_else".to_string(),
            ..Default::default()
        });

        let a = recommend_from(&rep);
        let b = recommend_from(&rep);
        assert_eq!(serde_json::to_string(&a).unwrap(), serde_json::to_string(&b).unwrap());
        assert_eq!(a.len(), 3);
        let ids: Vec<&str> = a.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, vec!["duplicate-attestation", "overlap-cpu_freq-encore", "rss-teesim"]);
        assert_eq!(a[0].title, "Duplicate attestation modules");
        assert_eq!(a[0].severity, "warning");
        assert_eq!(a[0].action, "advisory");
        assert_eq!(a[1].title, "Tuning domain overlap");
        assert_eq!(a[1].action, "yield");
        assert!(a[1].detail.contains("yields"));
        assert_eq!(a[2].title, "High memory overhead");
        assert_eq!(a[2].severity, "info");
    }
}
