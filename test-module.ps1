# test-module.ps1 — module hardening checks for v0.1.13 (game space focus)
# Run: powershell -ExecutionPolicy Bypass -File test-module.ps1   (exit 0 = all pass)
$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$fail = 0

function Check([string]$name, [bool]$ok) {
    if ($ok) { Write-Host "PASS: $name" } else { Write-Host "FAIL: $name"; $script:fail++ }
}

# 1. module.prop values
$propBytes = [System.IO.File]::ReadAllBytes((Join-Path $root "module-src\module.prop"))
Check "module.prop has no UTF-8 BOM" (-not ($propBytes.Length -ge 3 -and $propBytes[0] -eq 0xEF -and $propBytes[1] -eq 0xBB -and $propBytes[2] -eq 0xBF))
$prop = @{}
foreach ($line in Get-Content (Join-Path $root "module-src\module.prop")) {
    if ($line -match '^\s*([^=]+)=(.*)$') { $prop[$Matches[1].Trim()] = $Matches[2].Trim() }
}
Check "module.prop version is v0.1.13" ($prop["version"] -eq "v0.1.13")
Check "module.prop versionCode is 1013" ($prop["versionCode"] -eq "1013")
Check "module.prop author is nangningtung" ($prop["author"] -eq "nangningtung")
Check "module.prop description mentions game space" ($prop["description"] -match '(?i)game space')

# 2-4. all module shell scripts: no BOM, LF endings, valid syntax
$bash = "C:\Program Files\Git\bin\bash.exe"
if (-not (Test-Path $bash)) { $bash = "bash" }
foreach ($sh in @("customize.sh", "service.sh", "uninstall.sh")) {
    $p = Join-Path $root "module-src\$sh"
    $b = [System.IO.File]::ReadAllBytes($p)
    Check "$sh has no UTF-8 BOM" (-not ($b.Length -ge 3 -and $b[0] -eq 0xEF -and $b[1] -eq 0xBB -and $b[2] -eq 0xBF))
    $t = [System.IO.File]::ReadAllText($p)
    Check "$sh uses LF line endings" (-not $t.Contains("`r`n"))
    & $bash -n $p 2>&1 | Out-Null
    Check "$sh passes bash -n syntax check" ($LASTEXITCODE -eq 0)
}

# 5-6. customize.sh: root manager detection + author identity
$cs = [System.IO.File]::ReadAllText((Join-Path $root "module-src\customize.sh"))
Check "customize.sh detects root manager (ROOTER)" ($cs -match 'ROOTER')
Check "customize.sh covers KernelSU/Magisk/APatch" (($cs -match 'KernelSU') -and ($cs -match 'Magisk') -and ($cs -match 'APatch'))
Check "customize.sh shows nangningtung author" ($cs -match 'nangningtung')

if ($fail -gt 0) { Write-Host "RESULT: FAIL ($fail checks failed)"; exit 1 }
Write-Host "RESULT: PASS (all checks)"
exit 0
