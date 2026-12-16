# Secreto Space - Project Report

Status: **0.1.7 (2026-12-04) - rilis untuk A50; semua fitur inti terverifikasi di device; uninstall mengembalikan seluruh knob stok dan mengarsipkan data pengguna tanpa memblokir boot; modul tidak lagi mengirim payload `system/`, daemon berjalan dari `$MODDIR/bin/secretod`; dialog View/Copy export membaca JSON satu baris sehingga data tampil utuh; side panel keluar-masuk game instan (245-375 ms); state terakhir tersimpan di semua lapisan; capture preset + timer + tanpa batas waktu + aksen dinamis di side panel; renice + ionice game berjurnal; kontrak powercfg.json kompatibel Scene; standby hint + fail-safe apply + polling adaptif; daemon panic-resilient (catch_unwind + lock anti-poison); eksperimen HUD in-process dan app manager native sudah dihapus (tersedia di riwayat git); tombol KernelSU access di WebUI; cover flow flat + tema statis + daemon snapshot tanpa fork subproses; IPC `untrusted_app` berjalan di kernel enforcing tanpa permissive**  
Device uji: `RR8M50C0W8T` (Samsung Galaxy A50, GSI API 36)  

---

## 1. Ringkasan

Secreto Space adalah game space untuk Samsung A50 yang terdiri dari:

- **Rust daemon** (`secretod`) sebagai pemilik konfigurasi kernel, jaringan, profil, snapshot, dan restore.
- **Android app** (`com.secreto.space`) untuk library game, konfigurasi sesi, dan overlay in-game.
- **WebUI** (`module-src/webroot`) untuk kontrol utama.

Prinsip utama: **ringan, cepat, rapi, dan jujur terhadap data**.

---

## 2. Fitur Saat Ini

### 2.1 Game Library

- Hanya game terpasang yang ditampilkan.
- Dua mode tampilan: carousel cover-flow (default) dan grid 2 kolom, bisa diganti
  lewat tombol di toolbar. Mode carousel punya dots dan swipe tanpa loop di ujung.
- Tap card â†’ halaman detail terpisah.
- Card berisi:
  - **artwork asli**: banner 1024x500 dari Play Store sebagai latar, ikon 512x512
    di tengah, plus warna dominan artwork sebagai tint gradient
  - nama game
  - package
  - badge preset berwarna
  - tombol PLAY
- Tanpa jaringan, card tetap memakai ikon launcher asli dari `PackageManager`
  di atas gradient (bukan huruf inisial), jadi tidak pernah ada kotak kosong.
- Artwork di-cache di `cache/art/` per package dan dipakai ulang saat offline.
- Tombol toolbar: search, refresh, dan tambah game (ikon saja).
- Game bisa dihapus dari library lewat halaman detail.

### 2.2 Halaman Detail Game

- 4 preset:
  - Battery - hijau
  - Balanced - biru
  - Performance - kuning
  - Esports - pink
- BBR ON/OFF.
- Riwayat 10 sesi terakhir untuk game itu: waktu, durasi, rata-rata FPS, 1% low, jank,
  suhu puncak, jumlah app tidur, preset, dan event throttle.
  Bagian ini dilipat secara default; header menampilkan jumlah sesi dan bisa ditap
  untuk membuka (target sentuh 44 px). Setiap membuka halaman detail, bagian ini
  kembali tertutup supaya halaman tetap pendek.
- Saran preset muncul hanya kalau ada minimal 3 sesi berdurasi 5 menit atau lebih dan
  rata-rata terbaru turun lebih dari 8% dari sesi terbaik.
- Render scale (eksperimental): Native / 900p / 720p, default Native.
- Apply Profile dengan notifikasi:
  - `âœ“ PROFILE APPLIED`
  - `âœ• APPLY FAILED`

### 2.3 Overlay In-Game

**Floating monitor (edge handle)** punya 4 mode, semuanya menempel seamless ke bezel:

| Mode | Ukuran | Isi |
|---|---|---|
| OFF | 14 Ã— 48 dp | grip bar cyan (tap target 48 dp) |
| FPS (COMPACT) | 36 Ã— 44 dp terlihat, 44 dp tap | angka FPS + label kecil `FPS` |
| + TEMP (DETAIL) | 36 Ã— 48 dp terlihat, 44 dp tap | FPS + suhu |
| + GPU (FULL) | 36 Ã— 54 dp terlihat, 44 dp tap | FPS + suhu + GPU clock |

Detail perilaku:

- Sisi bezel memakai layer-list dengan inset negatif `-3dp`, sehingga permukaan menempel tepat di tepi layar tanpa garis tepi ganda.
- Permukaan memakai gradient gelap halus dan hairline 1 dp; bukan lagi border cyan penuh.
- Lebar permukaan 36 dp, tetapi window sentuh tetap 44 dp. Sisa 8 dp di sisi dalam transparan, jadi bubble terlihat lebih tipis tanpa mengorbankan tap target.
- Rail status 2 dp di sisi dalam (menghadap layar) mengikuti warna FPS, dengan inset 9 dp dari atas dan bawah.
- Sudut sisi dalam rounded 12 dp; konten selalu center (vertikal dan horizontal).
- Teks bertingkat: angka FPS dominan, suhu dan GPU clock memakai `RelativeSizeSpan` yang lebih kecil.
- Warna FPS: cyan â‰¥55, hijau â‰¥40, amber â‰¥25, merah <25; rail ikut warna yang sama.
- Warna suhu: amber â‰¥78 Â°C, merah â‰¥85 Â°C; GPU clock abu-abu.
- Drag bebas, lepas â†’ snap ke sisi terdekat; posisi X/Y tersimpan.
- Posisi edge, Y, dan mode HUD disimpan per game: setiap game punya layout
  sendiri, dan game baru mewarisi layout global. Berganti game memulihkan
  layout masing-masing tanpa saling menimpa.
- Tap vs drag dipisah touch slop dinamis (`max(12dp, getScaledTouchSlop())`), disertai press state (alpha 0.72 + scale 0.95).
- Tap atau fling inward â†’ side panel.

**Side panel** (cockpit GameSpace, lebar 306 dp):

- Header fixed: hero FPS + frametime, GPU, CPU big, network, battery.
- Strip sesi: SESSION (timer), JANK (%), ASLEEP (jumlah app), THERMAL (OK / HOT / LIMIT).
- Aksi scrollable: Boost RAM, Notifs (heads-up), Bypass CHG, No GOS.
- Preset switcher 4 tombol (ECO / BAL / PERF / ESPORTS).
- Segmen Floating Monitor: OFF / FPS / + TEMP / + GPU.
- Muncul dari sisi tempat handle menempel; tutup lewat tombol X atau swipe.
- Di layar pendek (720p render scale), blok status tetap bergabung ke area
  scroll sehingga preset dan mode tetap terjangkau jari.

### 2.4 Telemetry

Sumber:

```text
/data/local/tmp/secreto-snapshot.json
```

atau IPC:

```text
snapshot
```

Data:

- FPS (SurfaceFlinger `--timestats`: delta `totalFrames` per layer, prioritas SurfaceView, P1 low dari histogram present2present)
- P1 low FPS
- suhu
- GPU clock
- CPU big clock
- congestion control / BBR
- baterai (termasuk `bypass_charging`)
- GOS (`gos_disabled`, `has_gos`)

Aturan:

```text
Tidak ada angka palsu.
Kosong = -- / N/A.
```

FPS self-healing: TimeStats di-enable otomatis dan layer basi di-clear + enable ulang.
Kalau SurfaceFlinger tidak punya layer untuk paket itu, daemon memakai `dumpsys gfxinfo
framestats` sebagai delta per window. Tidak ada fallback ke rata-rata kumulatif dan tidak
ada Choreographer, karena keduanya menghasilkan angka yang terlihat hidup padahal bukan
laju frame saat itu. Kalau tidak ada frame baru, hasilnya kosong, bukan angka lama.

Integritas pengukuran FPS (diuji 2026-11-25):

- Window minimal 0,2 detik dan maksimal 3 detik. Di bawah 0,2 detik frame delta belum
  membentuk laju; di atas 3 detik layer dianggap hilang lalu di-rebaseline, supaya satu
  frame setelah jeda panjang tidak dilaporkan sebagai `0,0 FPS`.
- Poll yang datang terlalu cepat **tidak** menimpa baseline. Sebelumnya setiap panggilan
  mereset jam, sehingga aliran panggilan `fps` tidak pernah mengumpulkan window dan angka
  sempat jatuh ke `null` walau game masih menggambar.
- Bacaan yang dipakai ulang membawa `age_ms`; hanya laporan dengan `age_ms = 0` yang masuk
  statistik sesi, jadi frame yang sama tidak dihitung dua kali.
- Verifikasi device: 24 panggilan `fps` beruntun saat MLBB merender = 24/24 berisi angka,
  12 segar + 12 cache, umur cache maksimum 149 ms, `total_frames` naik monoton 208 â†’ 325.
  Pengukuran 10 detik di luar daemon: 598 frame = 59,8 FPS; snapshot daemon saat itu 59,8
  sampai 60,4 FPS.

Jank dihitung terhadap irama frame game itu sendiri: frame yang lebih dari 1,5x frame
time median dianggap jank, dengan periode vsync panel sebagai batas bawah. Definisi lama
(vsync panel x 1,5) melaporkan game 30 FPS yang stabil sebagai 97% jank; definisi baru
melaporkan game yang sama sekitar 2%.

### 2.5 Safety

- Snapshot & restore stock config (termasuk `charging_enabled=1` saat rollback).
- Thermal safety dengan hysteresis lebar (Warn 87 Â°C, kembali 82 Â°C, Crit 92 Â°C).
- Keep-alive profil tiap 5 detik untuk menahan reset clock dari layanan Samsung.
- Auto-hide overlay di luar game; deteksi keluar game instan saat pindah ke launcher / system UI (poll 250 ms, debounce 2).
- Stale-daemon guard.
- BBR per game.
- Multi-target ping.
- Quick Boost.
- Preset dan Apply boost di Policy hanya aktif kalau ada game yang sedang terdeteksi.
  Saat idle keduanya dinonaktifkan dan ada catatan `Select a game first to change its
  preset or apply a boost.`, karena `apply_preset` tidak menyimpan apa pun saat tidak
  ada game dan `apply_game` hanya menulis ulang nilai BAL yang sudah aktif.
- GOS bypass dengan deteksi paket: ROM tanpa GOS dianggap sudah bypass.
- Bypass charging dan toggle heads-up notifikasi lewat daemon.

### 2.6 Sesi game & background apps

Sesi adalah unit yang dilaporkan console, bukan sekadar kumpulan tweak.

- Sesi mulai otomatis saat game masuk foreground, berakhir saat game ditinggalkan.
- Aplikasi user yang tidak dipakai ditidurkan: `cmd appops set <pkg> RUN_IN_BACKGROUND ignore`
  lalu `am force-stop <pkg>`. `am set-inactive` tidak dipakai karena no-op di GSI ini.
- Yang tidak pernah ditidurkan: game aktif, semua game di library, launcher, keyboard aktif,
  app telepon/dialer, GMS, Secreto sendiri, dan whitelist user.
- Whitelist dan toggle on/off disimpan di `/data/adb/secreto_space/`.
- Journal `sleeping.list` berisi `pkg mode` ditulis **sebelum** aksi pertama, sehingga crash,
  reboot, atau uninstall selalu bisa mengembalikan mode appops semula.
- Batch tidur berjalan di worker thread dengan `APPLY_LOCK`, jadi tick loop termal tidak
  berhenti beberapa detik saat app ditidurkan.
- Laporan sesi: durasi, rata-rata FPS, 1% low dari p99 seluruh sesi, jank terhadap irama
  frame game, suhu puncak, baterai awal/akhir, jumlah app yang tidur, event throttle, dan
  alasan berakhir.
- Riwayat `session_history.json`: maksimal 10 sesi per game dan 120 total. Perintah
  `session_history <pkg>` mengembalikan daftar plus saran preset.
- `End session & restore` dan `RESTORE NOW` mengakhiri sesi, membangunkan app, memulihkan
  clock stock, lalu mem-pause Secreto untuk game itu sampai game ditutup.

### 2.7 Render scale (eksperimental)

- Mode per game: `native` (default), `900p`, `720p`; disimpan di
  `/data/adb/secreto_space/render_scale.json`.
- Ukuran mengikuti rasio panel: 720p = 720x1560, 900p = 900x1950 pada panel 1080x2340.
- Diterapkan lewat `wm size` hanya saat sesi game itu dimulai. Journal
  `wm_size.journal` ditulis sebelum perintah, lalu dihapus setelah reset berhasil.
- Reset terjadi di akhir sesi, saat daemon start, di `service.sh`, dan di `uninstall.sh`,
  jadi reboot atau crash tidak bisa meninggalkan layar dalam mode scaled.
- Spike 2026-11-25 di Auto Chess: native 60,1 FPS / jank 2,0% / 71 Â°C; 720p 59,4 FPS /
  jank 1,7% / 67 Â°C. Menu kena vsync cap, jadi selisih FPS di menu tidak membuktikan gain.
- Uji in-match MLBB (scene berjalan, `gpu_busy` valid): native 79,6% / 49,1 FPS,
  720p 68,5% / 58,9 FPS, lalu native lagi 58,5% / 56,4 FPS pada 82,8-84,5 Â°C. Arahnya
  mendukung 720p, tetapi scene match berubah selama pengukuran, jadi ini indikasi dan
  bukan A/B terkontrol. Klaim resmi tetap: mekanisme terbukti, gain in-match belum
  dipisahkan dari variasi scene.
- Bubble HUD tetap utuh di 720p: `frame=[1444,188][1560,304]` pada display 1560x720.

### 2.8 Hasil uji device (2026-11-25)

Semua angka di bawah diambil dari device, bukan estimasi.

- **Recovery crash**: sesi MLBB aktif dengan 720p, app tidur, dan knob preset. Daemon
  di-`kill -9`; watchdog menyalakan ulang dalam hitungan detik. Hasil: display kembali
  1080x2340, `wm_size.journal` dan `sleeping.list` hilang, appops kembali ke mode semula,
  governor GPU/CPU kembali stock, log menulis `session: recovered 33 apps, all knobs
  restored to stock`.
- **Single-instance**: daemon kedua dijalankan di tengah sesi aktif. Ia keluar dengan
  `another daemon is already listening` sebelum menyentuh device; PID daemon pertama tidak
  berubah, journal tetap 33 baris, 720p tetap aktif, dan tidak ada baris recovery baru.
- **FPS beruntun**: 24 panggilan `fps` beruntun = 24/24 berisi angka, tanpa `null`, tanpa
  `0,0`; umur cache maksimum 149 ms.
- **Sesi MLBB 168 detik** (binary final): rata-rata 50,6 FPS, 1% low 30,3, jank 3,1%,
  suhu puncak 87 Â°C, 1 throttle event, 33 app tidur.
- **Smoke test**: 17/17 PASS, termasuk `fps live`, `p1 low <= fps`, journal tidur, dan
  game aktif tidak ikut ditidurkan.
- **Unit test Rust**: 20 test dijalankan di A50 (`aarch64-linux-android`), 20 lulus.

### 2.9 Capability probe

Perintah `probe` dan kartu System menampilkan device, model, Android, ROM (GSI / One UI /
AOSP), ada tidaknya GOS, primitif freeze yang benar-benar bekerja, dukungan `wm size`,
cpuset dan controller-nya, root, serta status SELinux. Di A50 GSI hasilnya: `a50`,
Android 16, GSI, GOS absent, `appops + force-stop`, `wm size` didukung, cpuset hanya
`memory`.

### 2.10 Perbandingan dengan proyek komunitas (2026-11-25)

Audit lengkap ada di `docs/COMMUNITY-COMPARISON.md`. Ringkasnya:

- Proyek yang dicek: `uperf` (3.408 bintang), `fas-rs` (1.124), `AZenith` (151),
  `GameSpace` (44), `zkmnext-gamespace` (26), `PerfGame` (10), `ROR` (5).
- `uperf` dan `fas-rs` adalah engine performa. `GameSpace` adalah UI Android Game Mode
  yang butuh patch ROM, bukan modul root.
- Game Mode downscale resmi diuji di MLBB: `Scaling:0.667` bekerja dan SurfaceFlinger
  menunjukkan transform 1.4088, tetapi `cmd game reset` tidak mengembalikan layer sampai
  game membuat surface baru. Karena itu `wm size` tetap dipakai.
- Game Mode `performance` ditolak MLBB (`performance not supported`); hanya
  `standard` dan `custom` yang tersedia.
- `RenderThread` MLBB sudah di big core (`4-7`, mask `f0`), jadi affinity bukan gap.
- Saat dingin `cpu4` max 2.314 GHz; thermal HAL menurunkannya ke 1.768-1.898 GHz saat
  83-84 Â°C. Preset tidak melawan thermal.
- I/O dan VM stock sudah `cfq`, readahead 128, dirty 20/10; tidak ada knob baru.
- Render scale di lobby MLBB: native 59,3 FPS vs 720p 59,0 FPS, keduanya kena vsync cap.
  Mekanisme dan HUD terbukti; in-match ada indikasi gain, tetapi belum A/B terkontrol.

Keputusan: 0.1.0 tetap memakai preset statis + keep-alive + thermal, tanpa injeksi
SurfaceFlinger dan tanpa controller per frame. Frame aware scheduling ala `fas-rs`
dicatat sebagai kandidat v0.2, bukan ditambahkan diam-diam ke 0.1.0.

---

## 3. Arsitektur

```text
WebUI (module-src/webroot)
        â”‚ Unix socket IPC
        â–¼
Rust daemon (secretod)
        â”‚ snapshot JSON
        â–¼
Android HUD app
        â”‚ WindowManager overlay
        â–¼
Edge handle + side panel
```

File penting:

| File | Fungsi |
|---|---|
| `secretod/src/main.rs` | IPC, snapshot, command router, probe |
| `secretod/src/session.rs` | Sesi, journal, laporan, riwayat, saran preset |
| `secretod/src/render.rs` | Skala render per game, journal `wm size` |
| `secretod/src/apps.rs` | Sleep/wake appops, whitelist, proteksi library |
| `secretod/src/profile.rs` | Preset & per-game config |
| `secretod/src/net.rs` | Ping, BBR, network |
| `hud-app/src/.../OverlayService.java` | Overlay, drag, panel, preset IPC |
| `hud-app/src/.../SnapshotReader.java` | Parse snapshot |
| `hud-app/res/layout/overlay_layout.xml` | Handle + side panel |
| `module-src/webroot/index.html` | WebUI struktur |
| `module-src/webroot/app.js` | WebUI controller |
| `module-src/webroot/style.css` | Theme & layout |
| `deploy-device.ps1` | Build + install + deploy |

---

## 4. Sinkronisasi Preset

Alur WebUI â†’ overlay:

```text
WebUI pilih preset
â†’ set_game_profile <pkg> <preset>
â†’ daemon simpan config
â†’ snapshot.game_preset
â†’ OverlayService.highlightPreset()
```

Alur overlay â†’ WebUI:

```text
Side panel pilih preset
â†’ IpcClient.sendCommand("set_game_profile ...")
â†’ daemon simpan config
â†’ WebUI list_games membaca preset baru
```

BBR dipertahankan saat ganti preset.

---

## 5. Build & Deploy

Perintah utama:

```powershell
powershell -ExecutionPolicy Bypass -File .\deploy-device.ps1
```

Output:

- `hud-app/SecretoSpace.apk`
- `module-src/bin/secretod`
- `module-src/SecretoSpace.apk`
- `SecretoSpace-v0.1.7-A50.zip`

Catatan deploy:

- `deploy-device.ps1` melakukan `adb install -r`, push binary daemon + webroot + APK ke modul, menghapus payload `system/` lama bila ada, lalu restart daemon + watchdog.
- `build-hud-apk.ps1` menyalin APK ke payload ZIP dan menyegarkan `hud-app/assets/webroot`.
- `customize.sh` memasang APK sebagai user app (`pm install`) dan menambahkan `deviceidle whitelist`. Modul tidak lagi memakai priv-app.
- Payload modul (webroot dan APK) ikut disalin setiap deploy; tanpa itu KernelSU tetap menyajikan UI lama. Reinstall penuh lewat `ksud module install <zip>` + reboot hanya perlu bila `module.prop`/`sepolicy.rule` berubah.

Status:

```text
Build daemon: tanpa warning
Deploy: sukses
WebUI: tidak ada error JS
```

---

## 6. Catatan Penting

- `module-src/webroot` dan `hud-app/assets/webroot` harus selalu identik.
- Modul tidak boleh mengirim `system/`; daemon tinggal di `module-src/bin/` dan APK dipasang sebagai user app.
- Jangan menambahkan angka fallback palsu.
- Jangan memindahkan tuning kernel ke Java; tetap di Rust daemon.
- Riset ROR/FrameX diambil sebagai pola, bukan copy kode.
- Lisensi ROR tidak konsisten; hindari fork langsung.

---

## 7. Batasan Saat Ini

Belum termasuk fase ini:

- [x] Per-app layout side panel
- [x] Fallback FPS `gfxinfo framestats` saat SurfaceFlinger tidak punya layer (Choreographer sengaja tidak dipakai karena menghasilkan angka palsu)
- [x] Capability probe terpisah (System tab)
- [x] State machine overlay murni
- [x] Quick action tambahan (Boost RAM, Notifs, Bypass CHG, No GOS)
- [ ] A/B render scale terkontrol di dalam match (indikasi sudah ada: `gpu_busy` 79,6% â†’ 68,5% dan 49,1 â†’ 58,9 FPS, tetapi scene berubah selama sampel)
- [ ] Uji layout GSI pada 720p/900p untuk semua layar game, bukan hanya Auto Chess
- [x] Audit proyek komunitas dan intervensi Game Mode resmi (lihat `docs/COMMUNITY-COMPARISON.md`)
- [ ] Frame aware scheduling dengan target FPS per game (kandidat v0.2, sengaja tidak masuk 0.1.0)

---

## 8. Checklist Perbaikan / Fitur Baru

Gunakan checklist ini setiap kali ada perubahan.

### 8.1 Sebelum mulai

- [ ] Baca file ini.
- [ ] Tentukan apakah perubahan menyentuh WebUI, HUD, daemon, atau semua.
- [ ] Pastikan tidak merusak safety/restore.
- [ ] Pastikan tidak menambah data palsu.

### 8.2 Saat implementasi

- [ ] Perubahan WebUI â†’ update dua copy:
  - `module-src/webroot`
  - `hud-app/assets/webroot`
- [ ] Perubahan preset â†’ pastikan 4 preset tetap ada.
- [ ] Perubahan telemetry â†’ tetap pakai `--` / `N/A`.
- [ ] Perubahan overlay â†’ cek handle ON/OFF.
- [ ] Perubahan daemon â†’ build harus tanpa error.

### 8.3 Setelah implementasi

- [ ] `deploy-device.ps1` sukses.
- [ ] Cek snapshot device.
- [ ] Cek preset WebUI â†” side panel dua arah.
- [ ] Cek BBR tetap ON saat ganti preset.
- [ ] Cek overlay di game.
- [ ] Cek WebUI via CDP / screenshot.
- [ ] Update bagian **Changelog** di bawah.
- [ ] Commit dengan pesan jelas.

---

## 9. Changelog

### `manager-5tab-perf` - 2026-11-28

`feat: 5 tab lengkap (Sesi + Kebijakan) + optimisasi ringan untuk A50`

Perubahan (app manager):
- Tambah 2 tab baru: `SessionScreen` (telemetri live FPS/suhu/GPU/baterai, guard
  Game DND + bypass charging, ping 1.1.1.1) dan `PolicyScreen` (histeresis termal
  40â€“95 Â°C, Samsung GOS, kernel governor/swappiness, jalur pemulihan). Semua dari
  IPC `snapshot`/`gos_status` â€” data nyata, tidak ada nilai pura-pura.
- Cover flow jadi flat: hapus `rotationY` + `cameraDistance` (perspektif 3D berat
  di Mali-G72 A50), hapus `blur` ambient glow, hapus shadow kartu, ikon cover
  128 px dimuat off-main-thread (`produceState` + `Dispatchers.IO`).
- Tema: ganti `dynamicColorScheme` (query wallpaper + hitung palet tiap startup,
  jank di GSI) ke palet statis `CozyDark`/`CozyLight`.

Perubahan (daemon `secretod`):
- Cache `has_samsung_gos` (60 dtk) + `read_net` (2 dtk) supaya loop snapshot
  tidak lagi fork `pm`/`ip`/`tc` ~13Ã—/detik.
- File writer snapshot 250 ms â†’ 1000 ms (cukup untuk WebUI legacy).

Testing:
- build: `:app:assembleDebug` + `cargo build --release --target aarch64-linux-android` OK.
- device: install + relaunch OK; 5 tab tampil; Sesi & Kebijakan render data telemetri
  nyata; daemon baru menjawab `list_games`; memori app ~108 MB PSS.

### `manager-fase0` - 2026-11-28

`feat: Fase 0 - skeleton manager app Compose native, IPC terverifikasi di device`

Perubahan:
- Project Gradle baru `manager/` (AGP 8.9.2 + Kotlin 2.1 + Compose BOM 2025.01);
  toolchain CLI: JDK 21 Temurin + Gradle 8.12 di gamespace-research/tools.
- Semua kelas Java lama di-port utuh; `MainActivity` lama menjadi
  `LegacyWebViewActivity`; `MainActivity.kt` Compose baru = launcher.
- SigningConfig memakai `hud-app/debug.keystore` â€” install -r di atas
  priv-app tidak ditolak signature.
- Layar skeleton: status daemon via IPC `probe` + pintu konsol legacy.

Testing:
- device: APK debug 8.7 MB terinstall; layar Compose tampil; IPC
  TERHUBUNG (probe: a50/Android 16/GSI/gos:false/root:true); side panel
  tidak tersentuh.

### `daemon-panic-resilient` - 2026-11-27

`fix: tick daemon tahan panic + lock anti-poison`

Perubahan:
- Loop daemon adalah thread di proses yang sama dengan handler IPC â€” panic
  yang tidak tertangkap membunuh loop sementara watchdog tetap melihat pid
  hidup â†’ daemon mati diam-diam dan preset bisa nyangkut sampai reboot.
- `tick()` kini dibungkus `catch_unwind`: panic dicatat, tick dilewati, loop
  tetap hidup.
- 6 `unwrap()` lock (detector/Paused/game_sink) diganti
  `unwrap_or_else(into_inner)` â€” lock ter-poison pulih, tidak menjatuhkan
  thread.

Testing:
- device: swap OK (23:36), probe IPC menjawab.

### `daemon-tidy-2` - 2026-11-27

`chore: audit perapian - nol spawn pidof, SF check dikadali, drawable yatim dihapus`

Perubahan:
- `ensure_hud_running`: pidof diganti scan /proc (`priority::pids_of`, cache
  1 s); `dumpsys SurfaceFlinger --list` (spawn berat) hanya tiap keep-alive
  ke-4 (~20 s), bukan tiap 5 s.
- Blob stats eksperimen HUD (`hud_stats.json`) hanya ditulis saat flag
  eksperimen aktif â€” tidak ada lagi file yatim saat eksperimen di-shelve.
- `hud.rs`: tambah `enabled()`; `priority.rs`: `pids_of` jadi pub.
- Hapus drawable yatim: `bg_bubble.xml`, `bg_metric_card.xml`.
- Build daemon: **nol warning** (termasuk warning dead_code lama yang hilang
  setelah pembersihan sebelumnya).

Testing:
- device: daemon swap OK, probe IPC menjawab (device a50/SM-A505F/Android 16).

### `inproc-hud-shelved` - 2026-11-27

`chore: HUD in-process dikeluarkan dari payload, tetap di repo sebagai eksperimen`

Perubahan:
- `module-src/zygisk/` dihapus dari payload; `customize.sh` bersih dari blok
  zygisk; tombol HUD-IN dihapus dari WebUI (kedua webroot, ui11).
- Kode `inproc-hud/` + `hud.rs` + IPC `hud_inproc` tetap di repo
  (eksperimen terdokumentasi; bisa dipasang manual bila dibutuhkan).
- Alasan: MLBB render Vulkan (hook GL tidak kena frame), risiko anticheat,
  dan pelajaran deployment â€” zygisk .so dipetakan zygote sejak boot;
  menimpa in-place dengan `cp` membuat semua app crash hingga reboot.
- Verifikasi: inject terbukti jalan di proses com.secreto.space & MLBB
  (match + eglSwapBuffers hooked), bridge daemonâ†’hud_stats.json bekerja
  (fps 8.3 saat lobby loading). Side panel + FPS overlay tetap jalan
  in-game (terlihat di screenshot MLBB).

### `ksu-root-handshake` - 2026-11-27

`feat: tombol KernelSU access + perapian daemon`

Perubahan:
- WebUI tab System: panel "KernelSU access" â€” tombol request root yang
  menjalankan `su -c id` dari UID app lewat bridge (`requestRoot()`).
  Dialog Superuser KernelSU muncul sekali; setelah diizinkan app terdaftar
  di daftar Superuser. Badge GRANTED/NOT GRANTED + status line.
- Daemon: hapus dead code `get_foreground_pkg_live`, hapus renice duplikat
  di extras (boost/reapply sudah menangani), API root tidak berubah.
- Tidy device: targets HUD kembali default (MLBB), temp files
  /data/local/tmp dibersihkan.

Testing:
- build daemon + APK + ZIP ok; deploy device: daemon PID baru, APK
  "Success", `hud_inproc` â†’ targets [com.mobile.legends].

### `hud-inproc-powercfg` - 2026-11-27

`feat: HUD in-process Zygisk + kontrak powercfg + standby/fail-safe + poll adaptif`

Perubahan:
- `inproc-hud/`: modul Zygisk baru (Dobby hook `eglSwapBuffers` + ImGui)
  yang menggambar HUD FPS/frametime/preset **di dalam proses game**.
  Toggle via flag `/data/adb/secreto_space/inproc_enable`, target via
  `inproc_targets.list`, statistik dari `hud_stats.json` (ditulis daemon,
  throttle 2 s). Off by default; ImGui/Dobby/Magisk zygisk.hpp dicatat di
  THIRD_PARTY_NOTICES 17-19.
- Kontrak `powercfg.json` ala uperf/fas-rs (kompatibel Scene): daemon
  memasang `/data/powercfg.sh`; mode `balance/powersave/performance/fast/auto`
  dipetakan ke preset global ECO/BALANCED/PERFORMANCE/ESPORTS. Config
  per-game custom tetap menang. IPC baru: `hud_inproc`, `set_global_preset`.
- Standby hint ala uperf: layar mati 20 s saat sesi game -> restore stock,
  re-apply profil saat layar nyala.
- Fail-safe apply: 3 kegagalan beruntun -> suspend auto-apply sampai transisi
  state berikutnya (anti write/read-fail loop).
- Polling adaptif: 250 ms saat game aktif, 1 s saat idle (dumpsys churn turun ~4x).
- `priority.rs`: buang spawn `pidof` -> scan `/proc/*/cmdline` cache 1 s.
- WebUI: tombol HUD-IN di quick tools (kedua webroot, ui9); `module.yaml`
  schema KernelSU-Modules v1 sebagai pendamping `module.prop`.

Testing:
- build: daemon release tanpa error (1 warning dead_code pre-existing),
  .so 2.5 MB self-contained (REA: DT_NEEDED hanya lib sistem), APK + ZIP
  rebuild dengan payload `zygisk/arm64-v8a.so`.
- device: ReZygisk memuat modul (state.json), inject terverifikasi di
  `com.secreto.space` (`eglSwapBuffers hooked`); MLBB tertahan denylist
  umount KSU (per-app) - verifikasi in-game menunggu toggle user.
- IPC: `hud_inproc` status ok; `set_global_preset fast` -> preset ESPORTS +
  `cur_powermode.txt`; `/data/powercfg.sh auto` -> kembali ke auto (end-to-end).

### `preset-remap-safe` - 2026-11-27

`feat: remap preset agar sesuai nama + batas aman termal Exynos 9610`

Sebelumnya preset hanya menaikkan min clock; ECO tidak hemat, PERFORMANCEâ‰ˆESPORTS (CPU sama). Sekarang:

| Preset | GPU gov/min | CPU0 gov/min/max | CPU4 gov/min/max |
|---|---|---|---|
| ECO (BATTERY) | Dynamic 260M | energy_adaptive 702M/1742M | energy_adaptive 1040M/2314M |
| BALANCED | Booster 455M | energy_adaptive 910M/1742M | energy_adaptive 1352M/2314M |
| PERFORMANCE | Booster 572M | energy_adaptive 1118M/1742M | energy_adaptive 1664M/2314M |
| ESPORTS | Booster 683M | **performance** 1534M/1638M | **performance** 1768M/1898M |

Batas aman (dari kernel source `topser9/kernel_samsung_universal9610`):
- BIG cluster (A73) **tidak dikunci ke max 2314 MHz** â€” itu titik overheat (device sudah 81C di Balanced). ESPORTS di-cap 1898 MHz, tetap di bawah puncak.
- GPU ditahan di 683 MHz (level 4, sebelum thermal throttle 764).
- Tambah tulis/restore CPU governor + scaling_max_freq (sebelumnya hanya min), plus clamp ke ceiling termal yang aktif. Hasil: preset TIDAK akan memaksa clock naik saat thermal throttling aktif â€” ini yang mencegah freeze/reboot.

Testing device (Auto Chess):
- PERFORMANCE ter-apply benar (GPU 572M, CPU 1118M/1664M).
- ESPORTS `apply_preset` mengembalikan `fail` saat device panas (BIG cluster di-throttle ke 1248-1508M) â€” safety menolak naikkan clock. Ini bukti proteksi bekerja.
- Restore-on-exit: scaling_max_freq kembali ke 2314M setelah keluar game.

### `record-audio-investigation` - 2026-11-27

`docs: rekam suara game tidak feasible di device ini (temuan + keputusan)`

Upaya menambahkan suara game ke rekaman (MediaProjection + AudioPlaybackCapture) dieksplorasi penuh lalu dibatalkan. Dua dinding teknis yang terbukti dari logcat device:

1. **Token MediaProjection sekali pakai (Android 14+).** Error nyata: `SecurityException: Don't re-use the resultData to retrieve the same projection instance`. Setiap rekaman wajib consent baru -> wajib activity -> game ter-background/keluar. Token tidak bisa di-cache.
2. **RAM device kepepet saat game berat jalan.** `lowmemorykiller` membunuh proses rekaman (`low watermark is breached`) saat `MemFree` ~45-58 MB dari 3,6 GB. Bahkan setelah rekaman dipisah ke proses `:recorder`, prosesnya tetap di-kill OOM.

Keputusan: rekaman kembali ke daemon `screenrecord` (instan, tanpa dialog, stabil, **tanpa suara** â€” keterbatasan biner `screenrecord`). Kode audio (ScreenRecorder/RecorderService/RecordConsentActivity + root grant PROJECT_MEDIA/CAPTURE_AUDIO_OUTPUT) direvert; tetap tersedia di riwayat git jika device dengan RAM lebih besar dipakai.

Referensi riset: Screen-Recorder 178â˜… (Shizuku/root: `appops PROJECT_MEDIA allow` + `pm grant CAPTURE_AUDIO_OUTPUT`), OpenRecorder 39â˜…, ROR, RecCore, FluxRecorder, plus pola Game Space OEM China.

### `record-zombie-fix` - 2026-11-27

`fix: reap child screenrecord agar tidak ninggalin proses zombie`

Daemon `screenrecord` meninggalkan proses `[screenrecord]` state Z (defunct) setiap kali stop karena `Child` tidak pernah di-`wait()`. Fix: reaper thread `child.wait()` saat spawn.

Testing:
- device: `record_start std` -> `record_stop` -> `ps -A | grep screenrecord` kosong (tidak ada zombie).

### `capture-sidepanel-only` - 2026-11-26

`refactor: tangkap hanya di side panel, hapus panel capture dari WebUI`

Perubahan:
- Panel Capture (Screenshot + Record) yang baru ditambahkan ke WebUI tab Session dihapus dari keduanya (`module-src/webroot` dan `hud-app/assets/webroot`).
- Tombol SCREENSHOT dan RECORD tetap utuh di side panel overlay (`overlay_layout.xml` + `OverlayService.java`), terhubung ke daemon lewat IPC (`screenshot`, `record_start`, `record_stop`, `record_status`).
- `module-src/webroot` dan `hud-app/assets/webroot` kembali sinkron identik (v0.1.0-ui8), tanpa panel Capture duplikat.

Testing:
- build: daemon tanpa warning, APK sukses (`build-hud-apk.ps1`).
- device: APK di-install ke `192.168.1.3:5555`; WebUI tab Session diverifikasi tidak ada panel capture; side panel tombol capture masih tersedia.
- IPC verifikasi: `screenshot` â†’ `{"status":"ok","path":"/sdcard/Pictures/Secreto Space/..."}`; `record_start`/`record_stop` â†’ file `.mp4` tersimpan di `/sdcard/Movies/Secreto Space/`.

### `sidepanel-instant-hide` - 2026-11-25

### `sidepanel-fg-fix` - 2026-11-25

`fix: assignment daemonFgPkg hilang dari patch + `fg` pakai cache daemon`

Perubahan:
- `daemonFgPkg` tidak pernah diisi oleh patch sebelumnya (assignment hilang), sehingga overlay masih memakai fallback rantai lama; diperbaiki.
- Daemon: cache foreground `FG_CACHE` di `detect.rs`; command `fg` membaca cache yang di-refresh loop deteksi tiap 250 ms, jadi app bisa poll tiap 200 ms tanpa spawn dumpsys sendiri.

Testing:
- device: latensi HOME -> instant hide terukur 245-375 ms di 3 run (sebelumnya 0,9-1,2 s); smoke test PASS setelah reboot.


`feat: deteksi keluar game instan untuk side panel + tumpukan UI dirapikan`

Perubahan:
- Overlay visibility kini bertanya foreground package langsung ke daemon (`fg`, `dumpsys window displays`, ~400 ms), bukan menunggu rantai state daemon -> snapshot -> overlay (0,5-0,9 s). Pola "focused task as authority" ala AZenith/dumpsys fallback ala ROR; kredit di THIRD_PARTY_NOTICES.
- Loop telemetri overlay pindah ke HandlerThread khusus dengan repost tanpa syarat: main thread tidak bisa diblokir IPC, dan rantai tidak bisa mati oleh satu exception.
- UsageStatsManager dicoba dulu, tetapi `queryEvents` di ROM ini memflush event launcher telat; dibuang agar satu sumber kebenaran (daemon fg), tanpa izin PACKAGE_USAGE_STATS.
- Session tab: gov-rail (GPU/CPU governor) dihapus karena duplikat dengan Policy/System.

Testing:
- build: daemon tanpa warning, APK sukses.
- device: keluar game -> `instant hide` tercatat dan bubble hilang di launcher; smoke test PASS; `fg` menjawab foreground fresh.

### `pembersihan-0.1.0` - 2026-11-25

`refactor: hapus fitur gimmick dan rapikan repo`

Perubahan:
- Hapus Boost RAM (`drop_caches`) dari WebUI, side panel, dan daemon (`clean_ram`).
- Hapus tombol Apply boost di Policy dan command `apply_game` di daemon (idempotent, tidak memakai preset terpilih).
- Side panel: bar DND menjadi full width, drawable `ic_quick_ram` dihapus.
- Bersihkan repo root: screenshot sementara dan file referensi HTML dihapus, `cdp-eval.ps1` pindah ke `tools/`.

Testing:
- build: daemon release tanpa warning, APK sukses, parity webroot 3/3.
- device: `clean_ram`/`apply_game` -> unknown command, smoke test PASS, side panel terverifikasi di game tanpa BOOST RAM.
- WebUI: quick dock 3 tombol (bypass/DND/GOS), tidak ada error JS.

### `v0.1.0` - 2026-11-25

- **Identitas baru**: FrameBoost v2 menjadi Secreto Space 0.1.0.
  - modul `secreto_space`, daemon `secretod`, APK `com.secreto.space`
  - `versionName=0.1.0`, `versionCode=1000`
- **Device lock**: `customize.sh` menolak install dan `service.sh` menolak start
  kalau `ro.product.device` bukan `a50`.
- **Migrasi otomatis** dari FrameBoost 2.x: profil, stock snapshot, dan daftar game
  disalin ke `/data/adb/secreto_space/`; modul lama, APK lama, dan file runtime lama dihapus.
- **Path runtime baru**: `/data/local/tmp/secreto.sock`, `secreto-snapshot.json`, `secretod.log`.
- **Sesi game (M1)**:
  - Sesi dimulai saat game masuk foreground dan berakhir saat game ditinggalkan.
  - Background apps ditidurkan dengan `RUN_IN_BACKGROUND ignore` + `am force-stop`, karena
    `am set-inactive` terbukti no-op di GSI ini.
  - Journal `sleeping.list` ditulis sebelum aksi, dipulihkan oleh daemon, `service.sh`,
    dan `uninstall.sh`.
  - Game di library, launcher, IME, app telepon, GMS, dan whitelist tidak pernah ditidurkan.
  - Laporan sesi: durasi, rata-rata FPS, 1% low (p99 seluruh sesi), jank terhadap irama
    frame game, suhu puncak, baterai awal/akhir, jumlah app yang tidur.
  - `End session & restore` dan `RESTORE NOW` mengakhiri sesi, membangunkan app, dan
    mem-pause Secreto untuk game itu sampai game ditutup.
- **Laporan sesi dan riwayat (M2)**:
  - `session_history.json` menyimpan 10 sesi terakhir per game (maksimal 120 total).
  - Halaman detail game menampilkan 10 sesi terakhir dan saran preset kalau data cukup:
    minimal 3 sesi berdurasi 5 menit dan FPS turun lebih dari 8% dari sesi terbaik.
  - Side panel punya strip SESSION / JANK / ASLEEP / THERMAL, diperbarui tiap 200 ms.
  - Jank dihitung terhadap frame time median game, bukan vsync panel, supaya game 30 FPS
    yang stabil tidak dilaporkan 97% jank.
  - Peak temperature tetap tercatat walau game sedang tidak menggambar frame.
  - Bug IPC `window.__secretoIpc[N] is not a function` diperbaiki dengan menangkap nomor
    slot callback, sehingga respons yang datang berdekatan tidak saling menghapus.
- **Skala render (M3, eksperimental)**:
  - `render.rs` menyimpan mode per game dan menerapkan `wm size` 720p/900p hanya selama
    sesi game itu. Journal `wm_size.journal` ditulis sebelum perintah.
  - Reset di akhir sesi, start daemon, `service.sh`, dan `uninstall.sh`.
  - Default Native; UI memberi label `EXPERIMENTAL` dan menjelaskan cakupannya.
- **Produk (M3)**:
  - Empat tab: Games / Session / Policy / System. Network, background apps, preset, dan
    manual boost dilebur ke Policy; thermal guard dan rollback ke System.
  - Capability probe menampilkan ROM, GOS, primitif freeze, `wm size`, cpuset, root, dan
    SELinux lewat perintah `probe`.
  - Guard `ro.product.device=a50` juga ada di binary daemon.
  - Copy Indonesia di UI disapu ke English, termasuk `(referensi)` menjadi `(reference)`.
- **Floating monitor (redesign)**: permukaan terlihat 36 dp dengan window sentuh 44 dp,
  DETAIL 36 Ã— 48 dp, FULL 36 Ã— 54 dp. Sisa 8 dp di sisi dalam transparan tetapi tetap
  bisa disentuh. Border cyan penuh diganti gradient gelap, hairline 1 dp, dan rail status
  2 dp di sisi dalam yang mengikuti warna FPS. COMPACT kini memberi label kecil `FPS`, dan
  suhu/GPU memakai ukuran relatif supaya hierarki teks lebih rapi.

- **Integritas FPS dan recovery (2026-11-25)**:
  - Parser histogram hanya menerima bucket `NNms` dengan `ms > 0` dan `cnt > 0`, jadi baris
    seperti `averageFPS=...` tidak lagi masuk bucket 0 ms dan merusak 1% low.
  - Jalur `gfxinfo` memakai tracker delta per window, bukan angka kumulatif yang dijumlahkan
    berulang.
  - Poll yang terlalu cepat (<0,2 detik) tidak menimpa baseline; bacaan terakhir dipakai
    ulang dengan `age_ms` dan kedaluwarsa setelah 2 detik. Window >3 detik di-rebaseline.
  - Fallback `gfxinfo` hanya dipakai kalau paket benar-benar tidak punya layer
    SurfaceFlinger; game SurfaceView tidak lagi jatuh ke `null` saat window belum siap.
  - Guard single-instance dijalankan sebelum recovery dan tidak menghapus socket yang
    masih menjawab, sehingga daemon kedua tidak bisa membangunkan app atau mereset display
    di tengah sesi.
  - `session::sample` mengabaikan laporan dengan `age_ms > 0` supaya frame yang sama tidak
    dihitung dua kali.
  - 20 unit test Rust, dijalankan di A50. Drill device: recovery `kill -9`, single-instance,
    24 panggilan `fps` beruntun, dan smoke test 17/17 PASS.
- **WebUI Material You redesign (2026-11-25)**:
  - Palet warna diubah dari obsidian-cyan ke Material You dark
    (`#111318` / `#1B1F27` / accent `#A8C7FA`), mengikuti referensi Pixel OS
    Game Space.
  - Radius kartu 24px, border tipis `rgba(255,255,255,0.08)`, button dan badge
    pill-shaped, nav indicator pill dengan accent-soft background.
  - Font stack Inter + JetBrains Mono (dengan fallback system fonts karena
    WebView KSU tidak punya akses internet).
  - Transisi `cubic-bezier(0.2, 0, 0, 1)` (emphasized) untuk semua interaksi.
  - Semua ID binding dan logika `app.js` tetap utuh; tidak ada fitur baru.
  - Verifikasi device: 4 tab (Session, Games, Policy, System) terender benar,
    game detail dengan segmented control dan badge EXPERIMENTAL utuh, tidak
    ada error di logcat. Webroot parity 3/3 MATCH.
  - Game library (tab Games) diubah dari list row horizontal ke grid 2-kolom
    kartu vertikal bergaya cover poster: gradient per-package (golden-angle
    hue spread), inisial game besar di tengah, label source dan preset badge
    di atas, judul + package + tombol Play pill di overlay gradient bawah.
    Tombol Play berukuran 44dp (min tap target), tap card body membuka detail,
    tap Play langsung menjalankan game (diverifikasi: MLBB ter-launch via CDP
    bounding rect + adb input tap).
  - View mode toggle (grid <-> carousel): tombol icon di toolbar Games tab
    mengaktifkan carousel cover flow (kartu tengah besar, kartu samping
    menyinggung dengan scale dan opacity berkurang, dot indicator pill accent).
    Tap card samping untuk slide, tap dot untuk pindah, tap card tengah untuk
    buka detail, tap Play untuk launch. Diverifikasi: Play button di carousel
    menjalankan Auto Chess; toggle grid/carousel bolak-balik normal; tidak ada
    error logcat.
  - Carousel diperbesar (80% width, 312px height) dan mendukung swipe gesture:
    geser kiri/kanan pada stage untuk pindah card, dengan threshold 40px dan
    suppress click setelah swipe supaya tidak membuka detail secara tak
    sengaja. Verifikasi device: swipe left -> Auto Chess, swipe right -> MLBB,
    state CDP mengonfirmasi detail view tetap hidden setelah swipe.
  - Polish UI Pixel OS: carousel hero showcase (title, preset badge, Play pill,
    Tune button) di bawah stage menggantikan tombol Play di dalam card.
    Card carousel jadi pure visual cover. Session card di-redesign dengan
    mini cover ber-hue per game, status dot animasi pulse, badge status
    (STANDBY READY / ACTIVE SESSION), telemetry grid 4-kolom (AVG FPS, 1% LOW,
    JANK, PEAK). "Your games" di Home pakai cover icon ber-gradient per game
    dan tombol Play solid accent. Watermark initial digeser ke atas supaya
    tidak overlap title. Ambient glow backdrop di belakang app container
    sync dengan hue game aktif. Diverifikasi: hero Play launch MLBB, hero Tune
    buka detail view, semua tap target >= 44dp (CDP), tidak ada error logcat.
  - Bug fix: grid dan carousel tidak lagi muncul bersamaan saat pindah dari
    Session ke Games tab. renderGamesList sekarang menyembunyikan grid saat
    mode carousel aktif (sebelumnya grid DOM selalu di-built tapi tidak
    di-hidden). Diverifikasi via CDP: bothVisible=false dalam semua skenario
    (grid, carousel, session->games round-trip).
  - Toolbar Games tab di-rapikan: judul "Game library" dengan sparkle icon
    hijau (indikator auto-detect), search bar full-width dengan icon
    magnifier, tombol refresh/add/toggle jadi icon-only 44dp pill dengan
    stroke-based SVG. Cache buser bump ke v0.1.0-ui2. Search bar dihapus dari
    Games tab karena game list biasanya sedikit (2-5 game) sehingga filter
    tidak diperlukan.
  - Carousel 3D cover flow upgrade: kartu lebih besar (200x268px) dengan
    perspective 1000px, telescoping position (unit pertama full spacing,
    sisanya 55% spacing), rotateY clamped ke Â±52deg, translateZ depth
    (max 3 unit x 60px), dan scale 8% per unit. Drag mengikuti jari 1:1
    (transition disabled saat drag), snap-back dengan spring easing
    cubic-bezier(0.22, 1, 0.36, 1) 0.5s. Velocity-based flick: swipe cepat
    (>0.6 px/ms) melompat 2 kartu. DOM card di-build sekali, hanya
    transform yang diupdate supaya CSS transition beranimasi. Hero dan dots
    sync dengan card center. Cache buser bump ke v0.1.0-ui3.
  - Carousel: clone dihapus, kembali ke N card asli. Tidak loop di ujung:
    kiri mentok berhenti, kanan mentok berhenti. Rubber band effect
    (drag 30% strength) saat swipe di ujung supaya terasa responsif tapi
    tidak melompat. Swipe kiri/kanan ter-verifikasi: MLBB <-> Auto Chess,
    mentok di kedua ujung tidak loop.
  - UI optimization pass (2026-11-26):
    - Toast notification system menggantikan semua alert(). Refresh button
      cukup menampilkan toast "Game library refreshed" (tidak lagi mengubah
      teks tombol). Add game flow menggunakan toast untuk feedback.
    - Add game drawer di-redesign: close button (X) di header, select dan
      input lebih bersih, tombol Add full-width. Tidak ada auto-focus yang
      memunculkan keyboard secara tak terduga.
    - Native bridge `getInstalledApps()` via PackageManager: daftar app di
      Add Game drawer sekarang menampilkan nama app asli (e.g. "Discord",
      "Brave", "Gemini") dengan package name di bawahnya, bukan hanya
      package name mentah.
    - Daemon `derive_label()`: nama game manual/auto/config yang tidak ada
      di BUILTIN_GAMES sekarang di-resolve dari segment terakhir package
      (title-cased) sebagai fallback bila tidak ada di builtin database.
    - "Your games" section dihapus dari tab Session. Tab Session sekarang
      fokus ke instrument cluster dan quick tools saja.
    - Default tab saat buka app: Games dengan carousel (sebelumnya Session).
    - CSS home-games yang tidak terpakai dibersihkan.
    - Cache buser bump ke v0.1.0-ui4.
- **Remove from library + add game modal (2026-11-26)**:
  - Game detail view mendapat tombol "Remove from library" yang mengirim
    `remove_game <pkg>` ke daemon. Daemon menghapus game dari manual, auto,
    config, dan builtin (disabled). Setelah hapus, detail view tertutup,
    carousel diperbarui, dan toast "Game removed from library" muncul.
    Verifikasi device: hapus MLBB -> carousel berkurang dari 2 ke 1 card,
    toast muncul, detail view tertutup.
  - Add game drawer diubah menjadi modal bottom sheet popup. Backdrop
    semi-transparan dengan blur, sheet naik dari bawah dengan animasi
    spring. Tap di backdrop menutup sheet. Drag handle di atas sheet.
    Verifikasi device: tap tombol Add -> modal naik dari bawah, tap
    backdrop -> modal tutup, add game via modal -> toast + card baru.
- **State machine overlay murni (2026-11-25)**:
  - State overlay disatukan ke enum `OverlayState { HIDDEN, DOCKED, DRAGGING,
    PANEL_OPEN }` dengan transisi terpusat lewat `enterState()`. Sebelumnya
    state tersebar di boolean `panelOpen` plus flag drag di touch handler.
  - Setiap transisi dicatat di logcat (`SecretoOverlay: DOCKED -> PANEL_OPEN`)
    sehingga lifecycle bisa di-debug tanpa menebak dari UI.
  - Visibilitas overlay dan keputusan posisi bercabang pada satu field, tidak
    lagi pada beberapa boolean yang bisa tidak sinkron.
  - Verifikasi device: transisi `HIDDEN -> DOCKED` saat game dibuka,
    `DOCKED -> DRAGGING -> DOCKED` saat drag, `DOCKED -> PANEL_OPEN -> DOCKED`
    saat tap buka/tutup panel, `DOCKED -> HIDDEN` saat game ditutup. Per-app
    layout tetap bekerja; 17/17 smoke test PASS.
- **Per-app layout panel (2026-11-25)**:
  - Posisi edge, Y, dan mode HUD (OFF / COMPACT / DETAIL / FULL) disimpan per package
    game di `hud_prefs.xml` dengan key `layout_<pkg>_right`, `layout_<pkg>_y`,
    `layout_<pkg>_auto`, `layout_<pkg>_type`, `layout_<pkg>_fps`.
  - Saat game berganti, layout tersimpan dimuat otomatis; game baru tanpa layout
    tersimpan mewarisi layout global sebagai fallback.
  - Pref global (`hud_right`, `hud_y`, `hud_type`, `fps_overlay_enabled`) tetap
    diperbarui sehingga upgrade atau game baru mendapat posisi yang konsisten.
  - Panel di 720p: bila tinggi layar tidak cukup, blok status tetap di scroll
    sehingga semua tombol mode dan preset tetap terjangkau (`setPanelMerged`).
  - `bubbleY` selalu mengikuti posisi bubble terakhir, jadi berganti game tidak
    menimpa posisi game sebelumnya dengan posisi panel yang sedang terbuka.
  - Smoke test `fps live` kini mencoba ulang sekali setelah 2 detik bila snapshot
    pertama masih `null`, sama seperti cek `oom_score_adj`.
  - Verifikasi device: MLBB kiri-Y299-FULL, Auto Chess kanan-Y93-DETAIL. Berganti
    game dua arah, posisi dan mode masing-masing tetap. Panel 720p scroll utuh,
    semua tombol terjangkau. 17/17 smoke test PASS.
- **Audit komunitas dan intervensi resmi (2026-11-25)**:
  - Pembanding: `uperf` (3.408 bintang), `fas-rs` (1.124), `AZenith` (151), `GameSpace` (44),
    `PerfGame` (10), `ROR` (5). Detail di `docs/COMMUNITY-COMPARISON.md`.
  - Game Mode `--downscale 0.667` terbukti bekerja di MLBB (`Scaling:0.667`, transform
    1.4088), tetapi `reset` tidak mengembalikan layer sampai surface game dibuat ulang.
    Karena itu render scale tetap memakai `wm size`.
  - Game Mode `performance` ditolak MLBB (`performance not supported`); hanya `standard`
    dan `custom` yang tersedia.
  - Affinity tidak diubah: `RenderThread` sudah `Cpus_allowed_list: 4-7` dengan mask `f0`.
  - Thermal HAL menurunkan `cpu4` max dari 2.314 GHz ke 1.768-1.898 GHz saat 83-84 Â°C.
    Preset hanya menulis `scaling_min_freq`, jadi thermal tetap menjadi pengaman.
  - I/O stock sudah `cfq`, readahead 128, dirty 20/10; tidak ada knob baru.
  - Render scale in-match: `gpu_busy` 79,6% â†’ 68,5%, FPS 49,1 â†’ 58,9, tetapi scene berubah
    selama sampel. Dicatat sebagai indikasi, bukan A/B terkontrol. Bubble HUD tetap utuh
    di 720p (`frame=[1444,188][1560,304]`).

- **Artwork asli di game card (2026-11-25)**:
  - Sumber mengikuti cara game launcher: halaman Play Store `details?id=<pkg>` memuat
    ikon 512x512, banner 1024x500, dan warna dominan banner di payload awal.
    Diverifikasi di host dan device: MLBB butuh `gl=ID` (US 404), Free Fire/Discord
    jalan di `ID` maupun `US`.
  - `GameArt.java` mengambil halaman dengan User-Agent browser, memilih entri
    persegi >= 256 px untuk ikon dan entri rasio 1,85-2,25 dengan lebar >= 800 px
    untuk banner, lalu mengunduh `=s160` / `=w512` supaya ringan di A50.
  - Hasil disimpan di `cache/art/<pkg>.cover.jpg`, `.icon.png`, `.json`, `.poke`
    (banner 36-38 KB, ikon 45-55 KB pada uji MLBB dan Auto Chess). Cache berlaku
    7 hari; hasil ikon-only dicoba ulang setelah 6 jam supaya fetch yang gagal sembuh sendiri.
  - Bridge `getGameArt(pkg, callback)` berjalan di thread background dan memanggil
    balik JS lewat `evaluateJavascript`, sama seperti `sendSocketAsync`.
  - UI memasang `.card-art` (banner, gradient scrim) dan `.game-tile-icon` (ikon
    membulat) di grid maupun carousel, memakai warna dominan untuk `--tile-hue`.
    Huruf inisial hanya dipakai sebelum artwork tersedia.
  - Fallback tanpa jaringan memakai `PackageManager.getApplicationIcon`, jadi card
    tetap menampilkan ikon aplikasi asli. Diuji dengan iptables per-uid: 4/4 card
    ikon-only, tanpa gambar rusak, lalu banner kembali setelah aturan dihapus.
  - Verifikasi device lewat CDP: carousel dan grid menampilkan banner dan ikon asli
    MLBB + Auto Chess, halaman detail memakai ikon asli, dan cache bertahan setelah
    app di-force-stop lalu dibuka lagi.

- **Session reports dapat dilipat (2026-11-25)**:
  - Bagian riwayat di halaman detail tidak lagi memanjangkan halaman. Header selalu
    terlihat dengan jumlah sesi dan chevron; daftar 10 sesi plus saran preset hanya
    muncul setelah header ditap.
  - Header memakai target sentuh 44 px, `aria-expanded`/`aria-controls`, fokus
    terlihat, dan chevron berputar saat terbuka. State di-reset ke tertutup setiap
    kali halaman detail dibuka.
  - Verifikasi device: saat tertutup 10 SESSIONS ditampilkan, body `display: none`,
    dan halaman cukup pendek; setelah ditap 10 baris muncul; setelah back dan buka
    lagi, bagian kembali tertutup.

- **Preset Policy tidak lagi menipu saat idle (2026-11-25)**:
  - `apply_preset` di daemon hanya mengembalikan pesan `Profile saved; applies on next launch`
    tanpa benar-benar menyimpan kalau tidak ada game di foreground. UI dulu tetap
    mengubah tombol aktif beberapa detik lalu kembali, tanpa penjelasan.
  - Sekarang keempat tombol preset dan tombol Apply boost dinonaktifkan kalau
    `game_pkg` kosong, dan muncul catatan `Select a game first to change its preset
    or apply a boost.` Tombol tetap 44 px saat aktif.
  - Perubahan hanya WebUI, daemon tidak disentuh. Verifikasi device: idle â†’ 4/4 preset
    dan Apply boost disabled; tap sungguhan lewat CDP tidak mengubah `game_profiles.json`
    dan tidak mengubah label tombol.

### `v2.4.0` - 2026-11-25

```text
fix: honest live FPS, sticky presets and stable thermal hysteresis
```

Perubahan:

- **FPS**: TimeStats di-enable otomatis; layer basi dideteksi (2 poll tanpa frame) lalu `-clear` + `-enable` ulang; fallback `averageFPS` dihapus supaya tidak ada lagi angka 60 palsu; P1 low dihitung dari histogram window berjalan dan di-clamp supaya tidak melebihi FPS.
- **Preset**: keep-alive setiap 5 detik, hanya menulis kalau nilai benar-benar drift. Clock tidak lagi balik ke stock karena reset Samsung. Perubahan preset dari WebUI/panel ikut terbaca tanpa restart game.
- **Thermal**: ambang Warn 87 Â°C, kembali ke Game di 82 Â°C, Crit 92 Â°C. Extras (swappiness, DND, renice, BBR) hanya dijalankan sekali per sesi game, bukan setiap transisi suhu.
- **Apply**: min freq di-clamp ke `scaling_max_freq` yang sedang aktif (thermal cap), dan kegagalan satu write tidak lagi rollback ke stock; keep-alive yang retry.
- **Telemetry**: `read_u32` sekarang mem-parse nilai berakhiran `%` (mis. `gpu_busy` 78%) supaya `busy_pct` tidak lagi 0.
- **HUD watchdog**: kalau proses overlay mati (install APK / LMK), daemon menyalakan ulang foreground service dan menulis `oom_score_adj=-800`. Watchdog juga memeriksa layer overlay di SurfaceFlinger, jadi service yang hidup tanpa window tetap di-restart.
- **Log**: setiap baris daemon diberi timestamp WIB; `service.sh` merotasi log di 512 KB.
- **APK**: `versionName=2.4.0`, `versionCode=240`; warna FPS memakai nilai bulat supaya cocok dengan angka yang tampil.
- **Build**: `build-hud-apk.ps1` mendeteksi JDK Adoptium otomatis dan mengekspor `JAVA_HOME` untuk `d8`/`apksigner`.
- **Test**: `smoke-test.ps1` mengecek 14 titik secara otomatis (termasuk konsistensi DND) dan melaporkan PASS/FAIL.
- **Sinkronisasi panel/app**: `heads_up_blocked` sekarang membaca setting asli (cache 5 detik), tombol Apply Profile memakai preset game yang dipilih dan tidak mengubah clock saat game di background (hanya menyimpan untuk launch berikutnya).
- **Floating monitor dua arah**: app punya segment OFF/FPS/+TEMP/+GPU yang memakai prefs sama dengan side panel; OverlayService mendengarkan perubahan prefs. Selector preset app dibatasi ke `[data-preset]` supaya tidak menghapus state aktif tombol monitor.
- **Smoke test**: tanpa game aktif, pengecekan terkait game ditandai SKIP, bukan FAIL.
- **Responsive**: diuji pada lebar 320/360/411/540/700/820 CSS px, tanpa overflow horizontal dan semua tombol >= 44 px (tombol PLAY 56x44 px, padding 8 px, teks terpusat (gap kiri=kanan 14 px)). Layout berubah dua kolom mulai 700 px. Activity console dikunci portrait; overlay HUD tetap landscape saat game.
- **Versi**: modul naik ke v2.4.0.

Testing (Auto Chess, Galaxy A50, landscape):

```text
Sebelum:
  FPS battle 47.9, jank 20.3%
  GPU Dynamic / 385 MHz, CPU big min 1248 MHz
  monitor stuck di 61

Sesudah:
  clock hold Booster / 683 MHz + CPU big min 1508 MHz selama 60 detik
  battle 50.2 FPS, jank 14.4%
  lobby 58.3 FPS, jank 1%
  monitor live: 60 / 79 C / 683 MHz
```

Post-reboot (verifikasi akhir):

`	ext
modul v2.4.0 aktif, modules_update kosong
daemon v2.4.0 start dengan timestamp
APK versionName=2.4.0 / versionCode=240
overlay otomatis hidup saat game dibuka
preset ESPORTS diterapkan: Booster / 683 MHz, CPU big min 1508 MHz
saat keluar game: governor Interactive / 260 MHz, swappiness 130,
BBR westwood, heads-up kembali aktif (restore_all bekerja)
`

Catatan: thermal HAL Samsung tetap membatasi CPU big ke ~1.77-1.98 GHz saat 80-82 Â°C, jadi battle berat belum 60 stabil penuh.

---

### `0aa121d` - 2026-11-24

```text
feat: seamless edge monitor, cockpit panel and SurfaceFlinger FPS
```

Perubahan:

- **Floating monitor**: 4 mode dengan ukuran baru (OFF 14Ã—48, FPS 44Ã—44, +TEMP 46Ã—48, +GPU 48Ã—62 dp), semua memenuhi tap target minimal 44 dp.
- **Seamless bezel docking**: `bg_edge_handle.xml` dan `bg_edge_handle_left.xml` memakai layer-list inset negatif `-3dp`; stroke luar tidak terlihat dan sudut dalam rounded 10 dp. Grip bar baru `bg_handle_grip.xml`.
- **Konten simetris**: `view_bubble` jadi vertikal + `gravity=center`, `txt_bubble_fps` center + `maxLines=3`, jadi mode DETAIL dan FULL tidak terpotong.
- **Warna dinamis**: FPS cyan/hijau/amber/merah, suhu amber/merah, GPU abu-abu, memakai `SpannableStringBuilder`.
- **Touch**: touch slop dinamis, press state, ambang tap 320 ms / 22 dp, fling inward 320 ms / 36 dp, haptic saat tap.
- **Docking & clamp**: `dockedX()` dan `clampY()` tanpa margin supaya handle benar-benar menempel dan bisa digeser sampai ujung layar.
- **Side panel cockpit**: header fixed (hero FPS, GPU, CPU, network, battery) + aksi scrollable (Boost RAM, Notifs, Bypass CHG, No GOS) + preset switcher + segmen Floating Monitor.
- **Daemon**: FPS dari SurfaceFlinger `--timestats` dengan tracking per layer dan P1 low dari histogram; deteksi GOS; command `set_heads_up`, `set_bypass_charge`, `gos_disable/restore`; restore `charging_enabled` saat rollback; poll game 250 ms dengan keluar instan di launcher/system.
- **Snapshot**: field baru `gos_disabled`, `has_gos`, `bypass_charging`.
- **Manifest**: `MainActivity` dan `GameLibraryActivity` dikunci portrait agar console tidak melebar saat keluar dari game landscape.
- **WebUI**: rewrite dashboard GameSpace dengan tab Home / Games / Network / Settings, hero card, quick dock, dan multi-target ping.
- **Build**: APK disalin ke payload priv-app; `customize.sh` memasang sebagai priv-app dan whitelist deviceidle.
- **Root**: `MainActivity` meminta akses `su` lebih awal; `WebAppInterface` punya eksekusi shell umum via `su`.

Testing:

- build: `cargo build --release` tanpa warning, APK + ZIP sukses.
- device: Galaxy A50 (`RR8M50C0W8T`), landscape Auto Chess (`com.mobilechess.gp`).
- overlay: OFF / FPS / +TEMP / +GPU tampil simetris, dock kiri dan kanan seamless, tap membuka panel dari kedua sisi, drag + snap berfungsi.
- daemon: pid aktif, socket `list_games` merespons, log transisi state normal.
- modul: update via `ksud module install` + reboot, payload webroot/APK/daemon sinkron.
- parity: `module-src/webroot` dan `hud-app/assets/webroot` identik (3 file).
- bersih-bersih: 104 screenshot test di `/sdcard` dan file test di `/data/local/tmp` dihapus.

---

### `f72310c` - 2026-11-24

```text
feat: polished GameSpace UI, edge FPS handle, preset theming and dead-code cleanup
```

Perubahan:

- Game library grid + halaman detail.
- 4 preset dengan warna aksen.
- Edge FPS handle.
- Side panel responsif.
- `game_preset` ditambahkan ke snapshot.
- Sinkron preset dua arah.
- Dead code dibersihkan di Java, WebUI, dan Rust.
- Build daemon tanpa warning.

---

### Template entri baru

```markdown
### `<hash>` - `<tanggal>`

`feat/fix/refactor: <judul singkat>`

Perubahan:
- ...
- ...

Testing:
- build: ...
- device: ...
- WebUI: ...
```

---

## 10. Kesimpulan

Secreto Space stabil dan layak dipakai harian. Fase berikutnya sebaiknya difokuskan pada perbaikan arsitektur, bukan penambahan fitur besar yang tidak perlu.

---

### `capture-presets` - 2026-11-26

`feat: preset kualitas rekaman + indikator timer di side panel`

Perubahan:
- `capture.rs`: ladder bitrate ala ROR; preset `lite` (6 Mbps + `--size` turunan 480p dari `wm size`), `std` (8 Mbps, 720p), `high` (16 Mbps native). `screenrecord` tidak punya flag fps, jadi fps mengikuti panel.
- `record_start <preset>` via IPC; tanpa argumen = `std`.
- `record_status` kini mengembalikan `elapsed`; daemon menulis `record.start`.
- Side panel: segmen preset 480p/720p/1080p (tersimpan di prefs `record_preset`), tombol REC menampilkan timer berjalan (`STOP REC m:ss`), dan status resync tiap 1 detik saat panel terbuka (rekaman yang berhenti sendiri karena limit 300 s kini otomatis terdeteksi).

Testing:
- device: `record_start lite` -> cmdline `--bit-rate 6000000 --size 480x1040`; `high` -> `--bit-rate 16000000` tanpa `--size`; kedua file tersimpan dan ter-scan galeri; rasio ukuran file sesuai bitrate.
- panel E2E: tap LITE ter-highlight, REC -> STOP REC 0:04 merah dengan timer, stop -> Recording saved.

### `priority-boost` - 2026-11-27

`feat: renice + ionice proses game berjurnal saat sesi aktif`

Perubahan:
- `secretod/src/priority.rs`: saat sesi game mulai, proses game di-boost (`renice -n -10` + `ionice -c 2 -n 0`), dengan nilai nice dan I/O priority asli dicatat dulu ke `/data/adb/secreto_space/priority.list`.
- `reapply(pkg)` di loop keep-alive 5 detik: menjaga prioritas tetap aktif kalau engine game mereset nice sendiri, sekaligus menangkap proses yang baru spawn setelah `session::start`.
- `restore()` saat keluar game (`Idle`) dan di `session::recover()` (crash/reboot) dengan guard `pid_matches()` membaca `/proc/<pid>/cmdline` agar PID yang ter-recycle tidak salah dikembalikan.

Testing:
- Unit test Rust: 22/22 PASS di A50 (`parse_ioprio_be`, `parse_nice_from_stat`).
- E2E device (MLBB): `priority.list` ditulis (`13881 -20 2 4`), `ionice` naik ke `Best-effort: prio 0`; saat keluar game `priority: restored 1 pids` dan journal hilang; smoke test PASS.

### `sidepanel-theme-sync` - 2026-11-26

`feat: aksen side panel mengikuti preset game (tema senada dengan app)`

Perubahan:
- `accentColor()` mengikuti palet WebUI: ECO hijau `81C995`, BAL biru `A8C7FA`, PERF amber `FFB95E`, ESPORTS lime `C6FF00`.
- `styleSegment` dan tombol quick aktif (DND/BYPASS/GOS) memakai gradient aksen dinamis (soft fill + stroke 1dp, corner 10dp), bukan drawable cyan statis.
- Grip bubble dan label FLOATING MONITOR ikut aksen; warna FPS tetap data-driven (cyan/hijau/amber/merah) karena itu sinyal, bukan tema.
- Tipografi: 32 dari 38 elemen monospace pindah ke `sans-serif-medium`; nilai (FPS, timer strip) tetap monospace untuk stabilitas visual.
- Aksen diterapkan ulang saat preset berubah (WebUI maupun panel) dan saat service start.

Testing:
- E2E device: preset ESPORTS -> seluruh aksen lime; tap PERF -> seluruh aksen berganti amber real-time tanpa delay (screenshot).
- Tidak ada regresi: struktur panel, touch target 44dp+48dp, dan sinkronisasi dua arah tetap utuh.

## 11. Laporan Terbaru (2026-11-28, tata letak Policy, carousel non-loop & logo Pixel OS)

### Perubahan yang diselesaikan

| Item | Ringkasan | Verifikasi |
|---|---|---|
| **Floating HUD di tab Policy** | Kartu Floating HUD (`Overlay bubble`) dipindah dari tab Session ke bawah header `Policy` di `module-src/webroot/index.html` | Screenshot tab Policy & Session di HP (`1920x1080` / `1080x2340`) |
| **Carousel Game non-loop** | Swipe dan tap kartu samping di `module-src/webroot/app.js` mentok di kartu pertama/terakhir tanpa wrap-around; drag di ujung memakai redaman karet `0.3` | Swipe kiri/kanan di tab Games pada HP terverifikasi mentok |
| **Penyelarasan deskripsi** | Sub-hint tab Policy diperbarui menjadi `Floating HUD, presets and background apps`; deskripsi Floating HUD disesuaikan ke `Show live FPS, temperature and quick side panel over games.` | Screenshot tab Policy (`ui21`) |
| **Logo aplikasi Pixel OS** | Adaptive icon baru (`hud-app/res/mipmap-anydpi-v26/ic_launcher.xml`, `ic_launcher_background.xml`, `ic_launcher_foreground.xml`) + fallback `ic_launcher.xml` bertema Material You gelap (`#111318`, `#A8C7FA`, `#81C995`) + `<monochrome>` | Build `hud-app/SecretoSpace.apk` sukses & terpasang di HP; `OverlayService` tetap sinkron |

---

## 12. Laporan Sebelumnya (2026-11-27, capture preset, tema side panel & priority boost)

### Fitur & perbaikan yang diselesaikan

| Item | Ringkasan | Verifikasi |
|---|---|---|
| **Capture di side panel** | Screenshot & screenrecord dipusatkan di side panel; panel duplikat di WebUI dihapus (`capture.rs` + `OverlayService`) | IPC `screenshot`/`record_start`/`record_stop` PASS; media scan galeri |
| **Preset kualitas rekaman + timer** | Preset `lite` (480p 6M), `std` (720p 8M), `high` (1080p 16M) ala ROR; `record_status` mengembalikan `elapsed`; timer `STOP REC m:ss` + resync tiap 1s saat panel terbuka; `--time-limit 0` (tanpa batas waktu, berhenti saat stop/keluar game) | Cmdline `--bit-rate`/`--size`/`--time-limit 0` terverifikasi; timer `STOP REC 0:04` tampil di panel |
| **Tema dinamis side panel** | Aksen panel mengikuti preset aktif (ECO hijau, BAL biru, PERF amber, ESPORTS lime); 32 label pindah ke `sans-serif-medium`, nilai telemetri tetap monospace | ESPORTS lime -> tap PERF berganti amber real-time di screenshot |
| **Renice + ionice game** | `secretod/src/priority.rs`: boost proses game (`renice -10`, `ionice -c 2 -n 0`) berjurnal di `priority.list`, keep-alive `reapply(pkg)` tiap 5s, restore dengan guard `/proc/<pid>/cmdline` | 22/22 unit test Rust PASS; E2E MLBB boost -> restore + smoke test PASS |

### Kondisi akhir

- Daemon baru (`667.336` byte) terpasang persisten lewat `ksud module install` + reboot.
- `smoke-test.ps1` PASS; device IDLE, layar native `1080x2340`, tidak ada journal tersisa.
- Commit lokal `5138ab9` (belum di-push sesuai aturan kerja).

---

## 13. Laporan Sebelumnya (2026-11-26, sesi persistensi state)

### Masalah yang dilaporkan user

"Aplikasi tidak pernah menyimpan perubahan terakhir; hanya pengaturan game yang menyimpan." HUD yang di-off lalu app ditutup-buka kembali menyala lagi, begitu juga toggle lain.

### Akar masalah (3 bug + 2 follow-up)

| Bug | Penyebab | Perbaikan |
|---|---|---|
| HUD nyala lagi setelah buka app | `MainActivity` & `BootReceiver` selalu start overlay; tidak ada master switch | `hud_master_enabled` tersimpan saat toggle; auto-start hanya saat master on |
| HUD nyala lagi di game lain | `applyLayoutFor` membaca key per-game `layout_<pkg>_fps` yang stale | HUD on/off ditulis ke global + semua key per-game (`setFpsOverlayEverywhere`) |
| Bypass/DND tidak ingat state | `bypassActive=false` / `dndActive=true` hardcoded di `app.js` | Sinkron dari snapshot tiap poll (`battery.bypass_charging`, `heads_up_blocked`) |
| Follow-up 1 | `setFpsOverlayEverywhere` memakai filter `.fps` padahal key memakai `_fps`, jadi per-game key tidak ikut | Filter `layout_*_fps`; E2E: ON/OFF menulis global + MLBB + Auto Chess + CoC |
| Follow-up 2 | Sinkronisasi DND terbalik: `heads_up_blocked=true` (DND aktif) ditampilkan sebagai NOTIF ON | `dndActive = heads_up_blocked`; CDP verifikasi FOCUS DND aktif |

### Verifikasi

- Master HUD: off -> force-stop + buka ulang -> service tidak nyala; on -> service hidup (dumpsys service count).
- Per-game keys: toggle OFF menulis global + ketiga game false; toggle ON menulis semuanya true (prefs XML device).
- Tombol quick: label/kelas mengikuti snapshot (CDP).
- Logcat: nol FATAL, nol error overlay; state machine sehat.
- Bersih-bersih device: `/data/local/tmp` hanya file runtime, log di-truncate, `modules_update` kosong.
- Semua lewat ADB nirkabel; tidak perlu reboot (perubahan app-side).

### Git

Commit `97b4104`, `9fc225d`, `654d748` ter-push ke `origin/main`. Payload ZIP diperbarui (604.373 byte).

### Catatan perangkat

Saat pengujian, `system_server` GSI crash-restart 2x (load spike; bukan karena perubahan kita) dan sempat berhenti di FallbackHome; pulih dengan reboot dan seluruh verifikasi selesai setelahnya.

---

## 14. Laporan Sebelumnya (2026-11-25, pembersihan & side panel instan)

### Yang dihapus (gimmick)

| Fitur | Alasan |
|---|---|
| Boost RAM (`clean_ram` / `drop_caches`) | Cache langsung terisi balik; di 4 GB bisa picu jank sesaat. Hapus dari WebUI, side panel, dan daemon. |
| Tombol Apply boost (`apply_game`) | Idempotent dan tidak memakai preset terpilih; preset per game sudah otomatis saat sesi mulai. |
| `gov-rail` di tab Session | Duplikat info governor yang sudah ada di Policy/System. |
| File sisa repo root | Screenshot sementara dan file referensi HTML dihapus; `cdp-eval.ps1` pindah ke `tools/`. |

### Side panel instan (komparasi komunitas)

Bedah kode asli komunitas: ROR memakai `UsageStatsManager.queryEvents` window besar + fallback `dumpsys`, dengan loop monitor yang selalu repost; AZenith memakai `IProcessObserver` binder push plus koreksi focused-task tiap 1 detik (pola "focused task as authority").

Adopsi (pola, bukan copy; kredit di `THIRD_PARTY_NOTICES.md`):

- Command `fg` baru di daemon: foreground package dari cache `FG_CACHE` yang di-refresh loop deteksi tiap 250 ms (`dumpsys window displays`).
- Overlay bertanya foreground tiap 200 ms via socket, dan menyembunyikan bubble begitu fg bukan game.
- Loop telemetri overlay pindah ke `HandlerThread` khusus dengan repost tanpa syarat, jadi main thread tidak bisa diblokir IPC dan rantai tidak bisa mati.
- `UsageStatsManager` dibuang setelah terbukti `queryEvents` memflush event launcher telat di GSI ini; satu sumber kebenaran lebih bersih dan tanpa izin ekstra.

Hasil terukur: HOME -> bubble hilang **245-375 ms** (3 run), sebelumnya 0,9-1,2 s.

### Verifikasi akhir

- Smoke test **PASS** setelah reboot; daemon 635.752 byte persisten via `ksud module install`.
- `clean_ram` dan `apply_game` dibalas `unknown command` di daemon baru.
- Device bersih: state IDLE, layar native 1080x2340, journal kosong; `/data/local/tmp` hanya berisi file runtime (snapshot, socket, log).
- Sinkronisasi dua arah app <-> side panel tetap PASS (preset, DND, bypass, HUD).
- Git: commit `42f52ec` ter-push ke `origin/main`; working tree bersih.

---

## 15. Rilis 0.1.1 (2026-12-03, kernel enforcing)

Rilis patch setelah modul dipasang di kernel yang terkunci enforcing. Tidak ada fitur
baru; isinya tiga perbaikan dan satu pembersihan test.

### 15.1 IPC `priv_app` di SELinux enforcing

Aplikasi (`com.secreto.space`, `priv_app`) tidak bisa membuka Unix socket daemon karena
kernel menolak `connectto` ke `su` dan akses ke `shell_data_file`. `setenforce 0` tidak
tersedia di perangkat ini. Perbaikan: empat aturan di `module-src/sepolicy.rule`, dimuat
native oleh KernelSU saat boot.

```text
allow priv_app shell_data_file dir { search read open getattr }
allow priv_app shell_data_file sock_file { read write open getattr }
allow priv_app su unix_stream_socket { connectto read write getattr }
allow priv_app shell_data_file file { read open getattr }
```

Keempatnya harus ada; menghapus salah satu membuat IPC gagal lagi. Tidak ada aturan
`permissive`, tidak ada `dontaudit`, dan tidak ada fallback `su`/`nc` per panggilan di
aplikasi (terlalu mahal untuk polling 200 ms).

### 15.2 Ceiling CPU tidak lagi memicu retry storm

Dua perilaku driver cpufreq Samsung:

- menulis `scaling_max_freq` dengan nilai yang sudah sama membuat driver menerapkan ulang
  limiter internal dan menurunkan ceiling (2314 -> 1898 MHz);
- saat panas, platform menerima tulisan tetapi menahan nilai lebih rendah (clamp termal).

Kode lama memakai `write_verified` untuk keduanya, jadi clamp dicatat sebagai error dan
keep-alive 5 detik mengulang tulisan yang sama tanpa henti. Perbaikan di
`sysfs::write_max`: lewati tulisan no-op, terima readback di bawah target sebagai clamp
platform (log sekali `held at ... by the platform (requested ...)`), dan anggap error
hanya bila readback di atas target. `profile_drifted` juga hanya menandai drift bila
nilai di atas target, sehingga clamp termal bukan drift.

### 15.3 Snapshot stock memakai batas hardware

`StockSnapshot` dulu merekam `scaling_min_freq`/`scaling_max_freq` apa adanya. Capture
yang terjadi saat CPU ter-clamp atau profil masih aktif menyimpan nilai sementara sebagai
"stock", lalu memulihkannya saat game keluar sehingga perangkat tertahan di clock rendah.
Sekarang `cpu0_min/max` dan `cpu4_min/max` dibaca dari `cpuinfo_min_freq` /
`cpuinfo_max_freq`, fallback ke `scaling_*` bila node tidak ada.

### 15.4 Smoke test

Dua kegagalan lama ternyata bug test, bukan bug daemon:

- tabel `BATTERY` memakai nilai preset lama; sekarang sesuai `profile.rs`, termasuk cek
  `cpu0.little.min_freq` dan `cpu4.big.min_freq`;
- state `WARN` memakai `warn_min` untuk GPU floor, bukan `gpu_min`;
- perintah `session_status` lewat `nc` tidak berada di dalam `su -c`, jadi berjalan sebagai
  user `shell` dan ditolak socket; quoting diperbaiki.

### 15.5 Verifikasi

| Cek | Hasil |
|---|---|
| SELinux | `Enforcing`; `setenforce 0` tidak dipakai |
| Denial IPC | 0 baris `SecretoIPC`/`priv_app` di logcat |
| Modul | `v0.1.1` (1001), `sepolicy.rule` 790 byte |
| Daemon | `v0.1.1`, 681.032 byte, SHA256 `47acf1a6...e628a8` |
| APK | `0.1.1` (1001); 26 entri ZIP identik dengan build lokal |
| Snapshot saat idle | `cpu4_max` 2314000 (dari `cpuinfo`, bukan nilai ter-clamp) |
| Saat game | state `GAME`, preset cocok (Dynamic / 260 MHz / 702 / 1040) |
| Restore keluar game | governor `Interactive`, GPU 260000, min 702/1040, `cpu4` max 2314000 |
| Retry storm | 0 baris `re-apply` |
| Smoke test | **20/20 PASS** setelah reboot dengan MLBB terbuka |

Catatan termal: pada 80-86 Â°C platform memang menahan `cpu4` max di 1.664-1.976 GHz.
Daemon mencatat clamp sekali per perubahan state, tidak melawan; setelah dingin (68 Â°C)
platform sendiri mengembalikan 2314000.

### 15.6 Artefak

- `SecretoSpace-v0.1.1-A50.zip` - 648.655 byte (APK 0.1.1, daemon baru, `sepolicy.rule`).
- ZIP 0.1.1 baru menggantikan 0.1.0 di working tree; riwayat ZIP 0.1.0 tetap ada di Git.
- Branch: `feat/manager-game-space`.

## 16. Rilis 0.1.1 (lanjutan, 2026-12-03, recorder/export & verifikasi perangkat)

### 16.1 Recorder streaming ala AZenith

`session.rs` kini menulis CSV per detik (flush tiap 5 baris), lalu menutup sesi dengan
JSON atomik (`tmp` + rename). Aturan yang dipakai:

- segmen di bawah 30 detik dibuang, bukan diekspor;
- retensi global: 30 sesi terbaru **atau** 20 MiB, hapus yang tertua;
- nama file `<pkg>_<yyyyMMdd>_<HHmmss>` memakai waktu lokal (`localtime_r`/`mktime`,
  fallback `civil_from_days` murni Rust);
- nilai tidak tersedia ditulis `-1`, bukan angka palsu;
- CSV yatim (daemon di-`kill -9` saat rekam) dipulihkan jadi JSON `incomplete:true`
  dengan `reason:"recovered"`; `preset` dan `slept_apps` diambil dari journal sesi;
- rute IPC `session_record start|stop|status` terpisah dari rute capture;
- WebUI tombol **Export now / Start recording**, penampil JSON v2 dengan badge
  `incomplete`, dan daftar export dari `.json` yang sudah final.

### 16.2 Deteksi foreground native di GSI

Tabel kode transaksi `IActivityTaskManager.getFocusedRootTaskInfo()` di-hardcode untuk
AOSP (31 di API 36). GSI A50 ternyata menempatkan getter di **32**. Kode diubah jadi
daftar kandidat yang di-probe saat startup dan divalidasi terhadap paket foreground
sungguhan; string aksi Intent (`android.intent.action.*`) tidak lagi dianggap paket.

Hasil di perangkat: `{"native":true,"code":32,"foreground":"com.mobile.legends","sdk":36}`.
Daemon tidak lagi `fork` + `dumpsys` tiap detik.

### 16.3 Prediktor thermal berhenti berflap

Akar masalah: early-WARN dipicu di 80 Â°C, tetapi state `Warn` langsung kembali ke
`Game` saat suhu â‰¤82 Â°C. Sesi 51 detik mengalami transisi `Game â†” Warn` tiap tick dan
re-apply profil berulang â€” ini yang sebenarnya merusak metrik, bukan game-nya.

Perbaikan:

- latch histeresis Schmitt: menyala saat forecast â‰¥80 Â°C, mati hanya saat â‰¤77 Â°C;
- forecast di-clamp ke 95 Â°C (dulu sempat tercatat 159 Â°C dari gradien bising);
- log hanya pada rising edge;
- state `Warn` baru kembali ke `Game` kalau suhu **dan** prediksi sudah dingin.

| Metrik Â· sesi MLBB | Sebelum | Sesudah |
|---|---|---|
| rata-rata FPS | 27,4 | 58,6 |
| 1% low | 1,8 fps | 30,3 fps |
| jank | 8,8% | 2,2% |
| transisi state | tiap detik | 4 kal per ~90 detik |

### 16.4 Sleep app lebih aman

Sebelumnya 34 aplikasi di-force-stop termasuk Authenticator, WhatsApp dan ShopeePay.
`apps.rs` kini men-seed whitelist sekali saja (marker `sleep_whitelist.seeded`) berisi
OTP/chat/payment dan layanan platform. Kandidat turun **34 â†’ 27**. Whitelist tetap
bisa diedit dari console; marker mencegah default menimpa pilihan user kemudian.

### 16.5 Console sebagai permukaan kontrol sesi

Tombol Export berada di console, tetapi membuka console dulu mengakhiri sesi â€” jadi
tombol itu mustahil dipakai. Daemon kini mengecualikan `com.secreto.space` dari deteksi
keluar game, menjaga pause setelah `End session`, dan `session_start` menghapus pause
lama. Alur `game â†’ console â†’ Export â†’ End` sekarang berfungsi dan tidak restart.

### 16.6 Bug yang ketemu karena test benar-benar dijalankan

Binary unit test cross-compiled di-push dan dijalankan di perangkat (`--target
aarch64-linux-android`). Dari 42 test, satu gagal: `safe_name` mempertahankan semua
titik, sehingga `../etc/passwd` menjadi `.._etc_passwd` dan masih bisa keluar dari
folder export. Sekarang titik hanya dipertahankan di antara karakter nama.

### 16.7 Verifikasi final

| Cek | Hasil |
|---|---|
| Unit test di perangkat | **42/42 PASS** |
| `test-recorder.ps1` | **18/18 PASS** (export 37 sampel, segmen 7 dtk dibuang, `kill -9` pulih dengan preset) |
| `test-retention.ps1` | 35 file â†’ 30; 35 Ã— 900 KB â†’ 23 file / 20.703.105 byte (â‰¤20 MiB) |
| WebView asli (CDP) | tombol **Export now** â†’ `Exported 43 samples`, 0 error JS |
| Binder | `native:true`, `code:32`, `sdk:36` |
| SELinux | `Enforcing`, 0 AVC denial untuk `secreto` |
| Smoke test | **PASS** (state IDLE, modul 0.1.1, 0 keepalive error) |

### 16.8 Artefak & Git

- `secretod` 733.712 byte, SHA256 `47687762â€¦F031C`.
- `SecretoSpace.apk` 116.855 byte.
- `SecretoSpace-v0.1.1-A50.zip` 682.373 byte, SHA256 `295750D8â€¦E41A`.
- Commit `d1cd4f1`, `a7ca443`, `d62c478`, `784492a` â€” semua sudah di-push ke
  `origin/feat/manager-game-space`.

## 17. Rilis 0.1.1 (lanjutan, 2026-12-04, AstralOptimization & floor GPU)

Sesi ini menguji Secreto Space berdampingan dengan
[AstralOptimization 4.0.0](https://github.com/Liliya2727/AstralOptimization/releases/tag/4.0.0),
lalu memperbaiki dua bug yang baru terlihat karena uji itu benar-benar dijalankan.

### 17.1 Tidak ada tabrakan dengan AstralOptimization 4.0.0

AstralOpt pada awalnya dijalankan sebagai binary di `/data/local/tmp` (bukan sebagai
modul) supaya pengujian bisa dibatalkan tanpa reboot. Setelah lolos, modul dipasang
permanen (bagian 18). Hasil audit path dan knob:

| Area | Secreto Space | AstralOpt 4.0.0 |
|---|---|---|
| Modul | `/data/adb/modules/secreto_space` | `/data/adb/modules/AstralOpt` |
| Config | `/data/adb/secreto_space` | `/data/adb/.config/AstralOpt` |
| Binary | `secretod` | `AstralOpt` |
| Scheduler | `renice` / `ionice` saja | cpuset, affinity, RT, uclamp, WALT, FPSGO |
| Clock | cpufreq, GPU, thermal, net | tidak menyentuh |

Tidak ada file, socket, atau knob yang dipakai bersama. Keduanya juga me-resolve
`focus=32` dan cpuset yang sama (`little=0-3`, `big=4-7`, `prime=4-7`), tetapi
AstralOpt hanya memindahkan thread-nya sendiri.

Uji berdampingan pada sesi MLBB (preset ESPORTS): `secretod` pid 9151 dan AstralOpt
pid 21526 hidup bersama tanpa satu pun AVC. Sampel 60 detik fase loading menunjukkan
`avg_fps 35,6 -> 49,1`, `p1_low 2,9 -> 9,8`, `jank 5,7% -> 2,0%`; angka ini bukan
benchmark adil karena masih loading, hanya bukti keduanya tidak saling merusak.
Clock tetap di `policy0=1638000` / `policy4=1898000` dan sesi tetap berjalan saat
AstralOpt di-`SIGTERM` di tengah sesi. Saat sesi berakhir, seluruh knob kembali ke
stok dan AstralOpt tetap hidup.

Catatan operasional: `SIGTERM` AstralOpt hanya memulihkan sched policy dan sysctl;
direktori `/dev/cpuset/AstralOpt/*` tertinggal. Thread yang tersisa harus dipindah ke
`/dev/cpuset/background/tasks` sebelum tier dan parent-nya di-`rmdir`. Di kernel ini
sysctl RT bersifat read-only dan WALT/FPSGO tidak tersedia di Exynos, jadi bagian itu
no-op.

### 17.2 Floor GPU 475000 yang tidak pernah cocok

Smoke test gagal karena 156 baris `keepalive re-apply failed`. Semuanya berasal dari
satu nilai: `warn_floor_aware` menaikkan floor 455000 dengan `+20_000`, menghasilkan
475000. Node GPU Samsung hanya menerima step di `gpu_freq_table`
(`260000 338000 385000 455000 546000 572000 683000 764000 839000 949000 1053000`),
sehingga kernel membulatkan 475000 ke 546000. Readback `write_verified` menuntut
kecocokan persis, jadi setiap keep-alive (5 detik) melaporkan mismatch.

Perbaikan:
- `sysfs::snap_gpu_freq(target, ceiling)` membaca `gpu_freq_table` dan memilih step
  terkecil `>= target`, tidak pernah di atas `ceiling`; jika ceiling berada di antara
  dua step, dipakai step terbesar `<= ceiling`. Tanpa tabel, helper jatuh ke clamp
  biasa agar apply tidak mati.
- `apply::effective_targets` memakai helper itu, jadi tulis dan readback selalu sama.
- `warn_floor_aware` men-snap hasil raise dan tidak pernah turun di bawah `warn_min`.
  Ini penting untuk preset ECO: `gpu_min=260000` lebih rendah dari `warn_min=338000`,
  sehingga raise tidak boleh menarik floor ke bawah.

### 17.3 Predictor thermal berhenti memicu WARN terlalu dini

Log lama berisi 195 pasang transisi `Game <-> Warn` dalam sehari, semuanya prediktif
(di bawah 87 Â°C), mayoritas pada 68-74 Â°C, dengan burst 2-3 detik. Penyebabnya:
menurunkan clock mendinginkan SoC, forecast langsung turun, latch lepas, lalu naik lagi.

Perbaikan di `thermal.rs`:
- `PREDICT_ARM_TEMP = 74 Â°C`: forecast tidak boleh memulai throttle saat suhu masih
  jauh di bawah ambang reaktif.
- `PREDICT_DWELL_MS = 20 detik`: setelah latch menyala, WARN ditahan minimal 20 detik
  agar penurunan clock tidak langsung membatalkan forecast-nya sendiri.
- `daemon.rs` hanya menjalankan predictor saat sesi game aktif, sehingga panas
  setelah sesi berakhir tidak lagi memicu WARN.

### 17.4 Log keep-alive tidak lagi spam

Baris `fps floor: WARN gpu_min ...` dulu dicetak setiap 5 detik selama sesi karena
dibandingkan dengan konstanta profil, bukan dengan nilai knob saat itu. Sekarang baris
hanya dicetak ketika `gpu_min_clock` benar-benar berbeda dari target, sehingga satu
sesi 94 detik menghasilkan satu baris, bukan belasan.

### 17.5 Verifikasi

| Cek | Hasil |
|---|---|
| Unit test di perangkat | **47/47 PASS** (5 test baru: snap GPU, ceiling, fallback, ECO guard, dwell) |
| `smoke-test.ps1` | **PASS** (IDLE, modul 0.1.1, `no keepalive errors count=0`) |
| Sesi MLBB 94 detik | 3 transisi (Idle -> Game -> Warn -> Idle), **0** `re-apply`, **0** mismatch |
| Floor GPU saat WARN | 546000 (step valid), bukan 475000 |
| Restore setelah sesi | `gpu_min=260000`, `cpu4 min=1040000`, `cpu4 max=2314000`, DND=1 |
| SELinux / AVC | `Enforcing`, 0 denial untuk `secretod` |
| `test-recorder.ps1` | **PASS** (export 42 sampel, segmen pendek dibuang, `kill -9` pulih) |
| `test-retention.ps1` | **PASS** (30 sesi; 20.703.105 byte <= 20 MiB) |

### 17.6 Insiden: export lama terhapus saat bersih-bersih

Saat membersihkan sisa uji AstralOpt, seluruh isi
`/data/adb/secreto_space/exports` ikut terhapus. Yang hilang adalah CSV per-detik sesi
lama (MLBB 2026-12-03 22:59/23:01; chess 2026-12-03 14:55/23:26; 2026-12-04
00:29/11:39). Ringkasan metriknya masih ada di `session_history.json` (15.558 byte)
dan `session_last.json`, tetapi CSV-nya tidak bisa dipulihkan.

Penyebabnya bukan daemon: skrip `test-recorder.ps1` dan `test-retention.ps1` memang
menghapus folder export sebagai bagian dari pengujian. Keduanya sekarang membuat
backup di `/data/local/tmp/secreto-exports-backup`, memulihkannya di blok `finally`
(atau `trap` bila gagal), dan baru menghapus backup setelah restore berhasil.

### 17.7 Artefak & Git

- `secretod` 734.032 byte, SHA256 `7DEF0964...F76F2ADD`.
- `SecretoSpace.apk` 116.855 byte, SHA256 `B2B5548F...523D51`.
- `SecretoSpace-v0.1.1-A50.zip` 682.725 byte, SHA256 `1E66C2B6...9863365`.
- Tidak ada perubahan pada format data pengguna; upgrade tidak memerlukan reboot
  tambahan di luar aktivasi modul yang sudah ada.

## 18. Instalasi permanen AstralOptimization 4.0.0

Perangkat memakai KernelSU, jadi modul dipasang dengan mereplikasi `customize.sh`
resmi, bukan lewat installer Magisk. Sumber:
`AstralOpt-4.0.0-071450d-release.zip` (358.100 byte, SHA256
`41F75B7C...8056983`; seluruh file dicek terhadap `.sha256` masing-masing).

### 18.1 Yang dipasang

| Path | Isi |
|---|---|
| `/data/adb/modules/AstralOpt` | `module.prop`, `module.prop.orig`, `service.sh`, `cleanup.sh`, `uninstall.sh`, `tune.conf`, banner, `system/bin/AstralOpt` |
| `/data/adb/.config/AstralOpt/tune.conf` | default RT/WALT/uclamp, hanya dibuat bila belum ada |
| `/data/adb/ksu/bin/AstralOpt` | symlink ke binary modul (wajib karena `skip_mount`) |
| `/data/adb/service.d/.astral_cleanup.sh` | dibuat oleh `service.sh` saat boot |

Karena modul memakai `skip_mount`, binary tidak di-mount ke `/system`; `service.sh`
memanggil `AstralOpt` dari PATH `/data/adb/ksu/bin`, persis seperti yang dilakukan
`customize.sh` untuk KernelSU/APatch. `module.prop.orig` ikut dibuat karena
`cleanup.sh` bawaan mengasumsikannya ada; tanpa file itu, menonaktifkan modul akan
mengosongkan `module.prop`.

Hybrid Mount terpasang di perangkat ini, jadi aturan yang biasanya ditulis
`customize.sh` ditambahkan manual ke `/data/adb/hybrid-mount/config.toml`:

```toml
[rules.AstralOpt]
default_mode = "ignore"
```

### 18.2 Verifikasi setelah reboot

| Cek | Hasil |
|---|---|
| Modul aktif | tidak ada `disable` / `remove` |
| `AstralOpt` | pid 8945, log startup lengkap, `0 failed` saat assign thread |
| `secretod` | pid 9252, `v0.1.1`, snapshot IDLE setelah boot |
| SELinux / AVC | `Enforcing`, 0 denial untuk `AstralOpt` maupun `secretod` |
| cpuset | `/dev/cpuset/AstralOpt/{little,big,prime,all}` dibuat |
| Binder | `IProcessObserver` + `focus=32`, `walt=false` |
| RT sysctl | ditolak kernel (read-only), modul lanjut dengan `schedctl rt=true` |
| Tier CPU | `little=4 big=4 prime=0`; thread prime jatuh ke big |
| Smoke test | **PASS**, 0 keepalive error |

Sesi MLBB 76 detik setelah reboot: `secretod` menerapkan ESPORTS, floor GPU 546000,
dan AstralOpt meng-assign 12 thread ke `big`, 6 ke `little`, 111 ke `all`, dengan
**0 failed**. Tiga transisi state (Idle -> Game -> Warn -> Idle), 0 `re-apply`,
0 mismatch, dan setelah sesi berakhir semua knob kembali stok
(`gpu_min=260000`, `cpu4 min=1040000`, `cpu4 max=2314000`, DND=1). Kedua proses tetap
hidup setelah sesi.

### 18.3 Cara melepas

Paling aman lewat manajer KernelSU (uninstall modul) karena `uninstall.sh` akan
menghapus config dan symlink. Secara manual:

```sh
rm -rf /data/adb/modules/AstralOpt /data/adb/.config/AstralOpt
rm -f /data/adb/ksu/bin/AstralOpt /data/adb/service.d/.astral_cleanup.sh
# hapus blok [rules.AstralOpt] dari /data/adb/hybrid-mount/config.toml
```

lalu reboot. Melepas AstralOpt tidak menyentuh `secreto_space` atau data pengguna.

---

## 19. Rilis 0.1.2 (2026-12-04, uninstall aman & build portabel)

### 19.1 Alasan rilis

Artefak yang masih bernama 0.1.1 sudah memuat fitur yang masuk setelah commit
rilis (session recorder, daftar export, probe Binder native). Versi dinaikkan ke
**0.1.2 / versionCode 1002** supaya build baru tidak tertukar dengan ZIP 0.1.1
lama. Perubahan terbesar bukan fitur, melainkan jalur uninstall: sebelumnya
modul bisa meninggalkan daemon yang di-restart watchdog, DND terblokir, CPU
ter-cap, `/data/powercfg.sh` yatim, APK tetap terpasang, dan data pengguna
terhapus tanpa arsip.

### 19.2 Perubahan

| Area | Sebelum | Sekarang |
|---|---|---|
| Watchdog saat uninstall | `pkill secretod`, loop `service.sh` tetap hidup | penanda `.uninstalling` + `service.sh` keluar bila modul hilang |
| Graceful stop | `sleep 1` lalu `kill -9` | tunggu sampai 10 dtk sampai `restore_all()` selesai |
| Restore fallback | GPU governor/min, CPU min, TCP CC, `wm size` | semua knob dari `stock_snapshot.json`, default A50 bila tidak ada |
| `/data/powercfg.sh` | dibiarkan | dihapus |
| APK | tetap terpasang | `pm uninstall com.secreto.space` |
| Data pengguna | `rm -rf` | diarsipkan ke `/data/adb/secreto_space-backup-<ts>.tar.gz`; data dibiarkan bila arsip gagal |
| Versi | tersebar di 6+ file | satu sumber: `module-src/module.prop` |
| Build | path `C:\Users\Administrator` dan build-tools 36.0.0 | `ANDROID_HOME`/`ANDROID_SDK_ROOT`, build-tools/platform/JDK auto-detect |
| Deploy | hanya daemon | daemon + `module.prop` + `service.sh` + `uninstall.sh` + `powercfg.json` + webroot + APK priv-app |
| Smoke test | versi hardcoded | membaca `module.prop` repo, termasuk `versionCode` |

`make-zip.py` membaca versi dari `module.prop` dan menaruh `LICENSE` di root ZIP.
Mockup `game_space_pixel_os_game_launcher_cover.html` dipindah ke `docs/`.
`LICENSE` proprietary ditambahkan agar konsisten dengan `module.yaml`.

### 19.3 Verifikasi 2026-12-04

| Cek | Hasil |
|---|---|
| Unit test Rust di A50 | **47/47 PASS** |
| Modul perangkat | `v0.1.2 / 1002` |
| APK | `versionName 0.1.2`, `versionCode 1002` |
| Smoke test | **PASS** (11 cek, 1 SKIP karena tidak ada game) |
| Webroot modul | 3/3 hash sama dengan repo |
| APK modul | hash sama dengan repo |
| Keepalive error | 0 |
| SELinux | `Enforcing` |
| AVC khusus Secreto Space | 0 |
| AstralOpt | tetap hidup (pid 8945) |
| `sh -n` service.sh/uninstall.sh | OK |

| Artefak | Ukuran | SHA256 |
|---|---|---|
| ZIP | 684.897 B | `de1dea38â€¦7dec7f3a` |
| Daemon | 734.032 B | `20f5bf4bâ€¦cb5d295` |
| APK priv-app | 116.857 B | `5f4eb5aaâ€¦01e03ee` |

Detail rilis: `docs/RELEASE-0.1.2.md`.

### 19.4 Batasan

Uninstall belum dijalankan end-to-end di perangkat ini karena akan melepas modul
dan aplikasi. Yang diverifikasi adalah sintaks `sh -n`, isi skrip yang terpasang,
dan kecocokan hash seluruh payload. Jalur restore memakai snapshot yang sama
dengan `rollback.rs`, jadi perilakunya konsisten dengan restore saat sesi
berakhir.

---

## 20. Rilis 0.1.6 (2026-12-04, pembersihan, tanpa payload system/, uninstall tidak memblokir boot)

### 20.1 Perubahan

- **Pembersihan repo**: `manager/`, `inproc-hud/`, `test_client.py`, `tools/fb-*.sh`, dan `secretod/src/hud.rs` dihapus. IPC `hud_inproc` ikut dibuang; UI aktif hanya WebUI di `module-src/webroot`.
- **Tanpa payload `system/`**: `secretod` pindah ke `module-src/bin/secretod`, `service.sh` memakai `DAEMON="$MODDIR/bin/secretod"`, dan `customize.sh` memasang APK sebagai user app. Ini akar boot hang: KernelSU menghapus direktori modul tepat setelah `uninstall.sh` selesai di post-fs-data, sehingga mount `system/` hilang di tengah boot.
- **Uninstall aman pra-boot**: `uninstall.sh` hanya menyentuh sysfs dan menandai `.uninstalling`. Operasi yang butuh service Android (`wm size reset`, `settings put`, `cmd appops`, `pm uninstall`) ditulis ke `/data/adb/service.d/secreto-space-cleanup.sh`; skrip itu menunggu `sys.boot_completed`, memulihkan state, lalu menghapus dirinya.
- **Backup**: tar mengecualikan `secreto_space/.uninstalling`; direktori data hanya dihapus bila arsip berhasil.
- **Heads-up di namespace yang benar**: semua baca/tulis `heads_up_notifications_enabled` dipindah dari `global` ke `system` (`snapshot.rs`, `rollback.rs`, `daemon.rs`, `main.rs`, `uninstall.sh`, `smoke-test.ps1`). Snapshot lama yang berisi string `"null"` tidak lagi ditulis balik; capture memakai default `1`/`0` bila key belum pernah di-set.
- **SELinux**: `sepolicy.rule` memakai domain `untrusted_app`, sesuai konteks app nyata (`u:r:untrusted_app:s0:c21,c257,c512,c768`).
- **Versi**: `0.1.6 / 1006`, webroot `v0.1.6-ui28`.

### 20.2 Verifikasi 2026-12-04

| Cek | Hasil |
|---|---|
| Unit test Rust di A50 | **47/47 PASS** |
| Boot setelah install 0.1.6 | `boot_completed` 172 s, tanpa hang |
| Daemon | pid aktif, `/proc/<pid>/exe -> /data/adb/modules/secreto_space/bin/secretod` |
| Payload `system/` | tidak ada |
| Smoke test | **PASS** (webroot 3/3, APK/daemon match, snapshot IDLE, DND match, 0 keepalive error) |
| IPC app nyata | `list_games` tampil, tanpa `IPC command failed`, tanpa AVC |
| Uninstall 0.1.6 | `boot_completed` 147 s, tanpa hang |
| Knob pasca-uninstall | GPU `Interactive`, CPU0/4 `energy_adaptive`, TCP `westwood`, swappiness `130` |
| Heads-up pasca-uninstall | `system=1`, `global=null` |
| Brightness mode pasca-uninstall | `0` |
| APK | ter-uninstall |
| Sisa runtime | `/data/powercfg.sh`, socket, log, snapshot, cleanup `service.d`: semuanya hilang |
| Data pengguna | `/data/adb/secreto_space-backup-20261204-151528.tar.gz` |
| SELinux | `Enforcing` |

### 20.3 Artefak

| Artefak | Ukuran | SHA256 |
|---|---|---|
| `SecretoSpace-v0.1.6-A50.zip` | 577.795 B | `302bbb7b...2a2f55` |
| `module-src/bin/secretod` | 732.040 B | `c0dd54fb...a35371e` |
| `module-src/SecretoSpace.apk` | 116.855 B | `32530d73...12ab12` |

### 20.4 Catatan

Uninstall diuji end-to-end dua kali: pada build 0.1.4 dan 0.1.6. Keduanya mencapai
`boot_completed` tanpa hang, memulihkan seluruh knob stok, dan mengarsipkan data
pengguna. Setelah uji terakhir, modul 0.1.6 dipasang ulang dan data pengguna
dipulihkan dari arsip; state akhir diverifikasi dengan smoke test.

## 21. Rilis 0.1.7 (2026-12-04, View/Copy export membaca JSON satu baris)

### 21.1 Perubahan

- **Respons export satu baris**: `session.rs::export_read` memvalidasi lalu memadatkan JSON lewat `compact_json` sebelum dikirim. `IpcClient.sendCommand` hanya membaca satu baris, sehingga JSON pretty-print sebelumnya terpotong menjadi `{` dan memicu alert `Export data unreadable.`.
- **Unit test**: `export_json_is_compacted_to_one_line` memastikan hasil satu baris dan JSON rusak ditolak.
- **Versi APK mengikuti `module.prop`**: `build-hud-apk.ps1` menambahkan `--replace-version`; tanpa itu `aapt2` mempertahankan placeholder di manifest dan APK tetap 0.1.6 meski `module.prop` sudah 0.1.7.
- **Deploy**: `deploy-device.ps1` memakai `adb install -r` untuk `com.secreto.space` agar state WebView tidak hilang, dan hanya membersihkan paket lama `com.a50.frameboost.hud`.
- **Versi**: `0.1.7 / 1007`, webroot `v0.1.7-ui28`.

### 21.2 Verifikasi 2026-12-04

| Cek | Hasil |
|---|---|
| Unit test Rust di A50 | **48/48 PASS** |
| `session_export` via socket | 1 baris, 421 B, JSON valid |
| View export 13.47 | Game/Preset/Duration 76 s/Avg FPS 40.8/Samples 69/Max temp 83 Â°C |
| View export 13.37 | Duration 94 s/Avg FPS 45/Samples 87 |
| Copy export | tombol `Copied!`, tanpa alert |
| Smoke test | **PASS** (module v0.1.7, APK 1007, webroot/APK/daemon match, 0 keepalive error) |
| Data pengguna | 10 sesi + 3 export tetap tampil setelah reinstall APK |
| SELinux | `Enforcing` |

### 21.3 Artefak

| Artefak | Ukuran | SHA256 |
|---|---|---|
| `SecretoSpace-v0.1.7-A50.zip` | 577.955 B | `4c88e95e...b716ea1` |
| `module-src/bin/secretod` | 732.616 B | `731ca706...7921c9f` |
| `module-src/SecretoSpace.apk` | 116.854 B | `cd98c529...668b43f` |

### 21.4 Catatan akhir

Build 0.1.7 dinyatakan stabil. Smoke test diulang setelah reinstall APK dan
seluruh cek PASS (module v0.1.7/1007, APK 1007, webroot 3/3, APK + daemon
match, snapshot IDLE, DND match, 0 keepalive error). Daemon berjalan dari
`/data/adb/modules/secreto_space/bin/secretod`; SELinux `Enforcing`.

Data pengguna tetap utuh: 10 sesi dan 3 export tampil di app, dan tombol View
serta Copy diverifikasi pada dua export berbeda. Hanya satu arsip backup
konsolidasi yang disimpan: `/data/adb/secreto_space-backup-20261204-152547.tar.gz`
(5.912 B). File uji sementara di `/data/local/tmp` sudah dibersihkan.

Rilis ini di-commit sebagai `08c3f34` (`fix(export): compact export JSON for
the line-based IPC`) dan di-push ke `origin/feat/manager-game-space`.

---

## 22. Module Harmony Phase 1 (2026-12-16, inventory modul & conflict guard read-only)

### 22.1 Artefak & perubahan

- `secretod/src/harmony.rs` (baru): inventory `/data/adb/modules/*`, parser
  `module.prop`, deteksi flag `disable`/`remove`, pemetaan proses dari
  `/proc`, RSS, CPU persen, log error, registry domain & kepemilikan,
  deteksi konflik, cache 10 detik, dan 7 unit test.
- `secretod/src/main.rs`: field `harmony` di `Snapshot`; IPC `modules_get`
  (cached) dan `modules_scan` (paksa scan).
- WebUI: panel **Module Harmony** di tab System (3 file di `module-src/webroot`,
  disinkron ke `hud-app/assets/webroot`). Tombol Scan memanggil
  `modules_scan`; daftar modul, ownership, dan conflict dirender read-only.
- `secretod/.cargo/config.toml`: path linker NDK diperbarui ke
  `30.0.16248370` yang terpasang di mesin ini.

### 22.2 Hasil verifikasi device

- Perangkat `RR8M50C0W8T` (`a50`, Android 16); modul `secreto_space` v0.1.7
  di-install lewat `ksud module install` dan reboot, lalu
  `deploy-device.ps1` memperbarui daemon/APK/webroot.
- Unit test Rust lintas-compile ke `aarch64-linux-android`, dijalankan di HP:
  **56/56 PASS**.
- `smoke-test.ps1`: **PASS** (module 0.1.7/1007, APK 1007, webroot 3/3,
  APK + daemon match, snapshot IDLE, DND match, 0 keepalive error).
- `modules_scan` live: 12 modul terdeteksi; `healthy=12`, `degraded=0`,
  `stopped=0`, `error=0`; mode `coexist`; 5 konflik:
  `duplicate_role` integrity-box+teesim,
  `duplicate_role` hma_oss_zygisk+rezygisk+zygisk_vector,
  `duplicate_role` rawtouchinput+touchheal_a50, dan dua `resource_overhead`
  (teesim ~140 MB, Vector ~149 MB RSS).
- Ownership: `cpu_freq`, `gpu_freq`, `thermal`, `net`, `vm`, `render_scale`,
  `dnd_brightness`, `app_sleep` = `own` milik Secreto Space (belum ada
  Encore/peer tuner aktif); `sched_rt` = `yield` milik AstralOpt; domain
  touch/attestation/zygisk_hook/mount/framework_patch = `yield` milik
  modul terkait.
- Chimera `binder:<pid>_N` tidak lagi tampil sebagai nama proses;
  label diambil dari `cmdline` binary (`AstralOpt`, `secretod`, dll).

### 22.3 Batas

Phase 1 sengaja read-only: tidak ada penulisan sysfs/settings/config
modul lain. Arbitrase `YIELD` dan drift guard masuk Phase 2. Desain lengkap:
`docs/MODULE-HARMONY.md`.

---

## 23. Module Harmony Phase 2 (2026-12-16, arbitrase + drift guard)

### 23.1 Perubahan

- secretod/src/harmony.rs: API get_mode, set_mode, plan,
  policy_allows, 
ote_write, check_drift, 	ick, pply_summary;
  struct HarmonyPlan, PlanDomain, PlanAction, DriftEvent,
  HarmonyApplyResult; journal /data/adb/secreto_space/harmony_journal.jsonl
  (maks. 500 baris). 11 unit test baru (total 19 di harmony.rs).
- secretod/src/main.rs: IPC harmony_get_mode, harmony_set_mode <mode>,
  harmony_plan, harmony_apply.
- secretod/src/daemon.rs: harmony_apply_allowed() + apply_profile_gated()
  dipakai untuk Game/WARN apply dan keep-alive; harmony::tick() di loop.
  Saat mode ead_only atau domain YIELD, daemon tidak menulis
  CPU/GPU knob dan mencatat alasan di log.
- WebUI: mode selector (coexist/secreto_first/ead_only),
  Preview plan, Apply plan, status apply; disinkron ke hud-app/assets/webroot.

### 23.2 Verifikasi

- Unit test Rust di HP: **67/67 PASS** (56 Phase 1 + 11 Phase 2).
- smoke-test.ps1: PASS.
- IPC live: harmony_get_mode -> coexist; harmony_set_mode read_only
  -> ok; harmony_plan mode ead_only -> semua domain skip;
  harmony_apply mode ead_only -> pplied=[], semua masuk skipped;
  harmony_set_mode coexist -> ok; mode invalid -> error. Mode akhir: coexist.
- Snapshot: daemon_state=IDLE, 12 modul, 5 conflict (sama seperti Phase 1).

### 23.3 Batas

harmony_apply masih bersifat laporan (report-only): tulis knob nyata
dilakukan jalur apply_profile existing yang sudah digate policy.
Drift guard bersifat advisory (jurnal + event), belum auto-restore atau
auto-yield permanen. Sinkronisasi preset Encore/AstralOpt masuk Phase 3.
---

## 24. Module Harmony Phase 3 (2026-12-16, sync adapters & rekomendasi)

### 24.1 Perubahan

- secretod/src/harmony.rs: struct SyncAdapter, Recommendation;
  API sync_status() dan ecommend(); adapter read-only untuk encore
  (belum terpasang), powercfg (Scene/uperf contract), AstralOpt
  (sched_rt, tanpa overlap), dan modul tuner lain yang overlap.
  3 unit test baru (total 22 test di harmony.rs).
- secretod/src/main.rs: IPC harmony_sync_status dan harmony_recommend.
- WebUI: area "Sync & recommendations" di panel Module Harmony dengan
  tombol Refresh sync dan Preset plan; disinkron ke hud-app/assets/webroot.

### 24.2 Verifikasi

- Unit test Rust di HP: **70/70 PASS** (67 Phase 1+2 + 3 Phase 3).
- smoke-test.ps1: PASS.
- IPC live:
  - harmony_sync_status -> encore: not_installed, powercfg: ready,
    adapter AstralOpt/overlap tampil sesuai modul aktif, semua writable=false.
  - harmony_recommend -> rekomendasi dari 5 conflict Phase 1
    (duplicate attestation/zygisk/touch, overhead RSS), deterministik.
  - harmony_get_mode tetap coexist; harmony_plan tidak berubah.

### 24.3 Batas

Adapter Phase 3 bersifat read-only (writable=false); belum ada penulisan
config Encore/AstralOpt. Rekomendasi bersifat advisory, tidak otomatis
menonaktifkan/meng-uninstall modul. harmony_apply tetap report-only dan
game-foreground test masih SKIP karena tidak ada game dibuka saat verifikasi.
---

## 25. Uji sesi game nyata Module Harmony (2026-12-16)

### 25.1 Skenario & hasil

- **coexist**: MLBB dibuka, 32 snapshot saat sesi. Log: Idle -> Game 06:19:25,
  Game -> Warn 06:19:30 (forecast 90.7 C), FPS-aware floor 385 -> 455 MHz.
  gpu_min naik ke 455000, preset BALANCED aktif. Tidak ada harmony: YIELD
  karena tidak ada modul lain yang mengklaim cpu_freq/gpu_freq (Encore
  belum terpasang), jadi policy_allows = true.
- **read_only**: mode diubah sebelum MLBB dibuka, 8 snapshot saat sesi.
  gpu.governor=Interactive, gpu_min=260000 (stok) tetap tidak diubah;
  is_game=true berarti deteksi jalan. Log: dua baris
  harmony: YIELD, skipping profile apply (domain owned by another module or read_only).
- Setelah sesi, mode dikembalikan coexist; snapshot IDLE dengan gpu_min=260000,
  governor Interactive — restore stok berhasil.

### 25.2 Kesimpulan

Gating Phase 2 terbukti pada sesi nyata: coexist menerapkan preset,
ead_only menahan semua tulisan knob tuning sementara deteksi game, thermal,
sesi, dan restore tetap berjalan. Bukti: dump/20-harmony-game-session/
(coexist-session.txt, eadonly-session.txt, secretod.log).

Catatan operasional: journal drift sempat penuh (500 baris) karena tick saat
sesi pertama; sudah dikosongkan setelah uji. Tidak ada perubahan kode.
---

## 26. Sidepanel Game Space + perbaikan ketinggalan saat keluar game (2026-12-16)

### 26.1 Masalah & akar

Sidepanel/bubble sering ketinggalan (tetap tampil / berkedip
HIDDEN -> DOCKED <300 ms) setelah keluar game. Dua penyebab:

1. daemonFgPkg berasal dari IPC \g\, tapi fallback ke \data.isGame\
   saat fg kosong; snapshot bisa basi beberapa detik karena daemon sengaja
   menahan sesi selagi console \com.secreto.space\ di depan.
2. Animator \snap\ / \placeBubble\ yang masih antre menaikkan state
   \HIDDEN -> DOCKED\ setelah panel sudah disembunyikan.

### 26.2 Perubahan

- \hud-app/src/com/secreto/space/OverlayService.java\:
  field \daemonFgAt\, \AWAY_TICKS=3\, \GAME_TICKS=2\, \wayConfirm\,
  \gameConfirm\; \pplyHudData\ memakai fg Binder segar (<2 s) sebagai
  otoritas hide dan mende-bounce fallback; \placeBubble\ + \snap
  onAnimationEnd\ tidak lagi masuk DOCKED saat state HIDDEN.
- Drawable \g_panel.xml\ (radius 22dp, kaca translusen + rim),
  \g_hero_card.xml\, \g_segment_*.xml\, \g_icon_button.xml\ (tile
  rounded 12–16dp).
- \overlay_layout.xml\: header \GAME SPACE\, accent rail 3dp, padding
  disesuaikan.

### 26.3 Verifikasi

- Uji 3x game -> HOME: tidak ada lagi \HIDDEN -> DOCKED\ setelah hide;
  state tetap HIDDEN hingga game dibuka lagi.
- Screenshot panel terbuka di MLBB: header GAME SPACE, cockpit 58.8 FPS /
  17.0 ms, quick tools rounded.
- \smoke-test.ps1\: PASS (setelah game ditutup).
- Bukti: \dump/21-sidepanel-gamespace/\.
---

## 27. Sidepanel tampilan kalem ala Game Space (2026-12-16)

### 27.1 Permintaan & referensi
Tampilan sidepanel "alay lebay" disederhanakan mengikuti drawer Game Space di
\docs/game_space_pixel_os_game_launcher_cover.html\: surface \#141821\ 96%,
border putih 0.14, radius 22px, padding 12px; teks \#E2E2E9\/\#9EA3B0\;
satu accent \#A8C7FA\; tanpa gradasi, rail menyala, rainbow FPS/suhu, atau
letter-spacing.

### 27.2 Perubahan
- \OverlayService.java\: palet dinetralisir; \ccentColor()\ satu warna;
  angka FPS selalu teks primer; frame-time/jank/suhu teks sekunder; status
  dot tetap bermakna; GOS/record/preset aktif pakai accent tunggal.
- Drawable: bg_panel/hero_card/segment_*/icon_button/dot/monitor_rail/
  handle_grip/edge_handle{,_left} → permukaan netral, border hairline,
  tanpa gradient.
- \overlay_layout.xml\: accent rail dihapus, semua letterSpacing dihapus,
  label bold → normal (kecuali angka FPS besar), warna dinetralisir.

### 27.3 Verifikasi
- Screenshot panel di MLBB (dump/22-sidepanel-calm/sidepanel-calm.png):
  header GAME SPACE, teks putih/abu, satu accent biru lembut, tanpa neon.
- \smoke-test.ps1\: PASS.
---

## 28. UI/UX ala AZenith — menu & tab non-Games (2026-12-16)

### 28.1 Permintaan & desain
User (m01301): UI/UX seperti AZenith dari menu dan lainnya, tapi tampilan Games dipertahankan. Desain lengkap di \docs/UIUX-AZENITH.md\ berbasis audit source manager AZenith (bottom-nav + pager, pill ekspresif, Material 3 Expressive, tonal surfaces, grouped cards) dan audit WebUI (ID/JS Games yang sensitif).

### 28.2 Perubahan (CSS scoped, presentasi saja)
- \style.css\: blok AZenith — token tonal baru (nama lama tetap alias), nav pill mengambang + indikator aktif accent-container + pressable, \#tab-session/#tab-policy/#tab-system .panel\ jadi M3 card (radius 28px, shadow) dengan kicker accent rail, baris pengaturan tonal, segmented tonal, badge glass, tab motion spring; reduced-motion dihormati.
- \index.html\: cache-bust \?v=0.1.7-azenith1\; kedua file disinkron ke \hud-app/assets/webroot/\.
- Games (\#tab-games\) sengaja tidak disentuh: carousel/grid/artwork/detail, ID/data-*/JS/native bridge, gradient artwork, dan touch handler \#carousel-stage\ tetap persis.

### 28.3 Verifikasi
- Screenshot \dump/23-ui-azenith/\: tab Session & Policy menampilkan grouped cards + kicker rail + segmented tonal; tab Games tetap seperti sebelumnya.
- \smoke-test.ps1\: PASS.
- Theme light/AMOLED masih fase lanjutan (belum diimplementasi).
---

## 29. Panel bersih — hapus strip/garis (2026-12-16)

### 29.1 Permintaan
User (m01505): panel native \& WebUI dibersihkan — jangan ada strip/garis, ikuti referensi Game Space.

### 29.2 Perubahan
- \overlay_layout.xml\: 4 View divider 1dp \#14FFFFFF\ dihapus; session strip background \g_segment_track\ → \@null\; semua ID/Japanese-binding tetap utuh. Lebar 248dp \& opacity 0.85 tidak diubah.
- \style.css\: \.panel-head::before\ (rel aksen vertikal) dihapus; kartu Session/Policy/System jadi \gba(20,24,33,0.96)\ + blur(14px) + border putih 0.14 (nilai persis referensi \.hud-drawer\); \#tab-games\ tidak disentuh. Cache-bust \?v=0.1.7-clean1\.

### 29.3 Verifikasi
- Screenshot \dump/25-panel-clean/panel-clean-open.png\: panel tanpa garis divider/box strip, bersih \& transparan.
- \smoke-test.ps1\: PASS.