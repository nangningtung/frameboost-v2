$ErrorActionPreference = "Stop"

$root = $PSScriptRoot
$appDir = Join-Path $root "hud-app"
$moduleDir = Join-Path $root "module-src"
$buildDir = Join-Path $appDir "build"
$manifest = Join-Path $appDir "AndroidManifest.xml"

# module.prop is the single source of truth for the release version.
$prop = @{}
foreach ($line in Get-Content (Join-Path $moduleDir "module.prop")) {
    if ($line -match '^\s*([^=]+)=(.*)$') { $prop[$Matches[1].Trim()] = $Matches[2].Trim() }
}
$versionName = $prop["version"] -replace '^v', ''
$versionCode = $prop["versionCode"]
if (-not $versionName -or -not $versionCode) { throw "module.prop is missing version/versionCode" }

# Android SDK: environment first, then the default install location.
$sdk = $env:ANDROID_HOME
if (-not $sdk) { $sdk = $env:ANDROID_SDK_ROOT }
if (-not $sdk) { $sdk = Join-Path $env:LOCALAPPDATA "Android\Sdk" }
if (-not (Test-Path $sdk)) { throw "Android SDK not found; set ANDROID_HOME" }

function Get-VersionKey([string]$name) {
    try { return [version](($name -replace '[^0-9.]', '').TrimEnd('.')) } catch { return [version]"0.0" }
}

# Newest installed build-tools that actually ships aapt2.
$bt = Get-ChildItem (Join-Path $sdk "build-tools") -Directory -ErrorAction SilentlyContinue |
    Where-Object { Test-Path (Join-Path $_.FullName "aapt2.exe") } |
    Sort-Object { Get-VersionKey $_.Name } -Descending |
    Select-Object -First 1
if (-not $bt) { throw "No build-tools with aapt2 found under $sdk" }

# SDK levels come from the manifest so they cannot drift from the app.
$manifestText = Get-Content $manifest -Raw
$minSdk = if ($manifestText -match 'minSdkVersion="(\d+)"') { $Matches[1] } else { "26" }
$targetSdk = if ($manifestText -match 'targetSdkVersion="(\d+)"') { $Matches[1] } else { "36" }

# Prefer the platform matching targetSdk; otherwise the newest one installed.
$plat = Join-Path $sdk "platforms\android-$targetSdk\android.jar"
if (-not (Test-Path $plat)) {
    $platDir = Get-ChildItem (Join-Path $sdk "platforms") -Directory -ErrorAction SilentlyContinue |
        Where-Object { Test-Path (Join-Path $_.FullName "android.jar") } |
        Sort-Object { Get-VersionKey ($_.Name -replace '^android-', '') } -Descending |
        Select-Object -First 1
    if (-not $platDir) { throw "No Android platform found under $sdk" }
    $plat = Join-Path $platDir.FullName "android.jar"
}

# JDK: JAVA_HOME, then the project-local jdk17, then Adoptium/Java installs, then Android Studio's bundled JBR.
$jdkHome = $null
if ($env:JAVA_HOME -and (Test-Path (Join-Path $env:JAVA_HOME "bin\javac.exe"))) { $jdkHome = $env:JAVA_HOME }
if (-not $jdkHome -and (Test-Path (Join-Path $env:LOCALAPPDATA "Android\jdk17\bin\javac.exe"))) { $jdkHome = Join-Path $env:LOCALAPPDATA "Android\jdk17" }
if (-not $jdkHome) {
    $jdkRoot = Get-ChildItem "C:\Program Files\Eclipse Adoptium", "C:\Program Files\Java" -Directory -Filter "jdk-*" -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if ($jdkRoot) { $jdkHome = $jdkRoot.FullName }
}
if (-not $jdkHome) {
    foreach ($candidate in @("$env:LOCALAPPDATA\Programs\Android Studio\jbr", "C:\Program Files\Android\Android Studio\jbr")) {
        if (Test-Path (Join-Path $candidate "bin\javac.exe")) { $jdkHome = $candidate; break }
    }
}
if (-not $jdkHome) { throw "JDK not found; set JAVA_HOME" }
$jdk = Join-Path $jdkHome "bin"
$env:JAVA_HOME = $jdkHome
$env:Path = "$jdk;$env:Path"

$aapt2 = Join-Path $bt.FullName "aapt2.exe"
$d8 = Join-Path $bt.FullName "d8.bat"
$zipalign = Join-Path $bt.FullName "zipalign.exe"
$apksigner = Join-Path $bt.FullName "apksigner.bat"

# Native tools (javac, d8, apksigner, jar) routinely write notes and warnings to
# stderr. Under $ErrorActionPreference = "Stop", PowerShell 5.1 turns any stderr
# line from a native command into a terminating NativeCommandError, which aborts
# the build even though the tool succeeded. Run them with Stop temporarily off
# and decide success from the exit code instead.
function Invoke-Tool {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [string[]]$Arguments = @()
    )
    $prev = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try {
        $out = & $FilePath @Arguments 2>&1
    } finally {
        $ErrorActionPreference = $prev
    }
    $code = $LASTEXITCODE
    if ($out) {
        $out | ForEach-Object { Write-Host $_.ToString() }
    }
    if ($code -ne 0) {
        throw "$([System.IO.Path]::GetFileName($FilePath)) failed (exit $code)"
    }
}

Write-Host "=== 1. Sync assets (webroot) ==="
New-Item -ItemType Directory -Path "$appDir\assets\webroot" -Force | Out-Null
Copy-Item (Join-Path $moduleDir "webroot\*") "$appDir\assets\webroot\" -Force

Write-Host "=== 2. Clean & prepare build dirs ==="
Remove-Item -Path $buildDir -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path "$buildDir\gen", "$buildDir\obj" -Force | Out-Null

Write-Host "=== 3. Compile Android resources (aapt2 compile) ==="
Invoke-Tool $aapt2 @(
    "compile", "--dir", "$appDir\res", "-o", "$buildDir\resources.zip"
)

Write-Host "=== 4. Link resources & generate R.java (aapt2 link) ==="
Invoke-Tool $aapt2 @(
    "link", "-I", $plat,
    "$buildDir\resources.zip",
    "--manifest", $manifest,
    "--min-sdk-version", $minSdk,
    "--target-sdk-version", $targetSdk,
    # aapt2 only injects the version when the manifest has none, so ask it to
    # replace the placeholder values. module.prop stays the single source.
    "--replace-version",
    "--version-code", $versionCode,
    "--version-name", $versionName,
    "--java", "$buildDir\gen",
    "-o", "$buildDir\unaligned.apk"
)

Write-Host "=== 5. Compile Java classes (javac) ==="
$javaFiles = Get-ChildItem -Path "$appDir\src\com\secreto\space\*.java", "$buildDir\gen\com\secreto\space\*.java" | Select-Object -ExpandProperty FullName
$javacArgs = @("--release", "17", "-cp", "$plat;$buildDir\gen") + $javaFiles + @("-d", "$buildDir\obj")
Invoke-Tool "$jdk\javac.exe" $javacArgs

Write-Host "=== 6. Convert bytecode to Dalvik dex (d8) ==="
$classFiles = Get-ChildItem -Path "$buildDir\obj" -Recurse -Filter "*.class" | Select-Object -ExpandProperty FullName
$d8Args = @("--lib", $plat) + $classFiles + @("--output", "$buildDir")
Invoke-Tool $d8 $d8Args

Write-Host "=== 7. Add classes.dex and assets to APK ==="
Push-Location $buildDir
try {
    Invoke-Tool "$jdk\jar.exe" @("-uf", "$buildDir\unaligned.apk", "classes.dex")
} finally {
    Pop-Location
}
Push-Location $appDir
try {
    Invoke-Tool "$jdk\jar.exe" @("-uf", "$buildDir\unaligned.apk", "-C", ".", "assets")
} finally {
    Pop-Location
}

Write-Host "=== 8. Zipalign APK ==="
Invoke-Tool $zipalign @(
    "-p", "-f", "4", "$buildDir\unaligned.apk", "$buildDir\SecretoSpace-aligned.apk"
)

Write-Host "=== 9. Sign APK ==="
$keystore = "$appDir\debug.keystore"
if (-not (Test-Path $keystore)) {
    Invoke-Tool "$jdk\keytool.exe" @(
        "-genkey", "-v", "-keystore", $keystore,
        "-alias", "androiddebugkey", "-storepass", "android", "-keypass", "android",
        "-keyalg", "RSA", "-keysize", "2048", "-validity", "10000",
        "-dname", "CN=Android Debug,O=Android,C=US"
    )
}

$finalApk = "$appDir\SecretoSpace.apk"
Invoke-Tool $apksigner @(
    "sign", "--ks", $keystore, "--ks-pass", "pass:android",
    "--ks-key-alias", "androiddebugkey", "--out", $finalApk,
    "$buildDir\SecretoSpace-aligned.apk"
)

Write-Host "=== 10. Sync APK into module-src (ZIP payload) ==="
$moduleApk = Join-Path $moduleDir "SecretoSpace.apk"
Copy-Item $finalApk $moduleApk -Force

Write-Host "SUCCESS: $finalApk created!"
Get-Item $finalApk, $moduleApk | Select-Object Name, Length
