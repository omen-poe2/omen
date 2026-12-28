<#
.SYNOPSIS
  ~60-Second Local Ed25519-Signed Fast Release Publisher for Omen (omen-poe2/omen)
.DESCRIPTION
  Builds the Windows x64 NSIS installer locally with Tauri v2 + your local Ed25519 signing key,
  deploys the portable binary locally (3-way SHA-256 verified), builds the Portable ZIP, generates
  latest.json + SHA256SUMS.txt, updates docs/index.html + docs/app.js + README.md with the exact
  new SHA-256, pushes main + tag v<ver>, and publishes straight to GitHub Releases via gh CLI
  without waiting 10 minutes on GitHub Actions!
#>
param(
  [string]$Notes = "",
  [switch]$SkipPortableZip,
  [switch]$NoPublish
)

$ErrorActionPreference = 'Stop'
$sw = [System.Diagnostics.Stopwatch]::StartNew()

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$tauriDir = Join-Path $repoRoot 'src-tauri'
$confPath = Join-Path $tauriDir 'tauri.conf.json'
$cargoPath = Join-Path $tauriDir 'Cargo.toml'
$keyPath = Join-Path $env:USERPROFILE '.tauri\omen_poe2_updater.key'
$ghExe = 'C:\Program Files\GitHub CLI\gh.exe'
$ghRepo = 'omen-poe2/omen'

if (-not (Test-Path -LiteralPath $keyPath)) {
  throw "Signing private key not found at $keyPath"
}
if (-not (Test-Path -LiteralPath $ghExe)) {
  throw "GitHub CLI (gh.exe) not found at $ghExe"
}

$conf = Get-Content -LiteralPath $confPath -Raw | ConvertFrom-Json
$ver = [string]$conf.version
$tag = "v$ver"
$cargoRaw = Get-Content -LiteralPath $cargoPath -Raw
if ($cargoRaw -notmatch "(?m)^version\s*=\s*`"$([regex]::Escape($ver))`"") {
  throw "Version mismatch between tauri.conf.json ($ver) and Cargo.toml!"
}

Write-Host "=== Omen Fast-Ship $tag (local signed NSIS) ===" -ForegroundColor Cyan

# Stop running local Omen so portable copies aren't file-locked
Get-Process -Name 'Omen_PoE2','omen-poe2' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

# Load signing key strictly in process env (never logged, never committed)
$env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content -LiteralPath $keyPath -Raw).Trim()
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""

Push-Location $repoRoot
try {
  Write-Host "[1/5] Building signed Windows NSIS installer locally..."
  & cmd /c "npx --yes @tauri-apps/cli@2 build --bundles nsis"
  if ($LASTEXITCODE -ne 0) { throw "tauri build --bundles nsis failed (exit $LASTEXITCODE)" }
} finally {
  Pop-Location
  Remove-Item Env:\TAURI_SIGNING_PRIVATE_KEY -ErrorAction SilentlyContinue
  Remove-Item Env:\TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue
}

$exePath = Join-Path $tauriDir 'target\release\omen-poe2.exe'
$nsisDir = Join-Path $tauriDir 'target\release\bundle\nsis'
$setupExe = Get-ChildItem -LiteralPath $nsisDir -Filter "Omen_${ver}_x64-setup.exe" -File | Select-Object -First 1
if (-not $setupExe) {
  $setupExe = Get-ChildItem -LiteralPath $nsisDir -Filter "*-setup.exe" -File | Sort-Object LastWriteTime -Descending | Select-Object -First 1
}
if (-not $setupExe) { throw "NSIS setup.exe not found in $nsisDir" }
$sigFile = "$($setupExe.FullName).sig"
if (-not (Test-Path -LiteralPath $sigFile)) { throw "Ed25519 signature file missing: $sigFile" }

# 2. Deploy locally with 3-way SHA-256 verification (+ sync updated pob2-runtime bundle into portable dirs!)
Write-Host "[2/5] Deploying local portable Omen_PoE2.exe & pob2-runtime (3-way SHA-256 check)..."
$d1 = Join-Path $repoRoot 'dist\Omen_v7.0_Portable\Omen_PoE2.exe'
$d2 = 'C:\Users\KyleD\OneDrive\Desktop\ARC_Overdrive_PoE2_1.0_Pack\Omen_v7.0_Portable\Omen_PoE2.exe'
$srcManifest = Join-Path $repoRoot 'pob2-runtime\bundle\manifest.json'
$srcManifestHash = if (Test-Path -LiteralPath $srcManifest) { (Get-FileHash -LiteralPath $srcManifest -Algorithm SHA256).Hash } else { '' }
foreach ($dst in @($d1, $d2)) {
  $parent = Split-Path -Parent $dst
  if (Test-Path -LiteralPath $parent) {
    Copy-Item -LiteralPath $exePath -Destination $dst -Force
    $dstRuntime = Join-Path $parent 'pob2-runtime'
    $dstBundle = Join-Path $dstRuntime 'bundle'
    $dstManifest = Join-Path $dstBundle 'manifest.json'
    $dstManifestHash = if (Test-Path -LiteralPath $dstManifest) { (Get-FileHash -LiteralPath $dstManifest -Algorithm SHA256).Hash } else { '' }
    if ($srcManifestHash -and ($dstManifestHash -ne $srcManifestHash)) {
      Write-Host "  Syncing updated pob2-runtime/bundle -> $dstRuntime"
      New-Item -ItemType Directory -Path $dstRuntime -Force | Out-Null
      if (Test-Path -LiteralPath $dstBundle) { Remove-Item -LiteralPath $dstBundle -Recurse -Force }
      Copy-Item -LiteralPath (Join-Path $repoRoot 'pob2-runtime\bundle') -Destination $dstBundle -Recurse
      foreach ($tf in (Get-ChildItem -Path (Join-Path $repoRoot 'pob2-runtime') -Filter 'trade2_*.json' -File)) {
        Copy-Item -LiteralPath $tf.FullName -Destination (Join-Path $dstRuntime $tf.Name) -Force
      }
    }
    $srcWeights = Join-Path $repoRoot 'pob2-runtime\craft_weights.json'
    if (Test-Path -LiteralPath $srcWeights) {
      New-Item -ItemType Directory -Path $dstRuntime -Force | Out-Null
      Copy-Item -LiteralPath $srcWeights -Destination (Join-Path $dstRuntime 'craft_weights.json') -Force
    }
  }
}
$h0 = (Get-FileHash -LiteralPath $exePath -Algorithm SHA256).Hash
if ((Test-Path $d1) -and ((Get-FileHash -LiteralPath $d1 -Algorithm SHA256).Hash -ne $h0)) { throw "SHA-256 mismatch on dist portable!" }
if ((Test-Path $d2) -and ((Get-FileHash -LiteralPath $d2 -Algorithm SHA256).Hash -ne $h0)) { throw "SHA-256 mismatch on Desktop portable!" }

# 3. Package Portable ZIP + latest.json + SHA256SUMS.txt
Write-Host "[3/5] Generating latest.json, Portable ZIP & SHA256SUMS.txt..."
$outDir = Join-Path $repoRoot 'release-artifacts'
if (Test-Path -LiteralPath $outDir) { Remove-Item -LiteralPath $outDir -Recurse -Force }
New-Item -ItemType Directory -Path $outDir -Force | Out-Null

$setupName = $setupExe.Name
$setupSha = (Get-FileHash -LiteralPath $setupExe.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
$setupMB = [math]::Round(($setupExe.Length / 1MB), 1).ToString('0.0', [System.Globalization.CultureInfo]::InvariantCulture)
$sigText = (Get-Content -LiteralPath $sigFile -Raw).Trim()
$setupUrl = "https://github.com/$ghRepo/releases/download/$tag/$setupName"
$relNotes = if ([string]::IsNullOrWhiteSpace($Notes)) { "Omen $tag — Path of Exile 2 Companion & Overlay" } else { $Notes }

$latestObj = [ordered]@{
  version   = $ver
  notes     = $relNotes
  pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
  platforms = [ordered]@{
    'windows-x86_64'      = [ordered]@{ signature = $sigText; url = $setupUrl }
    'windows-x86_64-nsis' = [ordered]@{ signature = $sigText; url = $setupUrl }
  }
}
$latestPath = Join-Path $outDir 'latest.json'
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText($latestPath, ($latestObj | ConvertTo-Json -Depth 6), $utf8NoBom)

$uploadAssets = New-Object System.Collections.Generic.List[string]
$uploadAssets.Add($setupExe.FullName)
$uploadAssets.Add($sigFile)
$uploadAssets.Add($latestPath)

$sumLines = New-Object System.Collections.Generic.List[string]
$sumLines.Add("$setupSha  $setupName")

if (-not $SkipPortableZip) {
  $stageDir = Join-Path $outDir 'portable-stage'
  New-Item -ItemType Directory -Path (Join-Path $stageDir 'pob2-runtime') -Force | Out-Null
  Copy-Item -LiteralPath $exePath -Destination (Join-Path $stageDir 'Omen_PoE2.exe')
  Copy-Item -LiteralPath (Join-Path $repoRoot 'pob2-runtime\bundle') -Destination (Join-Path $stageDir 'pob2-runtime\bundle') -Recurse
  Copy-Item -LiteralPath (Join-Path $repoRoot 'pob2-runtime\craft_weights.json') -Destination (Join-Path $stageDir 'pob2-runtime\craft_weights.json')
  foreach ($tf in (Get-ChildItem -Path (Join-Path $repoRoot 'pob2-runtime') -Filter 'trade2_*.json' -File)) {
    Copy-Item -LiteralPath $tf.FullName -Destination (Join-Path $stageDir "pob2-runtime\$($tf.Name)")
  }
  Copy-Item -LiteralPath (Join-Path $repoRoot 'README.md') -Destination (Join-Path $stageDir 'README.md')
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  $zipName = "Omen_PoE2_v${ver}_Portable_Windows_x64.zip"
  $zipPath = Join-Path $outDir $zipName
  [System.IO.Compression.ZipFile]::CreateFromDirectory($stageDir, $zipPath, [System.IO.Compression.CompressionLevel]::Fastest, $false)
  $zipSha = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
  $sumLines.Add("$zipSha  $zipName")
  $uploadAssets.Add($zipPath)
}

$sumsPath = Join-Path $outDir 'SHA256SUMS.txt'
[System.IO.File]::WriteAllText($sumsPath, (($sumLines -join "`n") + "`n"), $utf8NoBom)
$uploadAssets.Add($sumsPath)

# 4. Sync docs/index.html, docs/app.js & README.md with exact version, MB size & SHA-256
Write-Host "[4/5] Updating landing site & README with $tag ($setupMB MB, SHA $($setupSha.Substring(0,8))...$($setupSha.Substring($setupSha.Length-8)))..."
$shortSha = "$($setupSha.Substring(0,8))...$($setupSha.Substring($setupSha.Length-8))"

$idxPath = Join-Path $repoRoot 'docs\index.html'
$idxTxt = [System.IO.File]::ReadAllText($idxPath)
$idxTxt = [regex]::Replace($idxTxt, 'brand-version">v[\d.]+<', "brand-version`">$tag<")
$idxTxt = [regex]::Replace($idxTxt, 'btn-sub">v[\d.]+ &middot; x64<', "btn-sub`">$tag &middot; x64<")
$idxTxt = [regex]::Replace($idxTxt, 'Omen_[\d.]+_x64-setup\.exe', $setupName)
$idxTxt = [regex]::Replace($idxTxt, 'btn-sub">[\d.]+ MB &middot; x64<', "btn-sub`">$setupMB MB &middot; x64<")
$idxTxt = [regex]::Replace($idxTxt, '<dd>[\d.]+ \(Rust \+ Tauri v2\)</dd>', "<dd>$ver (Rust + Tauri v2)</dd>")
$idxTxt = [regex]::Replace($idxTxt, 'id="copy-sha-btn"[^>]*>[^<]+<', "id=`"copy-sha-btn`" title=`"Copy full SHA-256 checksum`">$shortSha<")
[System.IO.File]::WriteAllText($idxPath, $idxTxt, $utf8NoBom)

$docJsPath = Join-Path $repoRoot 'docs\app.js'
$docJsTxt = [System.IO.File]::ReadAllText($docJsPath)
$docJsTxt = [regex]::Replace($docJsTxt, "const FULL_SHA = '[0-9a-fA-F]{64}';", "const FULL_SHA = '$setupSha';")
$docJsTxt = [regex]::Replace($docJsTxt, "const RELEASE_EXE_URL = '[^']+';", "const RELEASE_EXE_URL = '$setupUrl';")
$docJsTxt = [regex]::Replace($docJsTxt, "Starting v[\d.]+ download\.\.\.", "Starting $tag download...")
$docJsTxt = [regex]::Replace($docJsTxt, "Omen_[\d.]+_x64-setup\.exe", $setupName)
$docJsTxt = [regex]::Replace($docJsTxt, "&middot; [\d.]+ MB\)\.", "&middot; $setupMB MB).")
$docJsTxt = [regex]::Replace($docJsTxt, "Download v[\d.]+ &#8599;", "Download $tag &#8599;")
[System.IO.File]::WriteAllText($docJsPath, $docJsTxt, $utf8NoBom)

$readmePath = Join-Path $repoRoot 'README.md'
$readmeTxt = [System.IO.File]::ReadAllText($readmePath)
$readmeTxt = [regex]::Replace($readmeTxt, 'Download Latest Release \(v[\d.]+\)', "Download Latest Release ($tag)")
$readmeTxt = [regex]::Replace($readmeTxt, 'badge/Version-v[\d.]+-', "badge/Version-$tag-")
$readmeTxt = [regex]::Replace($readmeTxt, 'Omen_[\d.]+_x64-setup\.exe', $setupName)
$readmeTxt = [regex]::Replace($readmeTxt, 'Omen_[\d.]+_x64_en-US\.msi', "Omen_${ver}_x64_en-US.msi")
$readmeTxt = [regex]::Replace($readmeTxt, 'Omen_PoE2_v[\d.]+_Portable_Windows_x64\.zip', "Omen_PoE2_v${ver}_Portable_Windows_x64.zip")
[System.IO.File]::WriteAllText($readmePath, $readmeTxt, $utf8NoBom)

if ($NoPublish) {
  Write-Host "NoPublish set — built locally in $([math]::Round($sw.Elapsed.TotalSeconds, 1))s!" -ForegroundColor Green
  exit 0
}

# 5. Commit, push main + tag, and publish directly to GitHub Releases!
Write-Host "[5/5] Publishing $tag directly to GitHub Releases ($ghRepo)..."
Push-Location $repoRoot
try {
  git add -A
  $dirty = git status --porcelain
  if ($dirty) {
    git commit -m "release($tag): $relNotes"
    if ($LASTEXITCODE -ne 0) { throw "git commit failed" }
  }
  git push origin main
  if ($LASTEXITCODE -ne 0) { throw "git push main failed" }
  git tag -f $tag
  git push -f origin $tag
  if ($LASTEXITCODE -ne 0) { throw "git push tag $tag failed" }

  # Create or update GitHub Release cleanly (suppress PS5.1 NativeCommandError on probe)
  $prevEap = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  $null = & $ghExe release view $tag --repo $ghRepo 2>&1
  $exists = ($LASTEXITCODE -eq 0)
  $ErrorActionPreference = $prevEap

  if ($exists) {
    & $ghExe release upload $tag @uploadAssets --repo $ghRepo --clobber
    if ($LASTEXITCODE -ne 0) { throw "gh release upload failed" }
  } else {
    & $ghExe release create $tag @uploadAssets --repo $ghRepo --title "Omen — Path of Exile 2 Companion $tag" --notes $relNotes
    if ($LASTEXITCODE -ne 0) { throw "gh release create failed" }
  }
} finally {
  Pop-Location
}

Write-Host "DONE! $tag live & signed in $([math]::Round($sw.Elapsed.TotalSeconds, 1))s!" -ForegroundColor Green
Write-Host "Release: https://github.com/$ghRepo/releases/tag/$tag"
Write-Host "SHA-256 ($setupName): $setupSha"
