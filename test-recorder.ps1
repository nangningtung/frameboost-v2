# On-device end-to-end test for the session recorder / exporter.
#
# Covers the three paths that cannot be exercised by `cargo test --no-run`:
#  1. a >=30s segment exports JSON v2 + CSV
#  2. a <30s segment is discarded
#  3. kill -9 mid-segment is recovered as an incomplete JSON with journal
#     metadata (preset / slept_apps) restored
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File .\test-recorder.ps1
#   powershell -ExecutionPolicy Bypass -File .\test-recorder.ps1 -Serial <adb-target>
#
# The test force-stops a live game session and kills the daemon. Do not run it
# while someone is actually playing.

param(
    [string]$Serial = "adb-RR8M50C0W8T-AtaB22._adb-tls-connect._tcp",
    [string]$Game = "com.mobile.legends"
)

$ErrorActionPreference = "Stop"
$adb = "$env:LOCALAPPDATA\Android\Sdk\platform-tools\adb.exe"
$tmp = Join-Path $env:TEMP "opencode"
if (-not (Test-Path $tmp)) { New-Item -ItemType Directory -Path $tmp | Out-Null }
$ipc = Join-Path $tmp "fb-ipc.sh"
$kill = Join-Path $tmp "fb-kill-daemon.sh"

# LF only: a CRLF line ending leaves a stray \r on the socket path and makes
# nc report "No such file or directory" even though the socket exists.
$ipcBody = @'
#!/system/bin/sh
printf '%s\n' "$*" | nc -U /data/local/tmp/secreto.sock
'@
$killBody = @'
#!/system/bin/sh
for p in $(pidof secretod); do kill -9 "$p"; done
'@
[System.IO.File]::WriteAllText($ipc, $ipcBody.Replace("`r`n", "`n").TrimEnd("`n") + "`n")
[System.IO.File]::WriteAllText($kill, $killBody.Replace("`r`n", "`n").TrimEnd("`n") + "`n")
& $adb -s $Serial push $ipc /data/local/tmp/fb-ipc.sh | Out-Null
& $adb -s $Serial push $kill /data/local/tmp/fb-kill-daemon.sh | Out-Null

function Ipc([string]$command) {
    $raw = & $adb -s $Serial shell "su -c 'sh /data/local/tmp/fb-ipc.sh $command'" 2>&1
    $text = ($raw | Out-String).Trim()
    if (-not $text) { throw "IPC '$command' returned nothing" }
    try { return ($text | ConvertFrom-Json) } catch { throw "IPC '$command' was not JSON: $text" }
}
function ShellRoot([string]$command) {
    (& $adb -s $Serial shell "su -c '$command'" 2>&1 | Out-String).Trim()
}
function Check([bool]$ok, [string]$label, [string]$detail = "") {
    if ($ok) { Write-Host "  PASS  $label" } else { throw "FAIL: $label $detail" }
}

Write-Host "=== 0. preflight ==="
$b = Ipc "binder_status"
Check ($b.native -eq $true) "native foreground (code=$($b.code))" "$($b | ConvertTo-Json -Compress)"
Ipc "session_end" | Out-Null
# This test owns the exports directory while it runs. Keep the real files aside
# and restore them on both success and failure; the old code wiped them twice.
ShellRoot "rm -rf /data/local/tmp/secreto-exports-backup; if [ -d /data/adb/secreto_space/exports ]; then cp -a /data/adb/secreto_space/exports /data/local/tmp/secreto-exports-backup; fi; rm -f /data/adb/secreto_space/exports/*" | Out-Null
trap {
    ShellRoot "rm -rf /data/adb/secreto_space/exports; if [ -d /data/local/tmp/secreto-exports-backup ]; then cp -a /data/local/tmp/secreto-exports-backup /data/adb/secreto_space/exports; rm -rf /data/local/tmp/secreto-exports-backup; fi" | Out-Null
    Write-Host "  FAILED - exports restored from backup"
    exit 1
}
Write-Host "  exports backed up and cleared"

# Make sure a session is active. The daemon auto-starts one when the game gets
# foreground; a manual start is the deterministic fallback.
& $adb -s $Serial shell "monkey -p $Game -c android.intent.category.LAUNCHER 1" | Out-Null
Start-Sleep -Seconds 12
$snap = Ipc "snapshot"
if (-not $snap.session.active) {
    Ipc "session_start $Game" | Out-Null
    Start-Sleep -Seconds 6
    $snap = Ipc "snapshot"
}
Check ($snap.session.active) "session active for $Game"

Write-Host "=== 1. >=30s segment exports ==="
$r = Ipc "session_record start"
Check ($r.recording -eq $true) "record start" "$($r | ConvertTo-Json -Compress)"
Start-Sleep -Seconds 34
$r = Ipc "session_record stop"
Check ($r.exported -eq $true) "record stop exported" "$($r | ConvertTo-Json -Compress)"
$stem = $r.stem
$list = Ipc "session_export_list"
Check (@($list.exports | Where-Object { $_.stem -eq $stem }).Count -eq 1) "stem listed by export_list"
$ex = Ipc "session_export $stem"
Check ($ex.version -eq 2) "export JSON version 2"
Check ([int]$ex.samples -ge 30) "export has >=30 samples (got $($ex.samples))"
Check ($ex.incomplete -eq $false) "export is complete"
Check (-not [string]::IsNullOrEmpty($ex.summary.preset)) "summary preset present"
Ipc "session_export_delete $stem" | Out-Null
Write-Host "  cleaned export $stem"

Write-Host "=== 2. <30s segment discarded ==="
$r = Ipc "session_record start"
Check ($r.recording -eq $true) "short record start"
Start-Sleep -Seconds 7
$r = Ipc "session_record stop"
Check ($r.exported -eq $false) "short segment not exported" "$($r | ConvertTo-Json -Compress)"
$list = Ipc "session_export_list"
Check (@($list.exports | Where-Object { $_.stem -eq $r.stem }).Count -eq 0) "no file left for short segment"

Write-Host "=== 3. kill -9 recovery ==="
$r = Ipc "session_record start"
Check ($r.recording -eq $true) "crash record start"
$crashStem = $r.stem
Start-Sleep -Seconds 34
ShellRoot "sh /data/local/tmp/fb-kill-daemon.sh" | Out-Null
Write-Host "  daemon killed; waiting for watchdog"
Start-Sleep -Seconds 16
$list = Ipc "session_export_list"
Check (@($list.exports | Where-Object { $_.stem -eq $crashStem }).Count -eq 1) "orphan CSV recovered"
$ex = Ipc "session_export $crashStem"
Check ($ex.incomplete -eq $true) "recovered export marked incomplete"
Check ($ex.summary.reason -eq "recovered") "recovery reason recorded"
Check (-not [string]::IsNullOrEmpty($ex.summary.preset)) "recovered preset restored from journal" "$($ex.summary | ConvertTo-Json -Compress)"
Check ([int]$ex.samples -ge 25) "recovered samples >=25 (got $($ex.samples))"
Ipc "session_export_delete $crashStem" | Out-Null

Write-Host "=== 4. cleanup ==="
Ipc "session_end" | Out-Null
ShellRoot "rm -rf /data/adb/secreto_space/exports; if [ -d /data/local/tmp/secreto-exports-backup ]; then cp -a /data/local/tmp/secreto-exports-backup /data/adb/secreto_space/exports; rm -rf /data/local/tmp/secreto-exports-backup; fi" | Out-Null
& $adb -s $Serial shell "input keyevent KEYCODE_HOME" | Out-Null
Write-Host "ALL PASS - recorder / exporter verified on $Serial"
