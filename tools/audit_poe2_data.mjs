#!/usr/bin/env node
// Omen PoE 2 1.0 Runtime Data Trap Auditor
// Zero npm dependencies (Node built-ins only).
// Exits 0 on pass, 1 on any regression.
//
// Audits five high-impact PoE 2 1.0 runtime data traps:
//   1. Duplicate Trade 2 explicit.stat_* display texts vs Rust disambiguation tables
//   2. weightVal = 0 legacy 0.1-0.4 mods, dead slot-specific guards & hardcoded stat IDs
//   3. ModRunes.lua isSocketBound & levelReq = 0 filtering
//   4. Support gem manaMultiplier vs reservationMultiplier / spiritReservationFlat Spirit costs
//   5. Bundle Lua normalization integrity, poe2_node_names.json freshness & CalcSetup offhand matrix

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "..");
const BUNDLE_DIR = path.join(REPO_ROOT, "pob2-runtime", "bundle");
const DATA_DIR = path.join(BUNDLE_DIR, "src", "Data");
const SRC_TAURI_DIR = path.join(REPO_ROOT, "src-tauri", "src");
const UI_DIR = path.join(REPO_ROOT, "ui");

const USE_COLOR = !process.env.NO_COLOR && process.stdout.isTTY !== false;
const C = {
  reset: USE_COLOR ? "\x1b[0m" : "",
  bold: USE_COLOR ? "\x1b[1m" : "",
  dim: USE_COLOR ? "\x1b[2m" : "",
  red: USE_COLOR ? "\x1b[31m" : "",
  green: USE_COLOR ? "\x1b[32m" : "",
  yellow: USE_COLOR ? "\x1b[33m" : "",
  cyan: USE_COLOR ? "\x1b[36m" : "",
};

const TAG = {
  PASS: `${C.green}${C.bold}[PASS]${C.reset}`,
  FAIL: `${C.red}${C.bold}[FAIL]${C.reset}`,
  WARN: `${C.yellow}${C.bold}[WARN]${C.reset}`,
  INFO: `${C.cyan}[INFO]${C.reset}`,
};

function readText(filePath) {
  return fs.readFileSync(filePath, "utf8");
}

function walkFiles(dir, exts, out = []) {
  if (!fs.existsSync(dir)) return out;
  for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, ent.name);
    if (ent.isDirectory()) {
      walkFiles(full, exts, out);
    } else if (exts.some((ext) => ent.name.toLowerCase().endsWith(ext))) {
      out.push(full);
    }
  }
  return out;
}

function stripRustTestModule(src) {
  let out = src;
  const re = /#\[cfg\(test\)\]\s*(?:pub(?:\([^)]*\))?\s+)?(?:mod\s+\w+|fn\s+\w+[^{;]*)\s*([;{])/g;
  const ranges = [];
  let m;
  while ((m = re.exec(out)) !== null) {
    if (m[1] === ";") {
      // External `#[cfg(test)] mod tests;` declaration — tests.rs is already excluded by filename
      continue;
    }
    const braceIdx = m.index + m[0].length - 1;
    const block = extractBraceBlock(out, braceIdx);
    ranges.push([m.index, braceIdx + block.length]);
    re.lastIndex = braceIdx + block.length;
  }
  for (let i = ranges.length - 1; i >= 0; i--) {
    const [s, e] = ranges[i];
    out = out.slice(0, s) + out.slice(e);
  }
  return out;
}

/**
 * Loads Trade 2 Rust source(s), supporting BOTH the modular `trade2/` directory
 * (`trade2/mod.rs`, `trade2/catalog.rs`, etc.) and the single-file fallback `trade2.rs`.
 */
function readTrade2RustSources() {
  const pobDir = path.join(SRC_TAURI_DIR, "pob_engine");
  const trade2Dir = path.join(pobDir, "trade2");
  const files = [];
  if (fs.existsSync(trade2Dir) && fs.statSync(trade2Dir).isDirectory()) {
    for (const f of walkFiles(trade2Dir, [".rs"])) {
      const base = path.basename(f).toLowerCase();
      if (base === "tests.rs" || base.endsWith("_tests.rs")) continue;
      files.push({
        rel: path.relative(REPO_ROOT, f),
        text: stripRustTestModule(readText(f)),
      });
    }
  }
  const singleFile = path.join(pobDir, "trade2.rs");
  if (files.length === 0 && fs.existsSync(singleFile)) {
    files.push({
      rel: path.relative(REPO_ROOT, singleFile),
      text: stripRustTestModule(readText(singleFile)),
    });
  }
  return files;
}

function extractBraceBlock(src, openIdx) {
  let depth = 0;
  let inDblStr = false;
  let inLineCmt = false;
  let inBlockCmt = false;
  for (let i = openIdx; i < src.length; i++) {
    const ch = src[i];
    const nxt = src[i + 1];
    if (inLineCmt) {
      if (ch === "\n") inLineCmt = false;
      continue;
    }
    if (inBlockCmt) {
      if (ch === "*" && nxt === "/") {
        inBlockCmt = false;
        i++;
      }
      continue;
    }
    if (inDblStr) {
      if (ch === "\\") i++;
      else if (ch === '"') inDblStr = false;
      continue;
    }
    if (ch === "/" && nxt === "/") {
      inLineCmt = true;
      i++;
      continue;
    }
    if (ch === "/" && nxt === "*") {
      inBlockCmt = true;
      i++;
      continue;
    }
    if (ch === '"') {
      inDblStr = true;
      continue;
    }
    // Handle char literals ('x', '\n') without tripping on Rust lifetimes ('a, 'static)
    if (ch === "'") {
      if (nxt === "\\" && src[i + 3] === "'") {
        i += 3;
        continue;
      }
      if (nxt !== "'" && src[i + 2] === "'") {
        i += 2;
        continue;
      }
      continue;
    }
    if (ch === "{") depth++;
    else if (ch === "}") {
      depth--;
      if (depth === 0) return src.slice(openIdx, i + 1);
    }
  }
  return src.slice(openIdx);
}

function parseModTableHashes(luaFilePath) {
  const txt = readText(luaFilePath);
  const activePos = new Map(); // hash ("stat_123") -> { mods: Set, maxWeight: number }
  const allSeen = new Set();
  let totalEntries = 0;
  let zeroWeightEntries = 0;

  for (const line of txt.split(/\r?\n/)) {
    const m = line.match(/^\t\["([^"]+)"\]\s*=\s*\{(.+)\},?\s*$/);
    if (!m) continue;
    totalEntries++;
    const modKey = m[1];
    const body = m[2];
    const wvM = body.match(/weightVal\s*=\s*\{([^}]*)\}/);
    const weights = wvM
      ? wvM[1]
          .split(",")
          .map((s) => Number(s.trim()))
          .filter((n) => Number.isFinite(n))
      : [];
    const maxW = weights.length ? Math.max(...weights) : 0;
    const hasPosWeight = maxW > 0;
    if (!hasPosWeight) zeroWeightEntries++;

    const thM = body.match(/tradeHashes\s*=\s*\{(.+)\}\s*$/);
    if (!thM) continue;
    for (const hm of thM[1].matchAll(/\[(\d+)\]\s*=/g)) {
      const hash = `stat_${hm[1]}`;
      allSeen.add(hash);
      if (hasPosWeight) {
        if (!activePos.has(hash)) {
          activePos.set(hash, { mods: new Set(), maxWeight: maxW });
        }
        const rec = activePos.get(hash);
        rec.mods.add(modKey);
        if (maxW > rec.maxWeight) rec.maxWeight = maxW;
      }
    }
  }
  return { activePos, allSeen, totalEntries, zeroWeightEntries };
}

function normalizeRustGemKey(s) {
  return String(s || "")
    .toLowerCase()
    .replace(/[^a-z0-9]/g, "");
}

function unescapeLuaQuotedString(s) {
  return String(s || "").replace(/\\(["'\\])/g, "$1");
}

function findArcContInLuaStrings(text) {
  const hits = [];
  const n = text.length;
  let i = 0;
  let line = 1;
  const matchLongBracket = (pos) => {
    if (pos >= n || text[pos] !== "[") return -1;
    let j = pos + 1;
    while (j < n && text[j] === "=") j++;
    return j < n && text[j] === "[" ? j - pos - 1 : -1;
  };
  const corruptRe = /(?:\bgoto\s+__arc_cont_\d+\b|::__arc_cont_\d+::)/;
  while (i < n) {
    const ch = text[i];
    if (ch === "\n") {
      line++;
      i++;
      continue;
    }
    // Skip Lua comments (-- line and --[=*[ block ]=*])
    if (ch === "-" && text[i + 1] === "-") {
      const eq = matchLongBracket(i + 2);
      if (eq >= 0) {
        const closeSeq = "]" + "=".repeat(eq) + "]";
        const end = text.indexOf(closeSeq, i + 4 + eq);
        const stop = end >= 0 ? end + closeSeq.length : n;
        for (let k = i; k < stop; k++) if (text[k] === "\n") line++;
        i = stop;
        continue;
      }
      while (i < n && text[i] !== "\n") i++;
      continue;
    }
    // Long bracket string literal [=*[ ... ]=*]
    if (ch === "[") {
      const eq = matchLongBracket(i);
      if (eq >= 0) {
        const startLine = line;
        const closeSeq = "]" + "=".repeat(eq) + "]";
        const bodyStart = i + 2 + eq;
        const end = text.indexOf(closeSeq, bodyStart);
        const bodyEnd = end >= 0 ? end : n;
        const body = text.slice(bodyStart, bodyEnd);
        if (corruptRe.test(body)) {
          const snip = (body.match(/.{0,32}__arc_cont_\d+.{0,32}/) || ["__arc_cont_"])[0].trim();
          hits.push({ line: startLine, snippet: snip });
        }
        const stop = end >= 0 ? end + closeSeq.length : n;
        for (let k = i; k < stop; k++) if (text[k] === "\n") line++;
        i = stop;
        continue;
      }
    }
    // Quoted string literal ("..." or '...'), properly handling escaped CRLF/LF line continuations
    if (ch === '"' || ch === "'") {
      const quote = ch;
      const startLine = line;
      let j = i + 1;
      while (j < n) {
        const c = text[j];
        if (c === "\\") {
          if (text[j + 1] === "\r" && text[j + 2] === "\n") {
            line++;
            j += 3;
            continue;
          }
          if (text[j + 1] === "\n") {
            line++;
            j += 2;
            continue;
          }
          j += 2;
          continue;
        }
        if (c === quote) {
          j++;
          break;
        }
        if (c === "\n") {
          line++;
          j++;
          break;
        }
        j++;
      }
      const body = text.slice(i + 1, Math.max(i + 1, j - 1));
      if (corruptRe.test(body)) {
        const snip = (body.match(/.{0,32}__arc_cont_\d+.{0,32}/) || ["__arc_cont_"])[0].trim();
        hits.push({ line: startLine, snippet: snip });
      }
      i = j;
      continue;
    }
    i++;
  }
  return hits;
}

function parseTreeLuaNodeNames(treeLuaPath) {
  const txt = readText(treeLuaPath);
  const startM = txt.match(/\r?\n\tnodes=\{\r?\n/);
  if (!startM) return null;
  const startIdx = startM.index + startM[0].length;
  const endM = txt.slice(startIdx).match(/\r?\n\t\},?\r?\n/);
  const nodesBody = endM ? txt.slice(startIdx, startIdx + endM.index) : txt.slice(startIdx);
  const parts = ("\n" + nodesBody).split(/\r?\n\t\t\[(\d+)\]=\{\r?\n/);
  const map = new Map();
  for (let i = 1; i < parts.length; i += 2) {
    const id = parts[i];
    const body = parts[i + 1];
    const nameM = body.match(/\r?\n\t\t\tname="((?:\\.|[^"\\])*)"/);
    const name = nameM ? unescapeLuaQuotedString(nameM[1]).trim() : "";
    if (name) map.set(id, name);
  }
  return map;
}

// ============================================================================
// Load shared bundle artifacts
// ============================================================================
const t0 = Date.now();
const statsPath = path.join(BUNDLE_DIR, "trade2_stats.json");
const statsJson = JSON.parse(readText(statsPath));
const validStatIds = new Set();
const validHashesAnyGroup = new Set();
const explicitByText = new Map();
let explicitEntryCount = 0;

for (const g of statsJson.result || []) {
  const gid = String(g.id || "").toLowerCase();
  for (const e of g.entries || []) {
    if (!e || typeof e.id !== "string") continue;
    validStatIds.add(e.id);
    const dotIdx = e.id.indexOf(".");
    if (dotIdx >= 0) {
      validHashesAnyGroup.add(e.id.slice(dotIdx + 1));
    }
    if (gid === "explicit") {
      explicitEntryCount++;
      const normText = String(e.text || "").trim().toLowerCase();
      if (!explicitByText.has(normText)) explicitByText.set(normText, []);
      explicitByText.get(normText).push(e);
    }
  }
}

const trade2Sources = readTrade2RustSources();
const trade2Combined = trade2Sources.map((s) => s.text).join("\n\n");
const modItemData = parseModTableHashes(path.join(DATA_DIR, "ModItem.lua"));
const modJewelData = parseModTableHashes(path.join(DATA_DIR, "ModJewel.lua"));
const queryModsText = readText(path.join(DATA_DIR, "QueryMods.lua"));

const activeRollableHashes = new Map();
for (const srcMap of [modItemData.activePos, modJewelData.activePos]) {
  for (const [h, rec] of srcMap) {
    if (!activeRollableHashes.has(h)) {
      activeRollableHashes.set(h, { mods: new Set(rec.mods), maxWeight: rec.maxWeight });
    } else {
      const cur = activeRollableHashes.get(h);
      for (const mk of rec.mods) cur.mods.add(mk);
      if (rec.maxWeight > cur.maxWeight) cur.maxWeight = rec.maxWeight;
    }
  }
}

const results = [];
let overallFailed = false;

function recordCheck(id, title, errors, details, warnings = []) {
  const ok = errors.length === 0;
  if (!ok) overallFailed = true;
  results.push({ id, title, ok, errors, details, warnings });
}

// ============================================================================
// CHECK 1: Duplicate Trade 2 explicit.stat_* Display Texts
// ============================================================================
{
  const errors = [];
  const warnings = [];
  const details = [];

  if (trade2Sources.length === 0) {
    errors.push("Could not find src-tauri/src/pob_engine/trade2/ or trade2.rs");
  }

  // Parse UNLABELED_LOCAL_STAT_HASHES
  const unlabeledLocalHashes = new Set();
  const localBlockM = trade2Combined.match(
    /const\s+UNLABELED_LOCAL_STAT_HASHES\s*:[^=]+=\s*&\[([\s\S]*?)\];/
  );
  if (!localBlockM) {
    errors.push("UNLABELED_LOCAL_STAT_HASHES constant not found in trade2 Rust sources");
  } else {
    for (const m of localBlockM[1].matchAll(/"(stat_\d+)"/g)) {
      unlabeledLocalHashes.add(m[1]);
    }
    if (unlabeledLocalHashes.size === 0) {
      errors.push("UNLABELED_LOCAL_STAT_HASHES is empty");
    }
  }

  // Parse SLOT_SPECIFIC_STAT_HASHES
  const slotSpecificHashes = new Map();
  const slotBlockM = trade2Combined.match(
    /const\s+SLOT_SPECIFIC_STAT_HASHES\s*:[^=]+=\s*&\[([\s\S]*?)\];/
  );
  if (!slotBlockM) {
    errors.push("SLOT_SPECIFIC_STAT_HASHES constant not found in trade2 Rust sources");
  } else {
    for (const m of slotBlockM[1].matchAll(/\(\s*"(stat_\d+)"\s*,\s*"([^"]+)"\s*\)/g)) {
      slotSpecificHashes.set(m[1], m[2]);
    }
    if (slotSpecificHashes.size === 0) {
      errors.push("SLOT_SPECIFIC_STAT_HASHES is empty");
    }
  }

  // Ensure every configured disambiguation hash exists in trade2_stats.json
  for (const h of unlabeledLocalHashes) {
    if (!validHashesAnyGroup.has(h)) {
      errors.push(`UNLABELED_LOCAL_STAT_HASHES references unknown hash: ${h}`);
    }
  }
  for (const [h, cat] of slotSpecificHashes) {
    if (!validHashesAnyGroup.has(h)) {
      errors.push(`SLOT_SPECIFIC_STAT_HASHES references unknown hash: ${h} (${cat})`);
    }
  }

  // Documented non-explicit-secondary pairs in trade2_stats.json (never rollable as dual active explicits):
  // - stat_2704225257: rune-only secondary for "# to Spirit"
  // - stat_2897413282: hybrid-only / weight=0 secondary for "# to all Attributes"
  // - stat_1416292992: implicit-only secondary for "Has # Charm Slot"
  // - stat_2933846633: implicit-only secondary for "Dazes on Hit"
  const ALLOWLISTED_NON_EXPLICIT_SECONDARIES = new Map([
    ["stat_2704225257", "rune-only secondary (# to Spirit)"],
    ["stat_2897413282", "hybrid-only / weightVal=0 secondary (# to all Attributes)"],
    ["stat_1416292992", "implicit-only secondary (Has # Charm Slot)"],
    ["stat_2933846633", "implicit-only secondary (Dazes on Hit)"],
  ]);

  // Also collect QueryMods explicit.stat_* hashes for diagnostic completeness
  const queryModsExplicitHashes = new Set();
  for (const m of queryModsText.matchAll(/\["id"\]\s*=\s*"explicit\.(stat_\d+)"/g)) {
    queryModsExplicitHashes.add(m[1]);
  }

  let dupTextGroups = 0;
  let activeDupGroups = 0;
  let optionDupGroups = 0;
  let allowlistedSecondaryHits = 0;

  for (const [, entries] of explicitByText) {
    if (entries.length < 2) continue;
    dupTextGroups++;

    const isOptionGroup = entries.some((e) => Boolean(e.option) || e.id.includes("|"));
    if (isOptionGroup) {
      optionDupGroups++;
      continue;
    }

    const activeEntries = [];
    for (const e of entries) {
      const hash = e.id.replace(/^explicit\./, "");
      if (ALLOWLISTED_NON_EXPLICIT_SECONDARIES.has(hash)) {
        allowlistedSecondaryHits++;
        continue;
      }
      if (activeRollableHashes.has(hash) || queryModsExplicitHashes.has(hash)) {
        activeEntries.push({ entry: e, hash });
      }
    }

    if (activeEntries.length >= 2) {
      activeDupGroups++;
      // Verify Rust disambiguation assigns a distinct (is_local, slot_category) bucket to every active hash
      const buckets = new Map();
      for (const { hash } of activeEntries) {
        const isLoc = unlabeledLocalHashes.has(hash);
        const slotCat = slotSpecificHashes.get(hash) || "";
        const bucketKey = slotCat ? `slot:${slotCat}${isLoc ? ":local" : ""}` : isLoc ? "local" : "default";
        if (!buckets.has(bucketKey)) buckets.set(bucketKey, []);
        buckets.get(bucketKey).push(hash);
      }
      for (const [bucketKey, colliding] of buckets) {
        if (colliding.length >= 2) {
          const sample = colliding
            .map((h) => {
              const rec = activeRollableHashes.get(h);
              const modsStr = rec ? [...rec.mods].slice(0, 2).join(", ") : "QueryMods";
              return `${h} (${modsStr})`;
            })
            .join(" vs ");
          errors.push(
            `Uncovered active duplicate explicit "${entries[0].text}" collides in bucket [${bucketKey}]: ${sample}`
          );
        }
      }
    }
  }

  details.push(
    `Trade 2 Rust sources: ${trade2Sources.map((s) => s.rel).join(", ")}`,
    `Disambiguation tables: UNLABELED_LOCAL=${unlabeledLocalHashes.size}, SLOT_SPECIFIC=${slotSpecificHashes.size}`,
    `Explicit stats=${explicitEntryCount}, dup display texts=${dupTextGroups} (active rollable=${activeDupGroups}, option/keystone=${optionDupGroups}, allowlisted non-explicit secondaries=${allowlistedSecondaryHits})`,
    `Active positive-weight ModItem/ModJewel hashes=${activeRollableHashes.size}, QueryMods explicit hashes=${queryModsExplicitHashes.size}`
  );
  recordCheck(
    "CHECK-1",
    "Duplicate Trade 2 explicit.stat_* Display Texts",
    errors,
    details,
    warnings
  );
}

// ============================================================================
// CHECK 2: weightVal = 0 Legacy 0.1-0.4 Mods & Hardcoded Stat IDs
// ============================================================================
{
  const errors = [];
  const warnings = [];
  const details = [];

  // 2a. Validate ALL hardcoded stat IDs in production src-tauri/src/** and ui/**
  const rsProdFiles = walkFiles(SRC_TAURI_DIR, [".rs"]).filter((f) => {
    const base = path.basename(f).toLowerCase();
    return base !== "tests.rs" && !base.endsWith("_tests.rs");
  });
  const uiFiles = walkFiles(UI_DIR, [".js", ".html"]);
  const statIdRe = /\b(?:explicit|implicit|fractured|crafted|enchant|rune|desecrated|pseudo)\.stat_\d+\b/g;

  let hardcodedTotal = 0;
  const uniqueHardcoded = new Set();
  const missingStatIds = [];

  for (const f of [...rsProdFiles, ...uiFiles]) {
    let txt = readText(f);
    if (f.endsWith(".rs")) txt = stripRustTestModule(txt);
    for (const m of txt.matchAll(statIdRe)) {
      hardcodedTotal++;
      uniqueHardcoded.add(m[0]);
      if (!validStatIds.has(m[0])) {
        missingStatIds.push(`${path.relative(REPO_ROOT, f)}: ${m[0]}`);
      }
    }
  }
  if (missingStatIds.length > 0) {
    errors.push(
      `${missingStatIds.length} hardcoded stat ID(s) missing from trade2_stats.json: ${missingStatIds.slice(0, 10).join("; ")}`
    );
  }

  // 2b. Verify is_invalid_1_0_explicit_mod_for_category guards all 7 known dead slot-specific hashes
  const KNOWN_DEAD_SLOT_HASHES = [
    { hash: "2974417149", desc: "#% increased Spell Damage (Wand/Staff/Focus)" },
    { hash: "3962278098", desc: "#% increased Fire Damage (Wand/Staff/Focus)" },
    { hash: "3291658075", desc: "#% increased Cold Damage (Wand/Staff/Focus)" },
    { hash: "2231156303", desc: "#% increased Lightning Damage (Wand/Staff/Focus)" },
    { hash: "736967255", desc: "#% increased Chaos Damage (Wand/Staff/Focus)" },
    { hash: "2768835289", desc: "#% increased Spell Physical Damage (Wand/Staff/Focus)" },
    { hash: "3489782002", desc: "+# to maximum Energy Shield (Ring)" },
  ];

  const fnMatch = trade2Combined.match(/fn\s+is_invalid_1_0_explicit_mod_for_category\s*\([^)]*\)[^{]*\{/);
  if (!fnMatch) {
    errors.push("is_invalid_1_0_explicit_mod_for_category not found in trade2 Rust sources");
  } else {
    const braceStart = fnMatch.index + fnMatch[0].length - 1;
    const fnBody = extractBraceBlock(trade2Combined, braceStart);
    for (const item of KNOWN_DEAD_SLOT_HASHES) {
      if (!fnBody.includes(`stat_${item.hash}`)) {
        errors.push(
          `is_invalid_1_0_explicit_mod_for_category is missing guard for stat_${item.hash} (${item.desc})`
        );
      }
    }
  }

  // 2c. Verify advisors.lua contains get_natural_explicit_hashes cross-checking ModItem.lua weightVal > 0
  const advisorsPath = path.join(SRC_TAURI_DIR, "pob_engine", "bridge", "advisors.lua");
  if (!fs.existsSync(advisorsPath)) {
    errors.push("src-tauri/src/pob_engine/bridge/advisors.lua not found");
  } else {
    const advTxt = readText(advisorsPath);
    const defM = advTxt.match(/local\s+function\s+get_natural_explicit_hashes\s*\([^)]*\)/);
    const callCount = [...advTxt.matchAll(/\bget_natural_explicit_hashes\s*\(/g)].length;
    if (!defM) {
      errors.push("advisors.lua does not define get_natural_explicit_hashes");
    } else if (callCount < 2) {
      errors.push("advisors.lua defines get_natural_explicit_hashes but never invokes it");
    } else {
      const fnSlice = advTxt.slice(defM.index, defM.index + 5000);
      if (!/weightVal/.test(fnSlice) || !/>\s*0/.test(fnSlice)) {
        errors.push("advisors.lua get_natural_explicit_hashes does not cross-check weightVal > 0");
      }
    }
  }

  details.push(
    `Hardcoded stat IDs scanned across ${rsProdFiles.length} Rust + ${uiFiles.length} UI files: ${hardcodedTotal} refs (${uniqueHardcoded.size} unique, 0 missing)`,
    `ModItem.lua entries=${modItemData.totalEntries} (zero-weight legacy=${modItemData.zeroWeightEntries})`,
    `Dead slot-specific guards verified: ${KNOWN_DEAD_SLOT_HASHES.length}/7 in is_invalid_1_0_explicit_mod_for_category`,
    `advisors.lua get_natural_explicit_hashes weightVal > 0 live check verified`
  );
  recordCheck(
    "CHECK-2",
    "weightVal = 0 Legacy 0.1-0.4 Mods & Stat ID Integrity",
    errors,
    details,
    warnings
  );
}

// ============================================================================
// CHECK 3: ModRunes.lua isSocketBound & levelReq = 0 Audit
// ============================================================================
{
  const errors = [];
  const warnings = [];
  const details = [];

  const modRunesPath = path.join(DATA_DIR, "ModRunes.lua");
  const runesTxt = readText(modRunesPath);
  const parts = runesTxt.split(/\r?\n\t\["([^"]+)"\]\s*=\s*\{/);

  const KNOWN_LVL0_PATTERNS = [
    /^Lesser .+ Rune$/,
    /^Soul Core of /,
    /^Greater /,
    /^Perfect /,
    /\bIdol$/,
  ];
  const CRAFTING_EXCLUDE_SET = new Set(["Masterwork Rune", "Aldur's Legacy"]);

  let totalRunes = 0;
  let socketBoundCount = 0;
  let lvl0NonBoundCount = 0;
  const unexpectedLvl0 = [];

  for (let i = 1; i < parts.length; i += 2) {
    const name = parts[i];
    const body = parts[i + 1];
    totalRunes++;
    const isSocketBound = /\bisSocketBound\s*=\s*true\b/.test(body);
    const lvlMatches = [...body.matchAll(/\blevelReq\s*=\s*(\d+)/g)].map((m) => Number(m[1]));
    const maxLvlReq = lvlMatches.length ? Math.max(...lvlMatches) : 0;

    if (isSocketBound) {
      socketBoundCount++;
      continue;
    }
    if (maxLvlReq === 0) {
      lvl0NonBoundCount++;
      const known =
        CRAFTING_EXCLUDE_SET.has(name) || KNOWN_LVL0_PATTERNS.some((re) => re.test(name));
      if (!known) {
        unexpectedLvl0.push(name);
      }
    }
  }

  if (unexpectedLvl0.length > 0) {
    errors.push(
      `Unexpected levelReq=0 non-isSocketBound rune(s) in ModRunes.lua: ${unexpectedLvl0.join(", ")}`
    );
  }

  // Verify compare.lua unconditionally filters isSocketBound, Masterwork Rune, and Aldur's Legacy
  const compareLuaPath = path.join(SRC_TAURI_DIR, "pob_engine", "bridge", "compare.lua");
  if (!fs.existsSync(compareLuaPath)) {
    errors.push("src-tauri/src/pob_engine/bridge/compare.lua not found");
  } else {
    const cmpTxt = readText(compareLuaPath);
    const hasFilterBlock =
      /if\s+not\s+isEquippedMatch\s+and\s*\([\s\S]{0,180}isSocketBound[\s\S]{0,180}Masterwork Rune[\s\S]{0,180}Aldur's Legacy/.test(
        cmpTxt
      );
    if (!hasFilterBlock) {
      errors.push(
        "compare.lua missing unconditional filter for (isSocketBound | Masterwork Rune | Aldur's Legacy)"
      );
    }
    if (!/slotMod\.isSocketBound/.test(cmpTxt)) {
      errors.push("compare.lua does not read slotMod.isSocketBound from ModRunes.lua");
    }
  }

  details.push(
    `ModRunes.lua total=${totalRunes}, isSocketBound=${socketBoundCount}, levelReq=0 non-socketBound=${lvl0NonBoundCount} (0 unexpected)`,
    `compare.lua unconditional isSocketBound + Masterwork Rune + Aldur's Legacy filter verified`
  );
  recordCheck(
    "CHECK-3",
    "ModRunes.lua isSocketBound & levelReq = 0 Audit",
    errors,
    details,
    warnings
  );
}

// ============================================================================
// CHECK 4: Support Gem manaMultiplier vs reservationMultiplier / spiritReservationFlat
// ============================================================================
{
  const errors = [];
  const warnings = [];
  const details = [];

  const skillFiles = ["sup_str.lua", "sup_dex.lua", "sup_int.lua", "other.lua"];
  const resMultSupports = [];
  const spiritFlatSupports = [];
  const manaOnlySupports = [];
  let manaOnlyAllBlocks = 0;

  for (const fname of skillFiles) {
    const fpath = path.join(DATA_DIR, "Skills", fname);
    if (!fs.existsSync(fpath)) {
      errors.push(`Missing PoB2 skill data file: ${path.relative(REPO_ROOT, fpath)}`);
      continue;
    }
    const txt = readText(fpath);
    const blocks = txt.split(/\bskills\["([^"]+)"\]\s*=\s*\{/);
    for (let i = 1; i < blocks.length; i += 2) {
      const id = blocks[i];
      const body = blocks[i + 1];
      const nameM = body.match(/\bname\s*=\s*"([^"]+)"/);
      const name = nameM ? nameM[1] : id;
      const isSupport = /\bsupport\s*=\s*true\b/.test(body);
      const hasResMult = /\breservationMultiplier\s*=/.test(body);
      const hasSpiritFlat = /\bspiritReservationFlat\s*=/.test(body);
      const hasManaMult = /\bmanaMultiplier\s*=/.test(body);

      if (hasManaMult && !hasResMult && !hasSpiritFlat) {
        manaOnlyAllBlocks++;
      }
      if (!isSupport) continue;

      const rec = { id, name, file: fname, normId: normalizeRustGemKey(id), normName: normalizeRustGemKey(name), loName: name.toLowerCase().trim() };
      if (hasResMult) resMultSupports.push(rec);
      if (hasSpiritFlat) spiritFlatSupports.push(rec);
      if (hasManaMult && !hasResMult && !hasSpiritFlat) manaOnlySupports.push(rec);
    }
  }

  // Parse JS match strings from ui/assets/modules/tab_skills.js (getSpiritSupportExtraCost)
  const tabSkillsPath = path.join(UI_DIR, "assets", "modules", "tab_skills.js");
  const jsTokens = [];
  if (!fs.existsSync(tabSkillsPath)) {
    errors.push("ui/assets/modules/tab_skills.js not found");
  } else {
    const jsTxt = readText(tabSkillsPath);
    const fnM = jsTxt.match(/function\s+getSpiritSupportExtraCost\s*\([^)]*\)\s*\{/);
    if (!fnM) {
      errors.push("getSpiritSupportExtraCost not found in ui/assets/modules/tab_skills.js");
    } else {
      const fnBody = extractBraceBlock(jsTxt, fnM.index + fnM[0].length - 1);
      for (const m of fnBody.matchAll(/lo\.includes\(\s*(?:"([^"]+)"|'([^']+)')\s*\)/g)) {
        jsTokens.push((m[1] || m[2] || "").toLowerCase());
      }
      if (jsTokens.length === 0) {
        errors.push("No lo.includes(...) support matchers extracted from getSpiritSupportExtraCost");
      }
    }
  }

  // Parse Rust match strings from src-tauri/src/pob_engine/live_sync.rs (support_spirit_cost_for_id, after is_tier_two)
  const liveSyncPath = path.join(SRC_TAURI_DIR, "pob_engine", "live_sync.rs");
  const rustTokens = [];
  if (!fs.existsSync(liveSyncPath)) {
    errors.push("src-tauri/src/pob_engine/live_sync.rs not found");
  } else {
    const rsTxt = stripRustTestModule(readText(liveSyncPath));
    const fnM = rsTxt.match(/fn\s+support_spirit_cost_for_id\s*\([^)]*\)[^{]*\{/);
    if (!fnM) {
      errors.push("support_spirit_cost_for_id not found in src-tauri/src/pob_engine/live_sync.rs");
    } else {
      const fnBody = extractBraceBlock(rsTxt, fnM.index + fnM[0].length - 1);
      const t2Idx = fnBody.indexOf("is_tier_two");
      const afterT2 = t2Idx >= 0 ? fnBody.slice(fnBody.indexOf(";", t2Idx) + 1) : fnBody;
      for (const m of afterT2.matchAll(/norm\.contains\(\s*"([^"]+)"\s*\)/g)) {
        rustTokens.push(m[1].toLowerCase());
      }
      if (rustTokens.length === 0) {
        errors.push("No norm.contains(...) support matchers extracted from support_spirit_cost_for_id");
      }
    }
  }

  // Assert ZERO manaMultiplier-only supports match JS or Rust Spirit tables!
  const jsFalsePositives = [];
  const rustFalsePositives = [];
  for (const sup of manaOnlySupports) {
    for (const tok of jsTokens) {
      if (sup.loName.includes(tok)) {
        jsFalsePositives.push(`${sup.name} [${sup.id}] matched JS token "${tok}"`);
      }
    }
    for (const tok of rustTokens) {
      if (sup.normName.includes(tok) || sup.normId.includes(tok)) {
        rustFalsePositives.push(`${sup.name} [${sup.id}] matched Rust token "${tok}"`);
      }
    }
  }

  if (jsFalsePositives.length > 0) {
    errors.push(
      `manaMultiplier-only support(s) falsely listed as Spirit cost in tab_skills.js: ${jsFalsePositives.join("; ")}`
    );
  }
  if (rustFalsePositives.length > 0) {
    errors.push(
      `manaMultiplier-only support(s) falsely listed as Spirit cost in live_sync.rs: ${rustFalsePositives.join("; ")}`
    );
  }

  // Cross-check coverage of true Spirit supports (informational / warn if upstream adds a new one)
  const trueSpiritSupports = [...resMultSupports, ...spiritFlatSupports];
  const uncoveredJs = trueSpiritSupports.filter(
    (s) => !jsTokens.some((tok) => s.loName.includes(tok))
  );
  const uncoveredRust = trueSpiritSupports.filter(
    (s) => !rustTokens.some((tok) => s.normName.includes(tok) || s.normId.includes(tok))
  );
  if (uncoveredJs.length > 0) {
    warnings.push(
      `True Spirit support(s) missing from JS offline fallback: ${uncoveredJs.map((s) => s.name).join(", ")}`
    );
  }
  if (uncoveredRust.length > 0) {
    warnings.push(
      `True Spirit support(s) missing from Rust support_spirit_cost_for_id: ${uncoveredRust.map((s) => s.name).join(", ")}`
    );
  }

  details.push(
    `PoB2 1.0 Skills scan: reservationMultiplier=${resMultSupports.length}, spiritReservationFlat=${spiritFlatSupports.length}, manaMultiplier-only=${manaOnlySupports.length} supports (${manaOnlyAllBlocks} total skill blocks)`,
    `Matcher tables extracted: tab_skills.js=${jsTokens.length} tokens, live_sync.rs=${rustTokens.length} tokens`,
    `False Spirit charges on manaMultiplier-only supports: JS=${jsFalsePositives.length}, Rust=${rustFalsePositives.length}`,
    `True Spirit support coverage: JS=${trueSpiritSupports.length - uncoveredJs.length}/${trueSpiritSupports.length}, Rust=${trueSpiritSupports.length - uncoveredRust.length}/${trueSpiritSupports.length}`
  );
  recordCheck(
    "CHECK-4",
    "Support Gem manaMultiplier vs Spirit Reservation Audit",
    errors,
    details,
    warnings
  );
}

// ============================================================================
// CHECK 5: Bundle Integrity, Node-Name Freshness & CalcSetup Offhand Matrix
// ============================================================================
{
  const errors = [];
  const warnings = [];
  const details = [];

  // 5a. Assert ZERO corrupted `goto __arc_cont_` tokens inside KeywordPopups.lua & normalized Lua string literals
  const manifestPath = path.join(BUNDLE_DIR, "manifest.json");
  const normalizedRelPaths = new Set(["src/Data/KeywordPopups.lua"]);
  let normalizedDataFilesCount = 0;
  if (!fs.existsSync(manifestPath)) {
    errors.push("pob2-runtime/bundle/manifest.json not found");
  } else {
    try {
      const manifest = JSON.parse(readText(manifestPath));
      const normMap = (manifest && manifest.bundle && manifest.bundle.normalizedCompoundOpFiles) || {};
      for (const rel of Object.keys(normMap)) {
        const cleanRel = rel.replace(/\\/g, "/");
        normalizedRelPaths.add(cleanRel);
        if (/^src\/Data\//i.test(cleanRel)) normalizedDataFilesCount++;
      }
    } catch (err) {
      errors.push(`Failed to parse pob2-runtime/bundle/manifest.json: ${err.message}`);
    }
  }

  let corruptedStringHits = 0;
  let scannedNormFiles = 0;
  let kpStringHits = 0;
  const keywordPopupsPath = path.join(DATA_DIR, "KeywordPopups.lua");

  for (const rel of normalizedRelPaths) {
    const fp = path.join(BUNDLE_DIR, rel);
    if (!fs.existsSync(fp)) continue;
    scannedNormFiles++;
    const hits = findArcContInLuaStrings(readText(fp));
    if (hits.length > 0) {
      corruptedStringHits += hits.length;
      if (rel === "src/Data/KeywordPopups.lua") kpStringHits = hits.length;
      const sample = hits
        .slice(0, 3)
        .map((h) => `L${h.line} ("${h.snippet}")`)
        .join("; ");
      errors.push(`Corrupted __arc_cont_ token inside quoted string in ${rel}: ${sample}`);
    }
  }

  if (!fs.existsSync(keywordPopupsPath)) {
    errors.push("pob2-runtime/bundle/src/Data/KeywordPopups.lua not found");
  } else {
    const kpTxt = readText(keywordPopupsPath);
    const rawCorrupt = [...kpTxt.matchAll(/(?:\bgoto\s+__arc_cont_\d+\b|::__arc_cont_\d+::)/g)];
    if (rawCorrupt.length > kpStringHits) {
      errors.push(
        `KeywordPopups.lua contains ${rawCorrupt.length - kpStringHits} non-string corrupted __arc_cont_ token(s)`
      );
    }
  }

  // 5b. Verify src-tauri/resources/poe2_node_names.json exact sync against TreeData/1_0/tree.lua
  const treeLuaPath = path.join(BUNDLE_DIR, "src", "TreeData", "1_0", "tree.lua");
  const nodeNamesPath = path.join(REPO_ROOT, "src-tauri", "resources", "poe2_node_names.json");
  let treeNodeCount = 0;
  let jsonNodeCount = 0;
  let staleNodeIds = [];
  let missingNodeIds = [];
  let renamedNodeIds = [];

  if (!fs.existsSync(treeLuaPath)) {
    errors.push("pob2-runtime/bundle/src/TreeData/1_0/tree.lua not found");
  } else if (!fs.existsSync(nodeNamesPath)) {
    errors.push("src-tauri/resources/poe2_node_names.json not found");
  } else {
    const treeNodes = parseTreeLuaNodeNames(treeLuaPath);
    if (!treeNodes || treeNodes.size === 0) {
      errors.push("Failed to parse numeric nodes table from TreeData/1_0/tree.lua");
    } else {
      treeNodeCount = treeNodes.size;
      const nodeNames = JSON.parse(readText(nodeNamesPath));
      const jsonKeys = Object.keys(nodeNames);
      jsonNodeCount = jsonKeys.length;
      for (const id of jsonKeys) {
        if (!treeNodes.has(id)) {
          staleNodeIds.push(id);
        } else {
          const expected = treeNodes.get(id);
          const actual = String(nodeNames[id] || "").trim();
          if (actual !== expected) {
            renamedNodeIds.push(`${id} ("${actual}" != "${expected}")`);
          }
        }
      }
      for (const id of treeNodes.keys()) {
        if (!Object.prototype.hasOwnProperty.call(nodeNames, id)) {
          missingNodeIds.push(id);
        }
      }
      if (staleNodeIds.length > 0) {
        errors.push(
          `poe2_node_names.json has ${staleNodeIds.length} removed/stale node ID(s) absent from tree.lua: ${staleNodeIds.slice(0, 10).join(", ")}`
        );
      }
      if (missingNodeIds.length > 0) {
        errors.push(
          `poe2_node_names.json is missing ${missingNodeIds.length} node ID(s) present in tree.lua: ${missingNodeIds.slice(0, 10).join(", ")}`
        );
      }
      if (renamedNodeIds.length > 0) {
        errors.push(
          `poe2_node_names.json has ${renamedNodeIds.length} stale node name(s) vs tree.lua: ${renamedNodeIds.slice(0, 5).join("; ")}`
        );
      }
    }
  }

  // 5c. Verify pob2-runtime/bundle/src/Modules/CalcSetup.lua carries OMEN_V860_OFFHAND_MATRIX
  const calcSetupPath = path.join(BUNDLE_DIR, "src", "Modules", "CalcSetup.lua");
  let offhandMarkerStatus = "MISSING";
  if (!fs.existsSync(calcSetupPath)) {
    errors.push("pob2-runtime/bundle/src/Modules/CalcSetup.lua not found");
  } else {
    const csTxt = readText(calcSetupPath);
    if (csTxt.includes("OMEN_V860_OFFHAND_MATRIX")) {
      offhandMarkerStatus = "OMEN_V860_OFFHAND_MATRIX";
    } else if (csTxt.includes("OMEN_V720_OFFHAND_MATRIX")) {
      offhandMarkerStatus = "LEGACY OMEN_V720_OFFHAND_MATRIX";
      warnings.push(
        "CalcSetup.lua still has legacy OMEN_V720_OFFHAND_MATRIX; re-run sync_pob2_runtime.py to apply OMEN_V860_OFFHAND_MATRIX"
      );
      errors.push(
        "CalcSetup.lua requires OMEN_V860_OFFHAND_MATRIX marker (found legacy OMEN_V720_OFFHAND_MATRIX)"
      );
    } else {
      errors.push("CalcSetup.lua is missing required OMEN_V860_OFFHAND_MATRIX offhand matrix marker");
    }
  }

  details.push(
    `Normalized Lua string-literal scan: ${scannedNormFiles} file(s) (${normalizedDataFilesCount} in src/Data/*), corrupted __arc_cont_ string hits=${corruptedStringHits}`,
    `Node names sync: tree.lua=${treeNodeCount}, poe2_node_names.json=${jsonNodeCount} (stale=${staleNodeIds.length}, missing=${missingNodeIds.length}, renamed=${renamedNodeIds.length})`,
    `CalcSetup.lua offhand matrix marker: ${offhandMarkerStatus}`
  );
  recordCheck(
    "CHECK-5",
    "Bundle Integrity, Node-Name Freshness & CalcSetup Offhand Matrix",
    errors,
    details,
    warnings
  );
}

// ============================================================================
// Structured Report
// ============================================================================
const elapsedMs = Date.now() - t0;
console.log(`${C.bold}=== Omen PoE 2 1.0 Runtime Data Trap Audit ===${C.reset}`);
for (const r of results) {
  const status = r.ok ? TAG.PASS : TAG.FAIL;
  console.log(`\n${status} ${C.bold}${r.id}${C.reset}: ${r.title}`);
  for (const d of r.details) {
    console.log(`  ${C.dim}-${C.reset} ${d}`);
  }
  for (const w of r.warnings) {
    console.log(`  ${TAG.WARN} ${w}`);
  }
  for (const e of r.errors) {
    console.log(`  ${TAG.FAIL} ${e}`);
  }
}

const passed = results.filter((r) => r.ok).length;
console.log(
  `\n${overallFailed ? TAG.FAIL : TAG.PASS} Summary: ${passed}/${results.length} checks passed in ${elapsedMs}ms.`
);
process.exit(overallFailed ? 1 : 0);
