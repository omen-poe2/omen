<#
.SYNOPSIS
  Omen One-Command Pre-Release Safety Gate (PowerShell 5.1 Compatible)
.DESCRIPTION
  Runs all fast static, LuaJIT, PoE 2 data, frontend unit, release Cargo, and optional
  live E2E + dual-viewport visual QA checks and prints a crisp PASS/FAIL summary table.
.PARAMETER Full
  Also probes the running local Omen server (-Url), executes tools/verify_corpus.mjs
  with --include-mutating, and executes tools/qa_visual.mjs.
.PARAMETER SkipCargo
  Skips release Cargo unit tests (useful when iterating purely on frontend/docs/scripts).
.PARAMETER Url
  Base URL of a running local Omen instance used with -Full (default http://127.0.0.1:8765).
#>
param(
  [switch]$Full,
  [switch]$SkipCargo,
  [string]$Url = "http://127.0.0.1:8765"
)

$ErrorActionPreference = 'Stop'
$swTotal = [System.Diagnostics.Stopwatch]::StartNew()
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$Url = $Url.TrimEnd('/')

$results = New-Object System.Collections.Generic.List[object]

function Add-GateResult {
  param(
    [string]$Id,
    [string]$Name,
    [string]$Status,
    [string]$Detail,
    [double]$Seconds
  )
  $results.Add([pscustomobject]@{
    Id      = $Id
    Name    = $Name
    Status  = $Status
    Seconds = [math]::Round($Seconds, 2)
    Detail  = $Detail
  })
  $color = 'White'
  if ($Status -eq 'PASS') { $color = 'Green' }
  elseif ($Status -eq 'FAIL') { $color = 'Red' }
  elseif ($Status -eq 'WARN') { $color = 'Yellow' }
  elseif ($Status -eq 'SKIP') { $color = 'DarkGray' }
  Write-Host ("[{0}] {1} ({2:0.00}s) - {3}" -f $Status, $Name, $Seconds, $Detail) -ForegroundColor $color
}

function Invoke-NodeInline {
  param(
    [string]$Code,
    [string[]]$NodeArgs = @()
  )
  $tmp = [System.IO.Path]::Combine([System.IO.Path]::GetTempPath(), ("omen_verify_" + [System.Guid]::NewGuid().ToString("N") + ".cjs"))
  try {
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($tmp, $Code, $utf8NoBom)
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $output = & node $tmp @NodeArgs 2>&1
    $codeExit = $LASTEXITCODE
    $ErrorActionPreference = $prevEap
    return [pscustomobject]@{ ExitCode = $codeExit; Output = ($output -join "`n") }
  } finally {
    if (Test-Path -LiteralPath $tmp) {
      Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
    }
  }
}

Write-Host "=== Omen Pre-Release Safety Gate ===" -ForegroundColor Cyan
Write-Host ("Repo: {0}" -f $repoRoot) -ForegroundColor DarkGray

# ============================================================================
# 1. Version Sync (src-tauri/tauri.conf.json vs src-tauri/Cargo.toml)
# ============================================================================
$sw = [System.Diagnostics.Stopwatch]::StartNew()
try {
  $confPath = Join-Path $repoRoot 'src-tauri\tauri.conf.json'
  $cargoPath = Join-Path $repoRoot 'src-tauri\Cargo.toml'
  $conf = Get-Content -LiteralPath $confPath -Raw | ConvertFrom-Json
  $confVer = [string]$conf.version
  $cargoRaw = Get-Content -LiteralPath $cargoPath -Raw
  $cargoMatch = [regex]::Match($cargoRaw, '(?m)^version\s*=\s*"([^"]+)"')
  $cargoVer = if ($cargoMatch.Success) { $cargoMatch.Groups[1].Value } else { '<missing>' }
  if ([string]::IsNullOrWhiteSpace($confVer) -or $confVer -ne $cargoVer) {
    Add-GateResult '01' 'Version Sync' 'FAIL' ("tauri.conf.json={0} vs Cargo.toml={1}" -f $confVer, $cargoVer) $sw.Elapsed.TotalSeconds
  } else {
    Add-GateResult '01' 'Version Sync' 'PASS' ("v{0} synced across tauri.conf.json & Cargo.toml" -f $confVer) $sw.Elapsed.TotalSeconds
  }
} catch {
  Add-GateResult '01' 'Version Sync' 'FAIL' $_.Exception.Message $sw.Elapsed.TotalSeconds
}

# ============================================================================
# 2. JS/MJS Syntax Check (node --check)
# ============================================================================
$sw = [System.Diagnostics.Stopwatch]::StartNew()
try {
  $jsFiles = New-Object System.Collections.Generic.List[string]
  foreach ($f in (Get-ChildItem -Path (Join-Path $repoRoot 'ui\assets') -Filter '*.js' -File -ErrorAction SilentlyContinue)) {
    $jsFiles.Add($f.FullName)
  }
  foreach ($f in (Get-ChildItem -Path (Join-Path $repoRoot 'ui\assets\modules') -Filter '*.js' -File -ErrorAction SilentlyContinue)) {
    $jsFiles.Add($f.FullName)
  }
  foreach ($f in (Get-ChildItem -Path (Join-Path $repoRoot 'ui\assets\temple') -Filter '*.mjs' -File -ErrorAction SilentlyContinue)) {
    $jsFiles.Add($f.FullName)
  }
  foreach ($rel in @('docs\app.js', 'docs\galaxy-tree.js')) {
    $docPath = Join-Path $repoRoot $rel
    if (Test-Path -LiteralPath $docPath) { $jsFiles.Add($docPath) }
  }
  foreach ($f in (Get-ChildItem -Path (Join-Path $repoRoot 'tools') -Filter '*.mjs' -File -ErrorAction SilentlyContinue)) {
    $jsFiles.Add($f.FullName)
  }

  $badJs = New-Object System.Collections.Generic.List[string]
  $prevEap = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  foreach ($jf in $jsFiles) {
    $out = & node --check $jf 2>&1
    if ($LASTEXITCODE -ne 0) {
      $rel = $jf.Substring($repoRoot.Length + 1)
      $badJs.Add(("{0}: {1}" -f $rel, (($out | Select-Object -First 2) -join ' ')))
    }
  }
  $ErrorActionPreference = $prevEap

  if ($badJs.Count -gt 0) {
    Add-GateResult '02' 'JS/MJS Syntax (node --check)' 'FAIL' ($badJs -join ' | ') $sw.Elapsed.TotalSeconds
  } else {
    Add-GateResult '02' 'JS/MJS Syntax (node --check)' 'PASS' ("{0} files clean" -f $jsFiles.Count) $sw.Elapsed.TotalSeconds
  }
} catch {
  Add-GateResult '02' 'JS/MJS Syntax (node --check)' 'FAIL' ("line {0}: {1}" -f $_.InvocationInfo.ScriptLineNumber, $_.Exception.Message) $sw.Elapsed.TotalSeconds
}

# ============================================================================
# 3. Inline <script> vm.Script Syntax Check across ui/*.html
# ============================================================================
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$inlineScriptCode = @'
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const uiDir = process.argv[2];
const htmlFiles = fs.readdirSync(uiDir).filter(f => f.toLowerCase().endsWith(".html")).sort();
let checked = 0;
const errs = [];
for (const fname of htmlFiles) {
  const full = path.join(uiDir, fname);
  const html = fs.readFileSync(full, "utf8");
  const re = /<script(?![^>]*\bsrc\s*=)([^>]*)>([\s\S]*?)<\/script>/gi;
  let idx = 0;
  for (const m of html.matchAll(re)) {
    const attrs = m[1] || "";
    if (/type\s*=\s*["']application\/(?:json|ld\+json)["']/i.test(attrs)) continue;
    idx++;
    checked++;
    try {
      new vm.Script(m[2], { filename: `${fname}#script-${idx}` });
    } catch (e) {
      errs.push(`${fname}#script-${idx}: ${e.message}`);
    }
  }
}
if (errs.length) {
  console.error(errs.join(" | "));
  process.exit(1);
}
console.log(`${checked} inline script block(s) across ${htmlFiles.length} HTML file(s) clean`);
'@
$res3 = Invoke-NodeInline -Code $inlineScriptCode -NodeArgs @((Join-Path $repoRoot 'ui'))
if ($res3.ExitCode -eq 0) {
  Add-GateResult '03' 'HTML Inline Script Syntax' 'PASS' $res3.Output.Trim() $sw.Elapsed.TotalSeconds
} else {
  Add-GateResult '03' 'HTML Inline Script Syntax' 'FAIL' $res3.Output.Trim() $sw.Elapsed.TotalSeconds
}

# ============================================================================
# 4. omenCtx Live Getter/Setter Binding Audit
# ============================================================================
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$omenCtxCode = @'
const fs = require("fs");
const path = require("path");
const repoRoot = process.argv[2];
const appJs = fs.readFileSync(path.join(repoRoot, "ui", "assets", "app.js"), "utf8");
const start = appJs.indexOf("Object.defineProperties(omenCtx, {");
if (start < 0) {
  console.error("Object.defineProperties(omenCtx, { not found in ui/assets/app.js");
  process.exit(1);
}
const blockStart = appJs.indexOf("{", start);
let depth = 0, blockEnd = blockStart;
for (let i = blockStart; i < appJs.length; i++) {
  if (appJs[i] === "{") depth++;
  else if (appJs[i] === "}") { depth--; if (depth === 0) { blockEnd = i; break; } }
}
const defBlock = appJs.slice(blockStart + 1, blockEnd);

// Multi-line descriptor parser
const props = new Map();
let i = 0;
while (i < defBlock.length) {
  const slice = defBlock.slice(i);
  const wsOrCmt = slice.match(/^(?:\s+|\/\/[^\r\n]*|\/\*[\s\S]*?\*\/|,)*/);
  if (wsOrCmt && wsOrCmt[0].length > 0) { i += wsOrCmt[0].length; continue; }
  const km = defBlock.slice(i).match(/^([A-Za-z_$][\w$]*)\s*:\s*\{/);
  if (!km) { i++; continue; }
  const key = km[1];
  const open = i + km[0].length - 1;
  let d = 0, j = open;
  for (; j < defBlock.length; j++) {
    if (defBlock[j] === "{") d++;
    else if (defBlock[j] === "}") { d--; if (d === 0) break; }
  }
  const body = defBlock.slice(open, j + 1);
  props.set(key, {
    hasGet: /\bget\s*:/.test(body),
    hasSet: /\bset\s*:/.test(body)
  });
  i = j + 1;
}

function stripCommentsAndStrings(code) {
  // Replace comments and quoted strings with spaces so member scans never false-match text
  return code
    .replace(/\/\*[\s\S]*?\*\//g, " ")
    .replace(/(^|[^:\\])\/\/[^\r\n]*/g, "$1 ")
    .replace(/"(?:\\.|[^"\\\r\n])*"/g, '""')
    .replace(/'(?:\\.|[^'\\\r\n])*'/g, "''");
}

const modDir = path.join(repoRoot, "ui", "assets", "modules");
const modFiles = fs.readdirSync(modDir).filter(f => f.endsWith(".js")).sort();
const errors = [];
let scannedModules = 0;

for (const fname of modFiles) {
  const raw = fs.readFileSync(path.join(modDir, fname), "utf8");
  // Match factory parameter name (e.g. createTreeTab(omen) vs createGearTab(ctx))
  const fm = raw.match(/window\.OmenModules\.\w+\s*=\s*function\s*\w*\s*\(\s*([A-Za-z_$][\w$]*)/);
  if (!fm) continue;
  scannedModules++;
  const param = fm[1];
  const clean = stripCommentsAndStrings(raw);
  const re = new RegExp(`(?<![.\\w$])${param}\\.([A-Za-z_$][\\w$]*)\\s*(=(?![=>])|[+\\-*/%]=|\\+\\+|--)?`, "g");
  const missing = new Set();
  const badWrites = new Set();
  for (const m of clean.matchAll(re)) {
    const prop = m[1];
    const writeOp = m[2];
    const desc = props.get(prop);
    if (!desc) {
      missing.add(prop);
    } else if (writeOp && !desc.hasSet) {
      badWrites.add(prop);
    }
  }
  if (missing.size) errors.push(`${fname} (${param}.*): missing read(s) [${[...missing].join(", ")}]`);
  if (badWrites.size) errors.push(`${fname} (${param}.*): write(s) without set: [${[...badWrites].join(", ")}]`);
}

if (errors.length) {
  console.error(errors.join(" | "));
  process.exit(1);
}
console.log(`${props.size} omenCtx props audited across ${scannedModules} module factories (0 missing reads, 0 bad writes)`);
'@
$res4 = Invoke-NodeInline -Code $omenCtxCode -NodeArgs @($repoRoot)
if ($res4.ExitCode -eq 0) {
  Add-GateResult '04' 'omenCtx Getter/Setter Audit' 'PASS' $res4.Output.Trim() $sw.Elapsed.TotalSeconds
} else {
  Add-GateResult '04' 'omenCtx Getter/Setter Audit' 'FAIL' $res4.Output.Trim() $sw.Elapsed.TotalSeconds
}

# ============================================================================
# 5. Zero-Emoji Scan across ui/, src-tauri/src/, tools/, docs/
# ============================================================================
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$emojiScanCode = @'
const fs = require("fs");
const path = require("path");
const repoRoot = process.argv[2];
const roots = ["ui", path.join("src-tauri", "src"), "tools", "docs"];
const exts = new Set([".rs", ".lua", ".js", ".mjs", ".cjs", ".html", ".css", ".ps1", ".py", ".md"]);
const emojiRe = /[\u{1F300}-\u{1FAFF}\u{2600}-\u{26FF}\u{2700}-\u{27BF}\u{FE0F}\u{200D}]/gu;
let scanned = 0;
const hits = [];

function walk(dir) {
  if (!fs.existsSync(dir)) return;
  for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, ent.name);
    if (ent.isDirectory()) {
      if (ent.name === "node_modules" || ent.name === "target") continue;
      walk(full);
    } else if (exts.has(path.extname(ent.name).toLowerCase())) {
      scanned++;
      const lines = fs.readFileSync(full, "utf8").split(/\r?\n/);
      for (let i = 0; i < lines.length; i++) {
        const m = lines[i].match(emojiRe);
        if (m) {
          const codes = [...new Set(m)].map(c => "U+" + c.codePointAt(0).toString(16).toUpperCase()).join(",");
          hits.push(`${path.relative(repoRoot, full)}:${i + 1} (${codes})`);
        }
      }
    }
  }
}
for (const r of roots) walk(path.join(repoRoot, r));
if (hits.length) {
  console.error(`${hits.length} emoji hit(s): ${hits.slice(0, 12).join("; ")}`);
  process.exit(1);
}
console.log(`${scanned} source files scanned (0 emojis)`);
'@
$res5 = Invoke-NodeInline -Code $emojiScanCode -NodeArgs @($repoRoot)
if ($res5.ExitCode -eq 0) {
  Add-GateResult '05' 'Zero-Emoji Policy Scan' 'PASS' $res5.Output.Trim() $sw.Elapsed.TotalSeconds
} else {
  Add-GateResult '05' 'Zero-Emoji Policy Scan' 'FAIL' $res5.Output.Trim() $sw.Elapsed.TotalSeconds
}

# ============================================================================
# 6. LuaJIT luaL_loadfile + jit.util.funcinfo().stackslots across bridge/*.lua
# ============================================================================
$sw = [System.Diagnostics.Stopwatch]::StartNew()
try {
  $luajitCandidates = New-Object System.Collections.Generic.List[object]
  foreach ($profile in @('release', 'debug')) {
    $mluaRoot = Join-Path $repoRoot ("src-tauri\target\{0}\build\mlua-sys" -f $profile)
    if (Test-Path -LiteralPath $mluaRoot) {
      foreach ($hit in (Get-ChildItem -Path $mluaRoot -Filter 'luajit.exe' -Recurse -File -ErrorAction SilentlyContinue)) {
        $luajitCandidates.Add($hit)
      }
    }
  }
  $luajit = $luajitCandidates | Sort-Object LastWriteTime -Descending | Select-Object -First 1
  $luaFiles = Get-ChildItem -Path (Join-Path $repoRoot 'src-tauri\src\pob_engine\bridge') -Filter '*.lua' -File | Sort-Object Name

  if (-not $luajit) {
    Add-GateResult '06' 'LuaJIT Bridge Stackslots' 'WARN' ("luajit.exe not found under src-tauri/target/*/build/mlua-sys (run cargo build --release first); {0} lua chunks skipped" -f $luaFiles.Count) $sw.Elapsed.TotalSeconds
  } else {
    $luaFail = New-Object System.Collections.Generic.List[string]
    $luaWarn = New-Object System.Collections.Generic.List[string]
    $slotSummary = New-Object System.Collections.Generic.List[string]
    $tmpLua = [System.IO.Path]::Combine([System.IO.Path]::GetTempPath(), ("omen_luajit_" + [System.Guid]::NewGuid().ToString("N") + ".lua"))
    try {
      $luaRunner = @'
local j = require("jit.util")
for i = 1, #arg do
  local p = arg[i]
  local fn, err = loadfile(p)
  if not fn then
    io.stdout:write("ERR|" .. p .. "|" .. tostring(err) .. "\n")
  else
    local fi = j.funcinfo(fn)
    io.stdout:write("OK|" .. p .. "|" .. tostring(fi.stackslots or 0) .. "\n")
  end
end
'@
      $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
      [System.IO.File]::WriteAllText($tmpLua, $luaRunner, $utf8NoBom)
      $luaArgs = New-Object System.Collections.Generic.List[string]
      $luaArgs.Add($tmpLua)
      foreach ($lf in $luaFiles) { $luaArgs.Add($lf.FullName) }

      $prevEap = $ErrorActionPreference
      $ErrorActionPreference = 'Continue'
      $outLines = & $luajit.FullName @luaArgs 2>&1
      $rc = $LASTEXITCODE
      $ErrorActionPreference = $prevEap

      if ($rc -ne 0) {
        $luaFail.Add(("luajit exited {0}: {1}" -f $rc, ($outLines -join ' ')))
      } else {
        foreach ($line in $outLines) {
          $parts = ([string]$line).Split('|')
          if ($parts.Length -lt 3) { continue }
          $kind = $parts[0]
          $fname = [System.IO.Path]::GetFileName($parts[1])
          $bname = [System.IO.Path]::GetFileNameWithoutExtension($parts[1])
          if ($kind -eq 'ERR') {
            $luaFail.Add(("{0}: loadfile failed ({1})" -f $fname, ($parts[2..($parts.Length - 1)] -join '|')))
          } elseif ($kind -eq 'OK') {
            $slots = [int]$parts[2].Trim()
            $slotSummary.Add(("{0}={1}" -f $bname, $slots))
            if ($slots -ge 180) {
              $luaFail.Add(("{0} stackslots={1} (>=180 limit!)" -f $fname, $slots))
            } elseif ($slots -gt 150) {
              $luaWarn.Add(("{0} stackslots={1} (>150 warn)" -f $fname, $slots))
            }
          }
        }
        if ($slotSummary.Count + $luaFail.Count -eq 0) {
          $luaFail.Add("luajit produced no output")
        }
      }
    } finally {
      if (Test-Path -LiteralPath $tmpLua) {
        Remove-Item -LiteralPath $tmpLua -Force -ErrorAction SilentlyContinue
      }
    }

    if ($luaFail.Count -gt 0) {
      Add-GateResult '06' 'LuaJIT Bridge Stackslots' 'FAIL' ($luaFail -join ' | ') $sw.Elapsed.TotalSeconds
    } elseif ($luaWarn.Count -gt 0) {
      Add-GateResult '06' 'LuaJIT Bridge Stackslots' 'WARN' (($luaWarn -join '; ') + ' | ' + ($slotSummary -join ', ')) $sw.Elapsed.TotalSeconds
    } else {
      Add-GateResult '06' 'LuaJIT Bridge Stackslots' 'PASS' ("{0}/6 clean ({1})" -f $luaFiles.Count, ($slotSummary -join ', ')) $sw.Elapsed.TotalSeconds
    }
  }
} catch {
  Add-GateResult '06' 'LuaJIT Bridge Stackslots' 'FAIL' $_.Exception.Message $sw.Elapsed.TotalSeconds
}

# ============================================================================
# 7. PoE 2 1.0 Runtime Data Trap Audit (tools/audit_poe2_data.mjs)
# ============================================================================
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$prevEap = $ErrorActionPreference
$ErrorActionPreference = 'Continue'
$auditOut = & node (Join-Path $repoRoot 'tools\audit_poe2_data.mjs') 2>&1
$auditRc = $LASTEXITCODE
$ErrorActionPreference = $prevEap
if ($auditRc -eq 0) {
  $summaryLine = ([string]($auditOut | Select-Object -Last 1)) -replace '\x1b\[[0-9;]*m', ''
  Add-GateResult '07' 'PoE 2 Data Trap Audit' 'PASS' $summaryLine.Trim() $sw.Elapsed.TotalSeconds
} else {
  Write-Host ($auditOut -join "`n") -ForegroundColor Red
  Add-GateResult '07' 'PoE 2 Data Trap Audit' 'FAIL' ("exit {0} (see output above)" -f $auditRc) $sw.Elapsed.TotalSeconds
}

# ============================================================================
# 8. Frontend, Vaal Temple & Stash Lens Unit Test Suites (node --test)
# ============================================================================
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$prevEap = $ErrorActionPreference
$ErrorActionPreference = 'Continue'
$feOut = & node --test (Join-Path $repoRoot 'tools\test_frontend.mjs') (Join-Path $repoRoot 'tools\test_temple_solver.mjs') (Join-Path $repoRoot 'tools\test_lens.mjs') (Join-Path $repoRoot 'tools\test_atlas_trees.mjs') 2>&1
$feRc = $LASTEXITCODE
$ErrorActionPreference = $prevEap
if ($feRc -eq 0) {
  $passLine = (($feOut | Where-Object { $_ -match '(?:tests|pass)\s+\d+' } | Select-Object -First 2) | ForEach-Object { ([string]$_ -replace '^[^\w]*(?:tests|pass)', '$0').Trim() -replace '^[^A-Za-z0-9]+', '' }) -join ', '
  if ([string]::IsNullOrWhiteSpace($passLine)) { $passLine = 'all frontend + temple + lens tests passed' }
  Add-GateResult '08' 'Frontend + Temple + Lens Tests' 'PASS' $passLine $sw.Elapsed.TotalSeconds
} else {
  Write-Host ($feOut -join "`n") -ForegroundColor Red
  Add-GateResult '08' 'Frontend + Temple + Lens Tests' 'FAIL' ("exit {0} (see output above)" -f $feRc) $sw.Elapsed.TotalSeconds
}

# ============================================================================
# 9. Rust Release Unit Tests (NEVER debug cargo test!)
# ============================================================================
$sw = [System.Diagnostics.Stopwatch]::StartNew()
if ($SkipCargo) {
  Add-GateResult '09' 'Cargo Release Lib Tests' 'SKIP' '-SkipCargo specified' $sw.Elapsed.TotalSeconds
} else {
  Push-Location (Join-Path $repoRoot 'src-tauri')
  try {
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $cargoOut = & cargo test --release --lib -- --test-threads=1 2>&1
    $cargoRc = $LASTEXITCODE
    $ErrorActionPreference = $prevEap
    if ($cargoRc -eq 0) {
      $resLine = ($cargoOut | Where-Object { $_ -match '^test result:' } | Select-Object -Last 1)
      Add-GateResult '09' 'Cargo Release Lib Tests' 'PASS' ([string]$resLine).Trim() $sw.Elapsed.TotalSeconds
    } else {
      Write-Host (($cargoOut | Select-Object -Last 40) -join "`n") -ForegroundColor Red
      Add-GateResult '09' 'Cargo Release Lib Tests' 'FAIL' ("cargo test --release --lib exited {0}" -f $cargoRc) $sw.Elapsed.TotalSeconds
    }
  } finally {
    Pop-Location
  }
}

# ============================================================================
# 10. Optional -Full Live E2E Corpus + Dual-Viewport Visual QA
# ============================================================================
if ($Full) {
  # 10a. Probe /api/status (ok && pobReady)
  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  $serverReady = $false
  try {
    $st = Invoke-RestMethod -Uri ("{0}/api/status" -f $Url) -Method Get -TimeoutSec 5
    if ($st -and $st.ok -eq $true -and $st.pobReady -eq $true) {
      $serverReady = $true
      Add-GateResult '10a' 'Live Server Probe' 'PASS' ("{0}/api/status ok=true pobReady=true" -f $Url) $sw.Elapsed.TotalSeconds
    } else {
      Add-GateResult '10a' 'Live Server Probe' 'FAIL' ("ok={0} pobReady={1} at {2}" -f $st.ok, $st.pobReady, $Url) $sw.Elapsed.TotalSeconds
    }
  } catch {
    Add-GateResult '10a' 'Live Server Probe' 'FAIL' ("unreachable at {0}: {1}" -f $Url, $_.Exception.Message) $sw.Elapsed.TotalSeconds
  }

  if ($serverReady) {
    # 10b. Multi-Class Corpus Harness (including mutating baseline tests)
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $corpOut = & node (Join-Path $repoRoot 'tools\verify_corpus.mjs') --url $Url --include-mutating 2>&1
    $corpRc = $LASTEXITCODE
    $ErrorActionPreference = $prevEap
    if ($corpRc -eq 0) {
      $cLast = ($corpOut | Select-Object -Last 2) -join ' | '
      Add-GateResult '10b' 'Live Corpus Harness' 'PASS' $cLast.Trim() $sw.Elapsed.TotalSeconds
    } else {
      Write-Host (($corpOut | Select-Object -Last 30) -join "`n") -ForegroundColor Red
      Add-GateResult '10b' 'Live Corpus Harness' 'FAIL' ("verify_corpus.mjs exited {0}" -f $corpRc) $sw.Elapsed.TotalSeconds
    }

    # 10c. Dual-Viewport Visual QA Harness
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $visOut = & node (Join-Path $repoRoot 'tools\qa_visual.mjs') --url $Url 2>&1
    $visRc = $LASTEXITCODE
    $ErrorActionPreference = $prevEap
    if ($visRc -eq 0) {
      $vLast = ($visOut | Select-Object -Last 1)
      Add-GateResult '10c' 'Dual-Viewport Visual QA' 'PASS' ([string]$vLast).Trim() $sw.Elapsed.TotalSeconds
    } else {
      Write-Host ($visOut -join "`n") -ForegroundColor Red
      Add-GateResult '10c' 'Dual-Viewport Visual QA' 'FAIL' ("qa_visual.mjs exited {0}" -f $visRc) $sw.Elapsed.TotalSeconds
    }
  } else {
    Add-GateResult '10b' 'Live Corpus Harness' 'SKIP' 'live server probe failed' 0
    Add-GateResult '10c' 'Dual-Viewport Visual QA' 'SKIP' 'live server probe failed' 0
  }
} else {
  Add-GateResult '10' 'Live E2E & Visual QA' 'SKIP' 'pass -Full to run corpus + visual QA against running Omen' 0
}

# ============================================================================
# Final Summary Table
# ============================================================================
Write-Host ""
Write-Host "=== Summary ===" -ForegroundColor Cyan
$results | Format-Table -AutoSize Id, Status, Name, Seconds, Detail | Out-String | Write-Host

$failCount = @($results | Where-Object { $_.Status -eq 'FAIL' }).Count
$warnCount = @($results | Where-Object { $_.Status -eq 'WARN' }).Count
$passCount = @($results | Where-Object { $_.Status -eq 'PASS' }).Count
$skipCount = @($results | Where-Object { $_.Status -eq 'SKIP' }).Count

$summaryColor = if ($failCount -gt 0) { 'Red' } elseif ($warnCount -gt 0) { 'Yellow' } else { 'Green' }
Write-Host ("Total: PASS={0} WARN={1} SKIP={2} FAIL={3} in {4:0.00}s" -f $passCount, $warnCount, $skipCount, $failCount, $swTotal.Elapsed.TotalSeconds) -ForegroundColor $summaryColor

if ($failCount -gt 0) {
  exit 1
}
exit 0
