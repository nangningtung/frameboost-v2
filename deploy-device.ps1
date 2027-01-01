# Build + deploy Secreto Space to a rooted device over ADB.
# Usage: powershell -ExecutionPolicy Bypass -File .\deploy-device.ps1
#        powershell -ExecutionPolicy Bypass -File .\deploy-device.ps1 -SkipBuild

param(
    [switch]$SkipBuild,
    [string]$Serial = ""
)

$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } elseif ($env:ANDROID_SDK_ROOT) { $env:ANDROID_SDK_ROOT } else { "$env:LOCALAPPDATA\Android\Sdk" }
# adb may live under the SDK root or directly under the Android folder.
$adbCandidates = @(
    (Join-Path $sdk "platform-tools\adb.exe"),
    "$env:LOCALAPPDATA\Android\Sdk\platform-tools\adb.exe",
    "$env:LOCALAPPDATA\Android\platform-tools\adb.exe"
)
$adb = $adbCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
$modulePath = "/data/adb/modules/secreto_space"

if (-not $adb) {
    throw "adb not found (tried: $($adbCandidates -join ', '))"
}

Write-Host "=== 1. Build ARM daemon ==="
if (-not $SkipBuild) {
    Push-Location "$root\secretod"
    try {
        cargo build --release --target aarch64-linux-android
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
    } finally {
        Pop-Location
    }
    Copy-Item "$root\secretod\target\aarch64-linux-android\release\secretod" "$root\module-src\bin\secretod" -Force
}

Write-Host "=== 2. Build APK + module ZIP ==="
if (-not $SkipBuild) {
    & powershell -ExecutionPolicy Bypass -File "$root\build-hud-apk.ps1" | Select-Object -Last 4
    if ($LASTEXITCODE -ne 0) { throw "APK build failed" }
    python "$root\make-zip.py" | Select-Object -Last 2
    if ($LASTEXITCODE -ne 0) { throw "ZIP build failed" }
}

Write-Host "=== 3. Find device ==="
& $adb start-server | Out-Null
if (-not $Serial) {
    $Serial = (& $adb devices | Select-String "device$" | ForEach-Object { ($_ -split "\s+")[0] } | Select-Object -First 1)
}
if (-not $Serial) { throw "No ADB device connected" }
Write-Host "Device: $Serial"

Write-Host "=== 4. Install APK ==="
# Prefer installing from the module payload so the deployed APK is byte-for-byte
# the one that ships in the ZIP. Fall back to the build output for ad-hoc runs.
$apkSource = "$root\module-src\SecretoSpace.apk"
if (-not (Test-Path $apkSource)) { $apkSource = "$root\hud-app\SecretoSpace.apk" }
if (-not (Test-Path $apkSource)) { throw "APK not found at $apkSource" }

$installedProps = (& $adb -s $Serial shell dumpsys package com.secreto.space) -join "`n"
$apkVersionCode = $null
$versionMatch = [regex]::Match($installedProps, '(?m)^\s*versionCode=(\d+)')
if ($versionMatch.Success) { $apkVersionCode = [int]$versionMatch.Groups[1].Value }

# Try an in-place update first so a false-positive signer check never wipes
# app data. Only uninstall when PackageManager explicitly rejects the update
# for an incompatible signature/version.
$installOutput = (& $adb -s $Serial install -r -d -g $apkSource 2>&1) -join "`n"
if ($LASTEXITCODE -ne 0) {
    if ($installOutput -match 'INSTALL_FAILED_UPDATE_INCOMPATIBLE|INSTALL_FAILED_VERSION_DOWNGRADE|signatures do not match') {
        Write-Host "Incompatible installed APK; uninstalling com.secreto.space then reinstalling"
        & $adb -s $Serial uninstall com.secreto.space 2>$null | Out-Null
        $installOutput = (& $adb -s $Serial install -d -g $apkSource 2>&1) -join "`n"
    }
    if ($LASTEXITCODE -ne 0) {
        Write-Host $installOutput
        throw "APK install failed (adb exit $LASTEXITCODE)"
    }
} else {
    Write-Host $installOutput
}

& $adb -s $Serial shell appops set com.secreto.space SYSTEM_ALERT_WINDOW allow | Out-Null
& $adb -s $Serial shell cmd deviceidle whitelist +com.secreto.space | Out-Null

Write-Host "=== 5. Deploy daemon and module payload (root) ==="
# The signer check above needs the payload APK on the device before install.
& $adb -s $Serial push $apkSource /data/local/tmp/secreto-module.apk | Out-Null

& $adb -s $Serial push "$root\module-src\bin\secretod" /data/local/tmp/secretod-new | Out-Null
& $adb -s $Serial push "$root\module-src\module.prop" /data/local/tmp/secreto-module.prop | Out-Null
& $adb -s $Serial push "$root\module-src\module.yaml" /data/local/tmp/secreto-module.yaml | Out-Null
& $adb -s $Serial push "$root\module-src\sepolicy.rule" /data/local/tmp/secreto-sepolicy.rule | Out-Null
& $adb -s $Serial push "$root\module-src\customize.sh" /data/local/tmp/secreto-customize.sh | Out-Null
& $adb -s $Serial push "$root\THIRD_PARTY_NOTICES.md" /data/local/tmp/secreto-notices.md | Out-Null
& $adb -s $Serial push "$root\module-src\service.sh" /data/local/tmp/secreto-service.sh | Out-Null
& $adb -s $Serial push "$root\module-src\uninstall.sh" /data/local/tmp/secreto-uninstall.sh | Out-Null
& $adb -s $Serial push "$root\module-src\powercfg.json" /data/local/tmp/secreto-powercfg.json | Out-Null
& $adb -s $Serial push "$root\module-src\webroot\app.js" /data/local/tmp/secreto-webroot-app.js | Out-Null
& $adb -s $Serial push "$root\module-src\webroot\index.html" /data/local/tmp/secreto-webroot-index.html | Out-Null
& $adb -s $Serial push "$root\module-src\webroot\style.css" /data/local/tmp/secreto-webroot-style.css | Out-Null
& $adb -s $Serial push "$root\module-src\webroot\tokens.css" /data/local/tmp/secreto-webroot-tokens.css | Out-Null
& $adb -s $Serial push "$root\module-src\webroot\onboarding.html" /data/local/tmp/secreto-webroot-onboarding.html | Out-Null

$deviceScript = @'
#!/system/bin/sh
MODDIR=/data/adb/modules/secreto_space
DAEMON=$MODDIR/bin/secretod

# Stop watchdog so it cannot restart the daemon mid-replace.
for p in $(ps -A -o PID,ARGS | grep "secreto_space/service.sh" | grep -v grep | awk '{print $1}'); do
    kill -9 "$p" 2>/dev/null
done
sleep 1

for p in $(pidof secretod); do kill -9 "$p" 2>/dev/null; done
sleep 1

mkdir -p "$MODDIR/bin"
cp /data/local/tmp/secretod-new "$DAEMON"
chmod 755 "$DAEMON"

# The module no longer ships a system/ payload. Remove the one left by 0.1.3 so
# the next boot does not rebuild a /system mount that uninstall could dangle.
if [ -d "$MODDIR/system" ]; then
    rm -rf "$MODDIR/system"
    echo "removed legacy system/ payload (effective after reboot)"
fi

# Keep the module metadata, scripts and payload in step with the repo. The
# watchdog was stopped above, so replacing service.sh is safe.
cp -f /data/local/tmp/secreto-module.prop "$MODDIR/module.prop"
cp -f /data/local/tmp/secreto-module.yaml "$MODDIR/module.yaml"
cp -f /data/local/tmp/secreto-sepolicy.rule "$MODDIR/sepolicy.rule"
cp -f /data/local/tmp/secreto-customize.sh "$MODDIR/customize.sh"
cp -f /data/local/tmp/secreto-notices.md "$MODDIR/THIRD_PARTY_NOTICES.md"
cp -f /data/local/tmp/secreto-service.sh "$MODDIR/service.sh"
cp -f /data/local/tmp/secreto-uninstall.sh "$MODDIR/uninstall.sh"
cp -f /data/local/tmp/secreto-powercfg.json "$MODDIR/powercfg.json"
chmod 644 "$MODDIR/module.prop" "$MODDIR/module.yaml" "$MODDIR/sepolicy.rule" "$MODDIR/powercfg.json" "$MODDIR/THIRD_PARTY_NOTICES.md"
chmod 755 "$MODDIR/service.sh" "$MODDIR/uninstall.sh" "$MODDIR/customize.sh"
echo "installed: $(ls -l $DAEMON)"

# Keep the module WebUI and APK payload in step with the repo. KernelSU serves
# webroot straight from the module directory and customize.sh installs the APK
# from the module root, so a daemon-only deploy leaves users on an old UI.
mkdir -p "$MODDIR/webroot"
rm -f "$MODDIR/webroot"/*.js "$MODDIR/webroot"/*.html "$MODDIR/webroot"/*.css
cp -f /data/local/tmp/secreto-webroot-app.js "$MODDIR/webroot/app.js"
cp -f /data/local/tmp/secreto-webroot-index.html "$MODDIR/webroot/index.html"
cp -f /data/local/tmp/secreto-webroot-style.css "$MODDIR/webroot/style.css"
cp -f /data/local/tmp/secreto-webroot-tokens.css "$MODDIR/webroot/tokens.css"
cp -f /data/local/tmp/secreto-webroot-onboarding.html "$MODDIR/webroot/onboarding.html"
cp -f /data/local/tmp/secreto-module.apk "$MODDIR/SecretoSpace.apk"
chmod 644 "$MODDIR/webroot/app.js" "$MODDIR/webroot/index.html" "$MODDIR/webroot/style.css" "$MODDIR/webroot/tokens.css" "$MODDIR/webroot/onboarding.html" "$MODDIR/SecretoSpace.apk"
rm -f /data/local/tmp/secreto-module.prop /data/local/tmp/secreto-module.yaml /data/local/tmp/secreto-sepolicy.rule /data/local/tmp/secreto-customize.sh /data/local/tmp/secreto-notices.md /data/local/tmp/secreto-service.sh /data/local/tmp/secreto-uninstall.sh /data/local/tmp/secreto-powercfg.json
rm -f /data/local/tmp/secreto-webroot-app.js /data/local/tmp/secreto-webroot-index.html /data/local/tmp/secreto-webroot-style.css /data/local/tmp/secreto-webroot-tokens.css /data/local/tmp/secreto-webroot-onboarding.html /data/local/tmp/secreto-module.apk
echo "webroot: $(sha256sum $MODDIR/webroot/app.js | cut -d' ' -f1)"
echo "module: $(grep '^version=' $MODDIR/module.prop)"

rm -f /data/local/tmp/secreto.sock
"$DAEMON" >/data/local/tmp/secretod.log 2>&1 &
sleep 2

busybox sh "$MODDIR/service.sh" >/dev/null 2>&1 &
sleep 1

echo "daemon: $(pidof secretod)"
# Align with customize.sh: the package owns the overlay and doze exemption
# even when this deployment skipped the full ZIP flash.
appops set com.secreto.space SYSTEM_ALERT_WINDOW allow >/dev/null 2>&1 || true
cmd deviceidle whitelist +com.secreto.space >/dev/null 2>&1 || true
printf "list_games" | nc -U /data/local/tmp/secreto.sock
echo
'@

$tmp = Join-Path $env:TEMP "fb-deploy-device.sh"
Set-Content -Path $tmp -Value ($deviceScript -replace "`r`n", "`n") -NoNewline -Encoding ascii
& $adb -s $Serial push $tmp /data/local/tmp/fb-deploy-device.sh | Out-Null
& $adb -s $Serial shell su -c "sh /data/local/tmp/fb-deploy-device.sh"

Write-Host "=== 6. Relaunch app ==="
& $adb -s $Serial shell am force-stop com.secreto.space
& $adb -s $Serial shell monkey -p com.secreto.space 1 | Select-Object -Last 1

Write-Host ""
Write-Host "Done. Daemon and APK are up to date on $Serial"
