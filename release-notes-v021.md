## Secreto Space v0.2.1 — Render scale fix

Patch release by **nangningtung**. Fixes the render scale always snapping back to 720p.

### Fixes
- **Render scale "Native" now sticks** — choosing Native stores `"native"` explicitly per game instead of deleting the entry and falling back to the preset default (720p for BATTERY/BALANCED). Extracted a pure `resolve_mode` resolver with unit tests.
- **Render scale UI matches the daemon** — games without an explicit override now show 720p when the preset default is 720p instead of misleadingly showing Native.
- **Touch profiles** — package matching now covers `callofduty` (CODM) and `r3_` (Real Racing 3).
- **Telemetry** — fixed session duration when the first sample timestamp is 0.

### Verified
- Daemon: 109/109 unit tests passed on a real Galaxy A50 (SM-A505F, KernelSU).
- Device: `set_render_scale com.mobile.legends native` persists to `render_scale.json` on the A50.
- APK: signed, targetSdk 36, versionCode 2001 / versionName 0.2.1.
- ZIP: no BOM, LF shell scripts, ELF aarch64 daemon.

### Install
Flash `SecretoSpace-v0.2.1-A50.zip` via KernelSU or Magisk. Requires a Samsung Galaxy A50 (a50dd).

---
*Author: nangningtung*
