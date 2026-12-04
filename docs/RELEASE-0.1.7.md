# Rilis 0.1.7 — dialog View/Copy export membaca data lengkap

Tanggal: 2026-12-04

| Artefak | Nilai |
|---|---|
| ZIP | `SecretoSpace-v0.1.7-A50.zip` (577.955 byte) |
| SHA256 ZIP | `4c88e95e967d12366c9897778fd778d57eb9776291416aef6119b41fbe716ea1` |
| `module.prop` | `v0.1.7` / `1007` |
| APK | 116.854 byte, `versionCode 1007`, `versionName 0.1.7` |
| Daemon | 732.616 byte, SHA256 `731ca706ab76c8583e2a5c921f5ea2d6d2d4a71bf9ce8d73e021fa5577921c9f` |
| APK SHA256 | `cd98c529cd574bfdc1055a461f537501b458ba951321c8921855429a6668b43f` |

## Kenapa 0.1.7

Setelah 0.1.6 terpasang, tombol **View** pada daftar export selalu
memunculkan alert `Export data unreadable.` dan tombol **Copy** menyalin JSON
yang terpotong, padahal file di `/data/adb/secreto_space/exports/` valid.

Penyebabnya ada di kontrak IPC, bukan di file export:

- `export_read` mengembalikan isi file apa adanya, dan file export ditulis
  pretty-print (banyak baris).
- `IpcClient.sendCommand` di APK hanya menjalankan `BufferedReader.readLine()`,
  jadi klien menerima satu baris pertama saja, yaitu `{`.
- `app.js` lalu gagal `JSON.parse("{")` dan menampilkan alert tersebut. Copy
  ikut menyalin string satu karakter itu.

## Perubahan

### 1. Daemon mengirim JSON satu baris

- `session.rs`: `export_read` sekarang memvalidasi JSON lalu memadatkannya
  lewat `compact_json` (`serde_json::Value` → `to_string`) sebelum dikirim.
- File di disk tetap pretty-print agar mudah dibaca manusia; hanya respons IPC
  yang dipadatkan.
- Unit test baru `export_json_is_compacted_to_one_line` memastikan hasilnya satu
  baris dan JSON rusak tetap ditolak.

### 2. Versi APK benar-benar mengikuti `module.prop`

Bug lama ikut ketahuan saat bump versi: `aapt2 link` hanya menyuntikkan
`--version-code`/`--version-name` bila manifest belum punya nilai. Manifest
menyimpan placeholder `1006`/`0.1.6`, sehingga APK hasil build tetap 0.1.6
meskipun `module.prop` sudah 0.1.7.

- `build-hud-apk.ps1` sekarang menambahkan `--replace-version`, sehingga
  `module.prop` tetap menjadi satu-satunya sumber versi.

### 3. Deploy tidak lagi memakai paket lama

- `deploy-device.ps1` melakukan `adb install -r` pada `com.secreto.space`
  (paket HUD saat ini) dan hanya membersihkan `com.a50.frameboost.hud` bila
  masih ada. Reinstall `-r` mempertahankan state WebView.

## Verifikasi

| Cek | Hasil |
|---|---|
| Unit test Rust di A50 | **48/48 PASS** |
| Respons `session_export` | 1 baris, 421 byte, `JSON.parse` berhasil |
| Tombol View (export 13.47) | dialog menampilkan Game, Preset, Duration 76 s, Avg FPS 40.8, Samples 69, Max temp 83 °C |
| Tombol View (export 13.37) | dialog menampilkan Duration 94 s, Avg FPS 45, Samples 87 |
| Tombol Copy | tombol berubah menjadi `Copied!` tanpa alert |
| Smoke test | **PASS** (module v0.1.7, APK/webroot/daemon match, 0 keepalive error) |
| Data pengguna | 10 sesi + 3 export tetap tampil setelah reinstall APK |
| SELinux | `Enforcing` |

Deploy akhir dilakukan dengan `deploy-device.ps1 -SkipBuild`; APK 0.1.7
dipasang dengan `adb install -r` sehingga data aplikasi tidak hilang.
