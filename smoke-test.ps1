# Secreto Space smoke test. Run while a game is open for full coverage.
# Usage: powershell -ExecutionPolicy Bypass -File .\smoke-test.ps1
#        powershell -ExecutionPolicy Bypass -File .\smoke-test.ps1 -Serial RR8M50C0W8T

param(
    [string]$Serial = ""
)

$ErrorActionPreference = "Stop"
$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } elseif ($env:ANDROID_SDK_ROOT) { $env:ANDROID_SDK_ROOT } else { "$env:LOCALAPPDATA\Android\Sdk" }
$adb = Join-Path $sdk "platform-tools\adb.exe"
if (-not (Test-Path $adb)) { throw "adb not found at $adb" }

$results = New-Object System.Collections.ArrayList
function Short-Hash([string]$value) {
    if ([string]::IsNullOrEmpty($value)) { return "<missing>" }
    if ($value.Length -le 8) { return $value }
    return $value.Substring(0, 8)
}
function Add-Result([string]$name, [bool]$ok, [string]$detail) {
    [void]$results.Add([pscustomobject]@{ Check = $name; Result = $(if ($ok) { "PASS" } else { "FAIL" }); Detail = $detail })
}
function Add-Skip([string]$name, [string]$detail) {
    [void]$results.Add([pscustomobject]@{ Check = $name; Result = "SKIP"; Detail = $detail })
}

# 1. Device
if (-not $Serial) {
    $Serial = (& $adb devices | Select-String "device$" | ForEach-Object { ($_ -split "\s+")[0] } | Select-Object -First 1)
}
if (-not $Serial) {
    Write-Host "No ADB device connected" -ForegroundColor Red
    exit 1
}
Add-Result "adb device" $true $Serial

# 2. Daemon process
$daemonPid = (& $adb -s $Serial shell "pidof secretod").Trim()
Add-Result "daemon running" ($daemonPid -ne "") $(if ($daemonPid) { "pid $daemonPid" } else { "not running" })

# 3. Module version. Read from the repo module.prop so a release bump only
#    needs one edit and the test cannot silently accept an old build.
$prop = @{}
foreach ($line in Get-Content (Join-Path $PSScriptRoot "module-src\module.prop")) {
    if ($line -match '^\s*([^=]+)=(.*)$') { $prop[$Matches[1].Trim()] = $Matches[2].Trim() }
}
$expectVersion = $prop["version"]
$expectVersionName = $expectVersion -replace '^v', ''
$expectVersionCode = $prop["versionCode"]

$moduleProp = & $adb -s $Serial shell su -c "head -4 /data/adb/modules/secreto_space/module.prop"
$moduleVersion = ((($moduleProp | Select-String "version=") | Select-Object -First 1).Line -replace "version=", "").Trim()
$moduleVersionCode = ((($moduleProp | Select-String "versionCode=") | Select-Object -First 1).Line -replace "versionCode=", "").Trim()
$moduleOk = ($moduleVersion -eq $expectVersion) -and ($moduleVersionCode -eq $expectVersionCode)
Add-Result "module $expectVersion" $moduleOk "$moduleVersion/$moduleVersionCode"

# 4. APK version
$pkg = & $adb -s $Serial shell dumpsys package com.secreto.space
$apkVersion = (($pkg | Select-String "versionName=") | Select-Object -First 1).Line.Trim()
$apkVersionCode = (($pkg | Select-String "versionCode=") | Select-Object -First 1).Line.Trim()
$apkOk = ($apkVersion -match ('versionName=' + [regex]::Escape($expectVersionName) + '(\s|$)')) -and ($apkVersionCode -match ('versionCode=' + [regex]::Escape($expectVersionCode) + '(\s|$)'))
Add-Result "APK versionName" $apkOk "$apkVersion $apkVersionCode"

# 4b. Module payload must match the source/APK. KernelSU serves webroot from
# the module directory while the APK embeds its own copy; if they drift, the
# WebUI and the in-app console show different builds.
$webrootIssues = @()
foreach ($f in @("app.js", "index.html", "style.css")) {
    $localPath = Join-Path $PSScriptRoot "module-src\webroot\$f"
    $devHash = ((& $adb -s $Serial shell su -c "sha256sum /data/adb/modules/secreto_space/webroot/$f 2>/dev/null") -join "`n").Trim()
    $devHash = ($devHash -split "\s+")[0]
    $localHash = (Get-FileHash $localPath -Algorithm SHA256).Hash.ToLower()
    if ($devHash -ne $localHash) { $webrootIssues += "$f" }
}
Add-Result "module webroot in sync" ($webrootIssues.Count -eq 0) $(if ($webrootIssues.Count -eq 0) { "3/3 match" } else { "mismatch: " + ($webrootIssues -join ",") })

$modApkHash = ((& $adb -s $Serial shell su -c "sha256sum /data/adb/modules/secreto_space/SecretoSpace.apk 2>/dev/null") -join "`n").Trim()
$modApkHash = ($modApkHash -split "\s+")[0]
$localApkHash = (Get-FileHash (Join-Path $PSScriptRoot "hud-app\SecretoSpace.apk") -Algorithm SHA256).Hash.ToLower()
Add-Result "module APK in sync" ($modApkHash -eq $localApkHash) $(if ($modApkHash -eq $localApkHash) { 'match' } else { 'module=' + (Short-Hash $modApkHash) + ' local=' + (Short-Hash $localApkHash) })

# 4c. The daemon must run from the module directory (bin/secretod). A system/
# payload is gone on purpose: a /system mount whose source disappears during
# uninstall stalled PackageManagerService on this device.
$modDaemonHash = ((& $adb -s $Serial shell su -c "sha256sum /data/adb/modules/secreto_space/bin/secretod 2>/dev/null") -join "`n").Trim()
$modDaemonHash = ($modDaemonHash -split "\s+")[0]
$localDaemonHash = (Get-FileHash (Join-Path $PSScriptRoot "module-src\bin\secretod") -Algorithm SHA256).Hash.ToLower()
Add-Result "module daemon in sync" ($modDaemonHash -eq $localDaemonHash) $(if ($modDaemonHash -eq $localDaemonHash) { "match" } else { 'module=' + (Short-Hash $modDaemonHash) + ' local=' + (Short-Hash $localDaemonHash) })

$systemPayload = ((& $adb -s $Serial shell su -c "[ -d /data/adb/modules/secreto_space/system ] && echo yes || echo no") -join "`n").Trim()
Add-Result "no system payload" ($systemPayload -eq "no") ("system/=" + $systemPayload)

# 5. Snapshot
$snapRaw = & $adb -s $Serial shell "cat /data/local/tmp/secreto-snapshot.json"
try {
    $snap = $snapRaw | ConvertFrom-Json
    Add-Result "snapshot readable" $true ("state=" + $snap.daemon_state)
} catch {
    Add-Result "snapshot readable" $false "invalid JSON"
    $snap = $null
}

if ($snap) {
    # DND setting must match the snapshot field (side panel and app share it)
    $headsUp = (& $adb -s $Serial shell "settings get system heads_up_notifications_enabled").Trim()
    $dndOk = (($headsUp -eq "0") -eq [bool]$snap.heads_up_blocked)
    Add-Result "dnd state matches snapshot" $dndOk ("setting=" + $headsUp + " blocked=" + $snap.heads_up_blocked)

    $isGame = [bool]$snap.is_game
    if ($isGame) {
        Add-Result "game detected" $true $snap.game_pkg
    } else {
        Add-Skip "game detected" "no game in foreground (partial test)"
    }

    if ($isGame) {
        # 6. FPS sanity. The first snapshot after a game comes to the foreground
        # can land before the frame baseline exists; retry once instead of
        # failing on that one-tick window.
        $fpsValue = $snap.fps
        $fpsOk = ($null -ne $fpsValue) -and ([double]$fpsValue -gt 0) -and ([double]$fpsValue -le 120)
        if (-not $fpsOk) {
            Start-Sleep -Seconds 2
            try {
                $snapRetry = ((& $adb -s $Serial shell "cat /data/local/tmp/secreto-snapshot.json") -join "`n") | ConvertFrom-Json
                $fpsValue = $snapRetry.fps
                $fpsOk = ($null -ne $fpsValue) -and ([double]$fpsValue -gt 0) -and ([double]$fpsValue -le 120)
            } catch {}
        }
        Add-Result "fps live" $fpsOk ("fps=" + $fpsValue)
        if ($null -ne $snap.p1_low_fps) {
            $p1Ok = [double]$snap.p1_low_fps -le [double]$snap.fps
            Add-Result "p1 low <= fps" $p1Ok ("p1=" + $snap.p1_low_fps)
        }

        # 7. Profile applied. Values must match profile.rs (Preset::Battery etc).
        # In WARN (thermal) the keep-alive target for the GPU floor is warn_min,
        # while CPU floors stay at the preset values.
        $expected = @{
            "BATTERY"     = @{ gov = "Dynamic"; gpu = 260000; warn = 338000; cpu0 = 702000; cpu4 = 1040000 }
            "BALANCED"    = @{ gov = "Booster"; gpu = 455000; warn = 385000; cpu0 = 910000; cpu4 = 1352000 }
            "PERFORMANCE" = @{ gov = "Booster"; gpu = 572000; warn = 455000; cpu0 = 1118000; cpu4 = 1664000 }
            "ESPORTS"     = @{ gov = "Booster"; gpu = 683000; warn = 455000; cpu0 = 1534000; cpu4 = 1768000 }
        }
        $preset = ([string]$snap.game_preset).ToUpper()
        if ($expected.ContainsKey($preset)) {
            $target = $expected[$preset]
            $wantGpu = $(if (([string]$snap.daemon_state).ToUpper() -eq "WARN") { $target.warn } else { $target.gpu })
            $govOk = $snap.gpu.governor -eq $target.gov
            $gpuOk = [int]$snap.gpu.min_clock -eq $wantGpu
            $c0Ok = [int]$snap.cpu.little.min_freq -eq $target.cpu0
            $c4Ok = [int]$snap.cpu.big.min_freq -eq $target.cpu4
            Add-Result "preset governor ($preset)" $govOk ("got " + $snap.gpu.governor + ", want " + $target.gov)
            Add-Result "preset gpu min ($preset)" $gpuOk ("got " + $snap.gpu.min_clock + ", want " + $wantGpu + " in " + $snap.daemon_state)
            Add-Result "preset cpu0 min ($preset)" $c0Ok ("got " + $snap.cpu.little.min_freq + ", want " + $target.cpu0)
            Add-Result "preset cpu4 min ($preset)" $c4Ok ("got " + $snap.cpu.big.min_freq + ", want " + $target.cpu4)
        }

        # 8. Overlay layer present
        $layers = & $adb -s $Serial shell "dumpsys SurfaceFlinger --list | grep -c com.secreto.space"
        $layerOk = [int]$layers -ge 1
        Add-Result "overlay layer" $layerOk ("layers=" + $layers.Trim())

        # 9. Watchdog pin
        $hudPid = (& $adb -s $Serial shell "pidof com.secreto.space").Trim()
        if ($hudPid) {
            $oom = (& $adb -s $Serial shell su -c "cat /proc/$hudPid/oom_score_adj").Trim()
            # ActivityManager can overwrite the adj while the game is coming to
            # the foreground; the daemon repins it on the next tick. Retry once
            # instead of failing on that one-second window.
            if ($oom -ne "-800") {
                Start-Sleep -Seconds 2
                $oom = (& $adb -s $Serial shell su -c "cat /proc/$hudPid/oom_score_adj").Trim()
            }
            Add-Result "hud oom_score_adj" ($oom -eq "-800") ("adj=" + $oom)
        } else {
            Add-Result "hud process" $false "not running"
        }

        # 10. Session engine
        # Quoting matters: the pipe must reach the device shell INSIDE su -c,
        # otherwise nc runs as the unprivileged shell user and cannot open the
        # socket in /data/local/tmp (connect: Permission denied).
        $sessRaw = & $adb -s $Serial shell "su -c 'printf session_status | nc -U /data/local/tmp/secreto.sock'"
        try {
            $sess = $sessRaw | ConvertFrom-Json
            $sessOk = [bool]$sess.session.active -and ($sess.session.pkg -eq $snap.game_pkg)
            Add-Result "session active" $sessOk ("pkg=" + $sess.session.pkg)

            $journal = (& $adb -s $Serial shell su -c "cat /data/adb/secreto_space/sleeping.list 2>/dev/null").Trim()
            $lines = @($journal -split "`n" | Where-Object { $_.Trim() -ne "" })
            $badLines = @($lines | Where-Object { $_ -notmatch '^\S+ (allow|default|ignore|deny|foreground)$' })
            Add-Result "sleep journal" ($lines.Count -ge 1 -and $badLines.Count -eq 0) ("apps=" + $lines.Count)

            $gameSlept = @($lines | Where-Object { $_ -match [regex]::Escape([string]$snap.game_pkg) })
            Add-Result "active game not slept" ($gameSlept.Count -eq 0) ("matches=" + $gameSlept.Count)
        } catch {
            Add-Result "session active" $false "invalid JSON"
        }
    } else {
        $journalExists = (& $adb -s $Serial shell su -c "[ -f /data/adb/secreto_space/sleeping.list ] && echo yes || echo no").Trim()
        Add-Result "no stale sleep journal" ($journalExists -eq "no") ("journal=" + $journalExists)
    }
}

# 10. No apply errors from the current daemon run. The log survives reboots
# and module reinstalls, so scope the check to lines after the last start.
$logRaw = & $adb -s $Serial shell su -c "cat /data/local/tmp/secretod.log 2>/dev/null"
$logLines = @($logRaw -split "`n")
$startIdx = -1
for ($i = $logLines.Count - 1; $i -ge 0; $i--) {
    if ($logLines[$i] -match 'daemon v[\d.]+ started') { $startIdx = $i; break }
}
if ($startIdx -ge 0) { $logLines = @($logLines[$startIdx..($logLines.Count - 1)]) }
$logErrors = @($logLines | Where-Object { $_ -match 're-apply' }).Count
Add-Result "no keepalive errors" ($logErrors -eq 0) ("count=$logErrors of " + $logLines.Count + " lines")
$logRejected = @($logLines | Where-Object { $_ -match 'ipc: rejected|panicked at|another daemon holds' }).Count
Add-Result "no ipc/panic errors" ($logRejected -eq 0) ("count=$logRejected")

# Report
Write-Host ""
$results | Format-Table -AutoSize | Out-String -Width 140 | Write-Host
$failed = @($results | Where-Object { $_.Result -eq "FAIL" }).Count
if ($failed -eq 0) {
    Write-Host "SMOKE TEST PASS" -ForegroundColor Green
    exit 0
} else {
    Write-Host ("SMOKE TEST FAIL: " + $failed + " check(s)") -ForegroundColor Red
    exit 1
}
