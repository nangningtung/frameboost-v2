# test-webui.ps1 — WebUI AZenith restyle checks for v0.1.13
# Run: powershell -ExecutionPolicy Bypass -File test-webui.ps1   (exit 0 = all pass)
$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$wr = Join-Path $root "module-src\webroot"
$fail = 0

function Check([string]$name, [bool]$ok) {
    if ($ok) { Write-Host "PASS: $name" } else { Write-Host "FAIL: $name"; $script:fail++ }
}

$html = [System.IO.File]::ReadAllText((Join-Path $wr "index.html"))
$css = [System.IO.File]::ReadAllText((Join-Path $wr "style.css"))

# 1. cache-bust bumped to v0.1.13
Check "index.html style.css cache-bust v0.1.13" ($html -match 'style\.css\?v=0\.1\.13')
Check "index.html app.js cache-bust v0.1.13" ($html -match 'app\.js\?v=0\.1\.13')

# 2. author identity + version
Check "index.html shows nangningtung (About)" ($html -match 'nangningtung')
Check "index.html About/daemon shows 0.1.13" ($html -match '0\.1\.13')
Check "daemon meta card updated" ($html -match 'secretod v0\.1\.13')

# 3. new AZenith tokens present
foreach ($tok in @('--surface-lowest', '--surface-low:', '--surface:', '--surface-high', '--surface-variant', '--accent-container:', '--accent-container-strong', '--secondary-container', '--shadow-card', '--crit-soft')) {
    Check "style.css token $tok" ($css.Contains($tok))
}

# 4. old tokens kept (Games rules must not break)
foreach ($tok in @('--bg-base', '--bg-surface:', '--accent:', '--line:', '--radius-xl', '--ease-spring')) {
    Check "style.css keeps old token $tok" ($css.Contains($tok))
}

# 5. scoped grouped cards for non-Games tabs
Check "scoped .panel rule for #tab-session" ($css -match '(?s)#tab-session\s+\.panel')
Check "scoped .panel rule for #tab-policy" ($css -match '(?s)#tab-policy\s+\.panel')
Check "scoped .panel rule for #tab-system" ($css -match '(?s)#tab-system\s+\.panel')

# 6. nav pill restyle
Check "hud-nav floating pill (backdrop blur)" ($css -match '(?s)\.hud-nav[^}]*backdrop-filter')
Check "nav-tab pressable scale" ($css -match '(?s)\.nav-tab:active[^}]*scale')
Check "nav indicator uses accent-container" ($css -match '(?s)\.nav-indicator[^}]*--accent-container' -or $css -match '(?s)--accent-container[^}]*\.nav-indicator')

# 7. segmented tonal + glass badges
Check "preset-segment-btn active tonal" ($css -match '(?s)\.preset-segment-btn\.active[^}]*--accent-container-strong' -or $css -match '(?s)--accent-container-strong[^}]*preset-segment-btn')
Check "badge glass (backdrop blur)" ($css -match '(?s)\.badge[^}]*backdrop-filter')

# 8. motion
Check "tab panel transition" ($css -match '(?s)\.tab-panel[^}]*transition')
Check "prefers-reduced-motion respected" ($css -match 'prefers-reduced-motion')

# 9. Games selectors preserved in HTML
foreach ($sel in @('tab-games', 'games-list-view', 'games-container', 'games-carousel-view', 'carousel-stage', 'carousel-dots', 'carousel-hero', 'detail-game-name', 'detail-scale')) {
    Check "Games selector preserved: $sel" ($html.Contains($sel))
}

# 10. JS syntax
$node = "node"
& $node --check (Join-Path $wr "app.js") 2>&1 | Out-Null
Check "app.js passes node --check" ($LASTEXITCODE -eq 0)

# 11. no BOM in webroot files
foreach ($f in @("index.html", "style.css", "app.js")) {
    $b = [System.IO.File]::ReadAllBytes((Join-Path $wr $f))
    Check "$f has no UTF-8 BOM" (-not ($b.Length -ge 3 -and $b[0] -eq 0xEF -and $b[1] -eq 0xBB -and $b[2] -eq 0xBF))
}

if ($fail -gt 0) { Write-Host "RESULT: FAIL ($fail checks failed)"; exit 1 }
Write-Host "RESULT: PASS (all checks)"
exit 0
