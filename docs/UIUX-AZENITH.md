# Desain UI/UX — Secreto Space ala AZenith (Games dipertahankan)

Status: **draft desain** (belum ada perubahan kode)
Tanggal: 2026-12-16
Permintaan: "design ui ux aplikasi aku ingin seperti azenith dari menu dan lainnya, pertahankan tampilan gamesnya"

## 1. Prinsip utama

1. **Tampilan Games tidak diubah** — carousel cover-flow, grid, artwork, game detail, dan semua callback native/IPC di `#tab-games` tetap persis.
2. **Menu & tab lain (Session, Policy, System + Module Harmony) dibawa ke bahasa visual AZenith**: Material 3 Expressive, tonal surfaces, pill navigation, grouped settings cards, segmented tonal controls, spring motion.
3. **Perubahan murni presentasi** (CSS + kelas non-behavioral). Tidak ada ID, `data-tab`, `data-preset`, `data-scale`, fungsi JS, atau perintah IPC yang diganti nama.

## 2. Apa yang dipelajari dari AZenith

Sumber: source manager AZenith (lihat laporan audit) + `docs/game_space_pixel_os_game_launcher_cover.html`.

### 2.1 Arsitektur & menu
- Manager AZenith = **bottom nav + horizontal pager**, 4 tujuan: **Home / Apps / Tweaks / Settings**.
- Portrait: bottom bar; landscape: navigation dock vertikal di tepi — navigasi yang sama, beda layout.
- Item aktif memakai **pill animasi** (spring, accent-container), bukan underline/stock indicator.
- Game Space = window terpisah, landscape, gamepad-first (D-pad sweep ribbon, L1/R1 tab, A select, B back), hub dengan ribbon game + bento dashboard + spotlight + Now Playing.
- Sublayar: color palette, color scheme, Fas, bypass charging, preference tweaks, about, experimental, sidepanel, FPS telemetry, search, licenses, libraries, FPSGo, governor, per-app settings.

### 2.2 Bahasa visual (Material 3 Expressive)
- `MaterialExpressiveTheme`, `MotionScheme.expressive()`, dynamic color (MaterialKolor SPEC_2025), mode light/dark/AMOLED.
- Permukaan tonal: `surfaceContainerLowest → Highest`, `primaryContainer`/`secondaryContainer` untuk state aktif.
- Shape besar (28dp), pill, spring low-bouncy, emphasized easing `cubic-bezier(.2,0,0,1)`, rubber-band overscroll.
- Kartu bento yang morph, badge ekspresif (`MorphBadge`, `RollingCount`, `ModePill`), medallion, trophy.
- Grid game + filter chip + connected button group; settings switch/action card dengan icon + judul + ringkasan + trailing control; slider ekspresif.
- Warna kunci Web: dark fallback `#141218`/`#0F0D13`, AMOLED `#000000`/`#0A0A0A`, accent `#A8C7FA`, `primaryContainer`, `secondaryContainer`, `surfaceContainer*`, `scrim 0.35`, `errorContainer`.

### 2.3 Signature elements yang layak diadopsi ke WebUI
1. Pill navigasi aktif yang "hidup" (accent-container + spring).
2. Tonal surface ladder + shadow halus (elevasi kartu).
3. Grouped settings cards (icon + judul + ringkasan + kontrol).
4. Segmented tonal (active = container, bukan cuma border).
5. Badge glass + chip filter + status medallion.
6. Spring/pressable feedback dan transisi 350–450 ms.

## 3. Kondisi WebUI saat ini

- 4 tab: `#tab-games` (default, harus dipertahankan), `#tab-session`, `#tab-policy`, `#tab-system` (+ panel Module Harmony di dalam System).
- Nav: `nav.hud-nav` 4 kolom, `.nav-tab[data-tab]`, `.nav-indicator` aktif = `accent-soft` + border.
- Token sudah dekat: `--accent:#A8C7FA`, `--radius-xl:28px`, `--radius-lg:24px`, font Inter + JetBrains Mono; tapi belum ada tonal container/semantic soft, shadow, atau grouped-card language.
- Mockup `docs/game_space_pixel_os_game_launcher_cover.html` sudah memuat token target (`--bg-surface-high`, `--accent-container`, `--shadow-card`, `.m3-card`, `.segmented-mini`, `.chip-btn`, `.badge-glass`, `.bottom-nav` pill, 3 tema via `data-theme`).

## 4. Desain — pemetaan ke WebUI

### 4.1 Tidak disentuh (Games)
- Semua selector/JS di `#tab-games`: `#games-list-view`, `#games-container`, `#games-carousel-view`, `#carousel-stage`, `#carousel-dots`, `#carousel-hero*`, `#detail-*`, `.game-item[data-pkg]`, `.cover-card[data-pkg][data-idx][data-slot]`, `.active-profile`, `.cover-card-active`, `--tile-hue`, `.card-art`, `.game-tile-icon`, `bindCarouselSwipe`, `layoutCarousel`, `requestGameArt`/`__secretoApplyGameArt`, `openGameDetail`, dll.
- Tidak ada overlay baru di atas `#carousel-stage` (touch handler bergantung padanya).
- Rules CSS `.card-art::after` / `.game-tile-bottom` gradient tetap (keterbacaan artwork).

### 4.2 Token baru (ditambahkan, nama lama tetap alias)
Tambah di `style.css :root` (nilai dari mockup):
```
--surface-lowest:#111318; --surface-low:#181B22; --surface:#1B1F27;
--surface-high:#252A34; --surface-variant:#2D3340;
--accent-container:rgba(168,199,250,.16);
--accent-container-strong:rgba(168,199,250,.25);
--secondary-container:rgba(168,199,250,.12);
--ok-soft:#34D399; --warn-soft:#FBBF24; --crit-soft:#F87171;
--shadow-card:0 4px 16px rgba(0,0,0,.25);
--ease-emph:cubic-bezier(.2,0,0,1)  (sudah ada)
```
Nama lama (`--bg-surface`, `--accent`, `--line`, dll.) tetap dipertahankan agar aturan Games tidak putus.

### 4.3 Navigasi (menu ala AZenith)
- `.hud-nav`: pill mengambang — radius `--radius-pill`, background `rgba(17,19,24,.92)` + blur 12px, border 1px `--line`, shadow halus, margin 8px 10px, tidak full-width rampung.
- `.nav-tab.active .nav-indicator`: background `--accent-container`, border 1px `--accent-line`, ikon+label `--accent`, spring `transform` saat aktif.
- `.nav-tab`: pressable feedback (`:active { transform: scale(.96) }`).
- Label nav tetap mono/uppercase (identitas saat ini) — hanya indikator yang berubah.
- `data-tab` dan logika `nav-tab.active` **tidak diubah**.

### 4.4 Session / Policy / System → grouped cards
- `.panel` pada `#tab-session`, `#tab-policy`, `#tab-system` (termasuk `#tab-games` DILARANG): jadi `.m3-card` — background `--surface-high`, border `--line`, radius `--radius-xl`, `box-shadow: var(--shadow-card)`, padding 16px.
- `.panel-head`: kicker row — `.panel-title` 14px 700 tetap, tambah aksen tipis (border-left 3px `--accent` pada wrapper, atau dot accent sebelum judul via `::before`). `.panel-note` jadi ringkasan sekunder (`--text-dim`).
- Setiap baris pengaturan (`wrap-row`, `setting-row`) → tonal surface `--surface` + border `--line`, radius `--radius-md`, ikon di kiri, judul + ringkasan, kontrol di kanan (Switch/Chevron).
- `#tab-session .cluster` tetap sebagai "instrument cluster" tapi permukaannya tonal + shadow, radial gauges dapat inset `--surface-lowest`.

### 4.5 Segmented tonal & chip
- `.preset-segment-btn` (Policy) dan target chips (System): active = `--accent-container-strong`,border `--accent-line`, teks `--accent`; inactive = `--surface-high` + `--line`.
- `.detail-scale` (di Games detail) **tidak diubah**.
- Badge status (`.badge`, `.pill`) → glass: `backdrop-filter: blur(6px)`, background `--accent-container`, border `--accent-line`.

### 4.6 Motion & expressive touches
- Transisi panel/tab: `opacity + translateY(6px)` 280 ms `var(--ease-spring)`; `prefers-reduced-motion` tetap menonaktifkan.
- Tombol: `:active { transform: scale(.97) }`; focus-visible ring accent.
- Tambah `ModePill`-like status di header Session (mis. badge "AUTO"/"MANUAL" dari state yang sudah ada) — opsional, tidak wajib.

### 4.7 Tema (opsional, fase lanjutan)
- Mockup punya `data-theme=dark|amoled|light`. WebUI live dark-only via `<meta color-scheme=dark>`. Desain awan hanya menambahkan token; dukungan tema penuh menyusul setelah desain disetujui.

## 5. Roadmap implementasi

- **Fase A — Token & nav**: tambah token di `:root`, restyle `.hud-nav`/`.nav-indicator`, pressable. Verifikasi Games tidak berubah (screenshot carousel + grid).
- **Fase B — Grouped cards**: scoped CSS untuk `#tab-session`, `#tab-policy`, `#tab-system .panel` (+ Module Harmony). Tidak menyentuh `#tab-games`.
- **Fase C — Segmental & badge**: `.preset-segment-btn`, target chips, badge glass, motion.
- **Fase D — Verifikasi & sinkron**: salin `style.css` ke `hud-app/assets/webroot/`, build APK, deploy, screenshot tiap tab, smoke-test.

## 6. Risiko & mitigasi
| Risiko | Mitigasi |
|---|---|
| CSS global kena Games | Semua aturan baru di-scope ke `#tab-session/#tab-policy/#tab-system` atau selector baru; diff ditinjau sebelum build |
| JS/ID berganti | Dilarang mengubah ID/`data-*`; hanya CSS + kelas presentasi baru |
| Carousel touch rusak | Tidak ada overlay/elemen baru di atas `#carousel-stage`; tidak mengubah `.hidden` |
| Artwork gradient hilang | `.card-art::after` / `.game-tile-bottom` dikecualikan |
| Cache WebUI | `?v=` di `index.html` diperbarui saat deploy |

## 7. Pertanyaan terbuka
1. Setuju jika perubahan dibatasi CSS + kelas presentasi, tanpa mengubah skeleton/JS Games? (Disarankan: ya.)
2. Dukungan tema light/AMOLED masuk sekarang atau fase lanjutan? (Disarankan: fase lanjutan.)
3. Apakah navigasi tetap 4 tab (Games/Session/Policy/System) seperti AZenith's 4-destination, atau ingin label diganti? (Disarankan: tetap 4 tab, label dipertahankan.)
