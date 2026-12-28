#!/usr/bin/env node
/**
 * Omen — PoE 2 Empirical Spawn-Weight Overlay Builder (Schema v2)
 *
 * Joins Omen's bundled PoB2 Lua mod tables (ModItem, ModJewel, ModFlask, ModCharm,
 * ModVeiled, ModBloodmarked, ModCorrupted) with community empirical spawn weights
 * published on poe2db.tw across all 63 PoE 2 item classes, emitting Schema v2
 * `pob2-runtime/craft_weights.json` (backward-compatible with Schema v1 `weights`
 * plus per-tag `tagOverrides` for weapons/armour/jewellery weight differences).
 *
 * Usage:
 *   node tools/build_craft_weights.mjs [--dry-run] [--out pob2-runtime/craft_weights.json]
 */

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "..");
const BUNDLE_DATA_DIR = path.join(REPO_ROOT, "pob2-runtime", "bundle", "src", "Data");
const DEFAULT_OUT = path.join(REPO_ROOT, "pob2-runtime", "craft_weights.json");
const USER_AGENT = "Omen-PoE2-Companion/8.6.3 (craft-weights-builder)";

const ARGS = process.argv.slice(2);
const DRY_RUN = ARGS.includes("--dry-run");
const OUT_IDX = ARGS.indexOf("--out");
const OUT_PATH = OUT_IDX >= 0 && ARGS[OUT_IDX + 1] ? path.resolve(ARGS[OUT_IDX + 1]) : DEFAULT_OUT;

// All 63 PoE 2 craftable item class pages on poe2db.tw mapped to Omen/PoB2 item tags.
// `primaryTag` is the most specific tag used for tagOverrides when a mod's weight
// differs from its global modal weight; `tags` is the full tag set of that item class
// so we can match PoB2's `weightKey` ordering accurately.
const POE2DB_CLASSES = [
  // One-Handed Weapons
  { slug: "Claws", primaryTag: "claw", tags: ["claw", "one_hand_weapon", "weapon", "default"] },
  { slug: "Daggers", primaryTag: "dagger", tags: ["dagger", "one_hand_weapon", "weapon", "default"] },
  { slug: "Wands", primaryTag: "wand", tags: ["wand", "one_hand_weapon", "weapon", "default"] },
  { slug: "One_Hand_Swords", primaryTag: "sword", tags: ["sword", "one_hand_weapon", "weapon", "default"] },
  { slug: "One_Hand_Axes", primaryTag: "axe", tags: ["axe", "one_hand_weapon", "weapon", "default"] },
  { slug: "One_Hand_Maces", primaryTag: "mace", tags: ["mace", "one_hand_weapon", "weapon", "default"] },
  { slug: "Sceptres", primaryTag: "sceptre", tags: ["sceptre", "one_hand_weapon", "weapon", "default"] },
  { slug: "Spears", primaryTag: "spear", tags: ["spear", "one_hand_weapon", "weapon", "default"] },
  { slug: "Flails", primaryTag: "flail", tags: ["flail", "one_hand_weapon", "weapon", "default"] },
  // Two-Handed Weapons
  { slug: "Bows", primaryTag: "bow", tags: ["bow", "two_hand_weapon", "twohand", "ranged", "weapon", "default"] },
  { slug: "Staves", primaryTag: "staff", tags: ["staff", "two_hand_weapon", "twohand", "weapon", "default"] },
  { slug: "Two_Hand_Swords", primaryTag: "two_hand_weapon", tags: ["two_hand_weapon", "twohand", "sword", "weapon", "default"] },
  { slug: "Two_Hand_Axes", primaryTag: "two_hand_weapon", tags: ["two_hand_weapon", "twohand", "axe", "weapon", "default"] },
  { slug: "Two_Hand_Maces", primaryTag: "two_hand_weapon", tags: ["two_hand_weapon", "twohand", "mace", "weapon", "default"] },
  { slug: "Quarterstaves", primaryTag: "warstaff", tags: ["warstaff", "two_hand_weapon", "twohand", "weapon", "default"] },
  { slug: "Crossbows", primaryTag: "crossbow", tags: ["crossbow", "two_hand_weapon", "twohand", "ranged", "weapon", "default"] },
  { slug: "Traps", primaryTag: "trap", tags: ["trap", "two_hand_weapon", "twohand", "weapon", "default"] },
  { slug: "Talismans", primaryTag: "talisman", tags: ["talisman", "two_hand_weapon", "twohand", "weapon", "default"] },
  // Jewellery
  { slug: "Amulets", primaryTag: "amulet", tags: ["amulet", "default"] },
  { slug: "Rings", primaryTag: "ring", tags: ["ring", "default"] },
  { slug: "Belts", primaryTag: "belt", tags: ["belt", "default"] },
  // Gloves
  { slug: "Gloves_str", primaryTag: "gloves", subTag: "str_armour", tags: ["gloves", "str_armour", "armour", "default"] },
  { slug: "Gloves_dex", primaryTag: "gloves", subTag: "dex_armour", tags: ["gloves", "dex_armour", "armour", "default"] },
  { slug: "Gloves_int", primaryTag: "gloves", subTag: "int_armour", tags: ["gloves", "int_armour", "armour", "default"] },
  { slug: "Gloves_str_dex", primaryTag: "gloves", subTag: "str_dex_armour", tags: ["gloves", "str_dex_armour", "armour", "default"] },
  { slug: "Gloves_str_int", primaryTag: "gloves", subTag: "str_int_armour", tags: ["gloves", "str_int_armour", "armour", "default"] },
  { slug: "Gloves_dex_int", primaryTag: "gloves", subTag: "dex_int_armour", tags: ["gloves", "dex_int_armour", "armour", "default"] },
  // Boots
  { slug: "Boots_str", primaryTag: "boots", subTag: "str_armour", tags: ["boots", "str_armour", "armour", "default"] },
  { slug: "Boots_dex", primaryTag: "boots", subTag: "dex_armour", tags: ["boots", "dex_armour", "armour", "default"] },
  { slug: "Boots_int", primaryTag: "boots", subTag: "int_armour", tags: ["boots", "int_armour", "armour", "default"] },
  { slug: "Boots_str_dex", primaryTag: "boots", subTag: "str_dex_armour", tags: ["boots", "str_dex_armour", "armour", "default"] },
  { slug: "Boots_str_int", primaryTag: "boots", subTag: "str_int_armour", tags: ["boots", "str_int_armour", "armour", "default"] },
  { slug: "Boots_dex_int", primaryTag: "boots", subTag: "dex_int_armour", tags: ["boots", "dex_int_armour", "armour", "default"] },
  // Body Armours
  { slug: "Body_Armours_str", primaryTag: "body_armour", subTag: "str_armour", tags: ["body_armour", "str_armour", "armour", "default"] },
  { slug: "Body_Armours_dex", primaryTag: "body_armour", subTag: "dex_armour", tags: ["body_armour", "dex_armour", "armour", "default"] },
  { slug: "Body_Armours_int", primaryTag: "body_armour", subTag: "int_armour", tags: ["body_armour", "int_armour", "armour", "default"] },
  { slug: "Body_Armours_str_dex", primaryTag: "body_armour", subTag: "str_dex_armour", tags: ["body_armour", "str_dex_armour", "armour", "default"] },
  { slug: "Body_Armours_str_int", primaryTag: "body_armour", subTag: "str_int_armour", tags: ["body_armour", "str_int_armour", "armour", "default"] },
  { slug: "Body_Armours_dex_int", primaryTag: "body_armour", subTag: "dex_int_armour", tags: ["body_armour", "dex_int_armour", "armour", "default"] },
  { slug: "Body_Armours_str_dex_int", primaryTag: "body_armour", subTag: "str_dex_int_armour", tags: ["body_armour", "str_dex_int_armour", "armour", "default"] },
  // Helmets
  { slug: "Helmets_str", primaryTag: "helmet", subTag: "str_armour", tags: ["helmet", "str_armour", "armour", "default"] },
  { slug: "Helmets_dex", primaryTag: "helmet", subTag: "dex_armour", tags: ["helmet", "dex_armour", "armour", "default"] },
  { slug: "Helmets_int", primaryTag: "helmet", subTag: "int_armour", tags: ["helmet", "int_armour", "armour", "default"] },
  { slug: "Helmets_str_dex", primaryTag: "helmet", subTag: "str_dex_armour", tags: ["helmet", "str_dex_armour", "armour", "default"] },
  { slug: "Helmets_str_int", primaryTag: "helmet", subTag: "str_int_armour", tags: ["helmet", "str_int_armour", "armour", "default"] },
  { slug: "Helmets_dex_int", primaryTag: "helmet", subTag: "dex_int_armour", tags: ["helmet", "dex_int_armour", "armour", "default"] },
  // Offhands
  { slug: "Quivers", primaryTag: "quiver", tags: ["quiver", "default"] },
  { slug: "Tower_Shields", primaryTag: "str_shield", tags: ["str_shield", "shield", "str_armour", "armour", "default"] },
  { slug: "Targes", primaryTag: "str_dex_shield", tags: ["str_dex_shield", "shield", "str_dex_armour", "armour", "default"] },
  { slug: "Bucklers", primaryTag: "dex_shield", tags: ["dex_shield", "buckler", "shield", "dex_armour", "armour", "default"] },
  { slug: "Crest_Shields", primaryTag: "str_int_shield", tags: ["str_int_shield", "shield", "str_int_armour", "armour", "default"] },
  { slug: "Foci", primaryTag: "focus", tags: ["focus", "int_armour", "armour", "default"] },
  // Jewels
  { slug: "Ruby", primaryTag: "strjewel", tags: ["strjewel", "jewel", "default"], tableHint: "Jewel" },
  { slug: "Emerald", primaryTag: "dexjewel", tags: ["dexjewel", "jewel", "default"], tableHint: "Jewel" },
  { slug: "Sapphire", primaryTag: "intjewel", tags: ["intjewel", "jewel", "default"], tableHint: "Jewel" },
  { slug: "Diamond", primaryTag: "jewel", tags: ["jewel", "default"], tableHint: "Jewel" },
  { slug: "Time-Lost_Ruby", primaryTag: "str_radius_jewel", tags: ["str_radius_jewel", "strjewel", "jewel", "default"], tableHint: "Jewel" },
  { slug: "Time-Lost_Emerald", primaryTag: "dex_radius_jewel", tags: ["dex_radius_jewel", "dexjewel", "jewel", "default"], tableHint: "Jewel" },
  { slug: "Time-Lost_Sapphire", primaryTag: "int_radius_jewel", tags: ["int_radius_jewel", "intjewel", "jewel", "default"], tableHint: "Jewel" },
  { slug: "Time-Lost_Diamond", primaryTag: "radius_jewel", tags: ["radius_jewel", "jewel", "default"], tableHint: "Jewel" },
  // Flasks & Charms
  { slug: "Life_Flasks", primaryTag: "life_flask", tags: ["life_flask", "flask", "default"], tableHint: "Flask" },
  { slug: "Mana_Flasks", primaryTag: "mana_flask", tags: ["mana_flask", "flask", "default"], tableHint: "Flask" },
  { slug: "Charms", primaryTag: "charm", tags: ["charm", "default"], tableHint: "Charm" },
];

function normalizeText(raw) {
  if (!raw) return "";
  let s = String(raw)
    .replace(/<br\s*\/?>/gi, " ")
    .replace(/<[^>]+>/g, "")
    .replace(/&ndash;|&mdash;|—|–/g, "-")
    .replace(/&amp;/g, "&")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&nbsp;/g, " ")
    .replace(/\(\s*-?\d+(?:\.\d+)?\s*-\s*-?\d+(?:\.\d+)?\s*\)/g, "#")
    .replace(/-?\d+(?:\.\d+)?/g, "#")
    .replace(/\s+/g, " ")
    .trim()
    .toLowerCase();
  return s;
}

function parseQuotedList(str) {
  const out = [];
  const re = /"((?:\\.|[^"\\])*)"/g;
  let m;
  while ((m = re.exec(str)) !== null) {
    out.push(m[1].replace(/\\"/g, '"').replace(/\\\\/g, "\\"));
  }
  return out;
}

function parseNumberList(str) {
  return (str.match(/-?\d+(?:\.\d+)?/g) || []).map(Number);
}

/**
 * Parses a PoB2 `Data/Mod*.lua` table into normalized modifier records.
 */
function parsePob2ModFile(filePath, sourceTable) {
  const txt = fs.readFileSync(filePath, "utf8");
  const mods = [];
  for (const line of txt.split(/\r?\n/)) {
    const idMatch = line.match(/^\s*\["([^"]+)"\]\s*=\s*\{(.*)\},?\s*$/);
    if (!idMatch) continue;
    const modId = idMatch[1];
    const body = idMatch[2];

    const typeMatch = body.match(/\btype\s*=\s*"([^"]*)"/);
    const affixMatch = body.match(/\baffix\s*=\s*"([^"]*)"/);
    const levelMatch = body.match(/\blevel\s*=\s*(\d+)/);
    const groupMatch = body.match(/\bgroup\s*=\s*"([^"]*)"/);
    const wkMatch = body.match(/\bweightKey\s*=\s*\{([^}]*)\}/);
    const wvMatch = body.match(/\bweightVal\s*=\s*\{([^}]*)\}/);

    // Extract positional string lines between `affix = "..."` and `statOrder =` (or `level =`)
    let statSpan = body;
    const afterAffix = affixMatch ? body.indexOf(affixMatch[0]) + affixMatch[0].length : 0;
    const statOrderIdx = body.indexOf("statOrder", afterAffix);
    const levelIdx = body.indexOf("level =", afterAffix);
    const stopIdx = statOrderIdx > 0 ? statOrderIdx : (levelIdx > 0 ? levelIdx : body.length);
    statSpan = body.slice(afterAffix, stopIdx);
    const statLines = parseQuotedList(statSpan);

    const weightKey = wkMatch ? parseQuotedList(wkMatch[1]) : [];
    const weightVal = wvMatch ? parseNumberList(wvMatch[1]) : [];
    const enabledKeys = new Set();
    for (let i = 0; i < weightKey.length; i++) {
      if ((weightVal[i] ?? 0) > 0) enabledKeys.add(weightKey[i]);
    }

    mods.push({
      modId,
      sourceTable,
      type: typeMatch ? typeMatch[1] : "",
      affix: affixMatch ? affixMatch[1] : "",
      affixLo: (affixMatch ? affixMatch[1] : "").trim().toLowerCase(),
      level: levelMatch ? Number(levelMatch[1]) : 0,
      group: groupMatch ? groupMatch[1] : "",
      groupLo: (groupMatch ? groupMatch[1] : "").trim().toLowerCase(),
      normText: normalizeText(statLines.join(" ")),
      weightKey,
      weightVal,
      enabledKeys,
    });
  }
  return mods;
}

function modMatchesClassTags(mod, tagSet) {
  for (let i = 0; i < mod.weightKey.length; i++) {
    const k = mod.weightKey[i];
    if (tagSet.has(k)) {
      return (mod.weightVal[i] ?? 0) > 0;
    }
  }
  return false;
}

function matchedWeightKey(mod, tagSet) {
  for (let i = 0; i < mod.weightKey.length; i++) {
    const k = mod.weightKey[i];
    if (tagSet.has(k)) {
      return (mod.weightVal[i] ?? 0) > 0 ? k : null;
    }
  }
  return null;
}

function extractModsViewJson(html) {
  const start = html.indexOf("new ModsView(");
  if (start < 0) return null;
  const jsonStart = html.indexOf("{", start);
  if (jsonStart < 0) return null;
  let depth = 0, inStr = false, esc = false, end = -1;
  for (let i = jsonStart; i < html.length; i++) {
    const ch = html[i];
    if (inStr) {
      if (esc) esc = false;
      else if (ch === "\\") esc = true;
      else if (ch === '"') inStr = false;
    } else {
      if (ch === '"') inStr = true;
      else if (ch === "{") depth++;
      else if (ch === "}") {
        depth--;
        if (depth === 0) {
          end = i + 1;
          break;
        }
      }
    }
  }
  if (end < 0) return null;
  return JSON.parse(html.slice(jsonStart, end));
}

async function fetchClassModsView(slug) {
  const url = `https://poe2db.tw/us/${encodeURIComponent(slug)}`;
  let lastErr = null;
  for (let attempt = 0; attempt < 3; attempt++) {
    try {
      const resp = await fetch(url, {
        headers: { "User-Agent": USER_AGENT, Accept: "text/html" },
      });
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const html = await resp.text();
      const mv = extractModsViewJson(html);
      if (!mv) throw new Error("ModsView JSON not found");
      return mv;
    } catch (e) {
      lastErr = e;
      await new Promise(r => setTimeout(r, 400 * (attempt + 1)));
    }
  }
  throw new Error(`Failed fetching ${slug}: ${lastErr?.message || lastErr}`);
}

async function runPool(items, concurrency, fn) {
  const results = new Array(items.length);
  let idx = 0;
  async function worker() {
    while (true) {
      const cur = idx++;
      if (cur >= items.length) break;
      results[cur] = await fn(items[cur], cur);
    }
  }
  await Promise.all(Array.from({ length: Math.min(concurrency, items.length) }, worker));
  return results;
}

function genIdToType(genId) {
  const s = String(genId || "");
  if (s === "1") return "Prefix";
  if (s === "2") return "Suffix";
  if (s === "5") return "Corrupted";
  return "";
}

async function main() {
  const t0 = Date.now();
  const tables = [
    ["ModItem.lua", "Item"],
    ["ModJewel.lua", "Jewel"],
    ["ModFlask.lua", "Flask"],
    ["ModCharm.lua", "Charm"],
    ["ModVeiled.lua", "Desecrated"],
    ["ModBloodmarked.lua", "Bloodmarked"],
    ["ModCorrupted.lua", "Corruption"],
  ];

  const allPobMods = [];
  const byTable = new Map();
  for (const [fname, tbl] of tables) {
    const p = path.join(BUNDLE_DATA_DIR, fname);
    if (!fs.existsSync(p)) continue;
    const parsed = parsePob2ModFile(p, tbl);
    byTable.set(tbl, parsed);
    allPobMods.push(...parsed);
  }
  console.log(`Loaded ${allPobMods.length} PoB2 mods across ${byTable.size} tables.`);

  // Build fast lookup indexes per sourceTable
  function buildIndexes(mods) {
    const byAffixLvl = new Map();
    const byNormLvl = new Map();
    const byGroupLvl = new Map();
    for (const m of mods) {
      const k1 = `${m.type}|${m.affixLo}|${m.level}`;
      if (m.affixLo) {
        if (!byAffixLvl.has(k1)) byAffixLvl.set(k1, []);
        byAffixLvl.get(k1).push(m);
      }
      const k2 = `${m.type}|${m.normText}|${m.level}`;
      if (m.normText) {
        if (!byNormLvl.has(k2)) byNormLvl.set(k2, []);
        byNormLvl.get(k2).push(m);
      }
      const k3 = `${m.type}|${m.groupLo}|${m.level}`;
      if (m.groupLo) {
        if (!byGroupLvl.has(k3)) byGroupLvl.set(k3, []);
        byGroupLvl.get(k3).push(m);
      }
    }
    return { byAffixLvl, byNormLvl, byGroupLvl, mods };
  }

  const indexes = new Map();
  for (const [tbl, mods] of byTable.entries()) {
    indexes.set(tbl, buildIndexes(mods));
  }

  console.log(`Fetching ${POE2DB_CLASSES.length} item classes from poe2db.tw...`);
  const fetched = await runPool(POE2DB_CLASSES, 6, async (cls) => {
    try {
      const mv = await fetchClassModsView(cls.slug);
      return { cls, mv, err: null };
    } catch (err) {
      return { cls, mv: null, err: err.message };
    }
  });

  const failures = fetched.filter(x => x.err);
  if (failures.length > 0) {
    console.warn(`Warnings: ${failures.length} pages failed:`, failures.map(f => `${f.cls.slug} (${f.err})`));
  }

  // Observations per modId: Map<modId, { sourceTable, obs: Array<{ key, slotKey, weight, slug }> }>
  const observations = new Map();
  let totalRowsSeen = 0;
  let totalMatched = 0;
  let dummyOneSkipped = 0;
  const dummyOneSamples = [];

  function matchPobMod(row, targetTable, tagSet) {
    const idx = indexes.get(targetTable);
    if (!idx) return null;
    const mType = genIdToType(row.ModGenerationTypeID);
    const lvl = Number(row.Level || 0);
    const nameLo = String(row.Name || "").trim().toLowerCase();
    const normStr = normalizeText(row.str || "");
    const fams = Array.isArray(row.ModFamilyList) ? row.ModFamilyList.map(f => String(f).toLowerCase()) : [];

    const pickBest = (cands) => {
      if (!cands || cands.length === 0) return null;
      // Filter by tag match first
      const tagOk = cands.filter(c => modMatchesClassTags(c, tagSet));
      const pool = tagOk.length > 0 ? tagOk : cands;
      if (pool.length === 1) return pool[0];
      // Narrow by exact normalized text
      const textOk = pool.filter(c => c.normText === normStr);
      if (textOk.length === 1) return textOk[0];
      // Narrow by group/family overlap
      const famOk = (textOk.length > 0 ? textOk : pool).filter(c => fams.includes(c.groupLo));
      if (famOk.length >= 1) return famOk[0];
      // Narrow by affix name
      if (nameLo) {
        const affOk = (textOk.length > 0 ? textOk : pool).filter(c => c.affixLo === nameLo);
        if (affOk.length >= 1) return affOk[0];
      }
      return (textOk.length > 0 ? textOk[0] : pool[0]);
    };

    // 1. Exact (type, normText, level)
    let hit = pickBest(idx.byNormLvl.get(`${mType}|${normStr}|${lvl}`));
    if (hit) return hit;

    // 2. Exact (type, affix, level)
    if (nameLo) {
      hit = pickBest(idx.byAffixLvl.get(`${mType}|${nameLo}|${lvl}`));
      if (hit) return hit;
    }

    // 3. Exact (type, family/group, level)
    for (const f of fams) {
      hit = pickBest(idx.byGroupLvl.get(`${mType}|${f}|${lvl}`));
      if (hit) return hit;
    }

    // 4. For Desecrated/Corrupted where PoB2 may have empty type or level=1
    if (targetTable === "Desecrated" || targetTable === "Corruption" || targetTable === "Bloodmarked") {
      const loose = idx.mods.filter(c =>
        c.normText === normStr &&
        (!mType || !c.type || c.type === mType || targetTable === "Corruption")
      );
      hit = pickBest(loose);
      if (hit) return hit;
    }
    return null;
  }

  for (const { cls, mv } of fetched) {
    if (!mv) continue;
    const tagSet = new Set(cls.tags);
    const normalTable = cls.tableHint || "Item";

    // Detect whether a pool on this page has real empirical weights (max > 1) vs unmeasured dummy-1 weights
    const pools = [
      { arr: mv.normal, targetTable: normalTable },
      { arr: mv.desecrated, targetTable: "Desecrated" },
      { arr: mv.bloodmark, targetTable: "Bloodmarked" },
      { arr: mv.corrupted, targetTable: "Corruption" },
    ];

    for (const { arr, targetTable } of pools) {
      if (!Array.isArray(arr) || arr.length === 0) continue;
      const numericWeights = arr.map(r => Number(r.DropChance)).filter(w => Number.isFinite(w) && w > 0);
      const maxW = numericWeights.length ? Math.max(...numericWeights) : 0;
      // If EVERY row in this pool has weight <= 1, poe2db has no empirical weight for this pool (dummy 1s)
      if (maxW <= 1) continue;

      for (const row of arr) {
        totalRowsSeen++;
        const w = Number(row.DropChance);
        if (!Number.isFinite(w) || w <= 0) continue;
        // Skip sentinel DropChance == 1 inside a 25..1000 empirical pool (unmeasured new mod marker on poe2db!)
        if (w === 1 && maxW >= 50) {
          dummyOneSkipped++;
          if (dummyOneSamples.length < 10) {
            dummyOneSamples.push(`${cls.slug}: ${row.Name || ""} [${row.Level}] ${(row.str || "").replace(/<[^>]+>/g, "").slice(0, 60)}`);
          }
          continue;
        }
        const matched = matchPobMod(row, targetTable, tagSet);
        if (!matched) continue;
        totalMatched++;

        const mKey = matchedWeightKey(matched, tagSet) || cls.primaryTag;
        if (!observations.has(matched.modId)) {
          observations.set(matched.modId, { sourceTable: targetTable, obs: [] });
        }
        observations.get(matched.modId).obs.push({
          weightKey: mKey,
          primaryTag: cls.primaryTag,
          subTag: cls.subTag || null,
          weight: w,
          slug: cls.slug,
        });
      }
    }
  }

  // Compute canonical modal weight + minimal tagOverrides per modId
  const weights = {};
  const tagOverrides = {};
  const coverageByTable = {};

  for (const [modId, rec] of [...observations.entries()].sort((a, b) => a[0].localeCompare(b[0]))) {
    // Modal weight across all observations
    const freq = new Map();
    for (const o of rec.obs) {
      freq.set(o.weight, (freq.get(o.weight) || 0) + 1);
    }
    let modalWeight = rec.obs[0].weight;
    let bestCnt = -1;
    for (const [w, cnt] of freq.entries()) {
      if (cnt > bestCnt || (cnt === bestCnt && w > modalWeight)) {
        bestCnt = cnt;
        modalWeight = w;
      }
    }
    weights[modId] = modalWeight;
    coverageByTable[rec.sourceTable] = (coverageByTable[rec.sourceTable] || 0) + 1;

    // Emit tagOverrides keyed by the exact PoB2 `weightKey` (e.g. str_armour vs str_dex_armour, crossbow, sceptre).
    // Only fall back to primaryTag when weightKey is a coarse umbrella tag (`armour`, `weapon`, `shield`, `default`)
    // AND slot-specific weights genuinely differ.
    const coarseTags = new Set(["default", "armour", "weapon", "one_hand_weapon", "two_hand_weapon", "shield", "jewel", "flask"]);
    const byTag = new Map();
    for (const o of rec.obs) {
      const tk = (o.weightKey && !coarseTags.has(o.weightKey)) ? o.weightKey : o.primaryTag;
      if (!byTag.has(tk)) byTag.set(tk, new Map());
      const m = byTag.get(tk);
      m.set(o.weight, (m.get(o.weight) || 0) + 1);
    }

    const ov = {};
    for (const [tk, wCounts] of [...byTag.entries()].sort((a, b) => a[0].localeCompare(b[0]))) {
      let tagW = modalWeight;
      let tagBest = -1;
      for (const [w, cnt] of wCounts.entries()) {
        if (cnt > tagBest || (cnt === tagBest && w > tagW)) {
          tagBest = cnt;
          tagW = w;
        }
      }
      if (tagW !== modalWeight) {
        ov[tk] = tagW;
      }
    }
    if (Object.keys(ov).length > 0) {
      tagOverrides[modId] = ov;
    }
  }

  // Diagnostic: check which active Item mods were NOT weighted
  const activeItemMods = (byTable.get("Item") || []).filter(m => m.enabledKeys.size > 0);
  const missingItemMods = activeItemMods.filter(m => !weights[m.modId]);
  const missingByGroup = new Map();
  for (const m of missingItemMods) {
    const k = `${m.group || m.modId} (${[...m.enabledKeys].slice(0, 3).join(",")})`;
    missingByGroup.set(k, (missingByGroup.get(k) || 0) + 1);
  }
  const topMissing = [...missingByGroup.entries()].sort((a, b) => b[1] - a[1]).slice(0, 20);

  // Strict sanity assertions before writing
  const sanityErrors = [];
  const check = (cond, msg) => { if (!cond) sanityErrors.push(msg); };
  check(Object.keys(weights).length >= 1000, `Expected >= 1000 weighted mods, got ${Object.keys(weights).length}`);
  check(
    weights["LocalIncreasedPhysicalDamagePercent1"] === 1000 && weights["LocalIncreasedPhysicalDamagePercent8"] === 25,
    `Expected Heavy=1000 & Merciless=25; got Heavy=${weights["LocalIncreasedPhysicalDamagePercent1"]}, Merciless=${weights["LocalIncreasedPhysicalDamagePercent8"]}`
  );
  check(
    weights["LocalAddedPhysicalDamageTwoHand1"] === 1000 && weights["LocalAddedPhysicalDamageTwoHand9"] === 100,
    `Expected 2H Glinting=1000 & Flaring=100; got ${weights["LocalAddedPhysicalDamageTwoHand1"]} / ${weights["LocalAddedPhysicalDamageTwoHand9"]}`
  );
  check(
    weights["Strength1"] === 1000 && tagOverrides["Strength1"]?.crossbow === 500 && tagOverrides["Strength1"]?.str_dex_armour === 500 && !tagOverrides["Strength1"]?.str_armour,
    `Unexpected Strength1 weights: default=${weights["Strength1"]}, overrides=${JSON.stringify(tagOverrides["Strength1"])}`
  );

  const outObj = {
    schemaVersion: 2,
    gamePatch: "1.0.1.1",
    source: "poe2db-empirical-v2",
    updatedAt: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
    notes: "PoE 2 empirical spawn weights (Prohibited Library / Recombinator & trade-normalized community data via poe2db.tw) mapped to PoB2 modIds. Includes Schema v2 per-tag overrides for bases whose weights differ from global defaults.",
    coverage: coverageByTable,
    weights,
    tagOverrides,
  };

  console.log(`\n=== Build Summary (${((Date.now() - t0) / 1000).toFixed(1)}s) ===`);
  console.log(`Rows scanned: ${totalRowsSeen}, matched: ${totalMatched}, dummy-1 skipped: ${dummyOneSkipped}`);
  console.log(`Active ModItem.lua mods: ${activeItemMods.length}, weighted: ${coverageByTable.Item || 0} (${(((coverageByTable.Item || 0) / activeItemMods.length) * 100).toFixed(1)}%)`);
  console.log("Top missing active Item mod groups:\n  " + topMissing.map(([k, n]) => `${k}: ${n}`).join("\n  "));
  console.log("Unique modIds weighted:", Object.keys(weights).length);
  console.log("Coverage by table:", coverageByTable);
  const ovKeys = [...new Set(Object.values(tagOverrides).flatMap(o => Object.keys(o)))].sort();
  console.log("ModIds with tagOverrides:", Object.keys(tagOverrides).length, "override tags:", ovKeys.join(", "));
  console.log("Sample checks:");
  for (const id of [
    "Strength1",
    "IncreasedLife1",
    "IncreasedLife13",
    "LocalIncreasedPhysicalDamagePercent1",
    "LocalIncreasedPhysicalDamagePercent8",
    "LocalAddedPhysicalDamageTwoHand1",
    "LocalAddedPhysicalDamageTwoHand9",
    "FireResist1",
    "FireResist8",
    "JewelAttackSpeed",
  ]) {
    console.log(`  ${id}: default=${weights[id] ?? "NONE"} overrides=${JSON.stringify(tagOverrides[id] || {})}`);
  }

  if (sanityErrors.length > 0) {
    console.error("\nSANITY CHECK FAILED:\n - " + sanityErrors.join("\n - "));
    process.exit(1);
  }

  const serialized = JSON.stringify(outObj, null, 2) + "\n";
  console.log(`Output JSON size: ${(serialized.length / 1024).toFixed(1)} KiB`);

  if (!DRY_RUN) {
    fs.writeFileSync(OUT_PATH, serialized, "utf8");
    console.log(`Wrote ${OUT_PATH}`);
  } else {
    console.log("Dry-run complete (no file written).");
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
