# Stress-test export retention on the device: 35 finalized exports, then the
# same with ~900 KB each. Verifies the 30-session and 20 MB caps.
#
#   powershell -ExecutionPolicy Bypass -File .\test-retention.ps1
#   powershell -ExecutionPolicy Bypass -File .\test-retention.ps1 -Serial <target>

param([string]$Serial = "adb-RR8M50C0W8T-AtaB22._adb-tls-connect._tcp")

$ErrorActionPreference = "Stop"
$adb = "$env:LOCALAPPDATA\Android\Sdk\platform-tools\adb.exe"
$tmp = Join-Path $env:TEMP "opencode"
if (-not (Test-Path $tmp)) { New-Item -ItemType Directory -Path $tmp | Out-Null }

# LF only: CRLF leaves \r on the socket path and nc reports ENOENT.
$ipcBody = @'
#!/system/bin/sh
printf '%s\n' "$*" | nc -U /data/local/tmp/secreto.sock
'@
$stressBody = @'
#!/system/bin/sh
DIR=/data/adb/secreto_space/exports
mkdir -p "$DIR"
rm -f "$DIR"/*
mode=$1
n=${2:-35}
i=1
while [ $i -le $n ]; do
  stem="stress.pkg_20260101_00000$i"
  if [ "$mode" = "size" ]; then
    printf '{"version":2,"incomplete":false,"summary":{},"samples":0,"pad":"' > "$DIR/$stem.json"
    head -c 900000 /dev/zero | tr '\0' 'x' >> "$DIR/$stem.json"
    printf '"}\n' >> "$DIR/$stem.json"
  else
    printf '{"version":2,"incomplete":false,"summary":{},"samples":0}\n' > "$DIR/$stem.json"
  fi
  printf 't,fps,ft_avg,jank_pct,cpu_temp,bat_lvl,state\n0,60,16.7,0,40,80,GAME\n' > "$DIR/$stem.csv"
  i=$((i + 1))
done
ls "$DIR"/*.json | wc -l
'@
$ipc = Join-Path $tmp "fb-ipc.sh"
$stress = Join-Path $tmp "fb-stress.sh"
[System.IO.File]::WriteAllText($ipc, $ipcBody.Replace("`r`n", "`n").TrimEnd("`n") + "`n")
[System.IO.File]::WriteAllText($stress, $stressBody.Replace("`r`n", "`n").TrimEnd("`n") + "`n")
& $adb -s $Serial push $ipc /data/local/tmp/fb-ipc.sh | Out-Null
& $adb -s $Serial push $stress /data/local/tmp/fb-stress.sh | Out-Null

function Ipc([string]$command) {
    $raw = & $adb -s $Serial shell "su -c 'sh /data/local/tmp/fb-ipc.sh $command'" 2>&1
    $text = ($raw | Out-String).Trim()
    if (-not $text) { throw "IPC '$command' returned nothing" }
    try { return ($text | ConvertFrom-Json) } catch { throw "IPC '$command' was not JSON: $text" }
}
function Root([string]$command) {
    (& $adb -s $Serial shell "su -c '$command'" 2>&1 | Out-String).Trim()
}
function Check([bool]$ok, [string]$label, [string]$detail = "") {
    if ($ok) { Write-Host "  PASS  $label" } else { throw "FAIL: $label $detail" }
}

# The stress writes and the finally-block wipe are destructive. Keep a copy of
# any real exports and put it back when the run ends, pass or fail.
Root "rm -rf /data/local/tmp/secreto-exports-backup; if [ -d /data/adb/secreto_space/exports ]; then cp -a /data/adb/secreto_space/exports /data/local/tmp/secreto-exports-backup; fi" | Out-Null

try {
    Write-Host "=== A. 35 tiny exports -> 30 session cap ==="
    $made = Root "sh /data/local/tmp/fb-stress.sh tiny 35"
    Check ($made -eq "35") "created 35 exports" "got '$made'"
    $r = Ipc "session_retention"
    Check ($r.count -eq 30) "count capped at 30 (got $($r.count))"
    Write-Host "  total bytes: $($r.bytes)"

    Write-Host "=== B. 35 x 900KB exports -> 20 MB cap ==="
    $made = Root "sh /data/local/tmp/fb-stress.sh size 35"
    Check ($made -eq "35") "created 35 large exports" "got '$made'"
    $r = Ipc "session_retention"
    Check ($r.count -lt 30) "size cap trimmed count below 30 (got $($r.count))"
    # `bytes` comes from the same file metadata retention uses, so it is the
    # authoritative number. toybox `du -b` reports nonsense here.
    Check ([long]$r.bytes -le (20 * 1024 * 1024)) "total <= 20 MiB (got $($r.bytes))"
    Write-Host "  kept $($r.count) exports, $($r.bytes) bytes"

    Write-Host "ALL PASS - retention verified on $Serial"
} finally {
    Root "rm -rf /data/adb/secreto_space/exports; if [ -d /data/local/tmp/secreto-exports-backup ]; then cp -a /data/local/tmp/secreto-exports-backup /data/adb/secreto_space/exports; rm -rf /data/local/tmp/secreto-exports-backup; fi" | Out-Null
    Write-Host "  exports restored (test artifacts removed)"
}
