//! Game session engine.
//!
//! A session is the unit the console talks about: it starts when a game comes
//! to the foreground, sleeps the apps the user did not whitelist, and ends with
//! a report plus a guaranteed restore. The journal on disk is written before
//! any app is touched, so a crash or a reboot can always undo the sleep.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::apps;
use crate::fps::FpsReport;
use crate::sysfs::{log_line, read_u32};

const DIR: &str = "/data/adb/secreto_space";
const STATE_PATH: &str = "/data/adb/secreto_space/session.json";
const LIST_PATH: &str = "/data/adb/secreto_space/sleeping.list";
const LAST_PATH: &str = "/data/adb/secreto_space/session_last.json";
const HISTORY_PATH: &str = "/data/adb/secreto_space/session_history.json";

/// Recordings live here. One CSV is appended every second while a recording
/// runs and closed with a JSON summary when it stops, so a killed daemon
/// leaves at most a partial CSV that `recover_exports` can still summarise.
const EXPORT_DIR: &str = "/data/adb/secreto_space/exports";
const CSV_HEADER: &str = "t,fps,ft_avg,jank_pct,cpu_temp,bat_lvl,state\n";

/// The reference recorder drops stints shorter than this: a launcher bounce
/// carries no useful signal and would only rotate the retention window.
const MIN_EXPORT_SECONDS: u64 = 30;
/// Retention is global, like the reference: newest 30 sessions or 20 MB.
const RETENTION_MAX_SESSIONS: usize = 30;
const RETENTION_MAX_BYTES: u64 = 20 * 1024 * 1024;
/// Flush the CSV every few rows instead of every row: cheap on flash, and a
/// crash loses at most this many seconds.
const CSV_FLUSH_ROWS: u64 = 5;

/// Sessions kept per game, and the hard cap across every game.
const HISTORY_PER_GAME: usize = 10;
const HISTORY_MAX: usize = 120;

/// A report needs this much play time before its average FPS is trusted for
/// advice. A 30 second launcher stint says nothing about a preset.
const ADVICE_MIN_SECONDS: u64 = 300;

/// Serialises the sleep batch against wake/recovery. Without it, a session
/// that ends while the batch is still running could be woken and then slept
/// again by the late thread.
static APPLY_LOCK: Mutex<()> = Mutex::new(());

static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);

/// Serialises session starts so two concurrent `start` calls cannot both see
/// "no active session" and interleave their finish/create steps.
static START_LOCK: Mutex<()> = Mutex::new(());

struct Active {
    pkg: String,
    preset: String,
    started_at: u64,
    fps_sum: f64,
    fps_n: u64,
    /// Last few measured FPS windows; used by the thermal floor predictor so
    /// a long session does not average away a fresh stutter.
    fps_recent: VecDeque<f64>,
    /// Frame-time histogram in integer milliseconds, merged from every window
    /// of the session. A session-wide 1% low needs the whole distribution, not
    /// an average of per-window worst frames.
    hist: HashMap<u32, u32>,
    jank: u64,
    frames: u64,
    max_temp_mc: u32,
    battery_start: i32,
    battery_last: i32,
    slept: usize,
    throttle_events: u32,
    /// Live recorder for the current session, if the user has not stopped it.
    /// The CSV is written as samples arrive; the JSON summary is written when
    /// the recording stops.
    rec: Option<Recorder>,
}

/// One live recording segment. Kept separate from the session so the user can
/// stop it mid-session for an early export and start a fresh segment later.
struct Recorder {
    stem: String,
    csv_path: String,
    file: fs::File,
    started_at: u64,
    rows: u64,
    pending: u64,
    /// Per-segment statistics. The session keeps its own copy for the status
    /// card; the export summary must describe only this segment's samples.
    fps_sum: f64,
    fps_n: u64,
    hist: HashMap<u32, u32>,
    jank: u64,
    frames: u64,
    max_temp_mc: u32,
    battery_start: i32,
    battery_last: i32,
}

/// One row of the live CSV export. Built per measurement and written straight
/// to the open file, so a long session never queues samples in memory.
#[derive(Serialize, Clone, Debug)]
pub struct SampleRow {
    /// Seconds since session start.
    pub t_s: u64,
    pub fps: Option<f64>,
    pub frame_time_ms: Option<f64>,
    pub jank_pct: Option<f64>,
    pub temp_c: f64,
    pub battery: i32,
    pub state: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct SessionInfo {
    pub active: bool,
    pub pkg: String,
    pub preset: String,
    pub started_at: u64,
    pub elapsed_s: u64,
    pub slept_apps: usize,
    pub avg_fps: Option<f64>,
    #[serde(default)]
    pub recent_fps: Option<f64>,
    pub p1_low: Option<f64>,
    pub jank_pct: Option<f64>,
    pub max_temp_c: f64,
    /// Whether the live recorder is currently appending a CSV.
    #[serde(default)]
    pub recording: bool,
    /// Stem of the current (or just-stopped) export, for the WebUI.
    #[serde(default)]
    pub export_stem: String,
    /// Rows written in the current segment.
    #[serde(default)]
    pub sample_rows: u64,
}

/// Response for the `session_record` IPC route. Mirrors the reference
/// `record_cmd` start/stop contract, but tied to the game session.
#[derive(Serialize, Clone, Debug, Default)]
pub struct RecordStatus {
    pub status: String,
    pub recording: bool,
    pub stem: String,
    pub samples: u64,
    pub exported: bool,
    pub message: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct SessionReport {
    pub pkg: String,
    pub preset: String,
    pub started_at: u64,
    pub ended_at: u64,
    pub duration_s: u64,
    pub avg_fps: Option<f64>,
    pub p1_low: Option<f64>,
    pub jank_pct: Option<f64>,
    pub max_temp_c: f64,
    pub battery_start: i32,
    pub battery_end: i32,
    pub slept_apps: usize,
    pub reason: String,
    /// Thermal downgrades (WARN or CRIT) that happened during the session.
    #[serde(default)]
    pub throttle_events: u32,
}

#[derive(Serialize)]
struct StoredState<'a> {
    pkg: &'a str,
    preset: &'a str,
    started_at: u64,
    slept: usize,
}

fn epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn battery_pct() -> i32 {
    read_u32("/sys/class/power_supply/battery/capacity") as i32
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Session 1% low: the 99th percentile frame time of the whole session,
/// converted back to FPS. Averaging per-window worst frames instead turns a
/// single loading hitch into a fake 5 FPS session low.
fn p1_low_from(avg: Option<f64>, hist: &HashMap<u32, u32>) -> Option<f64> {
    let total: u64 = hist.values().map(|&c| c as u64).sum();
    if total == 0 {
        return None;
    }
    let threshold = (total as f64 * 0.99).ceil() as u64;
    let mut keys: Vec<u32> = hist.keys().copied().collect();
    keys.sort_unstable();
    let mut accum = 0u64;
    let mut p99_ms = 0u32;
    for ms in keys {
        accum += hist[&ms] as u64;
        if accum >= threshold {
            p99_ms = ms;
            break;
        }
    }
    if p99_ms == 0 {
        return None;
    }
    let v = 1000.0 / p99_ms as f64;
    Some(round1(avg.map_or(v, |a| v.min(a))))
}

fn write_state(a: &Active) {
    let _ = fs::create_dir_all(DIR);
    let body = StoredState {
        pkg: &a.pkg,
        preset: &a.preset,
        started_at: a.started_at,
        slept: a.slept,
    };
    if let Ok(json) = serde_json::to_string(&body) {
        let _ = fs::write(STATE_PATH, json);
    }
}

/// Read the journal and put every app back. Safe to call when there is no
/// journal: it simply does nothing.
fn wake_all() -> usize {
    let _guard = APPLY_LOCK.lock().unwrap();
    let raw = match fs::read_to_string(LIST_PATH) {
        Ok(v) => v,
        Err(_) => return 0,
    };
    let mut n = 0;
    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        let pkg = parts.next().unwrap_or("");
        let prior = parts.next().unwrap_or("default");
        if pkg.contains('.') {
            apps::wake(pkg, prior);
            n += 1;
        }
    }
    let _ = fs::remove_file(LIST_PATH);
    n
}

fn is_active_for(pkg: &str) -> bool {
    ACTIVE
        .lock()
        .unwrap()
        .as_ref()
        .map(|a| a.pkg == pkg)
        .unwrap_or(false)
}

pub fn start(pkg: &str, preset: &str) -> bool {
    if pkg.is_empty() {
        return false;
    }
    let _start_guard = START_LOCK.lock().unwrap();
    let already = {
        let g = ACTIVE.lock().unwrap();
        g.as_ref().map(|a| a.pkg == pkg).unwrap_or(false)
    };
    if already {
        return false;
    }
    finish("switch");

    let started_at = epoch();
    let active = Active {
        pkg: pkg.to_string(),
        preset: preset.to_string(),
        started_at,
        fps_sum: 0.0,
        fps_n: 0,
        fps_recent: VecDeque::new(),
        hist: HashMap::new(),
        jank: 0,
        frames: 0,
        max_temp_mc: 0,
        battery_start: battery_pct(),
        battery_last: battery_pct(),
        slept: 0,
        throttle_events: 0,
        rec: Recorder::create(pkg, started_at),
    };
    write_state(&active);
    log_line(&format!("session: start pkg={} preset={}", pkg, preset));
    *ACTIVE.lock().unwrap() = Some(active);
    // Applies only when this game has a non-native scale configured, and is a
    // no-op otherwise. Doing it here covers both the daemon and a manual start.
    crate::render::apply_for(pkg);
    true
}

/// Journal the plan, then sleep the apps on a worker thread. Planning costs
/// one app-op read per package and applying costs a force-stop per package, so
/// none of it may run on the tick loop: that would freeze thermal handling for
/// seconds right when the game needs it most.
pub fn sleep_background(game: &str) {
    if !apps::enabled() {
        return;
    }
    let game = game.to_string();
    std::thread::spawn(move || {
        let candidates = apps::candidates(&game);
        if candidates.is_empty() {
            return;
        }

        let planned: Vec<(String, String)> = candidates
            .into_iter()
            .map(|p| {
                let prior = apps::prior_mode(&p);
                (p, prior)
            })
            .collect();

        // Journal before the first app-op write. Recovery restores every
        // planned package, including ones the loop never reached.
        let mut body = String::new();
        for (pkg, prior) in &planned {
            body.push_str(pkg);
            body.push(' ');
            body.push_str(prior);
            body.push('\n');
        }
        if let Err(e) = fs::write(LIST_PATH, body) {
            log_line(&format!("session: cannot write sleep journal: {}", e));
            return;
        }

        let _guard = APPLY_LOCK.lock().unwrap();
        let started = Instant::now();
        let mut done = 0;
        for (pkg, _) in &planned {
            if !is_active_for(&game) {
                break;
            }
            apps::sleep(pkg);
            done += 1;
        }

        if done > 0 {
            if let Some(a) = ACTIVE.lock().unwrap().as_mut() {
                if a.pkg == game {
                    a.slept = done;
                    write_state(a);
                }
            }
        } else if !is_active_for(&game) {
            // The session ended while planning, so nothing was applied.
            let _ = fs::remove_file(LIST_PATH);
        }
        apps::log_sleep_summary(done, planned.len(), started.elapsed().as_millis());
    });
}

/// One FPS sample. Only called when the snapshot loop actually measured new
/// frames, so jank percentage is computed from real frame counts.
///
/// `state` is the daemon state label at the time of the sample (e.g. "GAME",
/// "WARN") so the per-sample export can show the thermal state timeline.
pub fn sample(rep: &FpsReport, temp_mc: u32, battery: i32, state: &str) {
    let mut guard = ACTIVE.lock().unwrap();
    let Some(a) = guard.as_mut() else {
        return;
    };
    // A reused reading (`age_ms > 0`) describes a window that was already
    // counted. Only a freshly measured window may enter the session stats,
    // otherwise the same frames are added twice.
    if rep.window_frames > 0 && rep.age_ms == 0 {
        a.frames += rep.window_frames as u64;
        a.jank += rep.jank_count as u64;
        for (ms, cnt) in &rep.hist {
            *a.hist.entry(*ms).or_insert(0) += *cnt;
        }
        if let Some(fps) = rep.fps {
            if fps > 0.0 {
                a.fps_sum += fps;
                a.fps_n += 1;
                a.fps_recent.push_back(fps);
                while a.fps_recent.len() > 10 {
                    a.fps_recent.pop_front();
                }
            }
        }
    }
    a.max_temp_mc = a.max_temp_mc.max(temp_mc);
    a.battery_last = battery;

    // Live recorder row. Only fresh measurements (age_ms == 0) become rows,
    // so the timeline reflects real measurement points and not reused
    // readings between the 1s FPS ticks. The row goes straight to the CSV and
    // never accumulates in memory, matching the reference recorder.
    if rep.age_ms == 0 {
        let now = epoch();
        let jank_pct = if rep.window_frames > 0 {
            Some(round1((rep.jank_count as f64 * 100.0 / rep.window_frames as f64).min(100.0)))
        } else {
            None
        };
        if let Some(rec) = a.rec.as_mut() {
            rec.observe(rep, temp_mc, battery);
            let row = SampleRow {
                t_s: now.saturating_sub(rec.started_at),
                fps: rep.fps,
                frame_time_ms: rep.frame_time_ms,
                jank_pct,
                temp_c: round1(temp_mc as f64 / 1000.0),
                battery,
                state: state.to_string(),
            };
            rec.write_row(&row);
        }
    }
}

/// Called by the daemon whenever it drops a preset because of heat. Counted
/// once per session so the report can say the game was thermally limited.
pub fn note_throttle() {
    if let Some(a) = ACTIVE.lock().unwrap().as_mut() {
        a.throttle_events += 1;
    }
}

/// Package of the running session, if any. Used so "End session" pauses the
/// game that actually had the session rather than whatever is foreground now
/// (the console itself, for example).
pub fn active_pkg() -> Option<String> {
    ACTIVE.lock().unwrap().as_ref().map(|a| a.pkg.clone())
}

pub fn info() -> SessionInfo {
    let guard = ACTIVE.lock().unwrap();
    let Some(a) = guard.as_ref() else {
        return SessionInfo::default();
    };
    let avg = if a.fps_n > 0 {
        Some(round1(a.fps_sum / a.fps_n as f64))
    } else {
        None
    };
    SessionInfo {
        active: true,
        pkg: a.pkg.clone(),
        preset: a.preset.clone(),
        started_at: a.started_at,
        elapsed_s: epoch().saturating_sub(a.started_at),
        slept_apps: a.slept,
        avg_fps: avg,
        recent_fps: if a.fps_recent.is_empty() {
            None
        } else {
            Some(round1(a.fps_recent.iter().sum::<f64>() / a.fps_recent.len() as f64))
        },
        p1_low: p1_low_from(avg, &a.hist),
        jank_pct: if a.frames > 0 {
            Some(round1((a.jank as f64 * 100.0 / a.frames as f64).min(100.0)))
        } else {
            None
        },
        max_temp_c: round1(a.max_temp_mc as f64 / 1000.0),
        recording: a.rec.is_some(),
        export_stem: a.rec.as_ref().map(|r| r.stem.clone()).unwrap_or_default(),
        sample_rows: a.rec.as_ref().map(|r| r.rows).unwrap_or(0),
    }
}

pub fn sleeping_apps() -> Vec<String> {
    fs::read_to_string(LIST_PATH)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .filter(|p| p.contains('.'))
        .map(|p| p.to_string())
        .collect()
}

/// Wake every journaled app but keep the session running. Used by the console
/// when the user wants their apps back without ending the game session.
pub fn wake_now() -> usize {
    let n = wake_all();
    if let Some(a) = ACTIVE.lock().unwrap().as_mut() {
        a.slept = 0;
        write_state(a);
    }
    n
}

pub fn last_report() -> Option<SessionReport> {
    let raw = fs::read_to_string(LAST_PATH).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Every report ever kept, newest first.
pub fn history_all() -> Vec<SessionReport> {
    let raw = match fs::read_to_string(HISTORY_PATH) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

/// Newest first, at most `HISTORY_PER_GAME` reports for one package.
pub fn history(pkg: &str) -> Vec<SessionReport> {
    history_all()
        .into_iter()
        .filter(|r| r.pkg == pkg)
        .take(HISTORY_PER_GAME)
        .collect()
}

/// Keep the newest `HISTORY_PER_GAME` reports per package and the global cap.
/// Pure so the retention rule can be tested without touching the journal.
fn trim_history(mut all: Vec<SessionReport>) -> Vec<SessionReport> {
    let mut per_game: HashMap<String, usize> = HashMap::new();
    all.retain(|r| {
        let seen = per_game.entry(r.pkg.clone()).or_insert(0);
        *seen += 1;
        *seen <= HISTORY_PER_GAME
    });
    all.truncate(HISTORY_MAX);
    all
}

fn append_history(report: &SessionReport) {
    let mut all = history_all();
    all.insert(0, report.clone());
    all = trim_history(all);

    if let Ok(json) = serde_json::to_string_pretty(&all) {
        let _ = fs::write(HISTORY_PATH, json);
    }
}

fn lower_preset(preset: &str) -> &'static str {
    match preset.to_ascii_uppercase().as_str() {
        "ESPORTS" => "Performance",
        "PERFORMANCE" => "Balanced",
        _ => "Battery",
    }
}

/// Honest advice, only when the data supports it: at least three sessions of
/// five minutes or more, and the newest average at least 8% below the best run
/// of the same game. Anything looser is just noise.
fn suggestion_from(reports: &[SessionReport]) -> Option<String> {
    let eligible: Vec<&SessionReport> = reports
        .iter()
        .filter(|r| r.duration_s >= ADVICE_MIN_SECONDS)
        .collect();
    if eligible.len() < 3 {
        return None;
    }
    let latest = eligible.first()?.avg_fps?;
    let best = eligible
        .iter()
        .filter_map(|r| r.avg_fps)
        .fold(0.0_f64, f64::max);
    if best <= 0.0 || latest >= best * 0.92 {
        return None;
    }
    let drop = ((best - latest) / best * 100.0).round() as u32;
    Some(format!(
        "Average FPS is {}% below the best run for this game. Try {} for the next session.",
        drop,
        lower_preset(&eligible[0].preset)
    ))
}

pub fn suggestion(pkg: &str) -> Option<String> {
    suggestion_from(&history(pkg))
}

// ---------------------------------------------------------------------------
// Session recorder / export
// ---------------------------------------------------------------------------

/// Local calendar fields, matching bionic's `struct tm` on 64-bit Android.
#[repr(C)]
struct Tm {
    tm_sec: i32,
    tm_min: i32,
    tm_hour: i32,
    tm_mday: i32,
    tm_mon: i32,
    tm_year: i32,
    tm_wday: i32,
    tm_yday: i32,
    tm_isdst: i32,
    tm_gmtoff: i64,
    tm_zone: *const i8,
}

extern "C" {
    fn localtime_r(timep: *const i64, result: *mut Tm) -> *mut Tm;
    fn mktime(tm: *mut Tm) -> i64;
}

/// `yyyyMMdd_HHmmss` in the device's local timezone, matching the reference
/// recorder. `localtime_r` is used instead of a hardcoded UTC+7 so a device in
/// another timezone still gets a readable, sortable name.
fn stamp_for(epoch_secs: u64) -> String {
    let t = epoch_secs as i64;
    let mut tm: Tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { !localtime_r(&t, &mut tm).is_null() };
    let (y, mo, d, h, mi, s) = if ok {
        (
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
            tm.tm_sec,
        )
    } else {
        utc_parts(epoch_secs)
    };
    format!("{y:04}{mo:02}{d:02}_{h:02}{mi:02}{s:02}")
}

/// Pure UTC fallback for the (unlikely) localtime_r failure.
fn utc_parts(epoch_secs: u64) -> (i32, i32, i32, i32, i32, i32) {
    let days = (epoch_secs / 86_400) as i64;
    let rem = epoch_secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    (
        y as i32,
        m as i32,
        d as i32,
        (rem / 3600) as i32,
        ((rem % 3600) / 60) as i32,
        (rem % 60) as i32,
    )
}

/// Howard Hinnant's days-to-civil algorithm (no leap-year approximation).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Sanitize a package name for use in a filename.
///
/// A dot is only safe between two name characters. Keeping every dot let
/// `../etc/passwd` become `.._etc_passwd`, which still walks out of the export
/// directory on the next `open`. Package dots always sit between name chars,
/// so the stricter rule preserves every real package name.
fn safe_name(pkg: &str) -> String {
    let chars: Vec<char> = pkg.chars().collect();
    chars
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else if c == '.' {
                let name_char = |x: char| x.is_ascii_alphanumeric() || x == '_';
                let prev_ok = i > 0 && name_char(chars[i - 1]);
                let next_ok = i + 1 < chars.len() && name_char(chars[i + 1]);
                if prev_ok && next_ok { '.' } else { '_' }
            } else {
                '_'
            }
        })
        .collect()
}

fn is_stamp(s: &str, len: usize) -> bool {
    s.len() == len && s.chars().all(|c| c.is_ascii_digit())
}

/// `<pkg>_<yyyyMMdd>_<HHmmss>`, with the legacy `<pkg>_<digits>` fallback.
fn pkg_from_stem(stem: &str) -> String {
    let mut parts = stem.rsplitn(3, '_');
    let time = parts.next().unwrap_or("");
    let date = parts.next().unwrap_or("");
    if let Some(head) = parts.next() {
        if is_stamp(time, 6) && is_stamp(date, 8) {
            return head.to_string();
        }
    }
    match stem.rsplit_once('_') {
        Some((head, tail)) if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) => {
            head.to_string()
        }
        _ => stem.to_string(),
    }
}

/// Recover the recording start epoch from the filename (local time → epoch).
fn epoch_from_stem(stem: &str) -> Option<u64> {
    let mut parts = stem.rsplitn(3, '_');
    let time = parts.next()?;
    let date = parts.next()?;
    parts.next()?;
    if !is_stamp(time, 6) || !is_stamp(date, 8) {
        return None;
    }
    let mut tm: Tm = unsafe { std::mem::zeroed() };
    tm.tm_year = date[0..4].parse::<i32>().ok()? - 1900;
    tm.tm_mon = date[4..6].parse::<i32>().ok()? - 1;
    tm.tm_mday = date[6..8].parse::<i32>().ok()?;
    tm.tm_hour = time[0..2].parse::<i32>().ok()?;
    tm.tm_min = time[2..4].parse::<i32>().ok()?;
    tm.tm_sec = time[4..6].parse::<i32>().ok()?;
    tm.tm_isdst = -1;
    let epoch = unsafe { mktime(&mut tm) };
    if epoch > 0 {
        Some(epoch as u64)
    } else {
        None
    }
}

/// JSON summary written when a recording stops. The per-sample timeline is the
/// CSV beside it, so only a row count is duplicated here.
#[derive(Serialize)]
struct ExportPayload<'a> {
    version: u8,
    incomplete: bool,
    summary: &'a SessionReport,
    samples: u64,
}

fn write_json_atomic(path: &str, body: &str) -> std::io::Result<()> {
    let tmp = format!("{path}.tmp");
    fs::write(&tmp, body)?;
    fs::rename(&tmp, path)
}

fn fmt_opt(v: Option<f64>) -> String {
    v.map(|x| round1(x).to_string()).unwrap_or_else(|| "-1".to_string())
}

impl Recorder {
    /// Open a new CSV. The stem is local-time based; if a session started twice
    /// in the same second, bump the timestamp until the file name is free.
    fn create(pkg: &str, requested_start: u64) -> Option<Recorder> {
        if fs::create_dir_all(EXPORT_DIR).is_err() {
            log_line("export: cannot create export dir");
            return None;
        }
        let safe = safe_name(pkg);
        for bump in 0..5u64 {
            let started_at = requested_start.saturating_add(bump);
            let stem = format!("{}_{}", safe, stamp_for(started_at));
            let csv_path = format!("{EXPORT_DIR}/{stem}.csv");
            let json_path = format!("{EXPORT_DIR}/{stem}.json");
            if Path::new(&json_path).exists() {
                continue;
            }
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&csv_path)
            {
                Ok(mut file) => {
                    if file.write_all(CSV_HEADER.as_bytes()).is_err() {
                        let _ = fs::remove_file(&csv_path);
                        return None;
                    }
                    let _ = file.flush();
                    log_line(&format!("export: recording {}", csv_path));
                    return Some(Recorder {
                        stem,
                        csv_path,
                        file,
                        started_at,
                        rows: 0,
                        pending: 0,
                        fps_sum: 0.0,
                        fps_n: 0,
                        hist: HashMap::new(),
                        jank: 0,
                        frames: 0,
                        max_temp_mc: 0,
                        battery_start: battery_pct(),
                        battery_last: battery_pct(),
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    log_line(&format!("export: cannot open {}: {}", csv_path, e));
                    return None;
                }
            }
        }
        None
    }

    /// Mirror the session statistics for this segment only.
    fn observe(&mut self, rep: &FpsReport, temp_mc: u32, battery: i32) {
        if rep.window_frames > 0 && rep.age_ms == 0 {
            self.frames += rep.window_frames as u64;
            self.jank += rep.jank_count as u64;
            for (ms, cnt) in &rep.hist {
                *self.hist.entry(*ms).or_insert(0) += *cnt;
            }
            if let Some(fps) = rep.fps {
                if fps > 0.0 {
                    self.fps_sum += fps;
                    self.fps_n += 1;
                }
            }
        }
        self.max_temp_mc = self.max_temp_mc.max(temp_mc);
        self.battery_last = battery;
    }

    fn write_row(&mut self, row: &SampleRow) {
        let line = format!(
            "{},{},{},{},{},{},{}\n",
            row.t_s,
            fmt_opt(row.fps),
            fmt_opt(row.frame_time_ms),
            fmt_opt(row.jank_pct),
            round1(row.temp_c),
            row.battery,
            row.state,
        );
        if self.file.write_all(line.as_bytes()).is_ok() {
            self.rows += 1;
            self.pending += 1;
            if self.pending >= CSV_FLUSH_ROWS {
                let _ = self.file.flush();
                self.pending = 0;
            }
        }
    }

    fn report(
        &self,
        pkg: &str,
        preset: &str,
        ended_at: u64,
        slept: usize,
        throttle_events: u32,
        reason: &str,
    ) -> SessionReport {
        let avg = if self.fps_n > 0 {
            Some(round1(self.fps_sum / self.fps_n as f64))
        } else {
            None
        };
        SessionReport {
            pkg: pkg.to_string(),
            preset: preset.to_string(),
            started_at: self.started_at,
            ended_at,
            duration_s: ended_at.saturating_sub(self.started_at),
            avg_fps: avg,
            p1_low: p1_low_from(avg, &self.hist),
            jank_pct: if self.frames > 0 {
                Some(round1(
                    (self.jank as f64 * 100.0 / self.frames as f64).min(100.0),
                ))
            } else {
                None
            },
            max_temp_c: round1(self.max_temp_mc as f64 / 1000.0),
            battery_start: self.battery_start,
            battery_end: self.battery_last,
            slept_apps: slept,
            reason: reason.to_string(),
            throttle_events,
        }
    }
}

/// Close the CSV, write the summary JSON atomically, and enforce retention.
/// Returns (stem, rows, exported). Stints below the minimum are discarded.
fn finalize(
    rec: Recorder,
    pkg: &str,
    preset: &str,
    ended_at: u64,
    slept: usize,
    throttle_events: u32,
    reason: &str,
) -> (String, u64, bool) {
    let report = rec.report(pkg, preset, ended_at, slept, throttle_events, reason);
    let Recorder {
        stem,
        csv_path,
        mut file,
        rows,
        ..
    } = rec;
    let _ = file.flush();
    drop(file);

    if rows == 0 || report.duration_s < MIN_EXPORT_SECONDS {
        let _ = fs::remove_file(&csv_path);
        log_line(&format!(
            "export: dropped {} ({} rows, {}s < {}s)",
            stem, rows, report.duration_s, MIN_EXPORT_SECONDS
        ));
        return (stem, rows, false);
    }

    let payload = ExportPayload {
        version: 2,
        incomplete: false,
        summary: &report,
        samples: rows,
    };
    let json_path = format!("{EXPORT_DIR}/{stem}.json");
    let ok = match serde_json::to_string_pretty(&payload) {
        Ok(json) => write_json_atomic(&json_path, &json).is_ok(),
        Err(_) => false,
    };
    if ok {
        apply_retention();
        log_line(&format!(
            "export: wrote {} ({} samples, {}s)",
            json_path, rows, report.duration_s
        ));
    } else {
        log_line(&format!("export: failed to write {}", json_path));
    }
    (stem, rows, ok)
}

/// List finalized exports for a package (or all packages when `pkg` is empty),
/// newest first. Active recordings have no JSON yet and are therefore hidden.
pub fn export_list(pkg: &str) -> Vec<ExportEntry> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(EXPORT_DIR) else {
        return out;
    };
    let prefix = if pkg.is_empty() {
        String::new()
    } else {
        format!("{}_", safe_name(pkg))
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(stem) = name.strip_suffix(".json") else {
            continue;
        };
        if !prefix.is_empty() && !name.starts_with(&prefix) {
            continue;
        }
        let Ok(md) = e.metadata() else {
            continue;
        };
        use std::os::unix::fs::MetadataExt;
        let csv_size = fs::metadata(format!("{EXPORT_DIR}/{stem}.csv"))
            .map(|m| m.len())
            .unwrap_or(0);
        out.push(ExportEntry {
            stem: stem.to_string(),
            pkg: pkg_from_stem(stem),
            size: md.size().saturating_add(csv_size),
            mtime: md.mtime() as u64,
        });
    }
    out.sort_by(|a, b| b.mtime.cmp(&a.mtime));
    out
}

/// Read one export file as a JSON string (summary + sample count). Returns None
/// if the file does not exist or is not valid JSON.
pub fn export_read(stem: &str) -> Option<String> {
    let path = format!("{EXPORT_DIR}/{}.json", safe_name(stem));
    let raw = fs::read_to_string(&path).ok()?;
    // Validate and minify before returning. The export file is pretty-printed,
    // but `IpcClient` reads a single line, so a multi-line reply arrives as
    // just "{" and the WebUI cannot parse it.
    compact_json(&raw)
}

/// Downsampled per-second series for the console's chart. The recorder writes
/// one row per second; a 30 minute session is 1800 rows, which is pointless to
/// ship over a line-based socket, so rows are averaged into at most
/// `SERIES_MAX_POINTS` buckets. Missing values stay `-1` so the UI can skip
/// them instead of drawing a fake zero.
pub fn export_series(stem: &str) -> Option<String> {
    const SERIES_MAX_POINTS: usize = 180;
    let path = format!("{EXPORT_DIR}/{}.csv", safe_name(stem));
    let csv = fs::read_to_string(&path).ok()?;
    let mut lines = csv.lines();
    let header = lines.next().unwrap_or("");
    let names: Vec<&str> = header.split(',').map(|s| s.trim()).collect();
    let col = |n: &str| names.iter().position(|x| *x == n).unwrap_or(usize::MAX);
    let (t_i, fps_i, ft_i, jank_i, temp_i, bat_i, state_i) = (
        col("t"),
        col("fps"),
        col("ft_avg"),
        col("jank_pct"),
        col("cpu_temp"),
        col("bat_lvl"),
        col("state"),
    );
    let mut rows: Vec<(u64, f64, f64, f64, f64, i32, String)> = Vec::new();
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split(',').collect();
        let num = |i: usize| -> f64 {
            cols.get(i)
                .map(|s| s.trim())
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(-1.0)
        };
        let state = cols
            .get(state_i)
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| {
                !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            })
            .unwrap_or_default();
        rows.push((
            num(t_i).max(0.0) as u64,
            num(fps_i),
            num(ft_i),
            num(jank_i),
            num(temp_i),
            num(bat_i) as i32,
            state,
        ));
    }
    if rows.is_empty() {
        return None;
    }
    let bucket = rows.len().div_ceil(SERIES_MAX_POINTS).max(1);
    let severity = |s: &str| match s {
        "CRIT" => 4,
        "WARN" => 3,
        "GAME" => 2,
        "IDLE" => 1,
        _ => 0,
    };
    let mut points = Vec::new();
    for chunk in rows.chunks(bucket) {
        let avg_of = |f: fn(&(u64, f64, f64, f64, f64, i32, String)) -> f64| -> f64 {
            let vals: Vec<f64> = chunk.iter().map(f).filter(|v| *v >= 0.0).collect();
            if vals.is_empty() {
                -1.0
            } else {
                round1(vals.iter().sum::<f64>() / vals.len() as f64)
            }
        };
        let fps = avg_of(|r| r.1);
        let ft = avg_of(|r| r.2);
        let jank = avg_of(|r| r.3);
        let temp = avg_of(|r| r.4);
        let bats: Vec<i32> = chunk.iter().map(|r| r.5).filter(|v| *v >= 0).collect();
        let bat = if bats.is_empty() {
            -1
        } else {
            (bats.iter().sum::<i32>() as f64 / bats.len() as f64).round() as i32
        };
        // The worst thermal state inside the bucket is what the user needs to
        // see; an average would hide a CRIT second.
        let state = chunk
            .iter()
            .map(|r| r.6.as_str())
            .max_by_key(|s| severity(s))
            .unwrap_or("")
            .to_string();
        points.push(serde_json::json!({
            "t": chunk.first().map(|r| r.0).unwrap_or(0),
            "fps": fps,
            "ft": ft,
            "jank": jank,
            "temp": temp,
            "bat": bat,
            "state": state,
        }));
    }
    let duration = rows.iter().map(|r| r.0).max().unwrap_or(0);
    Some(
        serde_json::json!({
            "status": "ok",
            "stem": safe_name(stem),
            "duration_s": duration,
            "samples": rows.len(),
            "points": points,
        })
        .to_string(),
    )
}

/// Parse a JSON document and re-emit it on one line, safe for the line-based
/// IPC channel.
fn compact_json(raw: &str) -> Option<String> {
    let value = serde_json::from_str::<serde_json::Value>(raw).ok()?;
    serde_json::to_string(&value).ok()
}

/// Delete an export file pair (JSON + CSV).
pub fn export_delete(stem: &str) -> bool {
    let safe = safe_name(stem);
    let json = format!("{EXPORT_DIR}/{safe}.json");
    let csv = format!("{EXPORT_DIR}/{safe}.csv");
    let mut removed = false;
    if fs::remove_file(&json).is_ok() {
        removed = true;
    }
    if fs::remove_file(&csv).is_ok() {
        removed = true;
    }
    removed
}

/// Run a retention pass on demand. Exposed for diagnostics and for the
/// on-device stress test; `finalize` and crash recovery call the same rule.
pub fn apply_retention_now() {
    apply_retention();
}

/// Global retention: newest 30 sessions or 20 MB, delete the oldest.
fn apply_retention() {
    let entries = export_list("");
    let mut kept = 0usize;
    let mut bytes = 0u64;
    for e in entries {
        let too_many = kept >= RETENTION_MAX_SESSIONS;
        // `kept > 0` normally protects the newest export from being deleted,
        // but a single export larger than the cap must still go once a newer
        // one has been kept (otherwise the budget can never be enforced).
        let too_big = bytes.saturating_add(e.size) > RETENTION_MAX_BYTES && (kept > 0 || e.size > RETENTION_MAX_BYTES);
        if too_many || too_big {
            let _ = export_delete(&e.stem);
        } else {
            kept += 1;
            bytes = bytes.saturating_add(e.size);
        }
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct ExportEntry {
    pub stem: String,
    pub pkg: String,
    pub size: u64,
    pub mtime: u64,
}

// ---------------------------------------------------------------------------
// Recovery from an interrupted recording
// ---------------------------------------------------------------------------

struct CsvRow {
    t: u64,
    fps: f64,
    jank: f64,
    temp: f64,
    battery: i32,
}

fn parse_csv_rows(csv: &str) -> Vec<CsvRow> {
    let mut lines = csv.lines();
    let header = lines.next().unwrap_or("");
    let names: Vec<&str> = header.split(',').map(|s| s.trim()).collect();
    let col = |n: &str| names.iter().position(|x| *x == n).unwrap_or(usize::MAX);
    let (t_i, fps_i, jank_i, temp_i, bat_i) = (
        col("t"),
        col("fps"),
        col("jank_pct"),
        col("cpu_temp"),
        col("bat_lvl"),
    );
    let mut out = Vec::new();
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split(',').collect();
        let num = |i: usize| -> f64 {
            cols.get(i)
                .map(|s| s.trim())
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(-1.0)
        };
        out.push(CsvRow {
            t: num(t_i).max(0.0) as u64,
            fps: num(fps_i),
            jank: num(jank_i),
            temp: num(temp_i),
            battery: num(bat_i) as i32,
        });
    }
    out
}

/// Rebuild a summary from the per-second rows the live writer left behind.
/// Without the in-memory histogram, 1% low and exact jank are unavailable;
/// the JSON marks itself `incomplete`.
fn report_from_csv(stem: &str, rows: &[CsvRow], duration: u64) -> SessionReport {
    let fps: Vec<f64> = rows.iter().map(|r| r.fps).filter(|v| *v > 0.0).collect();
    let avg = if fps.is_empty() {
        None
    } else {
        Some(round1(fps.iter().sum::<f64>() / fps.len() as f64))
    };
    let jank: Vec<f64> = rows.iter().map(|r| r.jank).filter(|v| *v >= 0.0).collect();
    let max_temp = rows
        .iter()
        .map(|r| r.temp)
        .filter(|v| *v > 0.0)
        .fold(0.0_f64, f64::max);
    let bat: Vec<i32> = rows.iter().map(|r| r.battery).filter(|v| *v >= 0).collect();
    let started_at = epoch_from_stem(stem).unwrap_or(0);
    let pkg = pkg_from_stem(stem);
    // `recover()` summarises orphan CSVs before it removes the session journal,
    // so the journal still knows the preset and how many apps were slept. The
    // CSV alone cannot answer either, which is why the old recovery report had
    // an empty preset and zero slept apps.
    #[derive(Deserialize)]
    struct Journal {
        pkg: String,
        preset: String,
        slept: usize,
    }
    let (preset, slept) = fs::read_to_string(STATE_PATH)
        .ok()
        .and_then(|s| serde_json::from_str::<Journal>(&s).ok())
        .filter(|j| j.pkg == pkg)
        .map(|j| (j.preset, j.slept))
        .unwrap_or_default();
    SessionReport {
        pkg,
        preset,
        started_at,
        ended_at: started_at.saturating_add(duration),
        duration_s: duration,
        avg_fps: avg,
        p1_low: None,
        jank_pct: if jank.is_empty() {
            None
        } else {
            Some(round1(jank.iter().sum::<f64>() / jank.len() as f64))
        },
        max_temp_c: round1(max_temp),
        battery_start: bat.first().copied().unwrap_or(-1),
        battery_end: bat.last().copied().unwrap_or(-1),
        slept_apps: slept,
        reason: "recovered".to_string(),
        throttle_events: 0,
    }
}

/// Startup-only: turn orphan CSVs (daemon killed mid-recording) into summaries.
pub fn recover_exports() -> usize {
    let Ok(rd) = fs::read_dir(EXPORT_DIR) else {
        return 0;
    };
    let mut fixed = 0usize;
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(stem) = name.strip_suffix(".csv") else {
            continue;
        };
        let json_path = format!("{EXPORT_DIR}/{stem}.json");
        if Path::new(&json_path).exists() {
            continue;
        }
        let csv_path = format!("{EXPORT_DIR}/{stem}.csv");
        let Ok(csv) = fs::read_to_string(&csv_path) else {
            continue;
        };
        let rows = parse_csv_rows(&csv);
        let duration = rows.last().map(|r| r.t.saturating_add(1)).unwrap_or(0);
        if duration < MIN_EXPORT_SECONDS || rows.is_empty() {
            let _ = fs::remove_file(&csv_path);
            continue;
        }
        let report = report_from_csv(stem, &rows, duration);
        let payload = ExportPayload {
            version: 2,
            incomplete: true,
            summary: &report,
            samples: rows.len() as u64,
        };
        if let Ok(json) = serde_json::to_string_pretty(&payload) {
            if write_json_atomic(&json_path, &json).is_ok() {
                fixed += 1;
                log_line(&format!(
                    "export: recovered {} ({} rows, incomplete)",
                    json_path,
                    rows.len()
                ));
            }
        }
    }
    if fixed > 0 {
        apply_retention();
    }
    fixed
}

// ---------------------------------------------------------------------------
// Live recording controls
// ---------------------------------------------------------------------------

pub fn record_start() -> RecordStatus {
    let mut g = ACTIVE.lock().unwrap();
    let Some(a) = g.as_mut() else {
        return RecordStatus {
            status: "idle".to_string(),
            message: "No active session".to_string(),
            ..Default::default()
        };
    };
    if let Some(r) = a.rec.as_ref() {
        return RecordStatus {
            status: "ok".to_string(),
            recording: true,
            stem: r.stem.clone(),
            samples: r.rows,
            message: "Already recording".to_string(),
            ..Default::default()
        };
    }
    match Recorder::create(&a.pkg, epoch()) {
        Some(r) => {
            let stem = r.stem.clone();
            a.rec = Some(r);
            RecordStatus {
                status: "ok".to_string(),
                recording: true,
                stem,
                samples: 0,
                exported: false,
                message: "Recording started".to_string(),
            }
        }
        None => RecordStatus {
            status: "error".to_string(),
            message: "Cannot create export file".to_string(),
            ..Default::default()
        },
    }
}

/// Stop the live recording and write its summary. The game session stays
/// active; this is the WebUI's "Export now".
pub fn record_stop() -> RecordStatus {
    let mut g = ACTIVE.lock().unwrap();
    let Some(a) = g.as_mut() else {
        return RecordStatus {
            status: "idle".to_string(),
            message: "No active session".to_string(),
            ..Default::default()
        };
    };
    let Some(rec) = a.rec.take() else {
        return RecordStatus {
            status: "ok".to_string(),
            recording: false,
            message: "Not recording".to_string(),
            ..Default::default()
        };
    };
    let (stem, rows, exported) = finalize(
        rec,
        &a.pkg,
        &a.preset,
        epoch(),
        a.slept,
        a.throttle_events,
        "record_stop",
    );
    RecordStatus {
        status: "ok".to_string(),
        recording: false,
        stem,
        samples: rows,
        exported,
        message: if exported {
            format!("Exported {} samples", rows)
        } else if rows == 0 {
            "No samples recorded; nothing to export".to_string()
        } else {
            format!(
                "Export skipped: under {}s or write failed (see daemon log)",
                MIN_EXPORT_SECONDS
            )
        },
    }
}

pub fn record_status() -> RecordStatus {
    let g = ACTIVE.lock().unwrap();
    let Some(a) = g.as_ref() else {
        return RecordStatus {
            status: "idle".to_string(),
            message: "No active session".to_string(),
            ..Default::default()
        };
    };
    match a.rec.as_ref() {
        Some(r) => RecordStatus {
            status: "ok".to_string(),
            recording: true,
            stem: r.stem.clone(),
            samples: r.rows,
            message: "Recording".to_string(),
            ..Default::default()
        },
        None => RecordStatus {
            status: "ok".to_string(),
            recording: false,
            message: "Recording stopped".to_string(),
            ..Default::default()
        },
    }
}

pub fn finish(reason: &str) -> Option<SessionReport> {
    let mut active = ACTIVE.lock().unwrap().take()?;
    // Touch settings are per-session too; restore the captured originals on
    // every exit path (idle, emergency, daemon stop), not just idle.
    crate::input_booster::release();
    // Only re-enables charging when this daemon paused it for auto-bypass; a
    // manual bypass is left untouched.
    let _ = crate::bypass::release();
    let slept = wake_all();
    crate::render::restore();
    let ended_at = epoch();
    let avg = if active.fps_n > 0 {
        Some(round1(active.fps_sum / active.fps_n as f64))
    } else {
        None
    };

    let report = SessionReport {
        pkg: active.pkg.clone(),
        preset: active.preset.clone(),
        started_at: active.started_at,
        ended_at,
        duration_s: ended_at.saturating_sub(active.started_at),
        avg_fps: avg,
        p1_low: p1_low_from(avg, &active.hist),
        jank_pct: if active.frames > 0 {
            Some(round1((active.jank as f64 * 100.0 / active.frames as f64).min(100.0)))
        } else {
            None
        },
        max_temp_c: round1(active.max_temp_mc as f64 / 1000.0),
        battery_start: active.battery_start,
        battery_end: active.battery_last,
        slept_apps: slept,
        reason: reason.to_string(),
        throttle_events: active.throttle_events,
    };

    if let Ok(json) = serde_json::to_string_pretty(&report) {
        let _ = fs::write(LAST_PATH, json);
    }
    append_history(&report);

    // Close the live recording: flush the CSV, write the summary JSON
    // atomically, and rotate retention. A session shorter than the minimum
    // leaves no export behind.
    if let Some(rec) = active.rec.take() {
        finalize(
            rec,
            &active.pkg,
            &active.preset,
            ended_at,
            slept,
            active.throttle_events,
            reason,
        );
    }

    let _ = fs::remove_file(STATE_PATH);
    log_line(&format!(
        "session: end pkg={} duration={}s slept={} reason={}",
        report.pkg, report.duration_s, report.slept_apps, reason
    ));
    Some(report)
}

/// Boot / crash recovery. Only touches the platform when a journal exists, so
/// a normal daemon restart never fights the user's own settings. Runs the
/// export recovery first: an interrupted recording has no journal, but its
/// partial CSV is still summarised.
pub fn recover() -> Option<String> {
    let recovered = recover_exports();
    let had_journal = fs::metadata(STATE_PATH).is_ok() || fs::metadata(LIST_PATH).is_ok();
    if !had_journal {
        if recovered > 0 {
            let msg = format!("session: recovered {} recording(s)", recovered);
            log_line(&msg);
            return Some(msg);
        }
        return None;
    }
    let woke = wake_all();
    let _ = crate::bypass::release();
    crate::render::restore();
    crate::priority::restore();
    *ACTIVE.lock().unwrap() = None;
    let _ = fs::remove_file(STATE_PATH);
    let restored = crate::rollback::restore_all().unwrap_or_else(|e| format!("restore failed: {}", e));
    let msg = format!("session: recovered {} apps, {}", woke, restored);
    log_line(&msg);
    Some(msg)
}

/// Used by the console to show how many apps would be slept, without doing it.
pub fn preview_candidates(game: &str) -> Vec<String> {
    apps::candidates(game)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hist(pairs: &[(u32, u32)]) -> HashMap<u32, u32> {
        pairs.iter().copied().collect()
    }

    fn report(pkg: &str, duration: u64, avg: f64, preset: &str) -> SessionReport {
        SessionReport {
            pkg: pkg.to_string(),
            preset: preset.to_string(),
            duration_s: duration,
            avg_fps: Some(avg),
            ..Default::default()
        }
    }

    #[test]
    fn p1_low_uses_the_whole_distribution() {
        // One slow frame in a hundred is not the 99th percentile.
        let h = hist(&[(16, 99), (100, 1)]);
        assert_eq!(p1_low_from(None, &h), Some(62.5));
        // Two slow frames are.
        let h = hist(&[(16, 98), (100, 2)]);
        assert_eq!(p1_low_from(None, &h), Some(10.0));
    }

    #[test]
    fn p1_low_never_exceeds_the_average() {
        let h = hist(&[(16, 100)]);
        assert_eq!(p1_low_from(Some(60.0), &h), Some(60.0));
    }

    #[test]
    fn p1_low_needs_real_frames() {
        assert_eq!(p1_low_from(Some(60.0), &HashMap::new()), None);
        assert_eq!(p1_low_from(None, &hist(&[(0, 5)])), None);
    }

    #[test]
    fn history_keeps_ten_per_game() {
        let mut all = Vec::new();
        for i in 0..15 {
            all.push(report("a", i, 60.0, "BALANCED"));
        }
        for i in 0..15 {
            all.push(report("b", i, 60.0, "BALANCED"));
        }
        let kept = trim_history(all);
        assert_eq!(kept.len(), 20);
        assert_eq!(kept.iter().filter(|r| r.pkg == "a").count(), 10);
        assert_eq!(kept.iter().filter(|r| r.pkg == "b").count(), 10);
        // Newest first: the first report of each package survives.
        assert_eq!(kept[0].duration_s, 0);
    }

    #[test]
    fn history_honours_the_global_cap() {
        let mut all = Vec::new();
        for p in 0..20 {
            for i in 0..7 {
                all.push(report(&format!("game{}", p), i, 60.0, "BALANCED"));
            }
        }
        assert_eq!(trim_history(all).len(), HISTORY_MAX);
    }

    #[test]
    fn advice_needs_three_long_sessions() {
        let two = vec![
            report("g", 600, 60.0, "ESPORTS"),
            report("g", 600, 40.0, "BATTERY"),
        ];
        assert_eq!(suggestion_from(&two), None);

        let short = vec![
            report("g", 600, 60.0, "ESPORTS"),
            report("g", 600, 60.0, "ESPORTS"),
            report("g", 299, 30.0, "BATTERY"),
        ];
        assert_eq!(suggestion_from(&short), None, "short stints carry no signal");
    }

    #[test]
    fn advice_fires_only_on_a_real_drop() {
        let dropped = vec![
            report("g", 600, 45.0, "BATTERY"),
            report("g", 600, 58.0, "BALANCED"),
            report("g", 600, 60.0, "ESPORTS"),
        ];
        let msg = suggestion_from(&dropped).expect("a 25% drop must be reported");
        assert!(msg.contains("25%"), "{}", msg);
        assert!(msg.contains("Battery"), "{}", msg);

        let close = vec![
            report("g", 600, 56.0, "BATTERY"),
            report("g", 600, 58.0, "BALANCED"),
            report("g", 600, 60.0, "ESPORTS"),
        ];
        assert_eq!(suggestion_from(&close), None, "7% is inside the noise floor");
    }

    #[test]
    fn rounding_is_one_decimal() {
        assert_eq!(round1(62.44), 62.4);
        assert_eq!(round1(62.45), 62.5);
    }

    #[test]
    fn export_json_is_compacted_to_one_line() {
        let pretty = "{\n  \"version\": 2,\n  \"summary\": {\"duration_s\": 76},\n  \"samples\": 69\n}";
        let out = compact_json(pretty).expect("valid JSON must compact");
        assert_eq!(
            out,
            "{\"samples\":69,\"summary\":{\"duration_s\":76},\"version\":2}"
        );
        assert!(!out.contains('\n'));
        assert!(compact_json("{\"broken\":").is_none());
    }

    #[test]
    fn safe_name_keeps_dots_and_alnum() {
        assert_eq!(safe_name("com.foo.bar"), "com.foo.bar");
        assert_eq!(safe_name("com.foo_bar.baz"), "com.foo_bar.baz");
        // Slashes and other dangerous chars are replaced. A dot only survives
        // between name characters, so no `..` can reach the path builder.
        assert_eq!(safe_name("../etc/passwd"), "___etc_passwd");
        assert_eq!(safe_name(".."), "__");
        assert_eq!(safe_name("a..b"), "a__b");
        assert_eq!(safe_name(".hidden"), "_hidden");
    }

    #[test]
    fn stamp_for_is_a_local_date_time() {
        let s = stamp_for(1_700_000_000);
        let (date, time) = s.split_once('_').expect("stamp must be date_time");
        assert!(is_stamp(date, 8), "date part: {s}");
        assert!(is_stamp(time, 6), "time part: {s}");
    }

    #[test]
    fn pkg_from_stem_keeps_underscores() {
        assert_eq!(
            pkg_from_stem("com.foo_bar_20261203_101500"),
            "com.foo_bar"
        );
        // Legacy numeric stamp stays readable.
        assert_eq!(pkg_from_stem("com.foo_1700000000123"), "com.foo");
        // Anything unexpected is returned verbatim rather than truncated.
        assert_eq!(pkg_from_stem("com.foo_bar"), "com.foo_bar");
    }

    #[test]
    fn csv_uses_the_minus_one_sentinel() {
        let row = SampleRow {
            t_s: 7,
            fps: None,
            frame_time_ms: Some(16.66),
            jank_pct: None,
            temp_c: 42.5,
            battery: 80,
            state: "GAME".to_string(),
        };
        let line = fmt_opt(row.fps);
        assert_eq!(line, "-1");
        assert_eq!(fmt_opt(row.frame_time_ms), "16.7");
        assert_eq!(fmt_opt(row.jank_pct), "-1");
        assert_eq!(round1(row.temp_c), 42.5);
    }

    #[test]
    fn utc_parts_handles_leap_days() {
        // 2024-02-29T00:00:00Z
        assert_eq!(utc_parts(1_709_164_800), (2024, 2, 29, 0, 0, 0));
        // 2026-12-03T00:00:00Z
        assert_eq!(utc_parts(1_796_256_000), (2026, 12, 3, 0, 0, 0));
    }

    #[test]
    fn csv_rows_round_trip_for_recovery() {
        let csv = "t,fps,ft_avg,jank_pct,cpu_temp,bat_lvl,state\n\
                   0,60,-1,-1,40.0,80,GAME\n\
                   1,-1,16.7,5.0,41.5,79,WARN\n";
        let rows = parse_csv_rows(csv);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].fps, 60.0);
        assert_eq!(rows[1].fps, -1.0);
        assert_eq!(rows[1].jank, 5.0);
        assert_eq!(rows[1].battery, 79);
    }
}
