# Secreto Space — Product Requirements Document (PRD)

> **Produk:** Secreto Space (KernelSU/Magisk module + HUD app)
> **Author:** nangningtung
> **Versi PRD:** 1.0 · untuk rilis **v0.2.0 "AZenith"**
> **Device target:** Samsung Galaxy A50 (SM-A505F, codename `a50dd`), Exynos 9610, Android 14, root KernelSU/Magisk

---

## 1. Ringkasan Produk

Secreto Space mengubah Galaxy A50 jadi **game space** yang fokus: mendeteksi game secara otomatis, menerapkan profil performa per-game, menampilkan overlay FPS/telemetry yang ringan, memangkan app latar (background sleep), dan **menjamin kembali ke kondisi stock** saat game selesai. Semua kontrol surfaces lewat WebUI bertema AZenith (dark) + HUD overlay in-game.

Satu kalimat: *"Buka game, performanya naik; tutup game, HP balik normal — tanpa user utak-atik sysfs."*

---

## 2. Masalah

| # | Masalah | Dampak |
|---|---|---|
| P1 | Device mid-range (Exynos 9610) FPS-nya nggak konsisten | Gameplay patah-patah, 1% low jelek |
| P2 | Thermal throttling bikin FPS drop setelah main lama | Suhu naik → performa turun |
| P3 | App latar makan RAM/battery | Battery cepat habis, game foreground kena race |
| P4 | Stock Android nggak expose per-game tuning (touch/thermal) | User harus manual tweak sysfs |
| P5 | Root users mau kontrol tapi nggak mau ngoding | Butuh UI yang jelas + otomatis |

---

## 3. Target Pengguna / Persona

- **P1 — Gamer mid-range (primary):** main Mobile Legends/PUBG/dll di A50, mau FPS stabil + battery awet, nggak mau ribet.
- **P2 — Tinkerer root (secondary):** suka ngATUR touch/thermal/profil sendiri, mau fine-grained control via WebUI.
- **P3 — User casual (tersebut):** install module, biarin otomatis, nggak sentuh setting.

---

## 4. Tujuan & Success Metrics

| Goal | Metric | Target |
|---|---|---|
| G1 — Deteksi game andal | False-positive rate (app non-game ke-add) | < 5% |
| G2 — FPS stabil | Avg FPS & 1% low saat game | 1% low ≥ 80% avg FPS |
| G3 — Thermal management | Suhu puncak saat main | < trip point throttling |
| G4 — Battery efficiency | Background drain saat game aktif | turun vs tanpa sleep |
| G5 — UX clean | Waktu user config dari install → main | < 2 menit |

---

## 5. User Stories

| ID | Story | Acceptance hint |
|---|---|---|
| US1 | Sebagai gamer, game terdeteksi otomatis biar nggak perlu add manual | daemon auto-learn game baru tanpa user input |
| US2 | Sebagai gamer, tiap game punya profil touch (responsive/precise/smooth) | profil ke-persist per pkg, kepakai saat game foreground |
| US3 | Sebagai gamer, ada overlay FPS saat main | HUD floating nampilin FPS + temp + battery |
| US4 | Sebagai user, app latar tertidur biar battery awet | sleeping.list + wake loop jalan |
| US5 | Sebagai user, HP balik stock setelah game | `--restore` on boot, wm_size.journal reset |
| US6 | Sebagai tinkerer, aku bisa atur touch/thermal/profil | WebUI POLICY tab + IPC |
| US7 | Sebagai user, UI dark yang enak dilihat (AZenith) | tokens.css dark default, kontras ok |
| US8 | Sebagai user, remove game beneran ke-remove | remove → disabled_games.list, nggak re-add |

---

## 6. Functional Requirements

| ID | Requirement | Source/Status |
|---|---|---|
| FR-1 | **Game detection** 5-layer (running services, `game list-modes`, package pattern, dll.) → auto-add ke game list | `detect.rs` ✅ |
| FR-2 | **Per-game profile** touch (responsive/precise/smooth) + persist di `powercfg.json`/`games.list` | `input_booster.rs` ✅ |
| FR-3 | **FPS/telemetry overlay** in-game (floating window, `SYSTEM_ALERT_WINDOW`) | `OverlayService` + `overlay_layout.xml` ✅ |
| FR-4 | **Telemetry ring buffer** (avg FPS, 1% low, max/min, duration, CPU/GPU, max temp) + IPC route `telemetry` | `telemetry.rs` ✅ |
| FR-5 | **Background app sleep** (sleeping.list + wake loop) | daemon ✅ |
| FR-6 | **Stock restore** (`--restore` on boot, `wm_size.journal` reset, watchdog single-instance) | service.sh ✅ |
| FR-7 | **WebUI** 4 tab (GAMES/SESSION/POLICY/SYSTEM), AZenith dark | `index.html`/`app.js`/`style.css`/`tokens.css` ✅ |
| FR-8 | **Remove game** → persist ke `disabled_games.list` (nggak re-add) | `detect.rs remove_game` ✅ |
| FR-9 | **Touch boost** native ke daemon (bukan module terpisah) | `input_booster.rs` ✅ |

---

## 7. Non-Functional Requirements

| ID | Requirement | Target |
|---|---|---|
| NFR-1 | **Lightweight** | daemon binary < 1 MB, CPU footprint minimal |
| NFR-2 | **Smooth** | UI/overlay 60fps, no jank |
| NFR-3 | **Minimal bugs** | daemon 88+ unit test, WebUI 43 checks, smoke-test device |
| NFR-4 | **Clean code** | no BOM, LF scripts, no dead code, token konsisten |
| NFR-5 | **Device guard** | tolak install non-A50 (verify di daemon) |
| NFR-6 | **Safe sysfs** | validasi node ada, fallback default, log tiap tulis, single-instance lock |
| NFR-7 | **Backward-compat IPC** | perintah v1 tetap jalan alongside v2 |

---

## 8. Acceptance Criteria (release gate)

- [ ] Daemon cross-compile ke **aarch64 ELF**, `cargo test` pass.
- [ ] APK **signed**, targetSdk 36, aapt2 badging version benar.
- [ ] ZIP: **no BOM** di module.prop, **LF** scripts, **ELF aarch64** daemon, versi align (0.2.0/2000).
- [ ] WebUI render **AZenith tokens**, selector game-tab utuh (`#tab-games`, `#games-list-view`, `#games-container`, carousel, `openGameDetail`).
- [ ] Deploy di **A50 nyata**: daemon jalan, WebUI load, telemetry IPC respond.
- [ ] Author identity `nangningtung` di module.prop + release notes.

---

## 9. Scope v0.2.0 "AZenith" (4 Pilar)

| Pilar | Isi |
|---|---|
| **Clean design** | AZenith design tokens (`tokens.css`, `colors.xml`): surface ladder, accent, semantic, shape, motion, 3 tema |
| **Smooth UX** | HUD M3 restyle (Material You) + touch boost per-game |
| **Robust telemetry** | live ring buffer (FPS/1% low/temp/battery) + IPC `telemetry` |
| **Clean code** | version alignment 0.2.0/2000, LF scripts, no BOM, tests |

---

## 10. Out of Scope (v0.2.0)

- **Multi-device** — A50 only (guard intentional).
- **Tema light/AMOLED** — Fase 4 (masih depan).
- **CI automation** (GitHub Actions) — Fase 5.
- **Home-screen widget** — Fase 4.
- **Onboarding first-run** — Fase 4.

---

## 11. Constraints & Asumsi

- **Device:** Galaxy A50 (SM-A505F, `a50dd`), Exynos 9610, Android 14.
- **Root:** KernelSU/Magisk wajib (akses sysfs).
- **Encoding:** UTF-8 no BOM; shell script LF (pelajaran v0.1.11).
- **Stack:** daemon Rust (`secretod`), HUD app Java (`hud-app`), WebUI vanilla (no framework).
- **Author:** nangningtung.

---

## 12. Release Criteria

1. Semua Acceptance Criteria (§8) terpenuhi.
2. Test pass (daemon unit + WebUI + smoke).
3. ZIP ke-package + verified (no BOM, LF, ELF).
4. GitHub release: ZIP asset + release notes author `nangningtung`.
5. (Opsional tapi preferred) Deploy + verify di A50 nyata.

---

*PRD v1.0 — Secreto Space v0.2.0 "AZenith" · nangningtung*
