# Secreto Space 0.1.11 (Samsung Galaxy A50)

> **Catatan:** UI aktif adalah WebUI di `module-src/webroot` (dibundel ke
> `hud-app/`). UI native lama (`manager/`) dan eksperimen HUD Zygisk
> (`inproc-hud/`) sudah dihapus dari repo; keduanya masih tersedia di riwayat
> git kalau suatu saat dibutuhkan.

A game space for the Galaxy A50 (SM-A505F/GN, Exynos 9610, Mali-G72 MP3) on GSI
and One UI. KernelSU/Magisk module with a native Rust daemon, a console app and
an in-game overlay.

This module is device locked on purpose. `customize.sh` aborts the install and
`service.sh` refuses to start unless `ro.product.device` is `a50`.

## Features

- **Native Rust daemon (`secretod`)**: low memory footprint, adaptive polling (250 ms in-game, 1 s idle), panic-resilient loop (catch_unwind + poison-recovering locks).
- **Scene-compatible `powercfg.json` contract**: `sh /data/powercfg.sh balance|powersave|performance|fast|auto` switches the global preset from any ecosystem UI.
- **Standby hint**: screen off for 20 s during a session restores stock floors; re-applies the profile when the screen returns.
- **Fail-safe apply**: 3 consecutive apply failures suspend auto-apply instead of fighting the knob in a loop.
- **Safety engine**: readback verification, stock snapshot, automatic rollback on exit or reboot.
- **4-layer game detection**:
  - `config.sh` static list (`GAME_PKGS`)
  - persistent lists (`games.list`, `custom_games.list`, `auto_games.list`)
  - Android `GameManagerService` (`dumpsys game`, `cmd game list-modes`)
  - engine process heuristics (`unity|game|render|glthread|cocos|godot|sdl|egl|vulkan`)
- **Installed-only library**: only games still installed by `pm list packages -3` are listed.
- **Per-game presets** (GPU floor, CPU little min, CPU big min):
  - `BATTERY`: GPU Dynamic 260 MHz, CPU0 702 MHz, CPU4 1.04 GHz
  - `BALANCED`: GPU Booster 455 MHz, CPU0 910 MHz, CPU4 1.352 GHz
  - `PERFORMANCE`: GPU Booster 572 MHz, CPU0 1.118 GHz, CPU4 1.664 GHz
  - `ESPORTS`: GPU Booster 683 MHz, CPU0 1.534 GHz, CPU4 1.768 GHz (ceiling capped at 1.898 GHz)
- **Auto BBR**: TCP congestion control switched during online sessions.
- **Auto-bypass charging (per game)**: optional toggle per game; while the game session is active the daemon pauses battery charging (`charging_enabled=0`) so the phone runs straight from the charger and stays cooler. Ownership is tracked in `bypass_owned` so it only re-enables charging it paused itself and never undoes a manual bypass.
- **In-game bubble and side panel**: snaps to the nearest edge, opens a cockpit with
  real FPS, GPU/CPU clocks, BBR, battery, quick actions and the preset switcher.
- **Honest telemetry**: FPS comes from SurfaceFlinger `--timestats` per layer, with
  `gfxinfo framestats` as the fallback only when the package has no layer at all. A reused
  reading carries its real age, and a window with no new frames reports nothing instead of
  a cumulative average.
- **Game sessions**: a session starts when a game comes forward, sleeps the user apps you
  do not need, and reports duration, average FPS, session-wide 1% low, jank against the
  game's own frame cadence, peak temperature and battery. Every slept app is journaled
  first, so a crash, reboot or uninstall restores its original app-op mode.
  Missing data shows `--`, never a fabricated number.
- **Session history**: the last 10 sessions per game, with a preset suggestion once three
  runs of five minutes or more show a drop of more than 8% from the best run.
- **Render scale (experimental)**: 720p or 900p while a game runs, applied through
  `wm size`, journaled, and always reset on exit, reboot or uninstall. Native by default.
- **Capability probe**: the System tab shows what the ROM really supports (GSI or One UI,
  GOS, sleep primitive, `wm size`, cpuset, root, SELinux) instead of pretending.
- **Four tabs**: Games, Session, Policy, System, with a compact dark console layout.
- **Quick Settings tile**: one tap toggles/shows the HUD status and opens the console.
- **Render scale defaults**: `BALANCED` starts at 720p; per-game overrides still win.
- **Wide thermal hysteresis**: warn 87C, recover 82C, critical 92C, plus a latched
  gradient forecast (80C in, 77C out, capped at 95C) that logs only on entry.
- **Native foreground detection**: probes the `getFocusedRootTaskInfo` transaction
  code at startup instead of trusting one hardcoded value; the API 36 GSI uses 32.
  Falls back to `dumpsys` only when no candidate answers.
- **Session export**: per-second CSV plus atomic JSON summary (30 s minimum), 30-session
  / 20 MiB retention, filename in local time, `-1` for missing values, and recovery of
  an interrupted recording into an `incomplete:true` export.
- **Session chart**: the Export view draws an in-console FPS / temperature / battery chart from the session CSV instead of only downloading the file.
- **Safer sleep defaults**: OTP, messaging and payment apps are whitelisted on first
  run; the list stays editable from the console.

## Requirements

- Samsung Galaxy A50 (`a50`). Other devices are rejected at install time.
- KernelSU or Magisk with root.
- Android 11 or newer. Tested on a GSI build, API 36.

## Build and deploy

### One command

```powershell
powershell -ExecutionPolicy Bypass -File .\deploy-device.ps1
```

Builds the ARM daemon, builds and signs the APK, packages the ZIP, installs the
APK as a user app, replaces the daemon and webroot inside the module on the
device, restarts the watchdog, checks `list_games`, and relaunches the app.

Deploy without rebuilding:

```powershell
powershell -ExecutionPolicy Bypass -File .\deploy-device.ps1 -SkipBuild
```

### Manual steps

```powershell
# 1. Compile the native binary (Android target, plain cargo build fails on Windows)
cd secretod
cargo build --release --target aarch64-linux-android
Copy-Item target\aarch64-linux-android\release\secretod ..\module-src\bin\secretod -Force

# 2. Build and sign the APK (also syncs it into module-src for the ZIP)
cd ..
powershell -ExecutionPolicy Bypass -File .\build-hud-apk.ps1

# 3. Package the module ZIP
python make-zip.py
```

Install the latest `SecretoSpace-v0.2.2-A50.zip` from [Releases](https://github.com/nangningtung/frameboost-v2/releases) through KernelSU or Magisk Manager.
`deploy-device.ps1` is faster for day-to-day updates and needs root ADB (`su`).
The ZIP name and the APK version are read from `module-src/module.prop`, so a
release bump is a one-file edit.

## Uninstalling

Remove the module in KernelSU/Magisk Manager. `uninstall.sh` runs during
post-fs-data, so it only does what is safe before the system is up: it stops the
watchdog, asks the daemon to restore stock with a 10 s grace period, then writes
the saved (or A50 default) clocks, governors, TCP congestion control, swappiness
and VM pressure itself if the daemon was already gone.

Anything that needs the settings, window or package services (`wm size reset`,
`settings put`, `cmd appops`, `pm uninstall`) is written to
`/data/adb/service.d/secreto-space-cleanup.sh`. That one-shot script waits for
`sys.boot_completed`, restores heads-up and brightness in the **system**
namespace, wakes slept apps and removes the app, then deletes itself. Calling
those services directly in `uninstall.sh` blocked boot at the logo on this
device.

Exports and session history are archived to
`/data/adb/secreto_space-backup-<timestamp>.tar.gz` before the data directory is
deleted. The stop marker is excluded from the archive, and if the backup fails
the data directory is kept instead.

## Upgrading from FrameBoost 2.x

`customize.sh` copies `game_profiles.json`, `stock_snapshot.json` and the game
lists from `/data/adb/a50_frameboost/` into `/data/adb/secreto_space/`, removes
the old module directory, uninstalls `com.a50.frameboost.hud`, and deletes the
old runtime files. Reboot once after installing so the new module takes over.

## Verification on device

The Rust unit tests are cross-compiled for Android and executed on the phone, not just
`--no-run`:

```powershell
cd secretod
cargo test --no-run --target aarch64-linux-android
# push target/aarch64-linux-android/debug/build/secretod/*/out/secretod-* to the
# device as /data/local/tmp/secretod-tests, chmod 755, then run it there
```

Two end-to-end scripts cover what unit tests cannot:

```powershell
powershell -ExecutionPolicy Bypass -File .\test-recorder.ps1 -Serial <adb-target>
powershell -ExecutionPolicy Bypass -File .\test-retention.ps1 -Serial <adb-target>
```

`test-recorder.ps1` exercises export â†’ short-segment drop â†’ `kill -9` recovery.
`test-retention.ps1` creates 35 exports and checks both the 30-session and 20 MiB caps.
Both restore the device state when they finish. Run `smoke-test.ps1` after deployment.

## Notes

- `sepolicy.rule` ships the four `untrusted_app` IPC rules, matching the real app domain, so the module runs on an enforcing kernel without switching SELinux to permissive.
- The module ships no `system/` payload. `secretod` runs from `$MODDIR/bin/secretod` and `customize.sh` installs the APK as a user app. Mounting `system/` made KernelSU remove the module mid-boot and hang the boot.
- CPU ceilings are written through a no-op-safe path that tolerates the platform's thermal clamp instead of retrying forever.
- Runtime files: `/data/local/tmp/secreto.sock`, `secreto-snapshot.json`, `secretod.log`.
- User data lives in `/data/adb/secreto_space/` and is never overwritten by updates.
- `disabled_games.list` hides games removed from the UI. Clear the file to show them again.
- `docs/game_space_pixel_os_game_launcher_cover.html` is a visual mockup kept for
  reference; it is not shipped in the ZIP.
- GPU floor requests are snapped to `/sys/kernel/gpu/gpu_freq_table`. Samsung rounds
  unsupported values up (475 MHz becomes 546 MHz), so snapping first keeps the
  write, the readback and the drift check identical.
- AstralOptimization 4.0.0 can run at the same time: it owns cpuset, affinity, RT,
  uclamp, WALT and FPSGO, while `secretod` owns cpufreq, GPU, thermal and net. No
  file or knob is shared. It is installed as a KernelSU module on this device; see
  `PROJECT_REPORT.md` section 18 for the post-boot verification and removal steps.
- The console counts as part of an active session: opening it to press Export no longer
  ends the game session. `End session & restore` keeps it ended until Play is used again.
- Full change log and measurements: `PROJECT_REPORT.md`, sections 15 to 18.
