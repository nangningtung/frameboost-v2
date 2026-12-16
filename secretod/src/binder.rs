//! Native Binder foreground detection via libbinder_ndk.so.
//!
//! Replaces the per-tick `dumpsys window displays` fork with a resident
//! `getFocusedRootTaskInfo()` Binder call once per second. The reply parcel is
//! scanned for the first package-like UTF-16 string, which is the activity on
//! screen, and the daemon reads that value instead of spawning a shell.
//!
//! Why no IProcessObserver: registering the observer needs the
//! IActivityManager transaction code, which is not stable across releases and
//! cannot be resolved safely from a raw binder call. The method takes a binder
//! argument, so probing with an empty parcel either fails or matches an
//! unrelated no-argument method; probing a wide code range could invoke real
//! AMS methods. The focused-task getter takes no arguments, is read-only, and
//! is enough for foreground detection at the daemon's 1s cadence, so it is the
//! only call this module makes.
//!
//! Transaction codes are not part of the AIDL contract, so they are hardcoded
//! per release instead of guessed. A wrong code can only make the transaction
//! fail, in which case the daemon keeps using dumpsys.
//!
//! Only the parcel prefix is read. Reading further into the reply crosses the
//! protected binder object region and makes libbinder log `protected data`
//! errors several times per second, so the scan is deliberately bounded.

use std::ffi::{c_void, CStr};
use std::os::raw::c_char;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use crate::sysfs::log_line;

// ---------------------------------------------------------------------------
// FFI types
// ---------------------------------------------------------------------------

type P = *mut c_void;
const UNKNOWN: i32 = i32::MIN;

/// Every libbinder_ndk symbol we touch. Loaded once via dlopen + dlsym.
/// A missing symbol aborts the native path and the daemon falls back to dumpsys.
#[allow(non_snake_case)]
struct Ndk {
    AServiceManager_getService: unsafe extern "C" fn(*const c_char) -> P,
    AIBinder_Class_define:
        unsafe extern "C" fn(*const c_char, unsafe extern "C" fn(P) -> P,
            unsafe extern "C" fn(P), unsafe extern "C" fn(P, u32, P, P) -> i32) -> P,
    AIBinder_associateClass: unsafe extern "C" fn(P, P) -> bool,
    AIBinder_prepareTransaction: unsafe extern "C" fn(P, *mut P) -> i32,
    AIBinder_transact: unsafe extern "C" fn(P, u32, *mut P, *mut P, u32) -> i32,
    AParcel_delete: unsafe extern "C" fn(P),
    AParcel_readInt32: unsafe extern "C" fn(P, *mut i32) -> i32,
    AParcel_readStatusHeader: unsafe extern "C" fn(P, *mut P) -> i32,
    AStatus_isOk: unsafe extern "C" fn(P) -> bool,
    AStatus_getExceptionCode: unsafe extern "C" fn(P) -> i32,
    AStatus_getMessage: unsafe extern "C" fn(P) -> *const c_char,
    AStatus_delete: unsafe extern "C" fn(P),
}

extern "C" {
    fn dlopen(filename: *const c_char, flag: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

const RTLD_NOW: i32 = 2;

/// RootTaskInfo writes the top component near the start of the parcel. Cap the
/// raw read so the scanner never walks into binder object offsets/protected
/// data. 1024 bytes is enough for a package/component plus the fixed header.
const MAX_SCAN_BYTES: usize = 960;
const SCAN_WORDS: usize = MAX_SCAN_BYTES / 4;

fn ndk() -> Option<&'static Ndk> {
    static N: OnceLock<Option<Ndk>> = OnceLock::new();
    N.get_or_init(|| {
        unsafe {
            let mut h = dlopen(c"/system/lib64/libbinder_ndk.so".as_ptr(), RTLD_NOW);
            if h.is_null() {
                h = dlopen(c"libbinder_ndk.so".as_ptr(), RTLD_NOW);
            }
            if h.is_null() {
                log_line("binder: dlopen libbinder_ndk.so failed, staying on dumpsys");
                return None;
            }
            // The handle is never closed: the symbols live for the lifetime of
            // the process and dlclose on a still-referenced library is undefined.

            macro_rules! sym {
                ($name:literal) => {{
                    let p = dlsym(h, concat!($name, "\0").as_ptr() as *const c_char);
                    if p.is_null() {
                        log_line(&format!("binder: missing symbol {}, staying on dumpsys", $name));
                        return None;
                    }
                    p
                }};
            }

            Some(Ndk {
                AServiceManager_getService: std::mem::transmute(sym!("AServiceManager_getService")),
                AIBinder_Class_define: std::mem::transmute(sym!("AIBinder_Class_define")),
                AIBinder_associateClass: std::mem::transmute(sym!("AIBinder_associateClass")),
                AIBinder_prepareTransaction: std::mem::transmute(sym!("AIBinder_prepareTransaction")),
                AIBinder_transact: std::mem::transmute(sym!("AIBinder_transact")),
                AParcel_delete: std::mem::transmute(sym!("AParcel_delete")),
                AParcel_readInt32: std::mem::transmute(sym!("AParcel_readInt32")),
                AParcel_readStatusHeader: std::mem::transmute(sym!("AParcel_readStatusHeader")),
                AStatus_isOk: std::mem::transmute(sym!("AStatus_isOk")),
                AStatus_getExceptionCode: std::mem::transmute(sym!("AStatus_getExceptionCode")),
                AStatus_getMessage: std::mem::transmute(sym!("AStatus_getMessage")),
                AStatus_delete: std::mem::transmute(sym!("AStatus_delete")),
            })
        }
    })
    .as_ref()
}

// ---------------------------------------------------------------------------
// Transaction codes
// ---------------------------------------------------------------------------
//
// IActivityTaskManager.getFocusedRootTaskInfo() takes no arguments and returns
// a RootTaskInfo. Its transaction code is the method's declaration index in
// IActivityTaskManager.aidl (FIRST_CALL_TRANSACTION = 1), which is not part of
// the AIDL contract. AOSP history:
//
//   android12-release  -> 29
//   android13-release  -> 31
//   android14-release  -> 31
//   android15-release  -> 30  (31 is focusTopTask there)
//   android16-release  -> 31
//
// OEM and GSI images can insert a method and shift every later code. The A50
// runs an API 36 GSI where the getter is 32, not 31, so the table is a list of
// candidates instead of one hardcoded value: startup probes them in order and
// keeps the first that returns a package. Only known getter codes are probed.
// A code that takes an argument cannot deserialize an empty parcel, so it fails
// harmlessly and the next candidate is tried.
//
// Android 10 and 11 only have the older getFocusedStackInfo() and are left on
// the dumpsys path; the A50 target is API 36.
fn focused_candidates(sdk: u32) -> &'static [u32] {
    match sdk {
        31 | 32 => &[29, 30, 31, 32],
        33 | 34 => &[31, 32, 30, 29],
        35 => &[30, 31, 32, 29],
        36 => &[32, 31, 30, 29],
        _ => &[],
    }
}

// ---------------------------------------------------------------------------
// Synchronous transactions
// ---------------------------------------------------------------------------

fn call(n: &Ndk, b: P, code: u32, fill: impl FnOnce(P)) -> Option<P> {
    unsafe {
        let (mut i, mut o): (P, P) = (null_mut(), null_mut());
        if (n.AIBinder_prepareTransaction)(b, &mut i) != 0 {
            return None;
        }
        fill(i);
        if (n.AIBinder_transact)(b, code, &mut i, &mut o, 0) != 0 {
            if !o.is_null() {
                (n.AParcel_delete)(o);
            }
            return None;
        }
        let mut sp: P = null_mut();
        let hr = (n.AParcel_readStatusHeader)(o, &mut sp);
        let ok = hr == 0 && !sp.is_null() && (n.AStatus_isOk)(sp);
        if !ok {
            let ec = if sp.is_null() { 0 } else { (n.AStatus_getExceptionCode)(sp) };
            let msg_ptr = if sp.is_null() { null() } else { (n.AStatus_getMessage)(sp) };
            let msg = if msg_ptr.is_null() {
                String::new()
            } else {
                format!(" ({})", CStr::from_ptr(msg_ptr).to_string_lossy())
            };
            log_line(&format!(
                "binder: reply code={} not ok (hr={hr} ec={ec}){msg}",
                code
            ));
        }
        if !sp.is_null() {
            (n.AStatus_delete)(sp);
        }
        if ok {
            Some(o)
        } else {
            (n.AParcel_delete)(o);
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Service acquisition
// ---------------------------------------------------------------------------

unsafe extern "C" fn noop_create(a: P) -> P {
    a
}
unsafe extern "C" fn noop_destroy(_: P) {}
unsafe extern "C" fn noop_tx(_: P, _: u32, _: P, _: P) -> i32 {
    UNKNOWN
}

fn service(n: &Ndk, name: &CStr, desc: &CStr) -> Option<P> {
    unsafe {
        let cl = (n.AIBinder_Class_define)(desc.as_ptr(), noop_create, noop_destroy, noop_tx);
        if cl.is_null() {
            return None;
        }
        let b = (n.AServiceManager_getService)(name.as_ptr());
        if b.is_null() {
            return None;
        }
        if !(n.AIBinder_associateClass)(b, cl) {
            return None;
        }
        Some(b)
    }
}

// ---------------------------------------------------------------------------
// Foreground state cell
// ---------------------------------------------------------------------------

/// The package the system believes is in the foreground, updated by the poller.
static FOREGROUND: Mutex<String> = Mutex::new(String::new());
static FOREGROUND_TS: OnceLock<Mutex<std::time::Instant>> = OnceLock::new();
static NATIVE_OK: AtomicBool = AtomicBool::new(false);
static ATM_BINDER: OnceLock<usize> = OnceLock::new();
static FOCUSED_CODE: OnceLock<u32> = OnceLock::new();

fn fg_ts() -> &'static Mutex<std::time::Instant> {
    FOREGROUND_TS.get_or_init(|| Mutex::new(std::time::Instant::now()))
}

/// True when the native poller is live and the cached foreground is fresh
/// (under `max_age_ms`). The daemon uses this to decide whether to skip dumpsys.
pub fn foreground_cached(max_age_ms: u64) -> Option<String> {
    if !NATIVE_OK.load(Ordering::Relaxed) {
        return None;
    }
    let ts = fg_ts().lock().ok()?;
    if ts.elapsed().as_millis() as u64 > max_age_ms {
        return None;
    }
    let pkg = FOREGROUND.lock().ok()?.clone();
    // No package seen yet: return None so the dumpsys fallback runs instead of
    // reporting that nothing is in the foreground.
    if pkg.is_empty() {
        None
    } else {
        Some(pkg)
    }
}

/// Record the foreground package from the poller.
fn set_foreground(pkg: &str) {
    if pkg.is_empty() {
        return;
    }
    if let Ok(mut g) = FOREGROUND.lock() {
        *g = pkg.to_string();
    }
    if let Ok(mut t) = fg_ts().lock() {
        *t = std::time::Instant::now();
    }
}

// ---------------------------------------------------------------------------
// Startup + poller
// ---------------------------------------------------------------------------

fn android_sdk() -> u32 {
    static SDK: OnceLock<u32> = OnceLock::new();
    *SDK.get_or_init(|| {
        crate::sysfs::read_file("/system/build.prop")
            .lines()
            .find(|l| l.starts_with("ro.build.version.sdk="))
            .and_then(|l| l.split('=').nth(1))
            .and_then(|v| v.trim().parse().ok())
            .or_else(|| {
                // /system/build.prop may not contain the key on some GSI builds;
                // getprop is the authoritative source.
                crate::sysfs::run_cmd("getprop", &["ro.build.version.sdk"])
                    .parse()
                    .ok()
            })
            .unwrap_or(0)
    })
}

/// Try to start the native poller. Returns true if the native path is usable.
///
/// Call this once at daemon startup. If it fails for any reason (no
/// libbinder_ndk, missing symbols, service unavailable, unexpected reply), it
/// returns false and the daemon keeps using dumpsys.
pub fn try_start() -> bool {
    let sdk = android_sdk();
    let candidates = focused_candidates(sdk);
    if candidates.is_empty() {
        log_line(&format!(
            "binder: no verified focused-task code for sdk={sdk}, staying on dumpsys"
        ));
        return false;
    }

    let Some(n) = ndk() else {
        return false;
    };
    let Some(atm) = service(n, c"activity_task", c"android.app.IActivityTaskManager") else {
        log_line("binder: activity_task service unavailable, staying on dumpsys");
        return false;
    };

    // Probe every candidate until one returns a package-like string. A wrong
    // code either fails the transaction or returns a parcel with no package,
    // and the next candidate is tried. Logging only the winner keeps the boot
    // log short on the (common) first-try hit.
    let mut chosen: Option<(u32, String)> = None;
    for &code in candidates {
        let Some(o) = call(n, atm, code, |_| {}) else {
            continue;
        };
        let bytes = parcel_prefix(n, o);
        unsafe { (n.AParcel_delete)(o) };
        let Some(bytes) = bytes else {
            continue;
        };
        if let Some(pkg) = first_package(&bytes) {
            chosen = Some((code, pkg));
            break;
        }
    }
    let Some((code, pkg)) = chosen else {
        log_line(&format!(
            "binder: no focused-task code answered for sdk={sdk} (tried {candidates:?}), staying on dumpsys"
        ));
        return false;
    };

    if ATM_BINDER.set(atm as usize).is_err() || FOCUSED_CODE.set(code).is_err() {
        log_line("binder: poller already started");
        return false;
    }
    set_foreground(&pkg);
    NATIVE_OK.store(true, Ordering::Relaxed);
    thread::spawn(focused_poller);
    log_line(&format!(
        "binder: native focused-task poller started (code={code} sdk={sdk}), dumpsys idle"
    ));
    true
}

const POLL: Duration = Duration::from_millis(250);

fn focused_poller() {
    loop {
        thread::sleep(POLL);
        if !NATIVE_OK.load(Ordering::Relaxed) {
            continue;
        }
        let Some(n) = ndk() else {
            continue;
        };
        let Some(&atm_us) = ATM_BINDER.get() else {
            continue;
        };
        let Some(&code) = FOCUSED_CODE.get() else {
            continue;
        };
        let atm = atm_us as P;

        // With the screen off the focused task can still be the app behind the
        // keyguard; leave the last known value alone instead of flapping.
        if !screen_on() {
            continue;
        }

        let Some(o) = call(n, atm, code, |_| {}) else {
            continue;
        };
        // Scan only the reply prefix for the first package-like string. RootTaskInfo
        // writes the top activity component before the base intent, so the first
        // match is the app on screen.
        let bytes = parcel_prefix(n, o);
        unsafe { (n.AParcel_delete)(o) };
        let Some(bytes) = bytes else {
            continue;
        };
        if bytes.len() < 8 {
            continue;
        }
        if let Some(pkg) = first_package(&bytes) {
            set_foreground(&pkg);
        }
    }
}

fn screen_on() -> bool {
    crate::powercfg::screen_on()
}

/// Raw payload prefix of a received parcel, bounded by [`SCAN_WORDS`].
///
/// `AParcel_marshal` cannot be used on a received parcel and is not exported
/// before Android 13, so the prefix is read word by word. A word is four bytes
/// whatever AIDL type it belongs to. Crucially, this never reads to exhaustion:
/// continuing past the package string walks through object offsets into the
/// protected binder data region and is what produced the recurring
/// `E/libbinder.Parcel` log spam.
fn parcel_prefix(n: &Ndk, parcel: P) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(MAX_SCAN_BYTES);
    for _ in 0..SCAN_WORDS {
        let mut v = 0i32;
        if unsafe { (n.AParcel_readInt32)(parcel, &mut v) } != 0 {
            break;
        }
        out.extend_from_slice(&v.to_le_bytes());
    }
    (!out.is_empty()).then_some(out)
}

/// The first package-like string in a RootTaskInfo parcel.
///
/// Parcel strings are UTF-16, so every ASCII char is followed by a zero byte.
/// A package name is a run of `[a-zA-Z0-9._]` with at least one dot.
fn first_package(blob: &[u8]) -> Option<String> {
    let mut i = 0;
    while i + 1 < blob.len() {
        if blob[i + 1] != 0 || !is_pkg_char(blob[i]) {
            i += 1;
            continue;
        }
        let start = i;
        let mut j = i;
        while j + 1 < blob.len() && blob[j + 1] == 0 && is_pkg_char(blob[j]) {
            j += 2;
        }
        let text: String = blob[start..j].iter().step_by(2).map(|&c| c as char).collect();
        let pkg = text.split('/').next().unwrap_or_default();
        // A string cut off at the end of the scanned prefix is not trustworthy
        // (e.g. "com.mobile.legends" truncated to "com.mo"). Only accept a
        // string that reached a terminator inside the buffer.
        if j + 1 < blob.len() && is_package(pkg) && !is_intent_marker(pkg) {
            return Some(pkg.to_string());
        }
        i = j.max(i + 1);
    }
    None
}

/// Strings that pass [`is_package`] but are never a foreground package.
///
/// A RootTaskInfo carries `topActivity` first, then the base intent, whose
/// action (`android.intent.action.MAIN`) and extras also look package-like.
/// Skipping them keeps the scanner on the component that is actually on screen.
fn is_intent_marker(s: &str) -> bool {
    s == "android"
        || s.starts_with("android.intent.")
        || s.starts_with("android.os.")
        || s.starts_with("android.permission.")
}

fn is_pkg_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'.' || c == b'_'
}

fn is_package(s: &str) -> bool {
    if !s.contains('.') || s.starts_with('.') || s.ends_with('.') {
        return false;
    }
    s.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
        && s.split('.').all(|p| !p.is_empty())
}

// ---------------------------------------------------------------------------
// Diagnostics
// ---------------------------------------------------------------------------

pub fn status() -> serde_json::Value {
    serde_json::json!({
        "native": NATIVE_OK.load(Ordering::Relaxed),
        "foreground": FOREGROUND.lock().map(|s| s.clone()).unwrap_or_default(),
        "code": FOCUSED_CODE.get().copied().unwrap_or(0),
        "sdk": android_sdk(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(s: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        for c in s.chars() {
            bytes.push(c as u8);
            bytes.push(0);
        }
        bytes
    }

    #[test]
    fn first_package_finds_a_dotted_name() {
        let mut blob = utf16("com.foo.bar");
        blob.extend_from_slice(&[0, 0]);
        assert_eq!(first_package(&blob), Some("com.foo.bar".to_string()));
    }

    #[test]
    fn first_package_rejects_truncated_prefix() {
        assert_eq!(first_package(&utf16("com.mo")), None);
    }

    #[test]
    fn first_package_strips_activity_component() {
        assert_eq!(
            first_package(&utf16("com.foo.bar/.MainActivity")),
            Some("com.foo.bar".to_string())
        );
    }

    #[test]
    fn first_package_skips_intent_actions() {
        // An action can appear before the component in some replies; it must
        // not be mistaken for the foreground package.
        assert_eq!(first_package(&utf16("android.intent.action.MAIN")), None);
        let mut blob = utf16("android.intent.action.MAIN");
        blob.extend_from_slice(&[0, 0]);
        blob.extend_from_slice(&utf16("com.foo.bar"));
        blob.extend_from_slice(&[0, 0]);
        assert_eq!(first_package(&blob), Some("com.foo.bar".to_string()));
    }

    #[test]
    fn is_package_rejects_empty_segments() {
        assert!(!is_package("com."));
        assert!(!is_package(".com"));
        assert!(!is_package("com..bar"));
        assert!(is_package("com.foo.bar"));
    }

    #[test]
    fn is_package_rejects_non_ascii() {
        assert!(!is_package("com.föö.bar"));
        assert!(is_package("com.foo_bar.baz"));
    }

    #[test]
    fn focused_candidates_cover_known_releases() {
        // The API 36 GSI on the A50 exposes the getter at 32, one past AOSP.
        assert_eq!(focused_candidates(36)[0], 32);
        assert_eq!(focused_candidates(34)[0], 31);
        assert_eq!(focused_candidates(32)[0], 29);
        // Android 15 moved the getter; the extra codes are safe fallbacks.
        assert_eq!(focused_candidates(35)[0], 30);
        assert!(focused_candidates(29).is_empty());
    }
}
