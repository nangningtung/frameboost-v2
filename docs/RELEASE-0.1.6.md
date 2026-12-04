# Rilis 0.1.6 — tanpa payload `system/`, uninstall tidak memblokir boot

Tanggal: 2026-12-04

| Artefak | Nilai |
|---|---|
| ZIP | `SecretoSpace-v0.1.6-A50.zip` (577.795 byte) |
| SHA256 ZIP | `302bbb7bc42cf08fce46827ec2e88fe991dee9ab282abf82e79d4474372a2f55` |
| `module.prop` | `v0.1.6` / `1006` |
| APK | 116.855 byte, `versionCode 1006`, `versionName 0.1.6` |
| Daemon | 732.040 byte, SHA256 `c0dd54fb4430e6bcb074f029c03b83ff2f9110f61cdc3456df9106d52a35371e` |
| APK SHA256 | `32530d73f2ebc78d8416f39df6b17144a29ac1e0aac1576fc507df8b1e12ab12` |

## Kenapa 0.1.6

Dua bug tersisa setelah 0.1.2 baru terlihat saat uninstall diuji end-to-end di
perangkat:

1. Uninstall memblokir boot. `uninstall.sh` berjalan di post-fs-data, sebelum
   service `settings`, `window`, dan `package` siap. Memanggil `wm`, `settings`,
   `cmd appops`, atau `pm` di sana menunggu tanpa batas dan boot tampak hang di
   logo.
2. Heads-up tetap mati setelah uninstall. Snapshot menyimpan nilai dari namespace
   `global`, sedangkan setting aslinya ada di `system`; nilai `"null"` juga ikut
   ditulis balik.

## Perubahan

### 1. Modul tidak lagi mengirim `system/`

- `secretod` pindah dari `module-src/system/bin/` ke `module-src/bin/`.
- `service.sh` menjalankan `DAEMON="$MODDIR/bin/secretod"`.
- `customize.sh` memasang APK sebagai user app (`pm install`), bukan priv-app.
- APK tidak lagi disalin ke `system/priv-app/`.
- `deploy-device.ps1` menghapus `$MODDIR/system` lama saat deploy.

KernelSU menghapus direktori modul tepat setelah `uninstall.sh` selesai pada
stage post-fs-data. Mount `system/` yang hilang di tengah boot adalah penyebab
hang; menghapus payload itu membuat boot normal kembali.

### 2. Uninstall hanya melakukan hal yang aman pra-boot

`uninstall.sh` sekarang:

- Menulis `.uninstalling`, mengirim `stop`, menunggu sampai 10 detik, lalu
  `kill -9` bila perlu.
- Memulihkan sysfs langsung: GPU governor/min, CPU0/CPU4 min+max+governor, TCP
  CC, swappiness, vfs_cache_pressure, dan `charging_enabled`.
- Menulis `/data/adb/service.d/secreto-space-cleanup.sh` untuk pekerjaan yang
  butuh service Android: `wm size reset`, `cmd appops` untuk app yang tidur,
  `settings put system heads_up_notifications_enabled`,
  `settings put system screen_brightness_mode`, dan `pm uninstall`.
- Skrip cleanup menunggu `sys.boot_completed` (maksimal 120 detik), lalu
  menghapus dirinya sendiri saat selesai.
- Membuat arsip data pengguna dengan `--exclude=secreto_space/.uninstalling`
  dan hanya menghapus direktori data bila arsip berhasil.

### 3. Heads-up di namespace `system`

- `snapshot.rs`: capture memakai helper `setting()` yang membaca namespace
  `system` dan mengganti `""`/`"null"`/`"unset"` dengan default (`1` untuk
  heads-up, `0` untuk brightness).
- `rollback.rs`: hanya menulis nilai heads-up `0`/`1` dan brightness `0`–`3`;
  nilai lain jatuh ke default.
- `daemon.rs`, `main.rs`: semua baca/tulis heads-up memakai `system`.
- `uninstall.sh` dan `smoke-test.ps1`: namespace yang sama.

### 4. Pembersihan repo

`manager/`, `inproc-hud/`, `test_client.py`, `tools/fb-*.sh`, dan
`secretod/src/hud.rs` dihapus. IPC `hud_inproc` dibuang. `sepolicy.rule` memakai
`untrusted_app`, sesuai konteks app nyata.

## Verifikasi

| Cek | Hasil |
|---|---|
| Unit test Rust di A50 | **47/47 PASS** |
| Boot install 0.1.6 | `boot_completed` 172 s |
| Boot uninstall 0.1.6 | `boot_completed` 147 s, tanpa hang |
| Daemon | berjalan dari `$MODDIR/bin/secretod` |
| Payload `system/` | tidak ada |
| Smoke test | **PASS**, 0 keepalive error |
| IPC app nyata | `list_games` tampil, tanpa error, tanpa AVC |
| Heads-up pasca-uninstall | `system=1`, `global=null` |
| Brightness pasca-uninstall | `0` |
| GPU/CPU/TCP pasca-uninstall | `Interactive` / `energy_adaptive` / `westwood` |
| APK pasca-uninstall | ter-uninstall |
| Sisa runtime | semua hilang |
| SELinux | `Enforcing` |

Setelah uji, modul 0.1.6 dipasang ulang dan data pengguna dipulihkan dari
`/data/adb/secreto_space-backup-20261204-151528.tar.gz`.
