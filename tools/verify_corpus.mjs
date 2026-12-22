#!/usr/bin/env node
// Omen PoE 2 1.0 Multi-Class Verification Corpus Harness
// Reusable release-gate suite verifying:
//   Suite A (builds.json):      Multi-class PoE 2 1.0 build imports (PoB2 codes, XML, GGG Character JSON)
//   Suite B (compare_cases.json): Adversarial item-compare & verdict trap guards + Fair Compare parity
//   Suite C (price_check_cases.json): Offline exact-stat Trade 2 query builder (zero GGG rate-limit calls)
//   Suite D (v810):             Starter Catalog (10 classes), Multi-Stage Switch, Batch Waystone, Buy-vs-Craft
//
// Usage:
//   node tools/verify_corpus.mjs [--url http://127.0.0.1:8765] [--suite all|builds|compare|price-check|v810] [--include-mutating] [--verbose] [--json]
//
// Safety:
//   - Default mode runs non-destructive target inspection (/api/pob-target), /api/calc/compare, and offline price-check query building,
//     restoring any previous targetPobImport in a `finally` block.
//   - `--include-mutating` additionally tests full active-character /api/pob-import & /api/import/character-json (verifying real DPS & minions)
//     and loads the deterministic Suite B baseline build so every adversarial compare trap triggers its exact preconditions,
//     always snapshotting and restoring the user's original live state cleanly in a `finally` block.

import fs from "fs";
import path from "path";
import zlib from "zlib";

const REPO_ROOT = path.resolve(import.meta.dirname, "..");
const CORPUS_DIR = path.join(import.meta.dirname, "corpus");
const GEMS_LUA_PATH = path.join(REPO_ROOT, "pob2-runtime", "bundle", "src", "Data", "Gems.lua");

// --- CLI parsing ---
function parseArgs(argv) {
  const opts = {
    url: "http://127.0.0.1:8765",
    suite: "all",
    includeMutating: false,
    verbose: false,
    json: false,
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--url" && argv[i + 1]) {
      opts.url = argv[++i].replace(/\/+$/, "");
    } else if (a.startsWith("--url=")) {
      opts.url = a.slice(6).replace(/\/+$/, "");
    } else if (a === "--suite" && argv[i + 1]) {
      opts.suite = argv[++i].toLowerCase();
    } else if (a.startsWith("--suite=")) {
      opts.suite = a.slice(8).toLowerCase();
    } else if (a === "--include-mutating") {
      opts.includeMutating = true;
    } else if (a === "--verbose" || a === "-v") {
      opts.verbose = true;
    } else if (a === "--json") {
      opts.json = true;
    } else if (a === "--help" || a === "-h") {
      console.log(
        "Usage: node tools/verify_corpus.mjs [--url http://127.0.0.1:8765] [--suite all|builds|compare|price-check] [--include-mutating] [--verbose] [--json]"
      );
      process.exit(0);
    }
  }
  return opts;
}

// --- ANSI formatting (zero emojis, respects NO_COLOR) ---
const USE_COLOR = !process.env.NO_COLOR && process.stdout.isTTY !== false;
const C = {
  reset: USE_COLOR ? "\x1b[0m" : "",
  bold: USE_COLOR ? "\x1b[1m" : "",
  dim: USE_COLOR ? "\x1b[2m" : "",
  red: USE_COLOR ? "\x1b[31m" : "",
  green: USE_COLOR ? "\x1b[32m" : "",
  yellow: USE_COLOR ? "\x1b[33m" : "",
  cyan: USE_COLOR ? "\x1b[36m" : "",
  gold: USE_COLOR ? "\x1b[38;5;179m" : "",
};

function badge(status) {
  if (status === "PASS") return `${C.green}${C.bold}PASS${C.reset}`;
  if (status === "FAIL") return `${C.red}${C.bold}FAIL${C.reset}`;
  if (status === "SKIP") return `${C.yellow}${C.bold}SKIP${C.reset}`;
  return status;
}

function pad(str, len) {
  const s = String(str ?? "");
  return s.length >= len ? s.slice(0, len - 1) + " " : s + " ".repeat(len - s.length);
}

// --- HTTP helpers ---
async function apiFetch(baseUrl, route, opts = {}) {
  const url = `${baseUrl}${route}`;
  const init = {
    method: opts.method || "GET",
    headers: { "Content-Type": "application/json", ...(opts.headers || {}) },
  };
  if (opts.body !== undefined) {
    init.body = typeof opts.body === "string" ? opts.body : JSON.stringify(opts.body);
  }
  const res = await fetch(url, init);
  const text = await res.text();
  let json = null;
  try {
    json = JSON.parse(text);
  } catch {
    json = null;
  }
  return { status: res.status, ok: res.ok, json, text };
}

// --- Optional Gems.lua lookup for lossless export-pob SkillSet hydration ---
let _gemByNameCache = null;
function getGemByNameMap() {
  if (_gemByNameCache) return _gemByNameCache;
  const map = new Map();
  if (fs.existsSync(GEMS_LUA_PATH)) {
    const txt = fs.readFileSync(GEMS_LUA_PATH, "utf8");
    for (const blk of txt.split(/\n\t\["/).slice(1)) {
      const endKey = blk.indexOf('"]');
      if (endKey < 0) continue;
      const meta = blk.slice(0, endKey);
      const nm = blk.match(/name\s*=\s*"([^"]+)"/)?.[1];
      const vid = blk.match(/variantId\s*=\s*"([^"]+)"/)?.[1];
      const gid = blk.match(/grantedEffectId\s*=\s*"([^"]+)"/)?.[1];
      if (nm && gid && !map.has(nm.toLowerCase())) {
        map.set(nm.toLowerCase(), { gemId: meta, name: nm, variantId: vid || nm, skillId: gid });
      }
    }
  }
  _gemByNameCache = map;
  return map;
}

function xmlEsc(s) {
  return String(s || "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function deflatePobXml(xml) {
  return zlib
    .deflateSync(Buffer.from(xml, "utf8"))
    .toString("base64")
    .replace(/\+/g, "-")
    .replace(/\//g, "_")
    .replace(/=+$/, "");
}

// --- Lossless live-state snapshot & restore ---
async function snapshotLiveState(baseUrl, includeMutating) {
  const [stRes, cfgRes] = await Promise.all([
    apiFetch(baseUrl, "/api/state"),
    apiFetch(baseUrl, "/api/config"),
  ]);
  const snap = {
    hadTarget: Boolean(stRes.json?.targetPobImport),
    originalTarget: stRes.json?.targetPobImport || null,
    originalState: stRes.json || null,
    originalConfig: cfgRes.json || null,
    exportedXml: null,
    exportedShareCode: null,
    originalSkills: null,
    originalPobConfig: stRes.json?.pobConfig || null,
    mutatedActive: false,
    mutatedTarget: false,
  };

  if (includeMutating) {
    const [expRes, skRes] = await Promise.all([
      apiFetch(baseUrl, "/api/calc/export-pob", { method: "POST" }),
      apiFetch(baseUrl, "/api/calc/skills"),
    ]);
    snap.originalSkills = skRes.json?.skills || stRes.json?.pobImport?.skills || null;
    if (expRes.json?.ok && expRes.json.xml) {
      let xml = expRes.json.xml;
      // Hydrate empty <SkillSet id="1"/> from active skills so v7.4.0 export-pob never drops skills on restore
      if (xml.includes('<SkillSet id="1"/>') && Array.isArray(snap.originalSkills) && snap.originalSkills.length > 0) {
        const gemMap = getGemByNameMap();
        const sgs = [];
        for (const sg of snap.originalSkills) {
          const gxml = [];
          for (const g of sg.gems || []) {
            const gi = gemMap.get(String(g.name || "").toLowerCase());
            if (!gi) continue;
            gxml.push(
              `\t\t\t\t<Gem enableGlobal1="true" enableGlobal2="true" enabled="${g.enabled !== false}" gemId="${xmlEsc(gi.gemId)}" level="${g.level || 15}" nameSpec="${xmlEsc(gi.name)}" quality="${g.quality || 0}" skillId="${xmlEsc(gi.skillId)}" variantId="${xmlEsc(gi.variantId)}"/>`
            );
          }
          if (gxml.length > 0) {
            sgs.push(
              `\t\t\t<Skill enabled="${sg.enabled !== false}" includeInFullDPS="${sg.includeInFullDPS === true}" label="${xmlEsc(sg.label || "")}" mainActiveSkill="1" mainActiveSkillCalcs="1" set1="true" set2="true" set3="true">\n${gxml.join("\n")}\n\t\t\t</Skill>`
            );
          }
        }
        if (sgs.length > 0) {
          xml = xml.replace('<SkillSet id="1"/>', `<SkillSet id="1" title="Default">\n${sgs.join("\n")}\n\t\t</SkillSet>`);
        }
      }
      xml = xml.replace(/<Skill\b(?![^>]*\bset1=)/g, '<Skill set1="true" set2="true" set3="true" ');
      xml = xml.replace(/<ItemSet id="1"[^>]*>/g, '<ItemSet id="1" title="Default" weaponSet="1">');
      snap.exportedXml = xml;
      snap.exportedShareCode = deflatePobXml(xml);
    }
  }
  return snap;
}

async function restoreLiveState(baseUrl, snap, quiet) {
  if (!snap) return;
  try {
    if (snap.mutatedActive && snap.exportedShareCode) {
      // Clear active pob_import first so same-class level guard never prevents restoring a lower original character level
      const curSt = await apiFetch(baseUrl, "/api/state");
      const curLvl = Number(curSt.json?.character?.level || 0);
      const origLvl = Number(snap.originalState?.character?.level || 0);
      if (origLvl > 0 && curLvl > origLvl) {
        await apiFetch(baseUrl, "/api/pob-import", {
          method: "POST",
          body: { clear: true },
        });
      }
      await apiFetch(baseUrl, "/api/pob-import", {
        method: "POST",
        body: { code: snap.exportedShareCode },
      });
      if (snap.originalPobConfig) {
        await apiFetch(baseUrl, "/api/calc/config", {
          method: "POST",
          body: snap.originalPobConfig,
        });
      }
      if (snap.originalConfig?.configuredProfile !== undefined) {
        await apiFetch(baseUrl, "/api/profile", {
          method: "POST",
          body: { activeProfile: snap.originalConfig.configuredProfile },
        });
      }
      if (snap.originalConfig?.activeGuideId) {
        await apiFetch(baseUrl, "/api/guides/select", {
          method: "POST",
          body: { id: snap.originalConfig.activeGuideId },
        });
      }
      await apiFetch(baseUrl, "/api/rescan", { method: "POST" });
    }
    if (snap.mutatedTarget && !snap.hadTarget) {
      await apiFetch(baseUrl, "/api/pob-target", {
        method: "POST",
        body: { clear: true },
      });
    }
    if (!quiet && (snap.mutatedActive || snap.mutatedTarget)) {
      const checkSt = await apiFetch(baseUrl, "/api/state");
      const ch = checkSt.json?.character || {};
      const origCh = snap.originalState?.character || {};
      console.log(
        `${C.dim}[Restore] Restored live state cleanly: class=${ch.class || "-"} lvl=${ch.level || 0} nodes=${(ch.allocatedNodeIds || []).length} (orig: ${origCh.class || "-"} lvl=${origCh.level || 0} nodes=${(origCh.allocatedNodeIds || []).length})${C.reset}`
      );
    }
  } catch (err) {
    console.error(`${C.red}[Restore ERROR] Failed to restore state cleanly: ${err.message}${C.reset}`);
  }
}

// --- Helper: count active minion skill groups/instances from imported skills ---
function countActiveMinions(skills) {
  if (!Array.isArray(skills)) return 0;
  let total = 0;
  for (const sg of skills) {
    if (sg.enabled === false) continue;
    for (const g of sg.gems || []) {
      if (g.enabled === false) continue;
      const nm = String(g.name || "").toLowerCase();
      if (
        g.skillMinion ||
        nm.includes("spectre") ||
        nm.includes("skeletal") ||
        nm.includes("zombie") ||
        nm.includes("raging spirits") ||
        nm.includes("tame beast") ||
        nm.includes("hellhound")
      ) {
        total += Math.max(1, Number(g.count) || 1);
      }
    }
  }
  return total;
}

// --- Suite A: Multi-Class Build Import Corpus ---
async function runBuildsSuite(baseUrl, opts, snap) {
  const doc = JSON.parse(fs.readFileSync(path.join(CORPUS_DIR, "builds.json"), "utf8"));
  const results = [];

  for (const b of doc.builds) {
    const t0 = Date.now();
    const failures = [];
    let actual = {};

    if (b.format === "ggg_character_json") {
      if (!opts.includeMutating) {
        results.push({
          suite: "builds",
          id: b.id,
          name: b.name,
          status: "SKIP",
          ms: 0,
          summary: "GGG Character JSON requires --include-mutating (mutates active character)",
          failures: [],
        });
        continue;
      }
      snap.mutatedActive = true;
      const res = await apiFetch(baseUrl, "/api/import/character-json", {
        method: "POST",
        body: { json: b.payload },
      });
      if (!res.ok || !res.json?.ok) {
        failures.push(`import_character_json failed: ${res.json?.error || res.status}`);
      } else {
        const calcRes = await apiFetch(baseUrl, "/api/calc/character");
        const sheet = calcRes.json?.sheet || res.json.sheet || {};
        const nodes = (res.json.allocatedNodeIds || []).length + (res.json.allocatedAscIds || []).length || Number(sheet.allocatedPassives || 0);
        const skills = (sheet.skills || res.json.skills || []).length;
        const gear = Object.keys(sheet.equippedSlots || res.json.equippedGear || {}).length;
        const dps = Math.max(
          Number(sheet.metrics?.totalDps || 0),
          Number(sheet.metrics?.combinedDps || 0),
          Number(sheet.metrics?.fullDps || 0),
          Number(sheet.metrics?.totalDotDps || 0)
        );
        actual = {
          className: sheet.className || res.json.className || "",
          ascendClassName: sheet.ascendancyName || res.json.ascendancyName || "",
          nodes,
          skills,
          gear,
          dps: Math.round(dps),
        };
        if (actual.className !== b.expected.className) {
          failures.push(`className=${actual.className} (expected ${b.expected.className})`);
        }
        if (actual.ascendClassName !== b.expected.ascendClassName) {
          failures.push(`ascendClassName=${actual.ascendClassName} (expected ${b.expected.ascendClassName})`);
        }
        if (nodes < b.expected.minNodes) failures.push(`nodes=${nodes} < ${b.expected.minNodes}`);
        if (skills < b.expected.minSkills) failures.push(`skills=${skills} < ${b.expected.minSkills}`);
        if (gear < b.expected.minGearSlots) failures.push(`gearSlots=${gear} < ${b.expected.minGearSlots}`);
        if (b.expected.expectedDpsPositive && !(dps > 0)) failures.push(`dps=${dps} (expected > 0)`);
      }
    } else if (opts.includeMutating) {
      // Full mutating test: both /api/pob-target (target inspect) AND /api/pob-import + /api/calc/character (live DPS & minions!)
      snap.mutatedTarget = true;
      snap.mutatedActive = true;
      const [tgtRes, impRes] = await Promise.all([
        apiFetch(baseUrl, "/api/pob-target", { method: "POST", body: { code: b.payload } }),
        apiFetch(baseUrl, "/api/pob-import", { method: "POST", body: { code: b.payload } }),
      ]);
      if (!impRes.ok || !impRes.json?.ok) {
        failures.push(`pob-import failed: ${impRes.json?.error || impRes.status}`);
      } else {
        const calcRes = await apiFetch(baseUrl, "/api/calc/character");
        const sheet = calcRes.json?.sheet || impRes.json.pobCalc || {};
        const tgt = tgtRes.json?.targetPobImport || tgtRes.json || {};
        const nodes = (impRes.json.nodes || tgt.nodes || []).length || Number(sheet.allocatedPassives || 0);
        const skills = (sheet.skills || impRes.json.skills || tgt.skills || []).length;
        const gear = Math.max(
          Object.keys(sheet.equippedSlots || {}).length,
          (tgt.targetItems || []).length
        );
        const dps = Math.max(
          Number(sheet.metrics?.totalDps || 0),
          Number(sheet.metrics?.combinedDps || 0),
          Number(sheet.metrics?.fullDps || 0),
          Number(sheet.metrics?.totalDotDps || 0)
        );
        const anoint = tgt.targetAnoint || null;
        const minionCnt = countActiveMinions(sheet.skills || impRes.json.skills || tgt.skills || []);
        actual = {
          className: sheet.className || impRes.json.className || "",
          ascendClassName: sheet.ascendancyName || impRes.json.ascendClassName || "",
          nodes,
          skills,
          gear,
          dps: Math.round(dps),
          anoint,
          minionCnt,
        };
        if (actual.className !== b.expected.className) {
          failures.push(`className=${actual.className} (expected ${b.expected.className})`);
        }
        if (actual.ascendClassName !== b.expected.ascendClassName) {
          failures.push(`ascendClassName=${actual.ascendClassName} (expected ${b.expected.ascendClassName})`);
        }
        if (nodes < b.expected.minNodes) failures.push(`nodes=${nodes} < ${b.expected.minNodes}`);
        if (skills < b.expected.minSkills) failures.push(`skills=${skills} < ${b.expected.minSkills}`);
        if (gear < b.expected.minGearSlots) failures.push(`gearSlots=${gear} < ${b.expected.minGearSlots}`);
        if (b.expected.expectedDpsPositive && !(dps > 0)) failures.push(`dps=${dps} (expected > 0)`);
        if (b.expected.expectedMinionCount && minionCnt < b.expected.expectedMinionCount) {
          failures.push(`minionCount=${minionCnt} < ${b.expected.expectedMinionCount}`);
        }
        if (
          b.expected.expectedAnoint &&
          (!anoint || anoint.toLowerCase() !== b.expected.expectedAnoint.toLowerCase())
        ) {
          failures.push(`anoint=${anoint || "null"} (expected ${b.expected.expectedAnoint})`);
        }
      }
    } else {
      // Non-mutating target inspection via /api/pob-target
      snap.mutatedTarget = true;
      const tgtRes = await apiFetch(baseUrl, "/api/pob-target", {
        method: "POST",
        body: { code: b.payload },
      });
      if (!tgtRes.ok || !tgtRes.json?.ok) {
        failures.push(`pob-target failed: ${tgtRes.json?.error || tgtRes.status}`);
      } else {
        const tgt = tgtRes.json.targetPobImport || tgtRes.json;
        const nodes = (tgt.nodes || tgt.passiveNodeIds || []).length;
        const skills = (tgt.skills || []).length;
        const gear = (tgt.targetItems || []).length;
        const anoint = tgt.targetAnoint || null;
        const minionCnt = countActiveMinions(tgt.skills || []);
        actual = {
          className: tgt.className || "",
          ascendClassName: tgt.ascendClassName || "",
          nodes,
          skills,
          gear,
          anoint,
          minionCnt,
        };
        if (actual.className !== b.expected.className) {
          failures.push(`className=${actual.className} (expected ${b.expected.className})`);
        }
        if (actual.ascendClassName !== b.expected.ascendClassName) {
          failures.push(`ascendClassName=${actual.ascendClassName} (expected ${b.expected.ascendClassName})`);
        }
        if (nodes < b.expected.minNodes) failures.push(`nodes=${nodes} < ${b.expected.minNodes}`);
        if (skills < b.expected.minSkills) failures.push(`skills=${skills} < ${b.expected.minSkills}`);
        if (gear < b.expected.minGearSlots) failures.push(`gearSlots=${gear} < ${b.expected.minGearSlots}`);
        if (b.expected.expectedMinionCount && minionCnt < b.expected.expectedMinionCount) {
          failures.push(`minionCount=${minionCnt} < ${b.expected.expectedMinionCount}`);
        }
        if (
          b.expected.expectedAnoint &&
          (!anoint || anoint.toLowerCase() !== b.expected.expectedAnoint.toLowerCase())
        ) {
          failures.push(`anoint=${anoint || "null"} (expected ${b.expected.expectedAnoint})`);
        }
      }
    }

    const ms = Date.now() - t0;
    const summaryParts = [
      `${actual.className || "?"}/${actual.ascendClassName || "?"}`,
      `nodes=${actual.nodes ?? "-"}`,
      `skills=${actual.skills ?? "-"}`,
      `gear=${actual.gear ?? "-"}`,
    ];
    if (actual.dps !== undefined) summaryParts.push(`dps=${actual.dps}`);
    if (actual.anoint) summaryParts.push(`anoint=${actual.anoint}`);
    if (b.expected.expectedMinionCount) summaryParts.push(`minions=${actual.minionCnt ?? 0}`);

    results.push({
      suite: "builds",
      id: b.id,
      name: b.name,
      status: failures.length === 0 ? "PASS" : "FAIL",
      ms,
      summary: failures.length === 0 ? summaryParts.join(" | ") : failures.join("; "),
      actual,
      failures,
    });
  }
  return results;
}

// --- Suite B: Adversarial Item Compare & Verdict Suite ---
async function runCompareSuite(baseUrl, opts, snap) {
  const doc = JSON.parse(fs.readFileSync(path.join(CORPUS_DIR, "compare_cases.json"), "utf8"));
  const results = [];
  let baselineLoaded = false;

  if (opts.includeMutating && doc.baselineBuild?.payload) {
    snap.mutatedActive = true;
    const imp = await apiFetch(baseUrl, "/api/pob-import", {
      method: "POST",
      body: { code: doc.baselineBuild.payload },
    });
    if (imp.ok && imp.json?.ok) {
      baselineLoaded = true;
      // Ensure calibrated resistancePenalty (-40) & clean default quest Spirit (100 base + 50 Solar Amulet = 150 total, 120 reserved = 30 unreserved)
      await apiFetch(baseUrl, "/api/calc/config", {
        method: "POST",
        body: {
          autoResistancePenalty: false,
          resistancePenalty: -40,
          customMods: [],
        },
      });
    }
  }

  // Inspect active character sheet so non-mutating mode knows which preconditions hold
  const charRes = await apiFetch(baseUrl, "/api/calc/character");
  const baseSheet = charRes.json?.sheet || {};
  const baseMetrics = baseSheet.metrics || {};

  for (const tc of doc.cases) {
    const t0 = Date.now();
    const failures = [];

    // Check if precondition requires calibrated baseline and we are in non-mutating mode
    if (tc.requiresBaseline && !baselineLoaded) {
      let precondMet = true;
      let skipReason = "";
      if (tc.id === "boots_zero_ms_vs_35_ms" && Number(baseMetrics.moveSpeedPct || 0) < 20) {
        precondMet = false;
        skipReason = `live character moveSpeed=${baseMetrics.moveSpeedPct}% (use --include-mutating for 35% MS baseline)`;
      } else if (tc.id === "fire_resist_cap_break" && Number(baseMetrics.fireRes || 0) < 70) {
        precondMet = false;
        skipReason = `live character fireRes=${baseMetrics.fireRes}% (use --include-mutating for 75% Fire Res baseline)`;
      } else if (tc.id === "unanointed_rare_amulet_fair_compare") {
        // Check if currently equipped Amulet has an Allocates enchant
        const stRes = await apiFetch(baseUrl, "/api/state");
        const amuRaw = stRes.json?.equippedGear?.Amulet?.raw || "";
        if (!/Allocates\s+/i.test(amuRaw)) {
          precondMet = false;
          skipReason = "live equipped Amulet has no Anoint (use --include-mutating for Anointed baseline)";
        }
      } else if (tc.id === "spirit_requirement_blocker") {
        const stRes = await apiFetch(baseUrl, "/api/state");
        const amuRaw = stRes.json?.equippedGear?.Amulet?.raw || "";
        if (!/to\s+(?:maximum\s+)?Spirit/i.test(amuRaw)) {
          precondMet = false;
          skipReason = "live equipped Amulet has no Spirit (use --include-mutating for tight-Spirit baseline)";
        }
      } else if (tc.id === "worst_max_hit_trap") {
        // Only skip if live Body Armour doesn't have enough life/res to cause >= -30% worst max hit
        if (Number(baseMetrics.fireRes || 0) < 60) {
          precondMet = false;
          skipReason = `live character uncapped fireRes=${baseMetrics.fireRes}% (use --include-mutating for calibrated baseline)`;
        }
      }
      if (!precondMet) {
        results.push({
          suite: "compare",
          id: tc.id,
          name: tc.name,
          status: "SKIP",
          ms: Date.now() - t0,
          summary: skipReason,
          failures: [],
        });
        continue;
      }
    }

    const res = await apiFetch(baseUrl, "/api/calc/compare", {
      method: "POST",
      body: {
        rawText: tc.rawText,
        slotName: tc.slotName || undefined,
        simulateFairSockets: true,
        mirrorToInspector: false,
      },
    });

    const ms = Date.now() - t0;
    if (!res.ok || !res.json?.ok) {
      failures.push(`compare HTTP/API error: ${res.json?.error || res.status}`);
      results.push({
        suite: "compare",
        id: tc.id,
        name: tc.name,
        status: "FAIL",
        ms,
        summary: failures.join("; "),
        failures,
      });
      continue;
    }

    const cmp = res.json.compare || res.json;
    const best = cmp.best || (Array.isArray(cmp.allSlots) ? cmp.allSlots[0] : null) || {};
    const fair = cmp.fairCompare || null;
    const parsed = cmp.parsedItem || {};
    const verdict = String(best.verdict || cmp.verdict || "").toUpperCase();
    const a = tc.assertions || {};

    if (Array.isArray(a.expectVerdicts) && !a.expectVerdicts.includes(verdict)) {
      failures.push(`verdict=${verdict || "NONE"} (expected one of ${a.expectVerdicts.join("|")})`);
    }
    if (Array.isArray(a.forbidVerdicts) && a.forbidVerdicts.includes(verdict)) {
      failures.push(`verdict=${verdict} is FORBIDDEN!`);
    }
    if (a.expectFlags) {
      for (const [k, expectedVal] of Object.entries(a.expectFlags)) {
        const got = Boolean(best[k]);
        if (got !== expectedVal) {
          failures.push(`flag ${k}=${got} (expected ${expectedVal})`);
        }
      }
    }
    if (a.minClearDpsPct !== undefined && Number(best.clearDpsPct || 0) < a.minClearDpsPct) {
      failures.push(`clearDpsPct=${best.clearDpsPct}% < ${a.minClearDpsPct}%`);
    }
    if (a.maxClearDpsPct !== undefined && Number(best.clearDpsPct || 0) > a.maxClearDpsPct) {
      failures.push(`clearDpsPct=${best.clearDpsPct}% > ${a.maxClearDpsPct}%`);
    }
    if (a.maxEhpPct !== undefined && Number(best.ehpPct || 0) > a.maxEhpPct) {
      failures.push(`ehpPct=${best.ehpPct}% > ${a.maxEhpPct}%`);
    }
    if (a.maxWorstMaxHitPct !== undefined && Number(best.worstMaxHitPct || 0) > a.maxWorstMaxHitPct) {
      failures.push(`worstMaxHitPct=${best.worstMaxHitPct}% > ${a.maxWorstMaxHitPct}%`);
    }
    if (a.maxMoveSpeedDeltaPct !== undefined && Number(best.moveSpeedDeltaPct || 0) > a.maxMoveSpeedDeltaPct) {
      failures.push(`moveSpeedDeltaPct=${best.moveSpeedDeltaPct}% > ${a.maxMoveSpeedDeltaPct}%`);
    }
    if (a.minUnparsedModCount !== undefined) {
      const upCnt = Math.max(Number(best.unparsedModCount || 0), Number(parsed.unparsedModCount || 0));
      if (upCnt < a.minUnparsedModCount) {
        failures.push(`unparsedModCount=${upCnt} < ${a.minUnparsedModCount}`);
      }
    }
    if (a.expectFairCompareAnointCopied) {
      const explicitAnoint =
        fair?.addedAnoint ||
        fair?.copiedAnoint ||
        fair?.simulatedAnoint ||
        fair?.anoint ||
        (Array.isArray(fair?.addedEnchants) ? fair.addedEnchants.find(s => /Allocates/i.test(s)) : null);
      const fairDpsDelta = fair?.delta ? Number(fair.delta.clearDpsPct || 0) - Number(best.clearDpsPct || 0) : 0;
      const fairText = JSON.stringify(fair || {});
      const mentionsAnoint = a.expectedCopiedAnoint
        ? fairText.toLowerCase().includes(a.expectedCopiedAnoint.toLowerCase())
        : /allocates/i.test(fairText);
      if (!fair || (!explicitAnoint && !mentionsAnoint && !(fairDpsDelta > 0.5))) {
        failures.push(
          `Fair Compare did NOT copy equipped Amulet anoint (${a.expectedCopiedAnoint || "Allocates ..."}); fairCompare=${fair ? `dpsDelta=${fairDpsDelta.toFixed(2)}%` : "null"}`
        );
      }
    }
    if (a.expectNoFairAddedSocketsOrQuality && fair) {
      const addedS = Number(fair.simulatedSockets || 0);
      const addedR = Array.isArray(fair.addedRunes) ? fair.addedRunes.length : 0;
      const addedQ = Number(fair.addedQuality || 0);
      if (addedS > 0 || addedR > 0 || addedQ > 0) {
        failures.push(
          `Mirrored item received illegal Fair Compare mods: sockets=${addedS}, runes=${addedR}, quality=+${addedQ}`
        );
      }
    }

    const summary =
      failures.length === 0
        ? `verdict=${verdict} | dps=${Number(best.clearDpsPct || 0).toFixed(1)}% | ehp=${Number(best.ehpPct || 0).toFixed(1)}% | worstHit=${Number(best.worstMaxHitPct || 0).toFixed(1)}% | ms=${Number(best.moveSpeedDeltaPct || 0).toFixed(0)}%`
        : `${failures.join("; ")} [got verdict=${verdict || "NONE"}, dps=${Number(best.clearDpsPct || 0).toFixed(1)}%, worstHit=${Number(best.worstMaxHitPct || 0).toFixed(1)}%, ms=${Number(best.moveSpeedDeltaPct || 0).toFixed(0)}%]`;

    results.push({
      suite: "compare",
      id: tc.id,
      name: tc.name,
      status: failures.length === 0 ? "PASS" : "FAIL",
      ms,
      summary,
      actual: {
        verdict,
        clearDpsPct: best.clearDpsPct,
        ehpPct: best.ehpPct,
        worstMaxHitPct: best.worstMaxHitPct,
        moveSpeedDeltaPct: best.moveSpeedDeltaPct,
        breaksResistCap: best.breaksResistCap,
        hasLevelBlocker: best.hasLevelBlocker,
        hasAttrBlocker: best.hasAttrBlocker,
        hasSpiritBlocker: best.hasSpiritBlocker,
        unparsedModCount: best.unparsedModCount ?? parsed.unparsedModCount,
        hasFairCompare: Boolean(fair),
      },
      failures,
    });
  }

  return { results, baselineLoaded };
}

// --- Suite C: Exact-Stat Market Price-Check Suite (Offline Query Builder — Zero GGG API Calls!) ---
async function runPriceCheckSuite(baseUrl, opts) {
  const doc = JSON.parse(fs.readFileSync(path.join(CORPUS_DIR, "price_check_cases.json"), "utf8"));
  const results = [];
  let endpointMode = "unknown";

  for (const tc of doc.cases) {
    const t0 = Date.now();
    const failures = [];
    let queryJson = null;
    let matchedMods = [];

    // Prefer dedicated offline POST /api/trade2/price-check-query (v8.0.0+)
    const directRes = await apiFetch(baseUrl, "/api/trade2/price-check-query", {
      method: "POST",
      body: { rawText: tc.rawText, league: doc.league || "Conquerors of Wraeclast" },
    });

    if (directRes.status !== 404 && directRes.status !== 405) {
      endpointMode = "POST /api/trade2/price-check-query";
      if (!directRes.ok || !directRes.json?.ok) {
        failures.push(`price-check-query error: ${directRes.json?.error || directRes.status}`);
      } else {
        queryJson = directRes.json.queryJson || directRes.json.query || null;
        matchedMods = directRes.json.matchedMods || [];
      }
    } else {
      // Clean v7.4.0 fallback: POST /api/calc/compare -> extract parsedItem + defaultChecked matchedMods -> POST /api/calc/trade-url (100% offline!)
      endpointMode = "fallback: /api/calc/compare + /api/calc/trade-url (v7.4.0)";
      const cmpRes = await apiFetch(baseUrl, "/api/calc/compare", {
        method: "POST",
        body: { rawText: tc.rawText, simulateFairSockets: false, mirrorToInspector: false },
      });
      const parsed = cmpRes.json?.compare?.parsedItem || cmpRes.json?.parsedItem || null;
      if (!cmpRes.ok || !parsed) {
        failures.push(`compare parse error: ${cmpRes.json?.error || cmpRes.json?.compare?.error || cmpRes.status}`);
      } else {
        matchedMods = cmpRes.json.matchedMods || [];
        const selectedMods = matchedMods
          .filter(m => m.defaultChecked)
          .map(m =>
            m.boundIsMax
              ? { statId: m.statId, min: null, max: m.maxRelaxed ?? m.maxExact ?? null }
              : { statId: m.statId, min: m.minRelaxed ?? m.minExact ?? null, max: null }
          );
        const urlRes = await apiFetch(baseUrl, "/api/calc/trade-url", {
          method: "POST",
          body: {
            parsedItem: parsed,
            selectedMods,
            includeBaseType: false,
            league: doc.league || "Conquerors of Wraeclast",
          },
        });
        if (!urlRes.ok || !urlRes.json?.ok) {
          failures.push(`trade-url build error: ${urlRes.json?.error || urlRes.status}`);
        } else {
          queryJson = urlRes.json.queryJson || null;
        }
      }
    }

    const ms = Date.now() - t0;
    const q = queryJson?.query || queryJson || {};
    const statusOpt = q?.status?.option || null;
    const corruptedOpt = q?.filters?.misc_filters?.filters?.corrupted?.option;
    const statFilters = [];
    for (const grp of q?.stats || []) {
      for (const f of grp?.filters || []) {
        statFilters.push(f);
      }
    }

    const a = tc.assertions || {};
    if (queryJson) {
      if (a.expectStatus && statusOpt !== a.expectStatus) {
        failures.push(`status.option="${statusOpt}" (expected "${a.expectStatus}")`);
      }
      if (a.expectCorruptedOption !== undefined && String(corruptedOpt) !== String(a.expectCorruptedOption)) {
        failures.push(`corrupted.option=${JSON.stringify(corruptedOpt)} (expected "${a.expectCorruptedOption}")`);
      }
      if (a.forbidCorruptedOption !== undefined && String(corruptedOpt) === String(a.forbidCorruptedOption)) {
        failures.push(`corrupted.option="${corruptedOpt}" is FORBIDDEN on a corrupted item!`);
      }
      for (const forbidId of a.forbidStatIds || []) {
        if (statFilters.some(f => f.id === forbidId)) {
          failures.push(`FORBIDDEN stat hash present in query: ${forbidId}`);
        }
      }
      for (const exp of a.expectStatFilters || []) {
        const hit = statFilters.find(f => {
          if (Array.isArray(exp.idAnyOf) && exp.idAnyOf.includes(f.id)) return true;
          if (exp.idPrefix && typeof f.id === "string" && f.id.startsWith(exp.idPrefix)) return true;
          return false;
        });
        if (!hit) {
          const matchedHint = matchedMods
            .filter(m => (exp.idAnyOf || []).includes(m.statId) || (exp.idPrefix && String(m.statId).startsWith(exp.idPrefix)))
            .map(m => `${m.statId}(checked=${m.defaultChecked},minRelax=${m.minRelaxed},minExact=${m.minExact})`)
            .join(",");
          failures.push(
            `missing filter [${(exp.idAnyOf || [exp.idPrefix]).join("|")}] (${exp.label})${matchedHint ? ` [matchedMods: ${matchedHint}]` : ""}`
          );
          continue;
        }
        const gotMin = hit.value?.min;
        if (exp.minEq !== undefined && gotMin !== exp.minEq) {
          failures.push(`${hit.id} min=${gotMin} (expected exact ${exp.minEq})`);
        }
        if (exp.minGt !== undefined && !(typeof gotMin === "number" && gotMin > exp.minGt)) {
          failures.push(`${hit.id} min=${gotMin} (expected > ${exp.minGt})`);
        }
        if (exp.minGte !== undefined && !(typeof gotMin === "number" && gotMin >= exp.minGte)) {
          failures.push(`${hit.id} min=${gotMin} (expected >= ${exp.minGte})`);
        }
      }
    }

    const filterBrief = statFilters
      .map(f => `${f.id}${f.value?.min !== undefined ? `>=${f.value.min}` : ""}`)
      .join(", ");

    results.push({
      suite: "price-check",
      id: tc.id,
      name: tc.name,
      status: failures.length === 0 ? "PASS" : "FAIL",
      ms,
      summary:
        failures.length === 0
          ? `status=${statusOpt} | corrupted=${corruptedOpt ?? "any"} | filters=[${filterBrief}]`
          : failures.join("; "),
      actual: { statusOpt, corruptedOpt, statFilters },
      failures,
    });
  }

  return { results, endpointMode };
}

// --- Suite D: v8.1.0 Curated Starters, Multi-Stage Switching, Batch Waystone, Buy vs. Craft ---
async function runV810Suite(baseUrl, opts, snap) {
  const results = [];

  // D1: Curated Starter Builds Catalog (all 10 PoE 2 1.0 classes)
  {
    const t0 = Date.now();
    const failures = [];
    const res = await apiFetch(baseUrl, "/api/starter-builds");
    const builds = res.json?.builds || [];
    const classes = new Set(builds.map(b => b.className));
    const duelist = builds.find(b => b.id === "duelist_knight_eviscerate");
    const shadow = builds.find(b => b.id === "shadow_assassin_eclipse_blade");
    if (!res.ok || !res.json?.ok) failures.push(`GET /api/starter-builds failed: ${res.status}`);
    if (builds.length < 14) failures.push(`expected >=14 starters, got ${builds.length}`);
    if (classes.size < 10) failures.push(`expected 10 classes, got ${classes.size}`);
    if (!duelist || (duelist.stages?.specs || []).length < 3) failures.push("duelist starter missing >=3 stages");
    if (!shadow || (shadow.stages?.specs || []).length < 3) failures.push("shadow starter missing >=3 stages");
    results.push({
      suite: "v810",
      id: "v810_starter_catalog_10_classes",
      name: "Starter Catalog covers all 10 PoE 2 1.0 classes & multi-stage builds",
      status: failures.length === 0 ? "PASS" : "FAIL",
      ms: Date.now() - t0,
      summary: failures.length === 0
        ? `${builds.length} starters | ${classes.size}/10 classes | Duelist=${duelist.stages.specs.length} stages, Shadow=${shadow.stages.specs.length} stages`
        : failures.join("; "),
      failures,
    });
  }

  // D2: Non-destructive Starter Target Apply + Stage Switch (1 -> 3)
  {
    const t0 = Date.now();
    const failures = [];
    snap.mutatedTarget = true;
    const r1 = await apiFetch(baseUrl, "/api/starter-builds/apply", {
      method: "POST",
      body: { id: "duelist_knight_eviscerate", mode: "target", selectSpecIndex: 1, selectSkillSetId: "1" },
    });
    if (!r1.ok || !r1.json?.ok) {
      failures.push(`starter target apply failed: ${r1.json?.error || r1.status}`);
    } else {
      const idx1 = Number(r1.json?.target?.activeSpecIndex || 0);
      const nodes1 = (r1.json?.target?.nodes || []).length;
      if (idx1 !== 1) failures.push(`expected activeSpecIndex=1, got ${idx1}`);
      if (nodes1 < 50) failures.push(`expected >=50 nodes on stage 1, got ${nodes1}`);
      const r3 = await apiFetch(baseUrl, "/api/pob-target", {
        method: "POST",
        body: { selectSpecIndex: 3, selectSkillSetId: "3" },
      });
      if (!r3.ok || !r3.json?.ok) {
        failures.push(`target stage switch failed: ${r3.json?.error || r3.status}`);
      } else {
        const idx3 = Number(r3.json?.targetPobImport?.activeSpecIndex || r3.json?.activeSpecIndex || 0);
        if (idx3 !== 3) failures.push(`expected activeSpecIndex=3 after switch, got ${idx3}`);
      }
    }
    results.push({
      suite: "v810",
      id: "v810_target_starter_and_stage_switch",
      name: "Apply starter as Target Build and switch Leveling -> Endgame stage",
      status: failures.length === 0 ? "PASS" : "FAIL",
      ms: Date.now() - t0,
      summary: failures.length === 0 ? "Target applied stage 1 -> switched stage 3 cleanly" : failures.join("; "),
      failures,
    });
  }

  // D3: Batch Waystone & Precursor Tablet Scanner + Bricked-Only <=50c Regex
  {
    const t0 = Date.now();
    const failures = [];
    const normalWs = "Item Class: Waystones\nRarity: Normal\nWaystone (Tier 15)\n--------\nWaystone Tier: 15\n--------\nItem Level: 80";
    const magicWs = "Item Class: Waystones\nRarity: Magic\nBountiful Waystone (Tier 15)\n--------\nWaystone Tier: 15\nWaystone Drop Chance: +115% (augmented)\n--------\nItem Level: 80\n--------\n18% increased Pack Size";
    const brickWs = "Item Class: Waystones\nRarity: Rare\nDoomed Passage\nWaystone (Tier 15)\n--------\nWaystone Tier: 15\nWaystone Drop Chance: +220% (augmented)\n--------\nItem Level: 81\n--------\n-14% maximum Player Resistances\nMonsters deal 28% of Damage as Extra Chaos\nPlayers are Cursed with Elemental Weakness";
    const tablet = "Item Class: Tablet\nRarity: Magic\nBreach Precursor Tablet\n--------\n5 uses remaining\n--------\nItem Level: 80\n--------\nAreas contain an additional Breach";
    const res = await apiFetch(baseUrl, "/api/waystone/batch", {
      method: "POST",
      body: { items: [normalWs, magicWs, brickWs, tablet], preset: "strict_hc", dedupe: true, logInspect: false },
    });
    const b = res.json || {};
    const regex1 = String(b.batchOnlyRegex50?.part1 || "");
    if (!res.ok || !b.ok) failures.push(`POST /api/waystone/batch failed: ${b.error || res.status}`);
    if (b.summary?.total !== 4) failures.push(`expected total=4, got ${b.summary?.total}`);
    if (!(b.summary?.brick >= 1)) failures.push(`expected brick>=1, got ${b.summary?.brick}`);
    if (b.items?.[0]?.craftAdvice?.action !== "ALCHEMY_OR_REGAL") {
      failures.push(`normal map craftAdvice=${b.items?.[0]?.craftAdvice?.action} (expected ALCHEMY_OR_REGAL)`);
    }
    if (b.items?.[1]?.craftAdvice?.action !== "REGAL_EXALT") {
      failures.push(`magic map craftAdvice=${b.items?.[1]?.craftAdvice?.action} (expected REGAL_EXALT)`);
    }
    if (!regex1.startsWith('!"') || regex1.length > 50) {
      failures.push(`invalid batchOnlyRegex50: "${regex1}" (len=${regex1.length})`);
    }
    results.push({
      suite: "v810",
      id: "v810_waystone_batch_scanner",
      name: "Batch Waystone & Tablet scanner + craft advice + <=50c bricked regex",
      status: failures.length === 0 ? "PASS" : "FAIL",
      ms: Date.now() - t0,
      summary: failures.length === 0
        ? `total=${b.summary.total} (safe=${b.summary.safe} risky=${b.summary.risky} brick=${b.summary.brick}) | regex=${regex1.length}c`
        : failures.join("; "),
      failures,
    });
  }

  // D4: Offline Buy-vs-Craft Verdict inside /api/calc/craft-analysis
  {
    const t0 = Date.now();
    const failures = [];
    const rareGloves = "Item Class: Gloves\nRarity: Rare\nStorm Grips\nBolstered Mitts\n--------\nItem Level: 80\n--------\n+75 to maximum Life\n12% increased Attack Speed\n+32% to Cold Resistance";
    const res = await apiFetch(baseUrl, "/api/calc/craft-analysis", {
      method: "POST",
      body: {
        rawText: rareGloves,
        mode: "quick",
        marketFairEx: 25.0,
        marketUpgradeEx: 12.0,
        marketUpgradeDpsPct: 8.0,
      },
    });
    const bvc = res.json?.buyVsCraft;
    if (!res.ok || !res.json?.ok) failures.push(`craft-analysis failed: ${res.json?.error || res.status}`);
    if (!bvc || !bvc.verdict) failures.push("missing buyVsCraft.verdict");
    if (!bvc?.headline || !bvc?.rationale) failures.push("incomplete buyVsCraft text fields");
    results.push({
      suite: "v810",
      id: "v810_buy_vs_craft_verdict",
      name: "Offline Buy-vs-Craft verdict synthesis inside Craft Lab",
      status: failures.length === 0 ? "PASS" : "FAIL",
      ms: Date.now() - t0,
      summary: failures.length === 0
        ? `verdict=${bvc.verdict} | craftExp=${bvc.expectedHitCostEx ?? "-"}ex vs mkt=${bvc.currentItemMarket?.fairEx ?? bvc.buyUpgradeComp?.costEx ?? "-"}ex`
        : failures.join("; "),
      failures,
    });
  }

  // D5: Character Stage Switch (mutating only — restores in finally!)
  if (opts.includeMutating) {
    const t0 = Date.now();
    const failures = [];
    snap.mutatedActive = true;
    const rChar = await apiFetch(baseUrl, "/api/starter-builds/apply", {
      method: "POST",
      body: { id: "shadow_assassin_eclipse_blade", mode: "character", selectSpecIndex: 2, selectSkillSetId: "2" },
    });
    if (!rChar.ok || !rChar.json?.ok) {
      failures.push(`character starter apply failed: ${rChar.json?.error || rChar.status}`);
    } else {
      const rSw = await apiFetch(baseUrl, "/api/pob-import", {
        method: "POST",
        body: { selectSpecIndex: 3, selectSkillSetId: "3" },
      });
      if (!rSw.ok || !rSw.json?.ok) {
        failures.push(`character stage switch failed: ${rSw.json?.error || rSw.status}`);
      } else {
        const idx3 = Number(rSw.json?.activeSpecIndex || rSw.json?.imported?.activeSpecIndex || 0);
        if (idx3 !== 3) failures.push(`expected activeSpecIndex=3, got ${idx3}`);
      }
    }
    results.push({
      suite: "v810",
      id: "v810_character_stage_switch",
      name: "Load Shadow starter as Character (stage 2) -> switch to Endgame (stage 3)",
      status: failures.length === 0 ? "PASS" : "FAIL",
      ms: Date.now() - t0,
      summary: failures.length === 0 ? "Character stage 2 -> stage 3 switched cleanly without re-pasting code" : failures.join("; "),
      failures,
    });
  }

  return results;
}

// --- Table Printer ---
function printSection(title, rows, verbose) {
  console.log(`\n${C.gold}${C.bold}=== ${title} ===${C.reset}`);
  console.log(
    `${C.dim}${pad("STATUS", 8)}${pad("CASE ID", 36)}${pad("TIME", 8)}DETAILS${C.reset}`
  );
  console.log(`${C.dim}${"-".repeat(110)}${C.reset}`);
  for (const r of rows) {
    const msStr = r.ms ? `${r.ms}ms` : "-";
    console.log(`${badge(r.status)}    ${pad(r.id, 36)}${pad(msStr, 8)}${r.summary}`);
    if (verbose && r.actual) {
      console.log(`${C.dim}        actual: ${JSON.stringify(r.actual)}${C.reset}`);
    }
  }
}

// --- Main Runner ---
async function main() {
  const opts = parseArgs(process.argv.slice(2));
  const statusRes = await apiFetch(opts.url, "/api/status").catch(err => ({ ok: false, error: err.message }));
  if (!statusRes.ok || !statusRes.json?.ok) {
    console.error(
      `${C.red}${C.bold}ERROR:${C.reset} Omen HTTP API unreachable at ${opts.url} (${statusRes.error || statusRes.status}). Start Omen before running verify_corpus.mjs.`
    );
    process.exit(2);
  }
  const st = statusRes.json;
  if (!st.pobReady) {
    console.error(`${C.red}${C.bold}ERROR:${C.reset} Embedded PoB2 engine is not ready yet (pobBooting=${st.pobBooting}).`);
    process.exit(2);
  }

  if (!opts.json) {
    console.log(`${C.cyan}${C.bold}Omen PoE 2 1.0 Multi-Class Verification Corpus Harness${C.reset}`);
    console.log(
      `${C.dim}Target: ${opts.url} | Version: ${st.version} | League: ${st.league} | Mode: ${opts.includeMutating ? "FULL (--include-mutating + lossless restore)" : "SAFE (non-destructive)"}${C.reset}`
    );
  }

  const snap = await snapshotLiveState(opts.url, opts.includeMutating);
  const allResults = [];
  let priceEndpointMode = null;
  let compareBaselineLoaded = false;

  try {
    if (opts.suite === "all" || opts.suite === "builds") {
      const rBuilds = await runBuildsSuite(opts.url, opts, snap);
      allResults.push(...rBuilds);
      if (!opts.json) {
        printSection(
          `Suite A: Multi-Class Build Import Corpus (${rBuilds.length} builds)`,
          rBuilds,
          opts.verbose
        );
      }
    }

    if (opts.suite === "all" || opts.suite === "compare") {
      const cmpOut = await runCompareSuite(opts.url, opts, snap);
      compareBaselineLoaded = cmpOut.baselineLoaded;
      allResults.push(...cmpOut.results);
      if (!opts.json) {
        printSection(
          `Suite B: Adversarial Item Compare & Verdict Suite (${cmpOut.results.length} cases, baseline=${compareBaselineLoaded ? "Lv78 calibrated" : "live character"})`,
          cmpOut.results,
          opts.verbose
        );
      }
    }

    if (opts.suite === "all" || opts.suite === "price-check") {
      const pcOut = await runPriceCheckSuite(opts.url, opts);
      priceEndpointMode = pcOut.endpointMode;
      allResults.push(...pcOut.results);
      if (!opts.json) {
        printSection(
          `Suite C: Exact-Stat Market Price-Check Suite (${pcOut.results.length} cases via ${priceEndpointMode})`,
          pcOut.results,
          opts.verbose
        );
      }
    }

    if (opts.suite === "all" || opts.suite === "v810") {
      const rV810 = await runV810Suite(opts.url, opts, snap);
      allResults.push(...rV810);
      if (!opts.json) {
        printSection(
          `Suite D: v8.1.0 Starters, Multi-Stage, Batch Waystone & Buy-vs-Craft (${rV810.length} cases)`,
          rV810,
          opts.verbose
        );
      }
    }
  } finally {
    await restoreLiveState(opts.url, snap, opts.json);
  }

  const passed = allResults.filter(r => r.status === "PASS").length;
  const failed = allResults.filter(r => r.status === "FAIL").length;
  const skipped = allResults.filter(r => r.status === "SKIP").length;

  if (opts.json) {
    console.log(
      JSON.stringify(
        {
          version: st.version,
          league: st.league,
          mode: opts.includeMutating ? "mutating" : "safe",
          priceEndpointMode,
          compareBaselineLoaded,
          totals: { total: allResults.length, passed, failed, skipped },
          results: allResults,
        },
        null,
        2
      )
    );
  } else {
    console.log(`\n${C.bold}${"=".repeat(110)}${C.reset}`);
    const summaryColor = failed > 0 ? C.red : C.green;
    console.log(
      `${summaryColor}${C.bold}CORPUS SUMMARY [${st.version}]: ${passed} PASSED | ${failed} FAILED | ${skipped} SKIPPED (Total: ${allResults.length})${C.reset}`
    );
    console.log(`${C.bold}${"=".repeat(110)}${C.reset}\n`);
  }

  process.exit(failed > 0 ? 1 : 0);
}

main().catch(err => {
  console.error(`${C.red}FATAL:${C.reset}`, err);
  process.exit(2);
});
