use std::fs;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use crate::apply::{apply_profile, apply_profile_if_drifted, BoostProfile};
use crate::detect::GameDetector;
use crate::esports::{self, Ctrl, Decision};
use crate::net::{apply_bbr, restore_stock_cc};
use crate::profile::{GameProfile, Preset};
use crate::rollback::restore_all;
use crate::sysfs::{log_line, read_u32, run_cmd};

const POLL_MS: u64 = 250;
const DEBOUNCE_MISSES: u32 = 2; // Instant for launcher/system, 2 x 250ms = 500ms for other non-game apps

/// Unity games (e.g. Magic Chess Go Go) recreate their Activity window during
/// intro/loading, causing `mCurrentFocus=null` gaps of 0.5-1 s. An empty
/// foreground while a game is active is a window transition, not a user exit.
/// 6 x 250ms = 1.5 s — longer than any observed Unity recreation gap.
const TRANSITION_MISSES: u32 = 6;

/// Per-preset WARN rung: the ceilings a heated presets drops to. ESPORTS never
/// uses this (its closed-loop ladder owns every step).
fn warn_boost(prof: &GameProfile, raise_floor: bool) -> BoostProfile {
    let (gpu_max, cpu4_max) = match prof.preset.as_str() {
        "BATTERY" => (338000, 1248000),
        "PERFORMANCE" => (839000, 1768000),
        _ => (572000, 1664000), // BALANCED
    };
    let gpu_min = if raise_floor {
        crate::thermal::warn_floor_aware(prof.warn_min, prof.gpu_min, crate::session::info().recent_fps.or(crate::session::info().avg_fps))
    } else {
        prof.warn_min
    };
    BoostProfile {
        name: "WARN".to_string(),
        gpu_gov: prof.gpu_gov.clone(),
        gpu_min,
        gpu_max,
        cpu0_gov: prof.cpu0_gov.clone(),
        cpu4_gov: prof.cpu4_gov.clone(),
        cpu0_min: prof.cpu0_min,
        cpu4_min: prof.cpu4_min,
        cpu0_max: prof.cpu0_max,
        cpu4_max,
    }
}

/// How often the daemon re-checks the platform against the active profile.
/// Samsung resets the GPU/CPU knobs a few seconds after they are written, so
/// this keep-alive is what makes a preset actually stick.
const KEEPALIVE_SECS: u64 = 5;

/// Set by the console's "end session" action. While this matches the
/// foreground package, Secreto stays out of the way so keep-alive cannot
/// re-apply a preset the user just removed.
static PAUSED_PKG: Mutex<String> = Mutex::new(String::new());

pub fn pause_current(pkg: &str) {
    let mut p = PAUSED_PKG.lock().unwrap_or_else(|e| e.into_inner());
    if pkg.is_empty() {
        p.clear();
    } else {
        *p = pkg.to_string();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum DaemonState {
    Idle = 0,
    Game = 1,
    Warn = 2,
    Crit = 3,
}

impl DaemonState {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => DaemonState::Game,
            2 => DaemonState::Warn,
            3 => DaemonState::Crit,
            _ => DaemonState::Idle,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            DaemonState::Idle => "IDLE",
            DaemonState::Game => "GAME",
            DaemonState::Warn => "WARN",
            DaemonState::Crit => "CRIT",
        }
    }
}

pub struct AutoDaemon {
    detector: Arc<RwLock<GameDetector>>,
    state: DaemonState,
    current_game: String,
    miss_count: u32,
    active_profile: Option<GameProfile>,
    last_keepalive: Instant,
    extras_pkg: String,
    apply_fail_streak: u32,
    screen_off_since: Option<Instant>,
    standby_active: bool,
    /// ESPORTS closed-loop controller (recreated every game session).
    ctrl: Option<Ctrl>,
    /// True after an ESPORTS emergency restore: no session/keep-alive apply
    /// until the controller has cooled down, released its latch and climbed
    /// back down the ladder on its own.
    esports_restored: bool,
    /// Boot-loop journal flag: true once this daemon wrote esports.session for
    /// the current game, even if the user switches to another preset mid-session.
    esports_marked: bool,
    started: Instant,
}

impl AutoDaemon {
    pub fn new(detector: Arc<RwLock<GameDetector>>) -> Self {
        Self {
            detector,
            state: DaemonState::Idle,
            current_game: String::new(),
            miss_count: 0,
            active_profile: None,
            last_keepalive: Instant::now(),
            extras_pkg: String::new(),
            apply_fail_streak: 0,
            screen_off_since: None,
            standby_active: false,
            ctrl: None,
            esports_restored: false,
            esports_marked: false,
            started: Instant::now(),
        }
    }

    pub fn tick(&mut self) -> DaemonState {
        // Powercfg contract: consume a pending external mode request and
        // re-apply the profile if the global override changed mid-session.
        if crate::powercfg::consume().is_some() && !self.current_game.is_empty() {
            let fresh = Self::resolve_profile(&self.current_game);
            self.set_active_profile(fresh);
            self.apply_state(self.state);
        }

        let fg = GameDetector::get_foreground_pkg();

        // A manual restore pauses Secreto for this game until it leaves the
        // foreground; otherwise keep-alive would undo the restore in 5s.
        {
            let mut paused = PAUSED_PKG.lock().unwrap_or_else(|e| e.into_inner());
            // The console is the control surface where "End session" is
            // pressed. Clearing the pause just because the user is still
            // looking at the console made the daemon immediately start a new
            // session after every explicit end. A real exit (launcher, another
            // app) still clears it.
            if !paused.is_empty() && *paused != fg && fg != "com.secreto.space" {
                paused.clear();
            }
        }
        let paused = {
            let p = PAUSED_PKG.lock().unwrap_or_else(|e| e.into_inner());
            // A manual end issued from the console must keep the game paused
            // while the console stays in front, otherwise the console
            // exemption below re-arms the session immediately.
            !p.is_empty() && (*p == fg || fg == "com.secreto.space")
        };

        // A paused game drops to Idle on this very tick. Waiting for the
        // debounce would keep `in_game` true for one tick and start a brand
        // new session right after the user ended the last one.
        if paused {
            self.miss_count = DEBOUNCE_MISSES;
            self.current_game.clear();
        }

        let fast_check = {
            let mut det = self.detector.write().unwrap_or_else(|e| e.into_inner());
            det.is_game_fast(&fg)
        };
        let is_game = if paused {
            false
        } else {
            match fast_check {
                Some(val) => val,
                None => self.detector.write().unwrap_or_else(|e| e.into_inner()).is_game(&fg),
            }
        };
        let temp_big = read_u32("/sys/class/thermal/thermal_zone0/temp");

        if is_game {
            self.miss_count = 0;
            if self.current_game != fg {
                self.current_game = fg.clone();
                self.active_profile = Some(Self::resolve_profile(&fg));
                self.ctrl = None;
                self.esports_restored = false;
                crate::telemetry::reset();
            }
        } else {
            // Empty foreground (mCurrentFocus=null) happens during Unity
            // Activity recreation — NOT a user exit. While a game session is
            // active, use a longer debounce so the session survives window
            // transitions. Only clear instantly on a *real* system package
            // (launcher, systemui, etc.), never on empty alone.
            if !self.current_game.is_empty() && fg.is_empty() {
                self.miss_count += 1;
                if self.miss_count >= TRANSITION_MISSES {
                    self.current_game.clear();
                }
            } else if fg == "com.secreto.space" && !self.current_game.is_empty() {
                // The console is this session's own control surface: the
                // Export / Start recording / End session buttons live there.
                // Treating it as a normal third-party app let the short
                // debounce tear the session down the moment the user opened
                // the console, making the export button impossible to use.
                self.miss_count = 0;
            } else if GameDetector::is_system_pkg(&fg) {
                // Real launcher / system UI → instant exit
                self.miss_count = DEBOUNCE_MISSES;
                self.current_game.clear();
            } else {
                // Non-game third-party app (e.g. user opened Settings) → short debounce
                self.miss_count += 1;
                if self.miss_count >= DEBOUNCE_MISSES {
                    self.current_game.clear();
                }
            }
        }

        let in_game = is_game || (self.miss_count < TRANSITION_MISSES && !self.current_game.is_empty());

        // Harmony drift guard: detect another module overwriting knobs we own.
        // Only useful while a game owns knobs. Running it on idle ticks parsed
        // the journal + read every journalled sysfs node every second and kept
        // appending drift markers after restore, needlessly heating the phone.
        if in_game {
            crate::harmony::tick();
        }

        // Live telemetry: one sample per tick while a game session is active,
        // so the HUD can draw real-time charts. The persistent session engine
        // (crate::session) owns disk/history; this is the short live ring.
        if in_game {
            let fps = crate::fps::measure_fps(&fg).fps.unwrap_or(0.0) as f32;
            let battery = read_u32("/sys/class/power_supply/battery/capacity") as f32;
            crate::telemetry::record(crate::telemetry::TelemetrySample {
                timestamp_ms: self.started.elapsed().as_millis() as u64,
                fps,
                cpu_pct: 0.0,
                gpu_pct: 0.0,
                temp_c: temp_big as f32 / 1000.0,
                battery_pct: battery,
            });
        }

        // Preset decides the thermal band. ESPORTS runs the closed-loop ladder
        // below instead of the reactive WARN/CRIT machine, so it never drops
        // just because the SoC warmed up.
        let preset = self
            .active_profile
            .as_ref()
            .map(|p| p.preset.clone())
            .unwrap_or_default();
        let smart = preset.eq_ignore_ascii_case("ESPORTS");
        let th = crate::thermal::Thresholds::for_preset(&preset);

        // Predictive thermal: only while a session is live and the preset
        // opts in (ESPORTS owns its own ladder). Running it while idle fed
        // post-game heat into the model and could latch WARN after the session
        // had already ended.
        let predict_warn = if in_game && th.predictive {
            crate::thermal::predict_early_warn(temp_big, th.warn_on)
        } else {
            false
        };

        // State machine evaluation
        let next_state = if smart {
            if in_game {
                DaemonState::Game
            } else {
                DaemonState::Idle
            }
        } else {
            match self.state {
                DaemonState::Idle => {
                    if in_game {
                        if temp_big >= th.crit_on {
                            DaemonState::Crit
                        } else if temp_big >= th.warn_on || predict_warn {
                            DaemonState::Warn
                        } else {
                            DaemonState::Game
                        }
                    } else {
                        DaemonState::Idle
                    }
                }
                DaemonState::Game => {
                    if !in_game {
                        DaemonState::Idle
                    } else if temp_big >= th.crit_on {
                        DaemonState::Crit
                    } else if temp_big >= th.warn_on || predict_warn {
                        DaemonState::Warn
                    } else {
                        DaemonState::Game
                    }
                }
                DaemonState::Warn => {
                    if !in_game {
                        DaemonState::Idle
                    } else if temp_big >= th.crit_on {
                        DaemonState::Crit
                    } else if temp_big <= th.warn_off && !predict_warn {
                        // The predictive latch must clear too. Early WARN
                        // fires below the off band, so without this guard the
                        // very next tick would drop back to Game and flap.
                        DaemonState::Game
                    } else {
                        DaemonState::Warn
                    }
                }
                DaemonState::Crit => {
                    if !in_game {
                        DaemonState::Idle
                    } else if temp_big <= th.crit_off {
                        DaemonState::Game
                    } else {
                        DaemonState::Crit
                    }
                }
            }
        };

        // Transition actions
        if next_state != self.state {
            log_line(&format!(
                "State transition: {:?} -> {:?} (pkg={}, temp={}mC)",
                self.state, next_state, self.current_game, temp_big
            ));
            if matches!(next_state, DaemonState::Warn | DaemonState::Crit) {
                crate::session::note_throttle();
            }
            self.apply_state(next_state);
            self.state = next_state;
        }

        // Session lifecycle follows the game, not the thermal state, so a game
        // that starts already hot still gets its session and its sleep batch.
        if in_game
            && !paused
            && !self.current_game.is_empty()
            && !(smart && self.esports_restored)
            && self.state != DaemonState::Crit
        {
            let preset = self
                .active_profile
                .as_ref()
                .map(|p| p.preset.clone())
                .unwrap_or_default();
            if crate::session::start(&self.current_game, &preset) {
                crate::session::sleep_background(&self.current_game);
                crate::priority::boost(&self.current_game);
                if smart {
                    if self.ctrl.is_none() {
                        self.ctrl = Some(Ctrl::new());
                    }
                    self.esports_restored = false;
                    self.esports_marked = true;
                    esports::mark_session_active(&self.current_game);
                }
            }
        }

        // Auto-bypass: when this game asks for it and the charger is plugged in,
        // pause charging for the session. Throttled internally and only ever
        // acts once per session; a manual bypass is never claimed.
        if in_game
            && !paused
            && !self.current_game.is_empty()
            && !self.standby_active
            && self.state != DaemonState::Crit
            && !(smart && self.esports_restored)
        {
            crate::bypass::apply_for(&self.current_game);
            crate::input_booster::apply_for(&self.current_game);
        }

        // ESPORTS closed-loop ceiling: one decision per tick while the game is
        // in front. Handles rung moves and emergency restore; an emergency
        // latch keeps the session suppressed until the controller climbs out.
        if in_game && !paused && smart && !self.current_game.is_empty() && !self.standby_active {
            self.esports_tick();
        }

        // Keep the active profile pinned. Samsung's power service reverts the
        // clock knobs a few seconds after they are written, so without this
        // loop a preset only lasts a few seconds.
        if matches!(self.state, DaemonState::Game | DaemonState::Warn)
            && !self.current_game.is_empty()
            && self.last_keepalive.elapsed() >= Duration::from_secs(KEEPALIVE_SECS)
            && !(smart && self.esports_restored)
        {
            self.last_keepalive = Instant::now();
            self.sync_active_profile();
            self.keepalive_apply();
            crate::priority::reapply(&self.current_game);
            self.ensure_hud_running();
        }

        // Clean up current_game if fully dropped to idle
        if self.state == DaemonState::Idle && !in_game {
            self.current_game.clear();
            self.active_profile = None;
            self.extras_pkg.clear();
        }

        // Standby hint (uperf-style): screen off for 20 s during a game ->
        // drop floors to stock; re-apply the profile when the screen returns.
        if in_game && !crate::powercfg::screen_on() {
            let since = *self.screen_off_since.get_or_insert_with(Instant::now);
            if !self.standby_active && since.elapsed() >= Duration::from_secs(20) {
                self.standby_active = true;
                log_line("standby: screen off 20s in-game, restoring stock floors");
                let _ = crate::bypass::release();
                let _ = restore_all();
                crate::priority::restore();
            }
        } else {
            self.screen_off_since = None;
            if self.standby_active {
                self.standby_active = false;
                log_line("standby: screen back on, re-applying profile");
                self.apply_state(self.state);
            }
        }

        self.state
    }

    /// Pick up preset changes made from the WebUI or side panel without
    /// waiting for the game to be restarted.
    fn sync_active_profile(&mut self) {
        let fresh = Self::resolve_profile(&self.current_game);
        let changed = match &self.active_profile {
            Some(cur) => cur.preset != fresh.preset || cur.auto_bbr != fresh.auto_bbr,
            None => true,
        };
        if changed {
            self.set_active_profile(fresh);
        }
    }

    /// Swap the active profile and keep the ESPORTS guard state consistent:
    /// switching out of ESPORTS closes the boot-loop marker cleanly, switching
    /// into ESPORTS mid-session arms the controller and marker.
    fn set_active_profile(&mut self, fresh: GameProfile) {
        let was_smart = self.active_profile.as_ref().map(|p| p.preset == "ESPORTS").unwrap_or(false);
        let now_smart = fresh.preset == "ESPORTS";
        if was_smart && !now_smart {
            esports::clear_session_marker(&self.current_game);
            self.esports_marked = false;
        } else if !was_smart && now_smart && !self.current_game.is_empty() {
            self.esports_marked = true;
            esports::mark_session_active(&self.current_game);
        }
        if was_smart != now_smart {
            self.ctrl = if now_smart { Some(Ctrl::new()) } else { None };
            self.esports_restored = false;
        }
        self.active_profile = Some(fresh);
    }

    /// Resolve the profile for a package, honouring the boot-loop guard: a
    /// game whose ESPORTS session failed to close cleanly twice was degraded.
    fn resolve_profile(pkg: &str) -> GameProfile {
        let prof = GameProfile::for_package(pkg);
        if prof.preset == "ESPORTS" && esports::is_degraded(pkg) {
            log_line(&format!(
                "esports: {} diturunkan ke PERFORMANCE (boot-loop guard)",
                pkg
            ));
            return GameProfile::build(pkg, Preset::Performance, prof.auto_bbr);
        }
        prof
    }

    fn harmony_apply_allowed(&self) -> bool {
        crate::harmony::policy_allows("gpu_freq")
            && crate::harmony::policy_allows("cpu_freq")
    }

    fn apply_profile_gated(&self, boost: &BoostProfile) -> bool {
        if !self.harmony_apply_allowed() {
            log_line("harmony: YIELD, skipping profile apply (domain owned by another module or read_only)");
            return false;
        }
        let rep = apply_profile(boost);
        rep.success
    }

    fn keepalive_apply(&self) {
        if let Some(prof) = &self.active_profile {
            if !self.harmony_apply_allowed() {
                return;
            }
            // ESPORTS: keep-alive pins the controller's current rung.
            if prof.preset == "ESPORTS" {
                let lvl = self.ctrl.as_ref().map(|c| c.level()).unwrap_or(0);
                let boost = esports::boost_for_level(lvl);
                if let Some(rep) = apply_profile_if_drifted(&boost) {
                    if !rep.success {
                        log_line(&format!("keepalive re-apply failed: {:?}", rep.errors));
                    }
                }
                return;
            }
            let th = crate::thermal::Thresholds::for_preset(&prof.preset);
            // FPS-aware floor: when the game is frame-starved (avg FPS < 90%
            // of the panel rate), raise the WARN floor so a thermal dip does
            // not yank clocks down and cause a stutter cascade. Not for ECO
            // (its band is already minimal) or ESPORTS (handled above).
            let base_warn_min = if self.state == DaemonState::Warn {
                prof.warn_min
            } else {
                prof.gpu_min
            };
            let target = if self.state == DaemonState::Warn {
                if th.fps_floor {
                    crate::thermal::warn_floor_aware(prof.warn_min, prof.gpu_min, crate::session::info().recent_fps.or(crate::session::info().avg_fps))
                } else {
                    prof.warn_min
                }
            } else {
                prof.gpu_min
            };
            // Log only when the FPS floor actually raises the knob. Keep-alive
            // runs every 5 s; comparing against the profile constant alone
            // repeated this line for the whole session even once 546 MHz held.
            if self.state == DaemonState::Warn
                && target > base_warn_min
                && crate::sysfs::read_u32(crate::apply::GPU_MIN) != target
            {
                log_line(&format!(
                    "fps floor: WARN gpu_min {} -> {} (frame-starved)",
                    base_warn_min, target
                ));
            }
            // The WARN ceilings must be the throttled ones, not the GAME
            // ceilings: keep-alive re-applies only when a knob drifted, and a
            // drifted governor/min used to drag the full-power GPU and big-core
            // ceilings back up while the SoC was still hot. warn_boost already
            // owns the per-preset WARN ceilings.
            let (gpu_max, cpu0_max, cpu4_max) = if self.state == DaemonState::Warn {
                let warn = warn_boost(prof, th.fps_floor);
                (warn.gpu_max, warn.cpu0_max, warn.cpu4_max)
            } else {
                (prof.gpu_max, prof.cpu0_max, prof.cpu4_max)
            };
            let boost = BoostProfile {
                name: "KEEP".to_string(),
                gpu_gov: prof.gpu_gov.clone(),
                gpu_min: target,
                gpu_max,
                cpu0_gov: prof.cpu0_gov.clone(),
                cpu4_gov: prof.cpu4_gov.clone(),
                cpu0_min: prof.cpu0_min,
                cpu4_min: prof.cpu4_min,
                cpu0_max,
                cpu4_max,
            };
            if let Some(rep) = apply_profile_if_drifted(&boost) {
                if !rep.success {
                    log_line(&format!("keepalive re-apply failed: {:?}", rep.errors));
                }
            }
        }
    }

    /// The HUD process can be killed by an APK install or by the low-memory
    /// killer. While a game is active the daemon restarts its foreground
    /// service only when the app process is actually gone, and pins its
    /// oom_score_adj. We intentionally do not probe SurfaceFlinger layers: a
    /// healthy auto-hidden HUD has no layer while the user is in a non-game
    /// app, which made the old check restart the live service every ~40 s.
    fn ensure_hud_running(&mut self) {
        let pids = crate::priority::pids_of("com.secreto.space");
        if pids.is_empty() {
            self.start_hud_service();
            return;
        }

        for p in &pids {
            let _ = fs::write(format!("/proc/{}/oom_score_adj", p), "-800");
        }
    }

    fn start_hud_service(&self) {
        let _ = run_cmd(
            "am",
            &[
                "start-foreground-service",
                "-n",
                "com.secreto.space/.OverlayService",
            ],
        );
        log_line("HUD overlay missing, restarting service");
    }

    /// ESPORTS closed-loop ceiling: one decision per tick while the game is
    /// in front. The controller owns every clock move; an emergency restore
    /// suppresses session and keep-alive writes until it has cooled, released
    /// its latch and climbed back onto the ladder by itself.
    fn esports_tick(&mut self) {
        let now_ms = self.started.elapsed().as_millis() as u64;
        let temps = crate::thermal::Temps::read_all();
        let ipa = crate::thermal::ipa_engaged_count();
        if self.ctrl.is_none() {
            self.ctrl = Some(Ctrl::new());
        }
        // The controller processes latch cool-down/release before the repeated
        // emergency guard; `esports_restored` is cleared only when a new rung
        // is actually applied (Decision::Apply), not while waiting to climb.
        let (dec, lvl) = match self.ctrl.as_mut() {
            Some(c) => {
                let dec = c.decide(now_ms, &temps, ipa);
                (dec, c.level())
            }
            None => return,
        };

        match dec {
            Decision::Hold => {}
            Decision::Apply(_) => {
                log_line(&format!(
                    "esports: rung L{} (BIG {}mC, G3D {}mC, LITTLE {}mC, IPA {})",
                    lvl, temps.big, temps.g3d, temps.little, ipa
                ));
                self.esports_restored = false;
                let boost = esports::boost_for_level(lvl);
                let _ = self.apply_profile_gated(&boost);
            }
            Decision::Emergency(why) => {
                // First emergency restores stock; repeated decisions while
                // `esports_restored` is already true are a no-op.
                if !self.esports_restored {
                    self.restore_emergency(why);
                }
            }
        }
    }

    /// Bring the whole session back to stock after an ESPORTS emergency.
    fn restore_emergency(&mut self, why: &str) {
        log_line(&format!("esports: EMERGENCY ({}) — restore stok", why));
        self.esports_restored = true;
        crate::session::finish("esports_emergency");
        crate::priority::restore();
        crate::capture::stop_if_recording("thermal_emergency");
        crate::input_booster::release();
        match restore_all() {
            Ok(m) => log_line(&format!("restore: {}", m)),
            Err(e) => log_line(&format!("restore: gagal: {}", e)),
        }
        crate::refresh_heads_up_cache();
    }

    fn apply_state(&mut self, st: DaemonState) {
        match st {
            DaemonState::Idle => {
                self.apply_fail_streak = 0;
                crate::session::finish("idle");
                crate::priority::restore();
                crate::capture::stop_if_recording("session_end");
                crate::input_booster::release();
                match restore_all() {
                    Ok(m) => log_line(&format!("restore: {}", m)),
                    Err(e) => log_line(&format!("restore: gagal: {}", e)),
                }
                crate::refresh_heads_up_cache();
                // Drop the thermal predictor history so the next game starts
                // from a clean gradient baseline.
                crate::thermal::reset();
                self.extras_pkg.clear();
                self.ctrl = None;
                self.esports_restored = false;
                let was_smart = self
                    .active_profile
                    .as_ref()
                    .map(|p| p.preset == "ESPORTS")
                    .unwrap_or(false);
                if was_smart || self.esports_marked {
                    // Clean session close: the boot-loop guard forgives it.
                    let pkg = self.current_game.clone();
                    esports::clear_session_marker(&pkg);
                    self.esports_marked = false;
                }
                if let Some(prof) = self.active_profile.clone() {
                    if prof.auto_bbr {
                        let _ = restore_stock_cc();
                    }
                }
            }
            DaemonState::Game => {
                let Some(prof) = self.active_profile.clone() else {
                    return;
                };
                if prof.preset == "ESPORTS" {
                    let emergency = self.esports_restored
                        || self
                            .ctrl
                            .as_ref()
                            .map(|c| c.is_emergency_active())
                            .unwrap_or(false);
                    if emergency {
                        // Emergency restore is still active (or waiting for the
                        // latch to cool); keep stock clocks, e.g. after a
                        // standby screen-off/on cycle.
                        return;
                    }
                }
                let boost = if prof.preset == "ESPORTS" {
                    // Re-enter the rung the controller is holding (L0 at session
                    // start, or the post-emergency rung after a standby wake).
                    let lvl = self.ctrl.as_ref().map(|c| c.level()).unwrap_or(0);
                    esports::boost_for_level(lvl)
                } else {
                    prof.to_boost("GAME")
                };
                // Fail-safe: after 3 consecutive apply failures, stop fighting
                // the knob and leave stock values until the session ends.
                // Prevents an endless write/read-fail loop from burning I/O.
                if self.apply_fail_streak >= 3 {
                    // suspended; checked again next state transition
                } else {
                    let ok = self.apply_profile_gated(&boost);
                    if ok {
                        self.apply_fail_streak = 0;
                    } else {
                        self.apply_fail_streak += 1;
                        log_line(&format!(
                            "apply: harmony-gated failure {} of 3",
                            self.apply_fail_streak
                        ));
                    }
                }

                // One-shot extras per game session. Running them again on
                // every thermal recovery just adds binder/IO churn.
                if self.extras_pkg != self.current_game {
                    self.extras_pkg = self.current_game.clone();

                    // 1. Anti-stutter RAM & ZRAM: lower swappiness from 130 -> 10 to eliminate kswapd0 thrashing
                    let _ = fs::write("/proc/sys/vm/swappiness", "10");
                    let _ = fs::write("/proc/sys/vm/vfs_cache_pressure", "50");

                    // 2. Gaming DND: block heads-up notifications from popping up over game
                    let _ = run_cmd("settings", &["put", "system", "heads_up_notifications_enabled", "0"]);
                        crate::set_heads_up_cache(true);

                    // 3. Anti-redup: lock brightness to manual mode (prevent palm from covering ambient light sensor)
                    let _ = run_cmd("settings", &["put", "system", "screen_brightness_mode", "0"]);

                    // ponytail: never drop_caches on game launch; causes eMMC I/O stalls and startup freeze
                    // 4. Renice handled by priority::boost at session start and
                    //    priority::reapply at every keep-alive tick — no fork needed here.

                    // 5. Auto-BBR for online titles
                    if prof.auto_bbr {
                        let _ = apply_bbr();
                    }
                }
            }
            DaemonState::Warn => {
                if let Some(prof) = self.active_profile.clone() {
                    // FPS-aware floor in the initial WARN apply too, so the
                    // first throttle does not immediately drop below the
                    // frame-starved floor. Only presets that opt in.
                    let th = crate::thermal::Thresholds::for_preset(&prof.preset);
                    let warn = warn_boost(&prof, th.fps_floor);
                    if self.apply_fail_streak >= 3 {
                        // suspended; leave stock knobs
                    } else {
                        let ok = self.apply_profile_gated(&warn);
                        if ok {
                            self.apply_fail_streak = 0;
                        } else {
                            self.apply_fail_streak += 1;
                            log_line(&format!(
                                "apply warn: harmony-gated failure {} of 3",
                                self.apply_fail_streak
                            ));
                        }
                    }
                }
            }
            DaemonState::Crit => {
                crate::capture::stop_if_recording("thermal_critical");
                // A critical state ends the session too: the display scale, the
                // foreground nice/ionice and the sleeping apps must all come
                // back, not just the clock knobs.
                crate::session::finish("thermal_critical");
                crate::priority::restore();
                let _ = restore_all();
                crate::refresh_heads_up_cache();
            }
        }
    }
}

pub fn spawn_auto_daemon(
    running: Arc<AtomicBool>,
    state_sink: Arc<AtomicU8>,
    game_sink: Arc<RwLock<String>>,
    detector: Arc<RwLock<GameDetector>>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut daemon = AutoDaemon::new(detector);
        let mut idle_streak: u32 = 0;
        while running.load(Ordering::Relaxed) {
            // Panic-resilient tick: the daemon loop is a THREAD inside the
            // same process as the IPC handlers — an uncaught panic here would
            // kill the loop while the watchdog keeps seeing a live pid,
            // leaving presets applied until the next reboot. Swallow the
            // panic, log it, and keep ticking (best effort).
            let st = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                daemon.tick()
            })) {
                Ok(st) => st,
                Err(_) => {
                    log_line("panic: tick gagal, dilewati — daemon tetap hidup");
                    DaemonState::Idle
                }
            };
            state_sink.store(st as u8, Ordering::Relaxed);
            *game_sink.write().unwrap_or_else(|e| e.into_inner()) = daemon.current_game.clone();
            // Adaptive polling: 250 ms while a game is active (snappy state
            // machine), a lazy 1 s when idle to cut dumpsys churn ~4x.
            idle_streak = if matches!(st, DaemonState::Idle) {
                idle_streak.saturating_add(1)
            } else {
                0
            };
            let sleep_ms = if idle_streak >= 20 { 1000 } else { POLL_MS };
            thread::sleep(Duration::from_millis(sleep_ms));
        }
        // Restore stock when daemon shuts down
        crate::session::finish("daemon_stop");
        crate::capture::stop_if_recording("daemon_stop");
        crate::input_booster::release();
        match restore_all() {
            Ok(m) => crate::log_line(&format!("restore: {}", m)),
            Err(e) => crate::log_line(&format!("restore: gagal: {}", e)),
        }
    })
}
