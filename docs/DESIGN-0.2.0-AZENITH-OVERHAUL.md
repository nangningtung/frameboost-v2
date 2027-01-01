# DESIGN 0.2.0 — Secreto Space "AZenith Game Space" Overhaul

Status: **disetujui** ("gas semua, aku ingin clean")
Tanggal: 2027-01-01
Author: nangningtung
Dasar: `docs/UIUX-AZENITH.md` + repo `TouchBoost A50` & `TouchHeal A50` + gap analysis v0.1.13

---

## 1. Visi

Secreto Space v0.2 = **"AZenith Game Space"** — transformasi dari *module + HUD app* menjadi **game space ecosystem** untuk Galaxy A50:

- Bahasa visual **Material 3 Expressive** (AZenith) konsisten di app, overlay, dan WebUI
- **Touch boost native** (integrasi konsep TouchBoost: `input_booster` Samsung)
- **Telemetry dalem** (thermal, dashboard real-time, session stats, automation)
- Arsitektur **clean**: design token terpusat, IPC v2, CI, test parity

Target: complex tapi clean, minimal bug, modern, lightweight, smooth.

---

## 2. Prinsip Desain

1. **Clean** — satu sumber kebenaran untuk token (warna/shape/motion); tidak ada duplikasi nilai.
2. **Game-first** — pengalaman berorientasi game, tapi **portrait phone-first** (A50 = phone portrait; gamepad-first landscape dianggap overkill — dicatat sebagai opsi).
3. **Touch-first** — touch boost jadi citizen kelas satu, bukan add-on.
4. **Telemetry-visible** — setiap klaim "boost" harus bisa dibuktikan angka (FPS, temp, CPU, battery).
5. **Regression-safe** — selector/ID/IPC lama tidak diganti nama; perubahan presentasi di-scope (pelajaran dari UIUX-AZENITH.md §6).
6. **Encoding disiplin** — UTF-8 no BOM, shell script LF (pelajaran v0.1.11).

---

## 3. Empat Pilar

### Pilar 1 — AZenith Design Language (everywhere)
| Komponen | Perubahan |
|---|---|
| **HUD app** | Material 3 Expressive: tonal surface (`surfaceContainerLowest→Highest`), shape 28dp, pill nav animasi (spring), expressive badge (`ModePill`, `RollingCount`), bento card |
| **Overlay HUD** | glass badge, tonal chip, FPS telemetry style AZenith |
| **WebUI** | lanjut Fase B/C UIUX-AZENITH.md (grouped card + segmented tonal); Fase A sudah done (v0.1.13) |
| **Tema** | light / dark / AMOLED via `data-theme` (UIUX-AZENITH.md §4.7) |

### Pilar 2 — Touch Boost Native
- Daemon menulis profil **`input_booster`** Samsung (4 tabel: frekuensi CPU head/tail phase saat sentuh) — konsep dari `TouchBoost A50`.
- **Per-game touch profile**: `Responsive` / `Balanced` / `Battery` (segmented tonal di WebUI).
- Touch sampling + sensitivity tuning (`/sys/class/sec/tsp`).
- Opsional: **watchdog TouchHeal** (`comm_err_count`, heal `mms_ts` via `module_on_master` + refresh `sec_touchscreen`) dilebur ke daemon Secreto Space.

### Pilar 3 — Telemetry Dalem ("bedah" device)
- **Thermal**: `read_thermal` (belum ada di daemon) → thermal profile per game, mitigasi throttle.
- **Dashboard real-time**: CPU/GPU/temp/battery/fps di overlay + chart WebUI (bento).
- **Session stats + history**: recorder sudah ada → surface sebagai chart.
- **Automation**: auto-DND, block notif (`heads_up_cache` sudah ada → extend), rotation lock, brightness per game.

### Pilar 4 — Architecture + Quality
- **IPC protocol v2**: perintah `touch_profile_set`, `thermal_set`, `automation_set`, `dashboard_snapshot` (backward-compatible dengan v1).
- **Design token file**: `tokens.css` (WebUI) + mirror `colors.xml` (HUD app) + overlay.
- **CI GitHub Actions**: build/test/release otomatis (`.github/workflows/`).
- **Test APK**: parity daemon (88 test) — unit test `IpcClient`, `SnapshotReader`, `GameArt`.
- **Multi-device generic mode** (opsional, beyond A50).

---

## 4. Fase Eksekusi

| Fase | Isi | Deliverable |
|---|---|---|
| **1** | Design tokens + HUD app restyle (M3 Expressive) | `tokens.css`, `colors.xml`, restyle app |
| **2** | Touch boost (daemon `input_booster` + per-game touch + UI) | `touch.rs`, IPC v2, segmented control |
| **3** | Telemetry dashboard (thermal, chart, session stats) | `thermal.rs`, `read_thermal`, bento chart |
| **4** | Automation + polish (DND, widget, onboarding, tema) | automation module, widget, light/AMOLED |
| **5** | Quality (CI, test APK, multi-device) | `.github/workflows/`, APK test, generic mode |

---

## 5. Design Tokens (AZenith)

Sumber kebenaran: `module-src/webroot/tokens.css`. Nilai kunci (dark default):

```
surface ladder : #111318 → #181B22 → #1B1F27 → #252A34 → #2D3340
accent         : #A8C7FA (+ container .16/.25, secondary .12)
semantic soft  : ok #34D399 · warn #FBBF24 · crit #F87171
shape          : 28 / 24 / 16 / 12 / pill 999
shadow card    : 0 4px 16px rgba(0,0,0,.25)
motion         : emph cubic-bezier(.2,0,0,1) · spring · 150/280/450ms
font           : Inter (sans) + JetBrains Mono (mono)
```

Tema: `dark` (default) · `amoled` (#000/#0A0A0A) · `light` (accent #4C6FFF untuk kontras).

---

## 6. Touch Boost Spec

- **Node**: `/sys/class/input_booster/` (tabel head/tail phase) + `/sys/class/sec/tsp/` (sampling/sensitivity).
- **Profil**: `Responsive` (freq tinggi) · `Balanced` (mid) · `Battery` (low).
- **Assignment**: per-game via WebUI/app, persist di `powercfg.json` / `games.list`.
- **TouchHeal (opsional)**: watchdog `comm_err_count` (poll 5–10s), heal `module_on_master` + refresh `sec_touchscreen`, cooldown 20s.
- **Safety**: hanya tulis ke node yang terverifikasi; fallback ke default bila node absen; single-instance lock.

---

## 7. Telemetry Spec

- **`read_thermal`**: `/sys/class/thermal/thermal_zone*/temp` (trip point → state).
- **CPU/GPU/net/battery**: `read_cpu`, `read_gpu`, `read_net`, `read_battery` (sudah ada).
- **Dashboard**: overlay HUD (FPS + temp + battery) + WebUI bento chart.
- **Recorder**: session history → chart (waktu main, avg FPS, temp curve).

---

## 8. Arsitektur

- **Daemon modules (Rust)**: `touch.rs`, `thermal.rs`, `automation.rs` (baru) + `detect.rs`/`main.rs` (existing).
- **IPC v2**: command baru di `handle_client`; v1 tetap jalan (backward-compat).
- **Token shared**: `tokens.css` → di-mirror ke `colors.xml` (HUD) + overlay; satu nilai, tiga tempat.
- **CI**: `.github/workflows/build.yml` → `cargo test` + `build-hud-apk.ps1` + `make-zip.py` + `smoke-test.ps1`.

---

## 9. Quality Gates

- Daemon: `cargo test` (88+ → tambah test `touch.rs`/`thermal.rs`/`automation.rs`).
- APK: unit test `IpcClient`, `SnapshotReader`, `GameArt`.
- WebUI: `test-webui.ps1` (43 checks → tambah token/tema checks).
- Smoke: `smoke-test.ps1` di device (version, hash, daemon, WebUI).
- Clean: no BOM, LF script, token konsisten, tidak ada dead code.

---

## 10. Risiko & Mitigasi

| Risiko | Mitigasi |
|---|---|
| CSS global kena `#tab-games` | scope aturan baru ke tab lain / selector baru; diff ditinjau sebelum build |
| IPC v2 breaking | backward-compat: perintah v1 tetap diterima |
| Tulis sysfs touch/thermal | validasi node ada; fallback default; log setiap tulis |
| Profil thermal agresif | default konservatif, user-tunable |
| Tema light kontrasAccent | accent light #4C6FFF (lebih gelap) |
| Cache WebUI stale | `?v=` bump saat deploy |

---

## 11. Keputusan Terbaca (asumsi yang diambil)

1. **Layout**: portrait phone-first dengan token AZenith (gamepad-first landscape = opsi fase lanjutan).
2. **Touch boost**: integrasi **native** ke daemon (bukan module terpisah) — lebih clean, satu IPC.
3. **Scope**: full overhaul 4 pilar, eksekusi bertahap per fase.
4. **Tema**: light/AMOLED masuk Fase 4 (fase lanjutan, sesuai saran UIUX-AZENITH.md).

> Koreksi bila ada yang meleset — sisanya jalan.
