## Secreto Space v0.2.0 — AZenith

A clean overhaul by **nangningtung**, built around four pillars: clean design, smooth UX, robust telemetry, and clean code.

### Highlights
- **Telemetry** — live ring-buffer session metrics (avg FPS, 1% low, temperature, battery) exposed via a `telemetry` IPC route.
- **Touch boost** — per-game input profiles (responsive / precise / smooth) for smoother gameplay.
- **HUD M3 restyle** — AZenith design tokens (surface ladder, accent, semantic colors) + Material You theme.
- **WebUI** — AZenith dark tokens, About card, cache-bust v0.2.0.
- **Version alignment** — module, manifest, daemon, and WebUI all aligned to 0.2.0 / 2000.

### Verified
- Daemon: 88/88 unit tests passed on a real Galaxy A50 (SM-A505F, KernelSU).
- APK: signed, targetSdk 36, verified with aapt2 badging.
- ZIP: no BOM, LF shell scripts, ELF aarch64 daemon.

### Install
Flash `SecretoSpace-v0.2.0-A50.zip` via KernelSU or Magisk. Requires a Samsung Galaxy A50 (a50dd).

---
*Author: nangningtung*
