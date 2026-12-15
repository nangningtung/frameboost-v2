# Module Harmony — Desain Koordinasi Modul Terpasang

Status: **draft desain** (belum ada perubahan kode)
Tanggal: 2026-12-16
Repo: `secreto space` (`nangningtung/frameboost-v2`, branch `feat/manager-game-space`)

## 1. Tujuan

Secreto Space bukan hanya mengejar preset sendiri, tetapi menjadi **lapisan
koordinasi** untuk semua modul root yang terpasang di Galaxy A50:

1. **Stabil** — tahu modul apa yang aktif, sehat atau tidak, dan konflik apa yang
   sedang terjadi; tidak menulis knob yang sedang dipegang modul lain; tidak
   fight-loop saat nilainya ditimpa modul lain.
2. **Maksimal** — menggabungkan kekuatan modul yang ada (Encore, AstralOpt,
   TouchHeal, RTI, dan lainnya) lewat pembagian domain yang jelas, bukan saling
   menimpa. Preset Secreto Space dipilih berdasarkan modul yang aktif.
3. **Aman** — default read-only. Tidak menonaktifkan, meng-uninstall, atau
   me-restart modul lain secara paksa. Semua aksi tulis berjurnal dan bisa
   di-rollback.

### Batas yang jujur

Fitur ini **tidak** memperbaiki bug internal modul pihak ketiga. Yang bisa
dilakukan Secreto Space:

- mendeteksi modul hilang/mati/error dan melaporkannya;
- mencegah konflik tuning antar modul;
- memilih knob mana yang boleh disentuh Secreto Space;
- menyinkronkan preset lewat kontrak resmi/terverifikasi;
- mengurangi beban ganda (proses/daemon yang tumpang tindih) dengan saran, bukan
  eksekusi otomatis.

## 2. Kondisi perangkat saat ini (baseline)

### 2.1 Scan live 2026-12-16 05:35 WIB (via ADB)

Perangkat: serial `RR8M50C0W8T`, `a50dd` / SM-A505F, `a50`, Android 16,
flavor `tdgsi_arm64_ab-user`, akses `su` root (uid 0). Uptime ~23 menit,
load average ~18, `MemAvailable` ~999 MB. Governor CPU big:
`energy_adaptive` (min 1.040.000, max 2.314.000 kHz); GPU `Interactive`
(min 260.000, max 1.053.000 kHz).

Modul yang benar-benar terpasang (semua tanpa flag `disable`/`remove`):

| Modul | Versi | Status live | Domain |
|---|---|---|---|
| `AstralOpt` | 4.0.1 (`22d06cc-release`, code 13) | Aktif, PID 7515; `service.sh` -> `exec AstralOpt`; config `/data/adb/.config/AstralOpt/tune.conf` + `daemon.log` | `sched_rt`: RT prime, WALT, uclamp/schedtune |
| `busybox-ndk` | 1.36.1 (13614) | Ada | utilitas shell |
| `flagsecurepatcher` | r17 | Ada; patch `services.jar` + backup `services.jar.bak.*`; `post-fs-data.sh` menonaktifkan diri jika build date berubah | patch framework screenshot |
| `hma_oss_zygisk` | oss-179 | Ada; `boot-completed.d/hmaoss.sh` | `zygisk_hook` |
| `hybrid_mount` | 6.2.6 | Ada | `mount` |
| `integrity-box` | v53 | Service PID 7797, `zygiskd64-integrity-box` PID 8694, 2x `autopilot.sh` PID 10283/10433 | `attestation` |
| `rawtouchinput` | v2.8.2 | Ada; log `/data/adb/rti.log`: `0/14 kernel nodes applied`, set `long_press_timeout`/`multi_press_timeout` = 200 | `touch` (filter) |
| `rezygisk` | Meow Zygisk v4 | `zygisk-ptrace64` PID 5690, `zygiskd64` 5708, `zygiskd32` 5711, `meow-wheel` 6370/6824 | `zygisk_hook` |
| `teesim` | v4.0 (77-83f75fc) | `supervise.sh` PID 6187, `teesim` PID 6192 | `attestation` |
| `touchheal_a50` | 0.1 | Watchdog `busybox sh service.sh` PID 6106; log: watchdog aktif, `comm_err=0`, stop `traced`/`traced_probes` | `touch` (heal) |
| `zygisk_vector` | v2.2 (3120-7afa2b83) | `vectord` PID 6118 | `zygisk_hook` |

Temuan penting yang mengubah baseline lama:

- **`encore` tidak terpasang** di device saat scan live (tidak ada direktori
  `/data/adb/modules/encore` maupun `/data/adb/.config/encore`).
- **`secreto_space` juga belum terpasang** (tidak ada direktori modul, tidak ada
  `/data/adb/secreto_space`, dan `pm list packages` tidak menemukan
  `com.secreto.space`). Phase 1 nanti perlu deploy dulu sebelum uji device.
- `AstralOpt` sudah naik dari 4.0.0 ke **4.0.1** dan aktif (PID 7515).
- Modul baru dibanding health check lama: **`flagsecurepatcher` r17**.
- `/data/adb/.config/` hanya berisi `AstralOpt/` (tune.conf, daemon.log,
  astralopt.lock, codes.36.1790080899, gameinfo kosong).
- `/data/adb/service.d/` berisi `.astral_cleanup.sh`, `.box_cleanup.sh`,
  `hash.sh`, `lineage.sh`, `prop.sh`, `tricky.sh`.

Isi `tune.conf` AstralOpt yang terbaca: `rt=1`, `rt_scope=prime`,
`rt_priority=1`, `walt=1`, `boost=1`, `uclamp_prime_min=512`,
`uclamp_big_min=256`, `uclamp_all_min=0`, `stune_prime_boost=50`,
`stune_big_boost=20`. Ini mengonfirmasi domain `sched_rt` milik AstralOpt dan
tidak berbagi knob dengan cpufreq/GPU/thermal Secreto Space.

### 2.2 Baseline lama (health check 2026-12-15, historis)

Sumber: `dump/14-health-check/CATATAN.md`, `health.txt`, `health2.txt`,
`PROJECT_REPORT.md` bagian 18. Daftar saat itu: `encore` (Encore Tweaks 5.2.2),
`AstralOpt` 4.0.0, `touchheal_a50`, `rawtouchinput`, `integrity-box`, `teesim`,
`rezygisk`, `zygisk_vector`, `hma_oss_zygisk`, `hybrid_mount`, `busybox-ndk`.
Data ini tetap berguna untuk memahami antarmuka Encore (config
`/data/adb/.config/encore`, `CPUFREQ` di `service.sh`, `binder_resolver.apk`)
jika modul itu dipasang kembali.

Tumpang tindih yang terlihat di baseline lama (tetap relevan untuk desain):

1. `integrity-box` + `teesim` — dua-duanya attestation.
2. `rezygisk` + `zygisk_vector` (dan `hma_oss_zygisk`) — beberapa lapis injeksi/hook.
3. `rawtouchinput` + `touchheal_a50` — dua-duanya menyentuh touch.
4. `encore` + Secreto Space — sama-sama tuning CPU/GPU/thermal (jika Encore
   dipasang kembali).
5. `AstralOpt` + Secreto Space — tidak berbagi knob; diverifikasi live di atas.

Daftar modul **tidak boleh di-hardcode** sebagai satu-satunya sumber. Scanner
harus membaca `/data/adb/modules/*` dan file konfigurasi live setiap kali scan.

## 3. Arsitektur

### 3.1 Modul Rust baru: `secretod/src/harmony.rs`

Ditambahkan ke `secretod/src/main.rs` (daftar `mod`) dan dipanggil dari
`AutoDaemon::tick` (`secretod/src/daemon.rs`) serta dari IPC
`handle_client` (`secretod/src/main.rs:463`).

Komponen internal:

```text
harmony.rs
├── inventory      scan /data/adb/modules + module.prop + flags + proses
├── registry       definisi domain & aturan per modul yang dikenal
├── ownership      peta domain -> pemilik (own / shared / yield / unknown)
├── health         proses hidup, RSS/PSS, CPU tick, log error, log growth
├── conflict       deteksi overlap domain, duplikat peran, drift knob
├── arbitrate      tentukan knob mana yang boleh ditulis Secreto Space
├── adapters       pembaca/penulis config modul (read-only dulu)
└── plan           rencana sesi: preset + render scale + DND + BBR + priority
```

### 3.2 Alur data

```text
scan (/data/adb/modules, /proc, logs, config)
        │
        ▼
ModuleInfo[] ──► registry/ownership ──► Conflict[] + Health[]
        │                                      │
        └──────────────┬───────────────────────┘
                       ▼
                HarmonyReport (snapshot)
                       │
        ┌──────────────┴──────────────┐
        ▼                             ▼
WebUI tab System → panel Modules   AutoDaemon session plan
(display, read-only)               (arbitrate → apply → verify → journal)
```

Polling: scan penuh setiap 5–10 detik saat idle dan 15–30 detik saat game
(jangan menambah beban fork di hot path 250 ms). Cache hasil scan di memori.
Event penting (modul mati, konflik baru, drift) ditulis ke log
`/data/adb/secreto_space/harmony.log` dan boleh memicu notifikasi.

## 4. Registry domain & aturan kepemilikan

Domain knob yang dipakai bersama:

| Domain | Contoh knob | Pemilik tipikal |
|---|---|---|
| `cpu_freq` | `scaling_min_freq`, `scaling_max_freq` | Secreto Space, Encore |
| `cpu_gov` | `scaling_governor` | Encore, AstralOpt (tidak: Secreto Space) |
| `gpu_freq` | `gpu_min_clock`, `gpu_max_clock` | Secreto Space, Encore |
| `gpu_gov` | `gpu_governor` | Encore |
| `thermal` | thermal guard, hysteresis, sensor | Secreto Space, Encore |
| `sched_rt` | cpuset, affinity, RT, uclamp, WALT, FPSGO | AstralOpt |
| `net` | `tcp_congestion_control`, qdisc | Secreto Space |
| `vm` | swappiness, vfs_cache_pressure | Secreto Space |
| `touch` | IDC, touch filtering, touch IC heal | TouchHeal, RTI |
| `attestation` | key attestation, Play Integrity | integrity-box, teesim |
| `zygisk_hook` | Zygisk/Xposed hook | rezygisk, Vector, HMA |
| `mount` | OverlayFS/mount | hybrid_mount |
| `render_scale` | `wm size` | Secreto Space |
| `dnd_brightness` | heads-up, brightness mode | Secreto Space |
| `app_sleep` | appops, force-stop | Secreto Space |
| `preload` | page cache preload | belum ada di Secreto Space |

Aturan arbitrase awal:

- **OWN** — Secreto Space boleh menulis jika tidak ada modul lain yang mengklaim
  domain itu sebagai aktif, atau modul lain sudah memberi izin/berbagi.
- **SHARED** — boleh menulis hanya jika nilainya kompatibel dan tidak ada
  penulis lain yang lebih baru (drift check).
- **YIELD** — jangan menulis knob domain tersebut; pakai nilai modul lain dan
  hanya pantau hasilnya.
- **UNKNOWN** — modul tidak dikenal yang menyentuh knob yang sama: masuk mode
  konservatif (yield) dan tampilkan peringatan di UI.

Keputusan mode global:

- `harmony_mode = "coexist"` (default) — Secreto Space hanya memiliki domain
  yang tidak diklaim modul aktif; preset tetap memberi telemetri, session,
  safety, DND, BBR, render scale, app sleep.
- `harmony_mode = "secreto_first"` — pilihan eksplisit user; Secreto Space
  menulis domain yang diklaimnya dan mencatat konflik bila modul lain menimpa.
- `harmony_mode = "read_only"` — hanya observasi; tidak ada knob ditulis.

### 4.1 Registry modul dikenal

Registry bersifat data-driven (tabel di Rust + file override opsional
`/data/adb/secreto_space/harmony_registry.json`), berisi:

| ID | Peran | Domain diklaim | Aksi default |
|---|---|---|---|
| `encore` | performance tuner | `cpu_freq`, `cpu_gov`, `gpu_freq`, `gpu_gov`, `thermal`, tweak lain | Tidak terpasang saat scan live 2026-12-16; adapter disiapkan, YIELD domain overlap jika aktif |
| `AstralOpt` | scheduler tuner | `sched_rt` | Terpasang 4.0.1 (PID 7515); tidak overlap; verifikasi proses & cpuset |
| `flagsecurepatcher` | patch framework screenshot | `framework_patch` | Jangan disentuh; pantau flag `disable` bila build date berubah |
| `touchheal_a50` | touch heal | `touch` (heal) | Jangan pernah disentuh/di-sleep; pantau proses & `touchheal.log` |
| `rawtouchinput` | touch filter | `touch` (filter) | Advisory overlap dengan TouchHeal; jangan auto-ubah |
| `integrity-box` | attestation | `attestation` | Advisory duplikat dengan `teesim`; jangan auto-ubah |
| `teesim` | attestation | `attestation` | Advisory duplikat; pantau RSS |
| `rezygisk` | Zygisk | `zygisk_hook` | Advisory overhead dengan Vector/HMA |
| `zygisk_vector` | hook framework | `zygisk_hook` | Advisory overhead |
| `hma_oss_zygisk` | Zygisk | `zygisk_hook` | Advisory |
| `hybrid_mount` | mount | `mount` | Infrastruktur, jangan disentuh |
| `busybox-ndk` | shell util | — | Infrastruktur, cek keberadaan |
| `secreto_space` | game space | `cpu_freq`, `gpu_freq`, `thermal`, `net`, `vm`, `render_scale`, `dnd_brightness`, `app_sleep` | Diri sendiri |

Modul tak dikenal tetap masuk inventaris dengan `known: false`, domain
`unknown`, dan tidak pernah ditulis.

### 4.2 Adapter Encore (disiapkan, tidak terpasang saat scan live)

Catatan live 2026-12-16: `encore` tidak ada di `/data/adb/modules` maupun
`/data/adb/.config`, jadi adapter ini belum bisa diuji di device saat ini dan
menjadi Phase 3 (opsional). Data dari health check lama (`health2.txt`) tetap
dipakai untuk menyiapkan adapter:

- `/data/adb/modules/encore/service.sh` memakai
  `MODULE_CONFIG="/data/adb/.config/encore"`, `CLEANUP_SCRIPT`, `CPUFREQ`.
- Modul punya `skip_mount`, `system/`, `binder_resolver.apk`, `webroot/`,
  `update.json`.

Rencana adapter:

1. **Phase 1 (read-only)** — deteksi modul, baca `module.prop`, cek file di
   `/data/adb/.config/encore`, catat mtime/ukuran, ambil 20 baris terakhir log
   `encore.log`/`sysmon.log` jika ada. Tidak menulis apa pun.
2. **Phase 2 (ownership)** — saat Encore terdeteksi aktif, Secreto Space masuk
   `YIELD` untuk domain yang diklaim Encore (CPU/GPU/thermal) dan tetap
   menjalankan telemetri, session journal, DND, BBR, render scale, app sleep.
3. **Phase 3 (sync)** — hanya setelah format config/antarmuka Encore
   terverifikasi di device (atau ada kontrak resmi seperti `powercfg.json`),
   tambahkan adapter tulis dengan dry-run, readback, dan rollback.

### 4.3 Adapter `powercfg.json` / Scene

Secreto Space sudah punya `secretod/src/powercfg.rs` dengan kontrak
`powercfg.json`. Modul/UI ekosistem (Scene/uperf) bisa memanggil preset global.
Harmony harus memastikan kontrak ini tidak bentrok dengan mode Encore:

- satu sumber kebenaran untuk `global_preset`;
- jika Encore mengubah preset, tulis event `external_preset_change` di log;
- jangan menimpa perubahan eksternal dalam loop keep-alive; hormati `paused`.

## 5. Kontrak data

Semua field JSON memakai `snake_case`, konsisten dengan `Snapshot` di
`secretod/src/main.rs`.

### 5.1 `ModuleInfo`

```json
{
  "id": "encore",
  "name": "Encore Tweaks",
  "version": "5.2.2 (1571-47cdb70-main)",
  "version_code": "1571",
  "author": "Rem01Gaming",
  "known": true,
  "enabled": true,
  "remove_pending": false,
  "path": "/data/adb/modules/encore",
  "has_service": true,
  "processes": ["encore", "encored"],
  "pids": [1234],
  "rss_kb": 12345,
  "config_dir": "/data/adb/.config/encore",
  "log_tail": ["..."],
  "domains": ["cpu_freq", "cpu_gov", "gpu_freq", "gpu_gov", "thermal"]
}
```

### 5.2 `ModuleHealth`

```json
{
  "id": "touchheal_a50",
  "state": "healthy",
  "process_alive": true,
  "pid": 6048,
  "rss_kb": 2048,
  "cpu_pct": 0.1,
  "log_errors_24h": 0,
  "log_last_write_age_s": 120,
  "flags": [],
  "detail": "watchdog running; comm_err=0"
}
```

`state`: `healthy` | `degraded` | `stopped` | `error` | `unknown`.

### 5.3 `Ownership`

```json
{
  "domain": "cpu_freq",
  "owner": "encore",
  "secreto_policy": "yield",
  "reason": "encore active; overlapping cpu_freq",
  "knobs": ["cpu0/scaling_min_freq", "cpu4/scaling_min_freq"]
}
```

### 5.4 `Conflict`

```json
{
  "id": "attestation-duplicate",
  "severity": "warning",
  "kind": "duplicate_role",
  "modules": ["integrity-box", "teesim"],
  "domain": "attestation",
  "action": "advisory",
  "message": "Dua modul attestation aktif; jangan auto-uninstall, cek manual jika ada masalah banking/Play Integrity."
}
```

`kind`: `domain_overlap` | `duplicate_role` | `drift` | `module_down` |
`log_error` | `resource_overhead` | `config_conflict`.
`action`: `advisory` | `yield` | `pause_apply` | `recommend_disable`.

### 5.5 `HarmonyReport` di snapshot

Tambahkan field ke `Snapshot` (`secretod/src/main.rs`):

```json
{
  "harmony": {
    "mode": "coexist",
    "scanned_at": 1765800000,
    "modules": [],
    "ownership": [],
    "conflicts": [],
    "health_summary": { "healthy": 8, "degraded": 0, "stopped": 0, "error": 0 },
    "pending_actions": []
  }
}
```

Field lama tidak diubah; WebUI lama tetap kompatibel.

### 5.6 IPC baru

Ditangani di `handle_client` (`secretod/src/main.rs:463`):

| Perintah | Aksi | Phase |
|---|---|---|
| `modules_scan` | scan ulang inventory + health + conflicts, kembalikan `HarmonyReport` | 1 |
| `modules_get` | ambil hasil scan terakhir dari cache | 1 |
| `harmony_set_mode coexist\|secreto_first\|read_only` | ubah mode, simpan ke `/data/adb/secreto_space/harmony.json` | 2 |
| `harmony_plan` | hitung rencana sesi tanpa menerapkan (dry-run) | 2 |
| `harmony_apply` | terapkan rencana dengan journal + readback + rollback | 2 |
| `module_action <id> <action>` | hanya aksi aman yang diizinkan (mis. `restart` bila modul punya hook resmi) | 4 |

## 6. Integrasi ke daemon & safety

### 6.1 Titik integrasi

- `secretod/src/daemon.rs` — `AutoDaemon::tick` memanggil `harmony::tick`
  secara periodik (cache 5–10 s idle, 15–30 s game) dan sebelum
  `apply_state`/`keepalive_apply` meminta `harmony::arbitrate()`.
- `secretod/src/apply.rs` — sebelum menulis knob, cek kepemilikan domain.
  Jika `YIELD`, lewati tulis dan catat alasannya (sekali per sesi, bukan spam).
- `secretod/src/thermal.rs` — tetap jalan untuk telemetri; jika domain thermal
  di-YIELD ke Encore, jangan tulis/ubah floor, hanya laporkan suhu dan saran.
- `secretod/src/rollback.rs` — rollback tetap mengembalikan knob yang memang
  pernah ditulis Secreto Space; knob milik modul lain tidak disentuh.
- `secretod/src/session.rs` — export session menyimpan `harmony_mode` dan
  daftar modul yang di-yield agar hasil benchmark bisa ditafsirkan.

### 6.2 Drift guard

Setelah apply, daemon sudah membaca balik knob (`write_verified`). Tambahan
Harmony:

1. Simpan nilai yang ditulis Secreto Space + timestamp.
2. Pada tick berikutnya, baca knob. Jika nilainya berbeda dan **bukan** karena
   thermal clamp/ROM, cari modul yang mungkin menimpa (config mtime berubah,
   log modul baru, proses aktif).
3. Jika penimpa adalah modul lain: catat `drift` conflict, turunkan domain ke
   `YIELD`, dan **jangan** retry-loop. Pulihkan otomatis hanya saat sesi
   berakhir atau user memilih `secreto_first`.
4. Jika penimpa tidak diketahui: masuk `UNKNOWN` konservatif + tampilkan
   peringatan.

### 6.3 Health monitor

- Proses: scan `/proc/*/cmdline` (hindari fork `ps` di hot path; boleh cache
  dan fork `pidof`/`ps` pada interval scan yang jarang).
- RSS/PSS: `/proc/<pid>/status` (`VmRSS`) atau `/proc/<pid>/smaps_rollup`.
- CPU: delta utime+stime dari `/proc/<pid>/stat` antar scan.
- Log error: hitung pola `error|failed|denied|crash|panic` di log modul
  (dibatasi 24 jam terakhir bila timestamp tersedia).
- Flag bootloop: file `disable`/`remove`/`update` dan hitungan boot modul bila
  ada.
- Watchdog hanya **melapor**. Restart otomatis modul lain tidak dilakukan di
  Phase 1–3.

### 6.4 Mode aman

- Semua perintah tulis Harmony lewat journal di
  `/data/adb/secreto_space/harmony_journal.jsonl` sebelum eksekusi.
- `harmony_mode=read_only` tersedia di UI dan file konfigurasi.
- Jika daemon crash/reboot, mode kembali ke `coexist` dan tidak ada perubahan
  modul lain yang tertinggal.
- Tidak ada pemanggilan `pm uninstall`, `rm -rf /data/adb/modules/<id>`, atau
  penulisan ke config modul lain tanpa adapter yang lolos verifikasi.

## 7. UI — tab System → panel "Module Harmony"

Lokasi: `module-src/webroot/index.html` (section `#tab-system`) dan
`module-src/webroot/app.js`; salinan WebUI juga di
`hud-app/assets/webroot/` (aturan repo: perubahan WebUI harus menyinkronkan
kedua copy).

Konten panel:

1. **Header**: mode Harmony (`Coexist` / `Secreto First` / `Read-only`),
   tombol `Scan`, ringkasan `8 healthy · 0 degraded · 0 stopped`.
2. **Daftar modul** (kartu):
   - nama, versi, badge `known`/`unknown`, `enabled`;
   - status health (hijau/kuning/merah/abu) + PID/RSS;
   - chip domain yang diklaim;
   - status kepemilikan Secreto Space: `OWN` / `SHARED` / `YIELD` / `UNKNOWN`.
3. **Konflik**:
   - daftar `Conflict` dengan severity dan rekomendasi;
   - tombol aksi hanya untuk aksi aman (Phase 3+: `Lihat log`, `Buka config`),
     tidak ada tombol uninstall/disable otomatis.
4. **Dry-run plan** (Phase 2): tombol `Preview plan` menampilkan domain yang
   akan ditulis / di-yield untuk sesi berikutnya.

Default Phase 1: panel hanya menampilkan data read-only.

## 8. Roadmap bertahap

### Phase 0 — Desain (dokumen ini)

- Output: `docs/MODULE-HARMONY.md`.
- Tidak ada perubahan kode.

### Phase 1 — Inventory, health, ownership, conflict (read-only)

- Tambah `secretod/src/harmony.rs` + `mod harmony;` di `secretod/src/main.rs`.
- Scan `/data/adb/modules`, `module.prop`, flag, proses, RSS, log tail.
- Registry domain + ownership awal + conflict rules.
- Tambah `harmony` ke `Snapshot` dan IPC `modules_scan` / `modules_get`.
- WebUI panel Modules read-only + sinkron ke `hud-app/assets/webroot`.
- Unit test Rust: parser `module.prop`, registry lookup, ownership matrix,
  conflict detector (fixture string, tanpa device).
- Acceptance: `cargo test --target aarch64-linux-android` di device PASS;
  snapshot memuat semua modul terpasang; tidak ada penulisan knob baru;
  `smoke-test.ps1` PASS.

### Phase 2 — Arbitrase & drift guard

- `harmony_set_mode`, `harmony_plan`, `harmony_apply`.
- Hook di `apply.rs` / `daemon.rs`: hormati `YIELD`, tulis hanya domain `OWN`.
- Drift detector + log `harmony.log` + penurunan otomatis ke `YIELD`.
- Simpan `harmony_mode` di export sesi.
- Unit test: arbitrase matrix, drift detection, rollback tidak menyentuh knob
  modul lain.
- Acceptance: dengan Encore aktif, Secreto Space tidak menulis knob yang
  di-yield; tidak ada retry-loop; telemetri & session tetap jalan; restore
  tetap bersih.

### Phase 3 — Sinkronisasi preset & adapter

- Adapter Encore read-only → verifikasi config → tulis dengan dry-run/readback
  hanya jika format terkonfirmasi.
- Hormati `powercfg.json`/`global_preset` sebagai satu sumber kebenaran.
- Rekomendasi di UI: duplikat attestation, overhead Zygisk/Vector, touch
  overlap, modul mati.
- Tombol `Preview plan` di panel Modules.

### Phase 4 — Remediasi opsional

- Restart modul hanya lewat hook resmi (mis. `service.sh` yang memang
  didesain restartable) dan hanya dengan persetujuan user.
- Mode benchmark: bandingkan sesi dengan/tanpa modul tertentu (tetap manual
  untuk disable/uninstall).
- Export laporan Harmony (`harmony-report-<timestamp>.json`) untuk diagnosis.

## 9. Rencana pengujian

- Unit test Rust (cross-compile ke Android, dijalankan di HP seperti
  `README.md` bagian Verification):
  - parser `module.prop` (id, name, version, versionCode, author);
  - registry/ownership untuk `encore`, `AstralOpt`, `touchheal_a50`,
    `rawtouchinput`, `integrity-box`, `teesim`, `rezygisk`, `zygisk_vector`,
    `hma_oss_zygisk`, `hybrid_mount`, `busybox-ndk`;
  - conflict matrix: attestation duplicate, zygisk overlap, touch overlap,
    tuner overlap;
  - drift guard: knob berubah oleh pihak lain → `YIELD`, bukan retry;
  - read-only mode tidak pernah memanggil fungsi tulis.
- Test di device:
  - `deploy-device.ps1` lalu `smoke-test.ps1`;
  - `test-recorder.ps1` dan `test-retention.ps1` tetap PASS;
  - verifikasi snapshot memuat `harmony` dan WebUI menampilkan panel Modules;
  - uji dengan Encore aktif: tidak ada perubahan knob milik Encore oleh
    Secreto Space; log Harmony mencatat `yield`;
  - uji `read_only`: tidak ada write ke sysfs/settings.

## 10. Risiko & mitigasi

| Risiko | Mitigasi |
|---|---|
| Modul lain menulis knob yang sama saat Secreto Space apply | `YIELD` default untuk domain yang diklaim modul aktif + drift guard tanpa retry-loop |
| Scan `/proc`/log membebani CPU | Cache 5–10 s idle, 15–30 s game; hindari fork di tick 250 ms |
| Config modul berubah format antar versi | Adapter read-only dulu; tulis hanya setelah verifikasi + dry-run + readback |
| Modul tak dikenal dianggap aman | Default `UNKNOWN` → konservatif `YIELD`, tampilkan peringatan |
| Rollback menyentuh knob modul lain | Journal mencatat pemilik tiap knob; rollback hanya knob milik Secreto Space |
| Modul mati karena dianggap tidak dipakai | Tidak ada auto-disable/uninstall/restart di Phase 1–3 |
| Device state beda dengan dump | Scan live wajib; daftar di dokumen ini hanya baseline |

## 11. Pertanyaan terbuka

1. Encore tidak terpasang saat scan live 2026-12-16. Apakah target utama tetap
   "bisa menangani Encore jika dipasang lagi", atau fokus dulu ke kombinasi
   yang benar-benar ada sekarang (AstralOpt 4.0.1 + TouchHeal + RTI +
   integrity-box + teesim + rezygisk + Vector + HMA + hybrid_mount +
   busybox + flagsecurepatcher)?
2. Secreto Space belum terpasang di device (`com.secreto.space` tidak ada,
   `/data/adb/secreto_space` tidak ada). Untuk uji Phase 1 di device, perlu
   deploy `SecretoSpace-v0.1.7-A50.zip` / `deploy-device.ps1` dulu.
3. `AstralOpt` sudah terverifikasi live 4.0.1 dan aktif; tetap perlu cek
   apakah AstralOpt punya antarmuka/preset yang ingin disinkronkan atau cukup
   dipantau sebagai pemilik `sched_rt`.
4. Keputusan produk: default `coexist` (Secreto Space mengalah ke modul lain
   untuk domain overlap) atau `secreto_first`? Desain ini menyarankan
   `coexist` sebagai default.
5. Apakah Phase 1 (inventory + health + ownership + conflict read-only)
   langsung dikerjakan setelah dokumen ini disetujui.
