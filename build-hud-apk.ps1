$ErrorActionPreference = "Stop"

$sdk = "C:\Users\Administrator\AppData\Local\Android\Sdk"
$bt = "$sdk\build-tools\36.0.0"
$plat = "$sdk\platforms\android-36\android.jar"
$appDir = "C:\Users\Administrator\Documents\code\frameboost-v2\hud-app"
$buildDir = "$appDir\build"
$jdkRoot = Get-ChildItem "C:\Program Files\Eclipse Adoptium" -Directory -Filter "jdk-*" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $jdkRoot) { throw "JDK not found in C:\Program Files\Eclipse Adoptium" }
$jdk = Join-Path $jdkRoot.FullName "bin"
$env:JAVA_HOME = $jdkRoot.FullName
$env:Path = "$jdk;$env:Path"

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
Copy-Item "C:\Users\Administrator\Documents\code\frameboost-v2\module-src\webroot\*" "$appDir\assets\webroot\" -Force

Write-Host "=== 2. Clean & prepare build dirs ==="
Remove-Item -Path $buildDir -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path "$buildDir\gen", "$buildDir\obj" -Force | Out-Null

Write-Host "=== 3. Compile Android resources (aapt2 compile) ==="
Invoke-Tool "$bt\aapt2.exe" @(
    "compile", "--dir", "$appDir\res", "-o", "$buildDir\resources.zip"
)

Write-Host "=== 4. Link resources & generate R.java (aapt2 link) ==="
Invoke-Tool "$bt\aapt2.exe" @(
    "link", "-I", $plat,
    "$buildDir\resources.zip",
    "--manifest", "$appDir\AndroidManifest.xml",
    "--min-sdk-version", "26",
    "--target-sdk-version", "36",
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
Invoke-Tool "$bt\d8.bat" $d8Args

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
Invoke-Tool "$bt\zipalign.exe" @(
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
Invoke-Tool "$bt\apksigner.bat" @(
    "sign", "--ks", $keystore, "--ks-pass", "pass:android",
    "--ks-key-alias", "androiddebugkey", "--out", $finalApk,
    "$buildDir\SecretoSpace-aligned.apk"
)

Write-Host "=== 10. Sync APK into module-src (ZIP payload) ==="
$moduleApk = Join-Path (Split-Path $appDir -Parent) "module-src\SecretoSpace.apk"
Copy-Item $finalApk $moduleApk -Force
$privAppDir = Join-Path (Split-Path $appDir -Parent) "module-src\system\priv-app\SecretoSpace"
New-Item -ItemType Directory -Path $privAppDir -Force | Out-Null
Copy-Item $finalApk "$privAppDir\SecretoSpace.apk" -Force

Write-Host "SUCCESS: $finalApk created!"
Get-Item $finalApk, $moduleApk, "$privAppDir\SecretoSpace.apk" | Select-Object Name, Length
