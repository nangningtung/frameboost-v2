## Secreto Space v0.2.2 — Cool after game exit

Patch release by **nangningtung**. Games no longer leave tweaks or background polling behind after you exit: everything returns to stock so the phone cools down.

### Fixes
- **Touch boost now restores original settings on game exit** — before the first boost of a session, the four touch settings are captured to `touch_original.json`; exiting restores the captured values (or deletes keys that were unset) instead of leaving boosted touch settings active. Crash recovery restores a leftover snapshot on daemon start.
- **No more 3-second `settings put` churn** — touch boost is applied once when the profile changes, not rewritten every 3 seconds throughout the game.
- **Restore can no longer be skipped** — `restore_all()` logs its result on idle/emergency/stop, and the `RESTORED_ONCE` latch cannot skip a new session whose snapshot file is missing; every applied boost is marked dirty and guaranteed a restore pass.
- **Idle heat from Harmony drift guard removed** — drift scanning now runs only during an active game and at most once per 5 seconds (was every 250 ms tick), so idle ticks no longer parse the journal or read sysfs nodes in a loop.
- **HUD false restarts removed** — `ensure_hud_running` only restarts the overlay service when the app process is actually gone, not when an auto-hidden HUD has no SurfaceFlinger layer (which previously restarted the service every ~40 s).
- **Hidden overlay polls slower** — auto-hidden HUD foreground poll interval 1000 ms → 1500 ms.
- **AndroidManifest BOM removed**; versions aligned to **0.2.2 / versionCode 2002** across module, daemon, APK, WebUI and tests.

### Verified
- Daemon: **112/112 unit tests passed** on a real Galaxy A50 (SM-A505F, KernelSU).
- End-to-end on A50: launching Mobile Legends applied `precise` touch values `7 / 180 / 1 / 6` and saved the original snapshot; pressing Home restored `5 / 120 / 1 / 8`, deleted the snapshot, and logged `touchboost: released (restored original settings)` + `restore: all knobs restored to stock`.
- APK: signed, targetSdk 36, versionCode 2002 / versionName 0.2.2.
- ZIP: 668,116 bytes, 16 files, no BOM, LF shell scripts, ELF aarch64 daemon.

### Install
Flash `SecretoSpace-v0.2.2-A50.zip` via KernelSU or Magisk. Requires a Samsung Galaxy A50 (a50dd).

---
*Author: nangningtung*
