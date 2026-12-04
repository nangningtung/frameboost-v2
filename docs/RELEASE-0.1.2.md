# Rilis 0.1.2 — uninstall aman & build portabel

Tanggal: 2026-12-04

| Artefak | Nilai |
|---|---|
| ZIP | `SecretoSpace-v0.1.2-A50.zip` (684.897 byte) |
| SHA256 ZIP | `de1dea38ed2fa3debdec82b62d57d246568473bb4cbac94d5c38b3107dec7f3a` |
| `module.prop` | `v0.1.2` / `1002` |
| APK | 116.857 byte, `versionCode 1002`, `versionName 0.1.2` |
| Daemon | 734.032 byte, SHA256 `20f5bf4b…cb5d295` |
| APK priv-app | SHA256 `5f4eb5aa…01e03ee` |

## Kenapa 0.1.2

Artefak 0.1.1 yang beredar sudah memuat fitur setelah commit rilis (session
recorder, daftar export, probe Binder native). Nomor versi dinaikkan supaya build
itu tidak tertukar dengan ZIP 0.1.1 yang lama.

## Perubahan

### 1. Uninstall yang benar-benar mengembalikan stok

`module-src/uninstall.sh` sebelumnya hanya `pkill` lalu memberi jeda 1 detik.
Sekarang:

- Menulis penanda `.uninstalling` sehingga watchdog berhenti dan tidak
  me-restart daemon setelah uninstall.
- Mengirim `stop` lewat socket lalu menunggu sampai 10 detik agar
  `restore_all()` selesai sebelum fallback `kill -9`.
- Memulihkan sendiri semua knob dari `stock_snapshot.json` (GPU governor/min,
  CPU0/CPU4 governor + min + max, TCP CC, swappiness, vfs_cache_pressure, DND,
  mode brightness), dengan nilai default A50 bila snapshot tidak ada.
- Menghapus `/data/powercfg.sh`, socket, snapshot, dan log.
- Meng-uninstall `com.secreto.space` agar tidak ada aplikasi yatim.
- Membuat arsip `exports/` + `session_history.json` ke
  `/data/adb/secreto_space-backup-<timestamp>.tar.gz` sebelum menghapus data.
  Kalau arsip gagal, direktori data dipertahankan.

`module-src/service.sh` juga keluar dari loop watchdog bila modul sudah hilang.

### 2. Build tidak lagi terikat satu mesin

- `build-hud-apk.ps1`: SDK dari `ANDROID_HOME`/`ANDROID_SDK_ROOT`, build-tools
  dan platform dipilih otomatis, JDK dari `JAVA_HOME`/Adoptium/Android Studio,
  dan `minSdk`/`targetSdk` dibaca dari manifest.
- `make-zip.py`: path dari `__file__`, nama ZIP mengikuti `module.prop`.
- `smoke-test.ps1`: versi yang diharapkan dibaca dari `module-src/module.prop`,
  termasuk `versionCode`.
- `customize.sh`: banner memakai versi dari `module.prop`.
- `deploy-device.ps1`: ikut menyalin `module.prop`, `service.sh`,
  `uninstall.sh`, `powercfg.json`, webroot, dan APK priv-app.

Versi sekarang bersumber dari satu file: `module-src/module.prop`.

### 3. Lisensi dan kerapian

- `LICENSE` ditambahkan (proprietary, konsisten dengan `module.yaml`).
- Mockup `game_space_pixel_os_game_launcher_cover.html` dipindah ke `docs/`.
- ZIP 0.1.1 lama dihapus dari repo.

## Verifikasi 2026-12-04

| Cek | Hasil |
|---|---|
| Unit test Rust di A50 | **47/47 PASS** |
| Deploy 0.1.2 | daemon pid aktif, modul `v0.1.2/1002` |
| Smoke test | **PASS** (11 cek, 1 SKIP: tidak ada game) |
| Module webroot in sync | PASS 3/3 |
| Module APK in sync | PASS |
| Keepalive error | 0 |
| SELinux | `Enforcing` |
| AVC `secretod`/Secreto Space | 0 |
| AstralOpt | tetap hidup (pid 8945) |
| `sh -n` service.sh / uninstall.sh | OK |

Hash file di modul perangkat sama persis dengan repo:

```text
1b7819bd…381bc3  module.prop
1a6cdbe5…529add  service.sh
7f7d6b22…a813b4  uninstall.sh
20f5bf4b…cb5d295  system/bin/secretod
5f4eb5aa…01e03ee  system/priv-app/SecretoSpace/SecretoSpace.apk
```

## Catatan

- Uninstall belum diuji end-to-end di perangkat ini karena akan melepas modul
  dan aplikasi. Yang diverifikasi: sintaks `sh -n`, jalur restore dibaca dari
  skrip yang terpasang, dan seluruh hash modul cocok dengan repo.
- `LICENSE` bersifat proprietary mengikuti `module.yaml`. Ganti ke GPL-3.0 atau
  MIT cukup dengan menukar isi `LICENSE` dan field `license` di `module.yaml`.
