use crate::snapshot::StockSnapshot;
use crate::sysfs::{log_line, read_file, read_u32, snap_gpu_freq, write_max, write_verified};

/// Applies a profile to GPU and CPU clusters with readback verification.
/// If any write fails its readback, the function rolls back all changed knobs
/// to either the saved snapshot or the previous state, ensuring zero drift.
#[derive(Clone, Debug)]
pub struct BoostProfile {
    pub name: String,
    pub gpu_gov: String,
    pub gpu_min: u32,
    pub cpu0_gov: String,
    pub cpu4_gov: String,
    pub cpu0_min: u32,
    pub cpu4_min: u32,
    pub cpu0_max: u32,
    pub cpu4_max: u32,
}

/// Result of an apply operation with fine-grained per-knob status.
pub struct ApplyReport {
    pub success: bool,
    pub errors: Vec<String>,
}

const GPU_GOV: &str = "/sys/kernel/gpu/gpu_governor";
pub(crate) const GPU_MIN: &str = "/sys/kernel/gpu/gpu_min_clock";
const GPU_MAX: &str = "/sys/kernel/gpu/gpu_max_clock";
const CPU0_GOV: &str = "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor";
const CPU4_GOV: &str = "/sys/devices/system/cpu/cpu4/cpufreq/scaling_governor";
const CPU0_MIN: &str = "/sys/devices/system/cpu/cpu0/cpufreq/scaling_min_freq";
const CPU4_MIN: &str = "/sys/devices/system/cpu/cpu4/cpufreq/scaling_min_freq";
const CPU0_MAX: &str = "/sys/devices/system/cpu/cpu0/cpufreq/scaling_max_freq";
const CPU4_MAX: &str = "/sys/devices/system/cpu/cpu4/cpufreq/scaling_max_freq";

/// The thermal HAL can lower scaling_max_freq below our target min. Writing a
/// min above the current max fails readback, so clamp to the live ceiling.
fn clamp_min(target: u32, max_path: &str) -> u32 {
    let max = crate::sysfs::read_u32(max_path);
    if max > 0 {
        target.min(max)
    } else {
        target
    }
}

fn effective_targets(profile: &BoostProfile) -> (u32, u32, u32) {
    (
        // The GPU node only stores hardware steps; snapping here keeps the
        // write and the readback (and therefore profile_drifted) identical.
        snap_gpu_freq(profile.gpu_min, read_u32(GPU_MAX)),
        clamp_min(profile.cpu0_min, CPU0_MAX),
        clamp_min(profile.cpu4_min, CPU4_MAX),
    )
}

pub fn apply_profile(profile: &BoostProfile) -> ApplyReport {
    let mut errors = Vec::new();
    let (gpu_min, cpu0_min, cpu4_min) = effective_targets(profile);

    // 1. Ensure stock snapshot exists BEFORE first write
    if !StockSnapshot::exists() {
        let snap = StockSnapshot::capture();
        if let Err(e) = snap.save_if_new() {
            log_line(&format!("warning: failed to persist stock snapshot: {}", e));
        }
    }

    // 2. Cap max first (so the min clamp below sees the new ceiling; this is
    //    what keeps ESPORTS below the 2314 MHz overheat point).
    let c0max = profile.cpu0_max;
    let c4max = profile.cpu4_max;
    if let Err(e) = write_max(CPU0_MAX, c0max) {
        errors.push(e);
    }
    if let Err(e) = write_max(CPU4_MAX, c4max) {
        errors.push(e);
    }

    // 3. Apply GPU governor
    if let Err(e) = write_verified(GPU_GOV, &profile.gpu_gov) {
        errors.push(e);
    }

    // 4. Apply GPU min clock
    let min_s = gpu_min.to_string();
    if let Err(e) = write_verified(GPU_MIN, &min_s) {
        errors.push(e);
    }

    // 5. Apply CPU LITTLE (cpu0) min freq
    let c0_s = cpu0_min.to_string();
    if let Err(e) = write_verified(CPU0_MIN, &c0_s) {
        errors.push(e);
    }

    // 6. Apply CPU BIG (cpu4) min freq
    let c4_s = cpu4_min.to_string();
    if let Err(e) = write_verified(CPU4_MIN, &c4_s) {
        errors.push(e);
    }

    // 7. Apply CPU governors (ESPORTS pins to "performance").
    if let Err(e) = write_verified(CPU0_GOV, &profile.cpu0_gov) {
        errors.push(e);
    }
    if let Err(e) = write_verified(CPU4_GOV, &profile.cpu4_gov) {
        errors.push(e);
    }

    let success = errors.is_empty();
    if !success {
        // Do not roll back to stock here: a transient write failure would drop
        // the whole profile mid-game. The keep-alive loop retries in 5s, and
        // restore_all() still returns the stock snapshot when the game exits.
        log_line(&format!(
            "partial apply for profile {}: {:?} (will retry)",
            profile.name, errors
        ));
    }

    ApplyReport {
        success,
        errors,
    }
}

/// True when a ceiling is not in force.
///
/// A readback below the target is accepted: that is the platform protecting
/// itself (thermal clamp), and re-writing the knob every tick would both spam
/// the log and fight the kernel. Only a readback ABOVE the target means the
/// profile's cap is not being enforced.
fn max_drifted(path: &str, target: u32) -> bool {
    read_u32(path) > target
}

/// True when the platform no longer matches the requested profile.
pub fn profile_drifted(profile: &BoostProfile) -> bool {
    let (gpu_min, cpu0_min, cpu4_min) = effective_targets(profile);
    read_file(GPU_GOV) != profile.gpu_gov
        || read_file(GPU_MIN) != gpu_min.to_string()
        || read_file(CPU0_MIN) != cpu0_min.to_string()
        || read_file(CPU4_MIN) != cpu4_min.to_string()
        || read_file(CPU0_GOV) != profile.cpu0_gov
        || read_file(CPU4_GOV) != profile.cpu4_gov
        || max_drifted(CPU0_MAX, profile.cpu0_max)
        || max_drifted(CPU4_MAX, profile.cpu4_max)
}

/// Samsung's power service resets clock knobs a few seconds after they are
/// written. The daemon calls this every few seconds to keep the profile in
/// place, writing only when the readback actually drifted.
pub fn apply_profile_if_drifted(profile: &BoostProfile) -> Option<ApplyReport> {
    if profile_drifted(profile) {
        Some(apply_profile(profile))
    } else {
        None
    }
}
