use std::fs;
use std::process::Command;

pub fn read_file(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_default().trim().to_string()
}

pub fn write_file(path: &str, val: &str) -> bool {
    fs::write(path, val).is_ok()
}

/// Write then readback-verify. Returns true only if written value matches.
pub fn write_verified(path: &str, val: &str) -> Result<(), String> {
    if !write_file(path, val) {
        return Err(format!("write failed: {}", path));
    }
    let readback = read_file(path);
    if readback != val {
        Err(format!(
            "readback mismatch: {} expected={} got={}",
            path, val, readback
        ))
    } else {
        Ok(())
    }
}

/// Samsung's GPU clock node accepts only values listed in `gpu_freq_table`.
/// Any other value is snapped UP by the kernel, so exact readback verification
/// of e.g. 475000 fails forever because the node reports 546000.
const GPU_FREQ_TABLE: &str = "/sys/kernel/gpu/gpu_freq_table";

/// Snap a requested GPU floor to a real hardware step.
///
/// Returns the smallest supported frequency `>= target`, but never above
/// `ceiling`. When the next step is above the ceiling (thermal clamp), the
/// largest supported step `<= ceiling` is used instead. Falls back to a plain
/// clamp when the table is unreadable, so a missing node cannot disable apply.
pub fn snap_gpu_freq(target: u32, ceiling: u32) -> u32 {
    let raw = read_file(GPU_FREQ_TABLE);
    let freqs: Vec<u32> = raw
        .split_whitespace()
        .filter_map(|t| t.parse::<u32>().ok())
        .collect();
    snap_to_table(&freqs, target, ceiling)
}

fn snap_to_table(freqs: &[u32], target: u32, ceiling: u32) -> u32 {
    let mut valid: Vec<u32> = freqs.iter().copied().filter(|f| *f > 0).collect();
    if valid.is_empty() {
        return if ceiling > 0 { target.min(ceiling) } else { target };
    }
    valid.sort_unstable();
    let up = valid
        .iter()
        .copied()
        .find(|f| *f >= target)
        .unwrap_or_else(|| *valid.last().unwrap());
    if ceiling == 0 || up <= ceiling {
        return up;
    }
    valid
        .iter()
        .copied()
        .rev()
        .find(|f| *f <= ceiling)
        .unwrap_or(up)
}

pub fn read_u32(path: &str) -> u32 {
    // Some Samsung nodes return values like "78%" or "764000\n"; parse the
    // leading digits instead of failing the whole parse.
    let raw = read_file(path);
    let digits: String = raw.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().unwrap_or(0)
}

/// Write a frequency ceiling, tolerating a thermal clamp.
///
/// Two device behaviours make write_verified wrong for scaling_max_freq:
///
/// * Rewriting a ceiling that already holds the requested value makes Samsung's
///   cpufreq driver re-apply its stored limiter, which pulls the ceiling down
///   (observed 2314000 -> 1898000). So no-op writes are skipped.
/// * When the platform is thermally limited it accepts the write but keeps a
///   lower value. That clamp is the kernel protecting the device, not an apply
///   failure, so only a readback ABOVE the target is an error.
pub fn write_max(path: &str, target: u32) -> Result<(), String> {
    if read_u32(path) == target {
        return Ok(());
    }
    let val = target.to_string();
    if !write_file(path, &val) {
        return Err(format!("write failed: {}", path));
    }
    let got = read_u32(path);
    if got == 0 {
        return Err(format!("unreadable after write: {}", path));
    }
    if got > target {
        return Err(format!(
            "readback mismatch: {} expected={} got={}",
            path, target, got
        ));
    }
    if got < target {
        log_line(&format!(
            "{} held at {} by the platform (requested {})",
            path, got, target
        ));
    }
    Ok(())
}

/// Timestamped daemon log. The device timezone is WIB (UTC+7); using the
/// kernel clock keeps this dependency-free while still readable in logcat.
pub fn log_line(msg: &str) {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let local = secs + 7 * 3600;
    let h = (local / 3600) % 24;
    let m = (local / 60) % 60;
    let s = local % 60;
    eprintln!("[{:02}:{:02}:{:02}] {}", h, m, s, msg);
}

pub fn read_i32(path: &str) -> i32 {
    read_file(path).parse().unwrap_or(0)
}

pub fn run_cmd(cmd: &str, args: &[&str]) -> String {
    Command::new(cmd)
        .args(args)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: [u32; 6] = [260_000, 338_000, 385_000, 455_000, 546_000, 683_000];

    #[test]
    fn gpu_floor_snaps_up_to_real_step() {
        // 455 + 20 MHz lands on an unsupported 475, which the kernel turned
        // into 546; snapping up front makes the readback match.
        assert_eq!(snap_to_table(&TABLE, 475_000, 0), 546_000);
        assert_eq!(snap_to_table(&TABLE, 455_000, 0), 455_000);
        assert_eq!(snap_to_table(&TABLE, 260_000, 0), 260_000);
    }

    #[test]
    fn gpu_floor_never_exceeds_ceiling() {
        assert_eq!(snap_to_table(&TABLE, 683_000, 546_000), 546_000);
        assert_eq!(snap_to_table(&TABLE, 683_000, 600_000), 546_000);
    }

    #[test]
    fn gpu_floor_falls_back_when_table_missing() {
        assert_eq!(snap_to_table(&[], 475_000, 0), 475_000);
        assert_eq!(snap_to_table(&[], 683_000, 546_000), 546_000);
    }
}
