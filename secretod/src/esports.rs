//! ESPORTS closed-loop thermal ceiling.
//!
//! The vendor IPA trips at 83 C (BIG) / 88 C (G3D) and cannot be moved from a
//! module. Instead of fighting it, ESPORTS walks a 7-rung clock ladder: the
//! hottest rung that stays below the vendor trips. Clocks never drop just
//! because the SoC warmed up — only an emergency (sensor loss, battery/charger
//! overheat) restores stock.

use crate::apply::BoostProfile;
use crate::sysfs::log_line;
use crate::thermal::Temps;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    pub gpu_min: u32,
    pub gpu_max: u32,
    pub cpu0_min: u32,
    pub cpu0_max: u32,
    pub cpu4_min: u32,
    pub cpu4_max: u32,
}

/// L0 = peak, L6 = emergency floor. Governors never change between rungs so a
/// step never pays a governor-switch stall.
pub const LEVELS: [Level; 7] = [
    Level { gpu_min: 683000, gpu_max: 1053000, cpu0_min: 1534000, cpu0_max: 1742000, cpu4_min: 1768000, cpu4_max: 2314000 },
    Level { gpu_min: 683000, gpu_max: 949000,  cpu0_min: 1534000, cpu0_max: 1742000, cpu4_min: 1768000, cpu4_max: 2210000 },
    Level { gpu_min: 683000, gpu_max: 949000,  cpu0_min: 1534000, cpu0_max: 1742000, cpu4_min: 1768000, cpu4_max: 2080000 },
    Level { gpu_min: 572000, gpu_max: 839000,  cpu0_min: 1534000, cpu0_max: 1638000, cpu4_min: 1768000, cpu4_max: 1976000 },
    Level { gpu_min: 572000, gpu_max: 839000,  cpu0_min: 1326000, cpu0_max: 1638000, cpu4_min: 1664000, cpu4_max: 1898000 },
    Level { gpu_min: 546000, gpu_max: 764000,  cpu0_min: 1326000, cpu0_max: 1534000, cpu4_min: 1508000, cpu4_max: 1768000 },
    Level { gpu_min: 455000, gpu_max: 683000,  cpu0_min: 1118000, cpu0_max: 1456000, cpu4_min: 1352000, cpu4_max: 1664000 },
];

/// First rung entered after an emergency latch releases.
pub const POST_EMERGENCY_LEVEL: usize = 4;

// Down thresholds (2 consecutive samples, 250 ms tick = 0.5 s).
pub const BIG_DOWN: u32 = 82000;
pub const G3D_DOWN: u32 = 87000;
pub const LITTLE_DOWN: u32 = 83000;
// Up thresholds (all three below these, continuously for UP_DWELL_MS).
pub const BIG_UP: u32 = 79000;
pub const G3D_UP: u32 = 84000;
pub const LITTLE_UP: u32 = 80000;
pub const DOWN_STREAK: u8 = 2;
pub const UP_DWELL_MS: u64 = 6000;
pub const MIN_DOWN_INTERVAL_MS: u64 = 1000;
pub const IPA_DROP: usize = 2;
pub const IPA_REDROP_MS: u64 = 2000;

// Emergency limits.
pub const EMERGENCY_BATTERY: u32 = 47000;
pub const EMERGENCY_AC: u32 = 58000;
pub const BATTERY_GUARD: u32 = 45000;
pub const MISSING_TICKS: u8 = 4;
pub const MAX_EMERGENCIES: u32 = 3;
// Latch release: all cores <= 80 C and battery < 42 C for 30 s.
pub const LATCH_COOL: u32 = 80000;
pub const LATCH_BATTERY: u32 = 42000;
pub const LATCH_RELEASE_MS: u64 = 30000;

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Hold,
    /// Move to this rung (level index).
    Apply(usize),
    /// Restore stock now. The controller has already moved itself to the
    /// post-emergency rung and latched.
    Emergency(&'static str),
}

pub struct Ctrl {
    level: usize,
    down_streak: u8,
    last_down_ms: Option<u64>,
    cool_since: Option<u64>,
    ipa_was_active: bool,
    missing_ticks: u8,
    latched: bool,
    latch_cool_since: Option<u64>,
    emergency_active: bool,
    /// Reason for the active emergency, so repeat decisions are byte-for-byte
    /// idempotent rather than merely suppressed by the daemon.
    emergency_why: Option<&'static str>,
    pub ipa_events: u32,
    pub emergency_count: u32,
}

impl Ctrl {
    pub fn new() -> Self {
        Self {
            level: 0,
            down_streak: 0,
            last_down_ms: None,
            cool_since: None,
            ipa_was_active: false,
            missing_ticks: 0,
            latched: false,
            latch_cool_since: None,
            emergency_active: false,
            emergency_why: None,
            ipa_events: 0,
            emergency_count: 0,
        }
    }

    pub fn level(&self) -> usize {
        self.level
    }

    pub fn is_latched(&self) -> bool {
        self.latched
    }

    /// True while the emergency restore is still active. Once the latch cools
    /// and the controller applies its first ladder rung, this clears and normal
    /// keeps-alive/session behaviour resumes.
    pub fn is_emergency_active(&self) -> bool {
        self.emergency_active
    }

    /// The controller's active emergency reason, if any.
    pub fn emergency_why(&self) -> Option<&'static str> {
        self.emergency_why
    }

    pub fn current(&self) -> Level {
        LEVELS[self.level]
    }

    fn move_to(&mut self, idx: usize) -> Option<usize> {
        let idx = idx.min(LEVELS.len() - 1);
        if idx == self.level {
            None
        } else {
            self.level = idx;
            self.emergency_active = false;
            self.emergency_why = None;
            Some(idx)
        }
    }

    /// Advance one tick. `now_ms` is monotonic; `ipa` is the number of vendor
    /// cooling devices engaged (0..=3).
    pub fn decide(&mut self, now_ms: u64, t: &Temps, ipa: u8) -> Decision {
        // 0. Unreadable primary cores: hold, then bail out if it persists.
        if !t.cores_ok() {
            self.missing_ticks = self.missing_ticks.saturating_add(1);
            if self.missing_ticks >= MISSING_TICKS {
                return self.emergency("sensor suhu hilang");
            }
            return Decision::Hold;
        }
        self.missing_ticks = 0;

        // 1. Emergency: a single sample is enough. A hot core is intentionally
        //    not an emergency — the ladder steps down on heat as designed.
        let emergency = if t.battery >= EMERGENCY_BATTERY {
            Some("baterai >= 47C")
        } else if t.ac >= EMERGENCY_AC {
            Some("charger >= 58C")
        } else {
            None
        };
        if let Some(why) = emergency {
            return self.emergency(why);
        }

        // 2. Latch cool-down/release runs BEFORE the repeated-emergency guard,
        //    so one long incident cannot lock ESPORTS to stock forever.
        if self.latched {
            let cool = t.big <= LATCH_COOL
                && t.little <= LATCH_COOL
                && t.g3d <= LATCH_COOL
                && t.battery < LATCH_BATTERY;
            if cool {
                let since = *self.latch_cool_since.get_or_insert(now_ms);
                if now_ms.saturating_sub(since) >= LATCH_RELEASE_MS {
                    self.latched = false;
                    self.latch_cool_since = None;
                    self.emergency_active = false;
                    self.emergency_why = None;
                }
            } else {
                self.latch_cool_since = None;
            }
        }

        if self.emergency_count >= MAX_EMERGENCIES {
            // Too many distinct rescues in one session: stay restored. Keep the
            // latch/emergency flags set so the daemon does not clear its restore
            // state and re-run restore on every tick.
            self.latched = true;
            self.emergency_active = true;
            self.emergency_why = Some("emergency berulang");
            return Decision::Emergency("emergency berulang");
        }

        // 3. Battery guard: hot battery blocks climbing and forces L4.
        let battery_hot = t.battery >= BATTERY_GUARD;
        if battery_hot && self.level < POST_EMERGENCY_LEVEL {
            self.cool_since = None;
            if let Some(idx) = self.move_to(POST_EMERGENCY_LEVEL) {
                return Decision::Apply(idx);
            }
        }

        // 4. Vendor IPA engaged: react on the rising edge, and keep stepping
        //    down slowly while it stays engaged.
        if ipa > 0 {
            self.cool_since = None;
            let rising = !self.ipa_was_active;
            let can_redrop = self
                .last_down_ms
                .map(|last| now_ms.saturating_sub(last) >= IPA_REDROP_MS)
                .unwrap_or(true);
            if rising || can_redrop {
                self.ipa_was_active = true;
                self.ipa_events = self.ipa_events.saturating_add(1);
                self.last_down_ms = Some(now_ms);
                self.down_streak = 0;
                let drop = if rising { IPA_DROP } else { 1 };
                let target = (self.level + drop).min(LEVELS.len() - 1);
                if let Some(idx) = self.move_to(target) {
                    return Decision::Apply(idx);
                }
            }
            return Decision::Hold;
        }
        self.ipa_was_active = false;

        // 5. Heated: two consecutive samples count as one rung down.
        let hot = t.big >= BIG_DOWN || t.g3d >= G3D_DOWN || t.little >= LITTLE_DOWN;
        if hot {
            self.down_streak = self.down_streak.saturating_add(1);
            let interval_ok = self
                .last_down_ms
                .map(|last| now_ms.saturating_sub(last) >= MIN_DOWN_INTERVAL_MS)
                .unwrap_or(true);
            if self.down_streak >= DOWN_STREAK && interval_ok && self.level + 1 < LEVELS.len() {
                self.down_streak = 0;
                self.last_down_ms = Some(now_ms);
                self.cool_since = None;
                if let Some(idx) = self.move_to(self.level + 1) {
                    return Decision::Apply(idx);
                }
            }
            return Decision::Hold;
        }
        self.down_streak = 0;

        // 6. Cool enough, long enough, and allowed to climb.
        let cool_enough = t.big <= BIG_UP && t.g3d <= G3D_UP && t.little <= LITTLE_UP;
        if cool_enough && !battery_hot && !self.latched {
            let since = *self.cool_since.get_or_insert(now_ms);
            if now_ms.saturating_sub(since) >= UP_DWELL_MS && self.level > 0 {
                self.cool_since = None;
                if let Some(idx) = self.move_to(self.level - 1) {
                    return Decision::Apply(idx);
                }
            }
        } else {
            self.cool_since = None;
        }

        Decision::Hold
    }

    fn emergency(&mut self, why: &'static str) -> Decision {
        // Counting only the entering edge keeps one long fault from exhausting
        // the rescue budget, and replaying the same reason keeps the decision
        // itself idempotent for callers that do not cache restore state.
        if self.emergency_active {
            return Decision::Emergency(self.emergency_why.unwrap_or(why));
        }
        self.emergency_count = self.emergency_count.saturating_add(1);
        self.emergency_why = Some(why);
        self.level = POST_EMERGENCY_LEVEL;
        self.latched = true;
        self.emergency_active = true;
        self.latch_cool_since = None;
        self.cool_since = None;
        self.down_streak = 0;
        self.last_down_ms = None;
        self.ipa_was_active = false;
        Decision::Emergency(why)
    }
}

impl Default for Ctrl {
    fn default() -> Self {
        Self::new()
    }
}

/// Writable profile for a rung. Governors stay pinned for the whole session.
pub fn boost_for_level(idx: usize) -> BoostProfile {
    let l = LEVELS[idx.min(LEVELS.len() - 1)];
    BoostProfile {
        name: format!("ESPORTS-L{}", idx.min(LEVELS.len() - 1)),
        gpu_gov: "Booster".to_string(),
        gpu_min: l.gpu_min,
        gpu_max: l.gpu_max,
        cpu0_gov: "performance".to_string(),
        cpu4_gov: "performance".to_string(),
        cpu0_min: l.cpu0_min,
        cpu4_min: l.cpu4_min,
        cpu0_max: l.cpu0_max,
        cpu4_max: l.cpu4_max,
    }
}

// ---------------------------------------------------------------------------
// Boot-loop guard
// ---------------------------------------------------------------------------
//
// ESPORTS pins every core to `performance` and drives the GPU governor to
// Booster. If the daemon dies mid-session the phone reboots with those knobs
// still applied. A marker written at session start survives that reboot; two
// unclean boots inside ten minutes degrade the game to PERFORMANCE so it can
// never boot-loop the device.

const DIR: &str = "/data/adb/secreto_space";
const SESSION_MARKER: &str = "/data/adb/secreto_space/esports.session";
const BOOT_COUNT: &str = "/data/adb/secreto_space/esports.boots";
const DEGRADED: &str = "/data/adb/secreto_space/esports.degraded";
const BOOT_WINDOW_SECS: u64 = 600;

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Journal that an ESPORTS session is live. Written before the first clock
/// write; removed by `clear_session_marker` on a clean close.
pub fn mark_session_active(pkg: &str) {
    let _ = std::fs::create_dir_all(DIR);
    // Redundant timestamp makes a truncated/stale marker with at==0 invalid.
    let now = now_secs();
    let _ = std::fs::write(SESSION_MARKER, format!("{} {} {}", pkg, now, now));
}

/// Clean session close: forgive the boot-loop debt for `pkg`. If the journal
/// belongs to a different game, keep it so that game's unclean exit is still
/// counted on the next boot.
pub fn clear_session_marker(pkg: &str) {
    let marker_pkg = std::fs::read_to_string(SESSION_MARKER)
        .ok()
        .and_then(|raw| raw.split_whitespace().next().map(str::to_owned));
    if marker_pkg.is_none() || marker_pkg.as_deref() == Some(pkg) {
        let _ = std::fs::remove_file(SESSION_MARKER);
        let _ = std::fs::remove_file(BOOT_COUNT);
    }

    let Ok(body) = std::fs::read_to_string(DEGRADED) else { return };
    let kept: Vec<&str> = body.lines().filter(|line| line.trim() != pkg).collect();
    let mut next = kept.join("\n");
    if !next.is_empty() {
        next.push('\n');
    }
    let _ = std::fs::write(DEGRADED, next);
}

/// True when the game was degraded by the boot-loop guard.
pub fn is_degraded(pkg: &str) -> bool {
    std::fs::read_to_string(DEGRADED)
        .map(|s| s.lines().any(|l| l.trim() == pkg))
        .unwrap_or(false)
}

/// Called once at daemon boot, after the crash recovery pass. Returns a log
/// line when a marker was found (unclean exit), and degrades the game after the
/// second unclean boot inside the window.
pub fn on_boot() -> Option<String> {
    let raw = std::fs::read_to_string(SESSION_MARKER).ok()?;
    let _ = std::fs::remove_file(SESSION_MARKER);
    let mut it = raw.split_whitespace();
    let pkg = it.next().unwrap_or("").to_string();
    let at: u64 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    if pkg.is_empty() || at == 0 {
        log_line("esports: marker waktu tidak valid, diabaikan");
        return None;
    }

    let prev = std::fs::read_to_string(BOOT_COUNT).unwrap_or_default();
    let mut pit = prev.split_whitespace();
    let prev_count: u32 = pit.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let prev_at: u64 = pit.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    // Only a forward jump inside the boot window counts as a second unclean
    // boot. A backwards clock (NTP, stale journal, duplicated write) resets.
    let diff = at.checked_sub(prev_at);
    let in_window = prev_count > 0
        && prev_at > 0
        && diff.map(|d| d <= BOOT_WINDOW_SECS).unwrap_or(false);
    let count = if in_window { prev_count + 1 } else { 1 };

    if count >= 2 {
        let mut body = std::fs::read_to_string(DEGRADED).unwrap_or_default();
        if !body.lines().any(|l| l.trim() == pkg) {
            if !body.is_empty() && !body.ends_with('\n') {
                body.push('\n');
            }
            body.push_str(&pkg);
            body.push('\n');
            let _ = std::fs::create_dir_all(DIR);
            let _ = std::fs::write(DEGRADED, body);
        }
        let _ = std::fs::remove_file(BOOT_COUNT);
        let msg = format!(
            "esports: {} tidak menutup sesi bersih {}x, diturunkan ke PERFORMANCE",
            pkg, count
        );
        log_line(&msg);
        return Some(msg);
    }

    let _ = std::fs::write(BOOT_COUNT, format!("{} {}", count, at));
    let msg = format!(
        "esports: sesi {} tidak ditutup bersih (boot ke-{}, dipantau)",
        pkg, count
    );
    log_line(&msg);
    Some(msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cool() -> Temps {
        Temps { big: 70000, little: 65000, g3d: 60000, isp: 50000, ac: 40000, battery: 38000 }
    }

    const GPU_TABLE: &[u32] = &[260000, 338000, 385000, 455000, 546000, 572000, 683000, 764000, 839000, 949000, 1053000];
    const LITTLE_TABLE: &[u32] = &[1742000, 1638000, 1534000, 1456000, 1326000, 1222000, 1118000, 1053000, 910000, 806000, 702000];
    const BIG_TABLE: &[u32] = &[2314000, 2210000, 2184000, 2080000, 1976000, 1898000, 1768000, 1664000, 1508000, 1456000, 1352000, 1248000, 1144000, 1040000];

    #[test]
    fn ladder_is_hardware_valid_and_monotonic() {
        for l in LEVELS.iter() {
            assert!(l.gpu_min <= l.gpu_max, "gpu min>max {:?}", l);
            assert!(l.cpu0_min <= l.cpu0_max, "cpu0 min>max {:?}", l);
            assert!(l.cpu4_min <= l.cpu4_max, "cpu4 min>max {:?}", l);
            assert!(GPU_TABLE.contains(&l.gpu_min) && GPU_TABLE.contains(&l.gpu_max));
            assert!(LITTLE_TABLE.contains(&l.cpu0_min) && LITTLE_TABLE.contains(&l.cpu0_max));
            assert!(BIG_TABLE.contains(&l.cpu4_min) && BIG_TABLE.contains(&l.cpu4_max));
        }
        for i in 1..LEVELS.len() {
            assert!(LEVELS[i].gpu_max <= LEVELS[i - 1].gpu_max);
            assert!(LEVELS[i].cpu0_max <= LEVELS[i - 1].cpu0_max);
            assert!(LEVELS[i].cpu4_max <= LEVELS[i - 1].cpu4_max);
            assert!(LEVELS[i].gpu_min <= LEVELS[i - 1].gpu_min);
        }
        assert_eq!(LEVELS[0].gpu_max, 1053000);
        assert_eq!(LEVELS[0].cpu4_max, 2314000);
    }

    #[test]
    fn single_hot_sample_does_not_drop() {
        let mut c = Ctrl::new();
        let mut t = cool();
        t.big = 83000;
        assert_eq!(c.decide(0, &t, 0), Decision::Hold);
        assert_eq!(c.level(), 0);
    }

    #[test]
    fn two_hot_samples_drop_one_rung() {
        let mut c = Ctrl::new();
        let mut t = cool();
        t.big = 83000;
        assert_eq!(c.decide(0, &t, 0), Decision::Hold);
        assert_eq!(c.decide(250, &t, 0), Decision::Apply(1));
        assert_eq!(c.level(), 1);
    }

    #[test]
    fn climbs_only_after_six_seconds_cool() {
        let mut c = Ctrl::new();
        let t = cool();
        // Force one rung down first.
        let mut hot = cool();
        hot.g3d = 88000;
        c.decide(0, &hot, 0);
        assert_eq!(c.decide(250, &hot, 0), Decision::Apply(1));
        assert_eq!(c.decide(500, &t, 0), Decision::Hold);
        assert_eq!(c.decide(6000, &t, 0), Decision::Hold);
        assert_eq!(c.decide(6499, &t, 0), Decision::Hold);
        assert_eq!(c.decide(6500, &t, 0), Decision::Apply(0));
    }

    #[test]
    fn ipa_drops_two_rungs_on_rising_edge() {
        let mut c = Ctrl::new();
        let t = cool();
        assert_eq!(c.decide(0, &t, 1), Decision::Apply(2));
        assert_eq!(c.level(), 2);
        assert_eq!(c.ipa_events, 1);
        // Still engaged: no immediate second drop.
        assert_eq!(c.decide(250, &t, 1), Decision::Hold);
        // Still engaged after 2 s: one more rung.
        assert_eq!(c.decide(2250, &t, 1), Decision::Apply(3));
        assert_eq!(c.ipa_events, 2);
    }

    #[test]
    fn emergency_on_battery_charger_and_sensor_loss() {
        let mut t = cool();
        t.big = 95000;
        t.g3d = 95000;
        assert_eq!(Ctrl::new().decide(0, &t, 0), Decision::Hold);

        let mut t = cool();
        t.battery = 47000;
        assert!(matches!(Ctrl::new().decide(0, &t, 0), Decision::Emergency(_)));

        let mut t = cool();
        t.ac = 58000;
        assert!(matches!(Ctrl::new().decide(0, &t, 0), Decision::Emergency(_)));

        let mut t = cool();
        t.g3d = 0;
        let mut c = Ctrl::new();
        for i in 0..3 {
            assert_eq!(c.decide(i * 250, &t, 0), Decision::Hold);
        }
        assert!(matches!(c.decide(750, &t, 0), Decision::Emergency(_)));
    }

    #[test]
    fn emergency_moves_to_l4_latches_and_does_not_climb() {
        let mut c = Ctrl::new();
        let mut t = cool();
        t.battery = EMERGENCY_BATTERY;
        assert!(matches!(c.decide(0, &t, 0), Decision::Emergency(_)));
        assert_eq!(c.level(), POST_EMERGENCY_LEVEL);
        assert!(c.is_latched());
        assert_eq!(c.emergency_count, 1);

        let cool_t = cool();
        for _ in 0..10 {
            assert!(matches!(c.decide(0, &t, 0), Decision::Emergency(_)));
        }
        assert_eq!(c.emergency_count, 1, "a single incident must not exhaust the rescue budget");
        // While latched, never climb even after the 6 s band.
        let mut now = 250;
        while now < 20000 {
            assert_eq!(c.decide(now, &cool_t, 0), Decision::Hold);
            now += 250;
        }
        assert!(c.is_latched());
        // Cool for 30 s releases the latch, then the 6 s climb clock runs.
        let start = 20000;
        for i in 0..120 {
            let _ = c.decide(start + i * 250, &cool_t, 0);
        }
        assert!(!c.is_latched());
        let mut climbed = false;
        for i in 120..200 {
            if let Decision::Apply(_) = c.decide(start + i * 250, &cool_t, 0) {
                climbed = true;
                break;
            }
        }
        assert!(climbed);
    }

    #[test]
    fn battery_guard_forces_l4_and_blocks_climb() {
        let mut c = Ctrl::new();
        let mut t = cool();
        t.battery = 45000;
        assert_eq!(c.decide(0, &t, 0), Decision::Apply(4));
        assert_eq!(c.level(), 4);
        // Still guard-hot: never climbs.
        let mut now = 250;
        while now < 20000 {
            assert_eq!(c.decide(now, &t, 0), Decision::Hold);
            now += 250;
        }
        assert_eq!(c.level(), 4);
    }

    #[test]
    fn hot_core_steps_down_instead_of_emergency() {
        let mut c = Ctrl::new();
        let mut t = cool();
        t.big = 91000;
        assert_eq!(c.decide(0, &t, 0), Decision::Hold);
        assert_eq!(c.decide(250, &t, 0), Decision::Apply(1));
        assert_eq!(c.emergency_count, 0);
        assert!(!c.is_latched());
    }

    #[test]
    fn boost_for_level_keeps_governors() {
        for idx in 0..LEVELS.len() {
            let b = boost_for_level(idx);
            assert_eq!(b.gpu_gov, "Booster");
            assert_eq!(b.cpu0_gov, "performance");
            assert_eq!(b.cpu4_gov, "performance");
        }
    }
}
