# Design: Secreto Space v0.1.13 — Game Space Focus

Date: 2027-01-01
Author: nangningtung
Branch: feat/manager-game-space (base v0.1.12)

## Intent

Upgrade Secreto Space module + HUD app to community-root-app quality: complex, clean, minimal bug, creative, modern, lightweight, smooth. App stays focused on **game space**: detect games, per-game profiles, FPS overlay, background app sleep, guaranteed restore to stock.

## Goals

- Module behaves like top community modules (busybox-ndk, adb-ndk, terminal_systemizer patterns): clean install, multi-rooter support, clean uninstall, manager-readable metadata.
- HUD/WebUI modern: dark AZenith-style look from docs/UIUX-AZENITH.md, smooth, lightweight. Game features unchanged.
- Identitas author **nangningtung** konsisten: module.prop, README, release notes, app about screen.
- Test di TinyDroid emulator dulu, lalu HP asli SM-A505F.

## Non-goals

- Rewrite dari nol. Inkremental di atas v0.1.12.
- Fitur di luar game space (audio mods, dsb) — tidak masuk scope.

## Constraints

- Galaxy A50 (SM-A505F/GN) Android 14, KernelSU root. Module harus refuse install di device lain (sudah ada di customize.sh).
- APK signing butuh JDK (belum ada di mesin) → download JDK 17.
- Daemon Rust cross-compile aarch64 → NDK r30 (zip sudah di TEMP, belum extract).

## Approach (dipilih: inkremental v0.1.13, bukan rewrite)

Alternatif yang ditolak:
1. **Rewrite total** — risiko bug fatal tinggi, buang work v0.1.11–0.1.12 yang sudah terverifikasi device.
2. **Patch kecil saja** — tidak memenuhi "kompleks, modern, community-grade".

Dipilih: **inkremental** — tiga workstream di bawah, tiap satu bisa diverifikasi terpisah.

### Workstream A — Module hardening

- `customize.sh`: deteksi KernelSU / Magisk / APatch + fallback root (su path), pesan error jelas per rooter.
- `module.yaml`: metadata rapi untuk manager (MMRL/FoxMMRL style): id, name, author nangningtung, version, description, minApi.
- `uninstall.sh`: bersihkan daemon, config, log — verified no orphan process.
- `module.prop`: author=nangningtung, description game-space focused.

### Workstream B — HUD app + WebUI modernization

- Terapkan desain AZenith (docs/UIUX-AZENITH.md): dark theme, spacing rapi, transisi smooth.
- Pertahankan: ESPORTS L0 profile, real SurfaceFlinger FPS overlay, per-game profiles, background sleep.
- About screen: identitas "nangningtung" + version.
- APK rebuild versionCode 1013, sign ulang (JDK 17 + apksigner).

### Workstream C — Build/test/release workflow

1. Extract NDK r30 → set linker di .cargo/config.toml.
2. `cargo build --release --target aarch64-linux-android` → copy binary ke module-src/bin/secretod.
3. Download JDK 17 → rebuild/sign APK → taruh di hud-app + module-src.
4. `python make-zip.py` → SecretoSpace-v0.1.13-A50.zip.
5. Install modul di TinyDroid emulator → verifikasi service.sh, daemon, WebUI.
6. Deploy ke SM-A505F asli → smoke-test.ps1 → release GitHub v0.1.13.

## What's left to builder

- Detail visual AZenith (warna, font) — ikut docs/UIUX-AZENITH.md, builder pilih yang konsisten.
- urutan download JDK vs extract NDK — paralel, tidak depends.
- TinyDroid test: kalau emulator tidak支持 module ZIP install, fallback ke direct adb push + manual service.sh run.
