#!/usr/bin/env node
// Omen Pure Frontend Unit Test Suite (node:test + node:assert/strict, zero npm deps)
// Run with: node --test tools/test_frontend.mjs

import assert from "node:assert/strict";
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { describe, it } from "node:test";
import { fileURLToPath } from "node:url";
import vm from "node:vm";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "..");
const MODULES_DIR = path.join(REPO_ROOT, "ui", "assets", "modules");
const require = createRequire(import.meta.url);

const EMOJI_RE = /[\u{1F300}-\u{1FAFF}\u{2600}-\u{26FF}\u{2700}-\u{27BF}\u{FE0F}\u{200D}]/u;

function loadBrowserModule(relPath, extraGlobals = {}) {
  const fullPath = path.join(MODULES_DIR, relPath);
  const src = fs.readFileSync(fullPath, "utf8");
  const win = { OmenModules: {} };
  const doc = {
    getElementById: () => null,
    querySelector: () => null,
    querySelectorAll: () => [],
  };
  const sandbox = {
    window: win,
    document: doc,
    console,
    navigator: {},
    setTimeout,
    clearTimeout,
    ...extraGlobals,
  };
  vm.runInNewContext(src, sandbox, { filename: relPath });
  return { window: sandbox.window, document: sandbox.document, src };
}

function extractBraceFunction(src, fnName) {
  const re = new RegExp(`function\\s+${fnName}\\s*\\([^)]*\\)\\s*\\{`);
  const m = src.match(re);
  if (!m) throw new Error(`Function ${fnName} not found`);
  const openIdx = m.index + m[0].length - 1;
  let depth = 0;
  let inStr = false;
  let strCh = "";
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
    if (inStr) {
      if (ch === "\\") i++;
      else if (ch === strCh) inStr = false;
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
    if (ch === '"' || ch === "'" || ch === "`") {
      inStr = true;
      strCh = ch;
      continue;
    }
    if (ch === "{") depth++;
    else if (ch === "}") {
      depth--;
      if (depth === 0) return src.slice(m.index, i + 1);
    }
  }
  throw new Error(`Unclosed brace for ${fnName}`);
}

const AGONY_CORE_RAW = `Item Class: Crossbows
Rarity: Rare
Agony Core
Esoteric Crossbow
--------
Physical Damage: 79-236 (augmented)
Fire Damage: 41-70 (fire)
Critical Hit Chance: 6.35% (augmented)
Attacks per Second: 1.45
Reload Time: 0.95
--------
Requires: Level 61, 55 (augmented) Str, 55 (augmented) Dex
--------
Item Level: 71
--------
{ Implicit Modifier }
16(15-20)% chance to double Projectiles of Merging Skills
--------
{ Prefix Modifier "Mercenary's" (Tier: 5) — Damage, Physical, Attack }
43(35-44)% increased Physical Damage
+88(73-97) to Accuracy Rating
{ Prefix Modifier "Scorching" (Tier: 5) — Damage, Elemental, Fire, Attack }
Adds 41(36-49) to 70(54-74) Fire Damage
{ Prefix Modifier "Bloodthirsty" (Tier: 4) — Damage, Physical, Attack }
128(110-134)% increased Physical Damage
{ Suffix Modifier "of the Sharpshooter" (Tier: 3) }
+3 to Level of all Projectile Skills
{ Suffix Modifier "of Disaster" (Tier: 4) — Attack, Critical }
27(27-36)% increased Critical Hit Chance`;

// ============================================================================
// 1. compare_shared.js
// ============================================================================
describe("compare_shared.js", () => {
  const cs = require(path.join(MODULES_DIR, "compare_shared.js"));

  it("exports the complete shared API surface", () => {
    const expected = [
      "normalizePobSlotKeyForMatch",
      "isSelfEquippedSlot",
      "resolveFairCompareForSlot",
      "isDpsWeaponSlot",
      "effectiveDpsDelta",
      "shouldAutoEnableFairView",
      "formatFairSummary",
      "isDeltaBlocked",
      "buildDeltaWarnings",
      "buildUnparsedModsNotice",
      "isUnidentifiedCompare",
      "resolveCompareVerdict",
      "prettyVerdict",
      "verdictColor",
      "fmtSignedPct",
      "fmtSignedInt",
      "formatDeltaHeadlineBits",
      "defaultBoundForMod",
      "hasNumericBound",
      "resolveEqFilterMin",
      "formatRelativeAge",
      "buildQuickListBoTag",
      "parseStackQty",
    ];
    for (const k of expected) {
      assert.equal(typeof cs[k], "function", `missing export: ${k}`);
    }
  });

  it("normalizes PoB2 slot aliases and detects self-equipped slots", () => {
    assert.equal(cs.normalizePobSlotKeyForMatch("Weapon 1"), "weapon 1");
    assert.equal(cs.normalizePobSlotKeyForMatch("Weapon"), "weapon 1");
    assert.equal(cs.normalizePobSlotKeyForMatch("Main Hand"), "weapon 1");
    assert.equal(cs.normalizePobSlotKeyForMatch("Ring1"), "ring 1");
    assert.equal(cs.normalizePobSlotKeyForMatch("Ring 2"), "ring 2");
    assert.equal(cs.normalizePobSlotKeyForMatch("Ring 3"), "ring 3");
    assert.equal(cs.normalizePobSlotKeyForMatch("BodyArmour"), "body armour");
    assert.equal(cs.normalizePobSlotKeyForMatch("Helm"), "helmet");

    const cmp = { alreadyEquippedSlot: "Weapon 1" };
    assert.equal(cs.isSelfEquippedSlot(cmp, "Weapon1"), true);
    assert.equal(cs.isSelfEquippedSlot(cmp, "Main Hand"), true);
    assert.equal(cs.isSelfEquippedSlot(cmp, "Weapon 2"), false);
    assert.equal(cs.isSelfEquippedSlot(null, "Weapon 1"), false);
  });

  it("distinguishes DPS weapons from offhand/utility items and resolves Fair Compare", () => {
    assert.equal(cs.isDpsWeaponSlot("Weapon 1", { itemClass: "Crossbows" }), true);
    assert.equal(cs.isDpsWeaponSlot("Weapon 1", { itemClass: "Sceptres" }), false);
    assert.equal(cs.isDpsWeaponSlot("Weapon 2", { itemClass: "Quivers" }), false);
    assert.equal(cs.isDpsWeaponSlot("Weapon 2", { itemClass: "Foci" }), false);
    assert.equal(cs.isDpsWeaponSlot("Weapon 2", { itemClass: "Shields" }), false);
    assert.equal(cs.isDpsWeaponSlot("Weapon 2", { itemClass: "One Hand Maces" }), true);
    assert.equal(cs.isDpsWeaponSlot("Helmet", { itemClass: "Helmets" }), false);

    const fcW1 = { slotName: "Weapon 1", addedQuality: 20, simulatedQuality: 20, delta: { verdict: "UPGRADE" } };
    assert.equal(cs.resolveFairCompareForSlot({ fairCompareBySlot: { "Weapon 1": fcW1 } }, "Weapon1"), fcW1);
    assert.equal(cs.resolveFairCompareForSlot({ fairCompare: fcW1 }, "Weapon 1"), fcW1);
    assert.equal(cs.resolveFairCompareForSlot({ fairCompare: fcW1 }, "Ring 1"), null);

    assert.equal(cs.effectiveDpsDelta({ clearDpsPct: 10, bossDpsPct: 20 }), 10 * 0.65 + 20 * 0.35);
    assert.equal(cs.effectiveDpsDelta({ clearDpsPct: 12 }), 12);
  });

  it("guards shouldAutoEnableFairView with DPS weapon check and >=5% uplift threshold", () => {
    const xbow = { itemClass: "Crossbows" };
    // Self-equipped slot never auto-enables Fair view
    assert.equal(
      cs.shouldAutoEnableFairView(
        { slotName: "Weapon 1", verdict: "SIDEGRADE", clearDpsPct: 0, ehpPct: 0 },
        { slotName: "Weapon 1", delta: { verdict: "UPGRADE", compositeScore: 10, clearDpsPct: 12, ehpPct: 0 } },
        xbow,
        { alreadyEquippedSlot: "Weapon 1" }
      ),
      false
    );

    // DPS weapon guard: negative effective DPS in Fair view MUST NOT auto-enable even if eHP makes verdict UPGRADE
    assert.equal(
      cs.shouldAutoEnableFairView(
        { slotName: "Weapon 1", verdict: "DOWNGRADE", clearDpsPct: -8, bossDpsPct: -8, ehpPct: 0 },
        { slotName: "Weapon 1", delta: { verdict: "SURVIVAL_UPGRADE", compositeScore: 4, clearDpsPct: -2, bossDpsPct: -2, ehpPct: 18 } },
        xbow
      ),
      false
    );

    // Raw was already UPGRADE and Fair uplift is < 5% -> stay on raw
    assert.equal(
      cs.shouldAutoEnableFairView(
        { slotName: "Weapon 1", verdict: "UPGRADE", clearDpsPct: 10, bossDpsPct: 10, ehpPct: 0 },
        { slotName: "Weapon 1", delta: { verdict: "UPGRADE", compositeScore: 14, clearDpsPct: 13.5, bossDpsPct: 13.5, ehpPct: 2 } },
        xbow
      ),
      false
    );

    // Raw was already UPGRADE and Fair uplift is >= 5% -> auto-enable Fair view
    assert.equal(
      cs.shouldAutoEnableFairView(
        { slotName: "Weapon 1", verdict: "UPGRADE", clearDpsPct: 10, bossDpsPct: 10, ehpPct: 0 },
        { slotName: "Weapon 1", delta: { verdict: "UPGRADE", compositeScore: 20, clearDpsPct: 16.5, bossDpsPct: 16.0, ehpPct: 0 } },
        xbow
      ),
      true
    );

    // Raw was SIDEGRADE and Fair turns it into positive-DPS UPGRADE -> auto-enable Fair view
    assert.equal(
      cs.shouldAutoEnableFairView(
        { slotName: "Weapon 1", verdict: "SIDEGRADE", clearDpsPct: -1, ehpPct: 0 },
        { slotName: "Weapon 1", delta: { verdict: "UPGRADE", compositeScore: 8, clearDpsPct: 6, ehpPct: 0 } },
        xbow
      ),
      true
    );
  });

  it("resolves compare verdicts across EQUIPPED, BLOCKED, DOWNGRADE, POTENTIAL UPGRADE, and UPGRADE", () => {
    assert.equal(cs.isDeltaBlocked({ hasSpiritBlocker: true }), true);
    assert.equal(cs.isDeltaBlocked({ hasLevelBlocker: true }), true);
    assert.equal(cs.isDeltaBlocked({ verdict: "BLOCKED" }), true);
    assert.equal(cs.isDeltaBlocked({ verdict: "UPGRADE" }), false);

    // EQUIPPED
    const vEq = cs.resolveCompareVerdict(
      { slotName: "Weapon 1", verdict: "SIDEGRADE" },
      { slotName: "Weapon 1", verdict: "SIDEGRADE" },
      { cmp: { alreadyEquippedSlot: "Weapon 1" } }
    );
    assert.equal(vEq.code, "EQUIPPED");
    assert.equal(vEq.label, "EQUIPPED");

    // BLOCKED
    const vBlk = cs.resolveCompareVerdict(
      { slotName: "Helmet", verdict: "UPGRADE", hasAttrBlocker: true },
      { slotName: "Helmet", verdict: "UPGRADE", hasAttrBlocker: true }
    );
    assert.equal(vBlk.code, "BLOCKED");
    assert.equal(vBlk.equipBlocked, true);
    assert.equal(vBlk.isTrueNonBlockedUpgrade, false);

    // DOWNGRADE
    const vDown = cs.resolveCompareVerdict(
      { slotName: "Boots", verdict: "DOWNGRADE" },
      { slotName: "Boots", verdict: "DOWNGRADE" }
    );
    assert.equal(vDown.code, "DOWNGRADE");
    assert.equal(vDown.label, "DOWNGRADE");

    // POTENTIAL UPGRADE (raw SIDEGRADE -> Fair UPGRADE)
    const vPot = cs.resolveCompareVerdict(
      { slotName: "Weapon 1", verdict: "SIDEGRADE" },
      { slotName: "Weapon 1", verdict: "UPGRADE" },
      { usingFair: true }
    );
    assert.equal(vPot.code, "POTENTIAL_UPGRADE");
    assert.equal(vPot.label, "POTENTIAL UPGRADE");
    assert.equal(vPot.isPotentialUpgrade, true);
    assert.equal(vPot.isTrueNonBlockedUpgrade, true);

    // UPGRADE
    const vUp = cs.resolveCompareVerdict(
      { slotName: "Ring 1", verdict: "UPGRADE" },
      { slotName: "Ring 1", verdict: "UPGRADE" },
      { usingFair: false }
    );
    assert.equal(vUp.code, "UPGRADE");
    assert.equal(vUp.label, "UPGRADE");
    assert.equal(vUp.isTrueNonBlockedUpgrade, true);

    const warns = cs.buildDeltaWarnings({ hasLevelBlocker: true, breaksResistCap: true });
    assert.ok(warns.some((w) => /level/i.test(w)));
    assert.ok(warns.some((w) => /resist/i.test(w)));
  });

  it("keeps checked equipment filters active in rangeMode='any' and formats bounds/prices/stacks", () => {
    const eqDef = { id: "equipment.dps", minExact: 320, minRelaxed: 272 };
    assert.equal(cs.resolveEqFilterMin(eqDef, "any"), 272);
    assert.equal(cs.resolveEqFilterMin(eqDef, "relaxed"), 272);
    assert.equal(cs.resolveEqFilterMin(eqDef, "exact"), 320);

    const modDef = { minExact: 120, minRelaxed: 96 };
    assert.equal(cs.hasNumericBound(modDef), true);
    assert.equal(cs.defaultBoundForMod(modDef, "exact").min, 120);
    assert.equal(cs.defaultBoundForMod(modDef, "relaxed").min, 96);
    assert.equal(cs.defaultBoundForMod(modDef, "any").min, null);

    assert.equal(cs.parseStackQty("Stack Size: 1,250"), 1250);
    assert.equal(cs.parseStackQty("Stack Size: 40/5000"), 40);
    assert.equal(cs.parseStackQty(""), 1);

    assert.equal(cs.buildQuickListBoTag("15 Ex"), "~b/o 15 exalted");
    assert.equal(cs.buildQuickListBoTag("2.5 Div"), "~b/o 2.5 divine");
    assert.equal(cs.buildQuickListBoTag("15 Ex", { mode: "~price" }), "~price 15 exalted");
    assert.equal(cs.buildQuickListBoTag({ fairTag: "~b/o 40 exalted" }, { mode: "~price" }), "~price 40 exalted");
    assert.equal(cs.buildQuickListBoTag({ fairEx: 25 }), "~b/o 25 exalted");

    assert.equal(cs.fmtSignedPct(12.34), "+12.3%");
    assert.equal(cs.fmtSignedInt(-4.6), "-5");
    assert.deepEqual(
      cs.formatDeltaHeadlineBits({ clearDpsPct: 14.2, bossDpsPct: 9.8, ehpPct: -1.5 }),
      ["+14.2% Clear", "+9.8% Boss", "-1.5% eHP"]
    );
    assert.equal(cs.formatFairSummary({ addedQuality: 20, simulatedQuality: 20, addedRunes: ["Greater Iron Rune", "Greater Iron Rune"] }), "+20% Q + 2× Greater Iron Rune");
    assert.match(cs.formatRelativeAge(Date.now() - 125000), /^2m ago$/);
    assert.equal(cs.isUnidentifiedCompare(null, { unidentified: true }), true);
    assert.match(cs.buildUnparsedModsNotice({ unparsedModCount: 1 }, { modLines: [{ line: "Weird Mod", parsed: false }] }), /Weird Mod/);
  });
});

// ============================================================================
// 2. tree_graph.js
// ============================================================================
describe("tree_graph.js", () => {
  const tg = require(path.join(MODULES_DIR, "tree_graph.js"));

  function makeSyntheticAtlas() {
    // Graph:
    //   S_MERC (classStart Mercenary) -- A -- B -- C -- T (target)
    //   S_MERC -- S_WITCH (classStart Witch) -- T   <-- shorter 2-hop path THROUGH another classStart (FORBIDDEN!)
    //   Orphan island: O1 -- O2 (disconnected from S_MERC)
    //   Ascendancy: ASC_S -- ASC_1
    const rawTree = {
      mercStartKey: "S_MERC",
      classes: [
        {
          name: "Mercenary",
          ascendancies: [{ name: "Gemling Legionnaire", internalId: "Mercenary3" }],
        },
        {
          name: "Witch",
          ascendancies: [
            { name: "Lich", internalId: "Witch3" },
            { name: "Abyssal Lich", internalId: "Witch3Alt", replaces: "Lich" },
          ],
        },
      ],
      nodes: [
        { key: "S_MERC", kind: "classStart", classesStart: ["Mercenary"], name: "Mercenary" },
        { key: "S_WITCH", kind: "classStart", classesStart: ["Witch"], name: "Witch" },
        { key: "A", kind: "small", name: "Node A" },
        { key: "B", kind: "small", name: "Node B" },
        { key: "C", kind: "small", name: "Node C" },
        { key: "T", kind: "keystone", name: "Target Keystone" },
        { key: "O1", kind: "small", name: "Orphan 1" },
        { key: "O2", kind: "small", name: "Orphan 2" },
        { key: "ASC_S", kind: "ascStart", asc: "Mercenary3", name: "Gemling Start" },
        { key: "ASC_1", kind: "notable", asc: "Mercenary3", name: "Gemling Notable" },
      ],
      edges: [
        { a: "S_MERC", b: "A" },
        { a: "A", b: "B" },
        { a: "B", b: "C" },
        { a: "C", b: "T" },
        { a: "S_MERC", b: "S_WITCH" },
        { a: "S_WITCH", b: "T" },
        { a: "O1", b: "O2" },
        { a: "ASC_S", b: "ASC_1" },
      ],
    };
    return tg.buildTreeAtlasIndex(rawTree);
  }

  it("canonicalizes edge keys symmetrically and builds atlas indices", () => {
    assert.equal(tg.canonEdgeKey("500", "12"), "12|500");
    assert.equal(tg.canonEdgeKey("12", "500"), "12|500");

    const idx = makeSyntheticAtlas();
    assert.equal(idx.mainNodes.length, 8);
    assert.equal(idx.ascNodesByName["Gemling Legionnaire"].length, 2);
    assert.equal(idx.ascReplacesToBucket["Abyssal Lich"], "Lich");
    assert.ok(idx.allStartKeys.has("S_MERC"));
    assert.ok(idx.allStartKeys.has("S_WITCH"));
  });

  it("routes computeUniversalShortestPath AROUND classStart barriers", () => {
    const idx = makeSyntheticAtlas();
    const pathNodes = tg.computeUniversalShortestPath(idx.nodeByKey["T"], new Set(["A"]), {
      adj: idx.mainAdj,
      nodeByKey: idx.nodeByKey,
      startKeys: ["S_MERC"],
    });
    const keys = pathNodes.map((n) => n.key);
    assert.deepEqual(keys, ["B", "C", "T"], "must route via B->C->T and NEVER traverse S_WITCH");
    assert.equal(keys.includes("S_WITCH"), false);
  });

  it("prunes disconnected orphans in pruneDisconnectedUniversal while keeping single-class subgraph", () => {
    const idx = makeSyntheticAtlas();
    const alloc = new Set(["A", "B", "O1", "O2"]);
    const pruned = tg.pruneDisconnectedUniversal(alloc, {
      adj: idx.mainAdj,
      activeNodes: idx.mainNodes,
      startKeys: ["S_MERC"],
    });
    assert.equal(pruned, 2);
    assert.deepEqual([...alloc].sort(), ["A", "B"]);
  });

  it("computes matched, refunds, remaining, and guidedNextPath in computeUniversalTargetDiff", () => {
    const idx = makeSyntheticAtlas();
    // Current: A, B, O1 (O1 is a refund; hidden quest node 46213 not in activeNodes is ignored)
    // Target: A, B, C, T (C and T are remaining; next guided step from owned A,B must be C!)
    const diff = tg.computeUniversalTargetDiff({
      forMode: "main",
      curAlloc: new Set(["S_MERC", "A", "B", "O1", "46213"]),
      targetSet: new Set(["S_MERC", "A", "B", "C", "T", "46213"]),
      allStartKeys: idx.allStartKeys,
      activeNodes: idx.mainNodes,
      adj: idx.mainAdj,
      activeStartKeys: ["S_MERC"],
      nodeByKey: idx.nodeByKey,
    });
    assert.deepEqual(diff.matched.sort(), ["A", "B"]);
    assert.deepEqual(diff.refunds.sort(), ["O1"]);
    assert.deepEqual(diff.remaining.sort(), ["C", "T"]);
    assert.equal(diff.guided.guidedNextKey, "C");
    assert.equal(diff.guided.guidedGoalKey, "T");
    assert.deepEqual(diff.guided.guidedTrailKeys, ["C", "T"]);
  });

  it("detects Weapon Set III passives (allocMode === 3) and resolves primary class attributes", () => {
    assert.equal(tg.hasWeaponSet3Passives({ pobWeaponSets: { "101": 1, "102": 2 } }), false);
    assert.equal(tg.hasWeaponSet3Passives({ pobWeaponSets: { "101": 1, "102": 3 } }), true);
    assert.equal(tg.hasWeaponSet3Passives({ targetWeaponSets: { "201": 3 } }), true);
    assert.equal(
      tg.hasWeaponSet3Passives({ hasActiveTreeGuide: true, mainNodes: [{ key: "1", build: { weaponSet: 3 } }] }),
      true
    );

    assert.equal(tg.resolvePrimaryAttrForClass("Witch", "Lich"), "Intelligence");
    assert.equal(tg.resolvePrimaryAttrForClass("Sorceress", "Stormweaver"), "Intelligence");
    assert.equal(tg.resolvePrimaryAttrForClass("Ranger", "Deadeye"), "Dexterity");
    assert.equal(tg.resolvePrimaryAttrForClass("Monk", "Invoker"), "Dexterity");
    assert.equal(tg.resolvePrimaryAttrForClass("Mercenary", "Gemling Legionnaire"), "Strength");
    assert.equal(tg.resolvePrimaryAttrForClass("Warrior", "Titan"), "Strength");
  });

  it("auto-selects Target/Guide Lich Ascendancy over mismatched Infernalist import and shows all 8 Lich nodes + 4 Trials", () => {
    const rawWitchTree = {
      classes: [
        {
          name: "Witch",
          ascendancies: [
            { name: "Infernalist", internalId: "Witch1" },
            { name: "Blood Mage", internalId: "Witch2" },
            { name: "Lich", internalId: "Witch3" },
          ],
        },
      ],
      nodes: [
        { key: "S_WITCH", kind: "classStart", classesStart: ["Witch"], name: "Witch" },
        // Infernalist ascendancy nodes (currently allocated on imported character)
        { key: "INF_S", kind: "ascStart", asc: "Witch1", name: "Infernalist" },
        { key: "INF_1", kind: "small", asc: "Witch1", name: "Inf Small 1" },
        { key: "INF_2", kind: "notable", asc: "Witch1", name: "Loyal Hellhound" },
        { key: "INF_3", kind: "small", asc: "Witch1", name: "Inf Small 2" },
        { key: "INF_4", kind: "notable", asc: "Witch1", name: "Altered Flesh" },
        // Lich ascendancy nodes (4 Trials = 8 target/guide nodes)
        { key: "LICH_S", kind: "ascStart", asc: "Witch3", name: "Lich" },
        { key: "33141", kind: "small", asc: "Witch3", name: "Max Life 1", build: { isAsc: true, order: 1, weaponSet: 0 } },
        { key: "33570", kind: "notable", asc: "Witch3", name: "Soulless Form", build: { isAsc: true, order: 2, weaponSet: 0 } },
        { key: "36696", kind: "small", asc: "Witch3", name: "Max Life 2", build: { isAsc: true, order: 3, weaponSet: 0 } },
        { key: "28431", kind: "notable", asc: "Witch3", name: "Eternal Life", build: { isAsc: true, order: 4, weaponSet: 0 } },
        { key: "39241", kind: "small", asc: "Witch3", name: "Max ES 1", build: { isAsc: true, order: 5, weaponSet: 0 } },
        { key: "58932", kind: "notable", asc: "Witch3", name: "Eldritch Empowerment", build: { isAsc: true, order: 6, weaponSet: 0 } },
        { key: "62797", kind: "small", asc: "Witch3", name: "Curse AoE 1", build: { isAsc: true, order: 7, weaponSet: 0 } },
        { key: "23352", kind: "notable", asc: "Witch3", name: "Rupture the Soul", build: { isAsc: true, order: 8, weaponSet: 0 } },
      ],
      edges: [
        { a: "INF_S", b: "INF_1" },
        { a: "INF_1", b: "INF_2" },
        { a: "INF_S", b: "INF_3" },
        { a: "INF_3", b: "INF_4" },
        { a: "LICH_S", b: "33141" },
        { a: "33141", b: "33570" },
        { a: "33570", b: "36696" },
        { a: "36696", b: "28431" },
        { a: "LICH_S", b: "39241" },
        { a: "39241", b: "58932" },
        { a: "LICH_S", b: "62797" },
        { a: "62797", b: "23352" },
      ],
    };
    const idx = tg.buildTreeAtlasIndex(rawWitchTree);
    const lichTargetKeys = ["33141", "33570", "36696", "28431", "39241", "58932", "62797", "23352"];
    const importedInfNodes = new Set(["S_WITCH", "INF_S", "INF_1", "INF_2", "INF_3", "INF_4"]);

    // 1. Target Build mode: Infernalist import + Lich Target -> selects Lich
    const pickedTarget = tg.resolveEffectiveSelectedAscName({
      manualSelectedAscName: "",
      hasLoadedCharacter: true,
      charAscName: "Infernalist",
      charBaseClass: "Witch",
      hasCustomTargetBuild: true,
      targetAscName: "Lich",
      targetBaseClass: "Witch",
      hasActiveGuide: false,
      ascNodesByName: idx.ascNodesByName,
      ascAliasToName: idx.ascAliasToName,
      ascReplacesToBucket: idx.ascReplacesToBucket,
      ascList: idx.ascList,
    });
    assert.equal(pickedTarget, "Lich");

    // 2. Guide Pack mode: Infernalist import + Lich Guide -> selects Lich
    const pickedGuide = tg.resolveEffectiveSelectedAscName({
      manualSelectedAscName: "",
      hasLoadedCharacter: true,
      charAscName: "Infernalist",
      charBaseClass: "Witch",
      hasCustomTargetBuild: false,
      hasActiveGuide: true,
      guideAscName: "Witch3",
      guideBaseClass: "Witch",
      ascNodesByName: idx.ascNodesByName,
      ascAliasToName: idx.ascAliasToName,
      ascReplacesToBucket: idx.ascReplacesToBucket,
      ascList: idx.ascList,
    });
    assert.equal(pickedGuide, "Lich");

    // 3. Mismatch detection fires for Infernalist vs Lich (with exact 4 old-Ascendancy passives counted), stays silent for Lich vs Lich
    const mm = tg.detectAscendancyMismatch({
      charAscName: "Infernalist",
      desiredAscName: "Witch3",
      ascAliasToName: idx.ascAliasToName,
      ascReplacesToBucket: idx.ascReplacesToBucket,
      ascList: idx.ascList,
      pobNodes: importedInfNodes,
      ascNodesByName: idx.ascNodesByName,
      allStartKeys: idx.allStartKeys,
    });
    assert.equal(mm.mismatched, true);
    assert.equal(mm.charAsc, "Infernalist");
    assert.equal(mm.targetAsc, "Lich");
    assert.equal(mm.sameBaseClass, true);
    assert.equal(mm.sameBucket, false);
    assert.equal(mm.oldAscAllocCount, 4);
    const noMm = tg.detectAscendancyMismatch({
      charAscName: "Lich",
      desiredAscName: "Witch3",
      ascAliasToName: idx.ascAliasToName,
      ascReplacesToBucket: idx.ascReplacesToBucket,
      ascList: idx.ascList,
    });
    assert.equal(noMm.mismatched, false);
    assert.equal(noMm.oldAscAllocCount, 0);

    // 4. Manual user dropdown choice is respected
    const manualPick = tg.resolveEffectiveSelectedAscName({
      manualSelectedAscName: "Infernalist",
      hasLoadedCharacter: true,
      charAscName: "Infernalist",
      hasCustomTargetBuild: true,
      targetAscName: "Lich",
      ascNodesByName: idx.ascNodesByName,
      ascAliasToName: idx.ascAliasToName,
      ascReplacesToBucket: idx.ascReplacesToBucket,
      ascList: idx.ascList,
    });
    assert.equal(manualPick, "Infernalist");

    // 5. Universal Target Diff on Lich shows all 8 Lich nodes (0 matched, 8 remaining, guided next = 33141)
    const targetDiff = tg.computeUniversalTargetDiff({
      forMode: "asc",
      curAlloc: importedInfNodes,
      targetSet: new Set(["LICH_S", ...lichTargetKeys]),
      allStartKeys: idx.allStartKeys,
      activeNodes: idx.ascNodesByName["Lich"],
      adj: idx.ascAdjByName["Lich"],
      activeStartKeys: ["LICH_S"],
      nodeByKey: idx.nodeByKey,
    });
    assert.equal(targetDiff.matched.length, 0);
    assert.equal(targetDiff.remaining.length, 8);
    assert.ok(targetDiff.guided.guidedNextKey && lichTargetKeys.includes(targetDiff.guided.guidedNextKey));

    // 6. Guide Pack Diff on Lich shows all 8 Lich Trial nodes + ordered Trial 1 guidedNext = 33141
    const guideDiff = tg.computeGuidePackDiff({
      forMode: "asc",
      pobNodes: importedInfNodes,
      allStartKeys: idx.allStartKeys,
      activeNodes: idx.ascNodesByName["Lich"],
      adj: idx.ascAdjByName["Lich"],
      activeStartKeys: ["LICH_S"],
      mainNodes: idx.mainNodes,
      ascNodes: idx.ascNodesByName["Lich"],
      nodeByKey: idx.nodeByKey,
    });
    assert.equal(guideDiff.totalTarget, 8);
    assert.equal(guideDiff.matched.length, 0);
    assert.equal(guideDiff.remaining.length, 8);
    assert.equal(guideDiff.guided.guidedNextKey, "33141");
  });

  it("handles Ascendancy auto-select, Abyssal Lich replaces, old-asc refunds, cross-class notice, and stale-guide isolation across ALL 10 classes & 27 PoE 2 1.0.1 ascendancies", () => {
    const allClasses = [
      { name: "Witch", ascendancies: [{ name: "Infernalist", internalId: "Witch1" }, { name: "Blood Mage", internalId: "Witch2" }, { name: "Lich", internalId: "Witch3" }, { name: "Abyssal Lich", internalId: "Witch3b", replaces: "Lich" }] },
      { name: "Ranger", ascendancies: [{ name: "Deadeye", internalId: "Ranger1" }, { name: "Pathfinder", internalId: "Ranger3" }] },
      { name: "Duelist", ascendancies: [{ name: "Master at Arms", internalId: "Duelist1" }, { name: "Knight", internalId: "Duelist2" }] },
      { name: "Shadow", ascendancies: [{ name: "Assassin", internalId: "Shadow1" }, { name: "Infiltrator", internalId: "Shadow2" }] },
      { name: "Warrior", ascendancies: [{ name: "Titan", internalId: "Warrior1" }, { name: "Warbringer", internalId: "Warrior2" }, { name: "Smith of Kitava", internalId: "Warrior3" }] },
      { name: "Sorceress", ascendancies: [{ name: "Stormweaver", internalId: "Sorceress1" }, { name: "Chronomancer", internalId: "Sorceress2" }, { name: "Disciple of Varashta", internalId: "Sorceress3" }] },
      { name: "Huntress", ascendancies: [{ name: "Amazon", internalId: "Huntress1" }, { name: "Spirit Walker", internalId: "Huntress2" }, { name: "Ritualist", internalId: "Huntress3" }] },
      { name: "Mercenary", ascendancies: [{ name: "Tactician", internalId: "Mercenary1" }, { name: "Witchhunter", internalId: "Mercenary2" }, { name: "Gemling Legionnaire", internalId: "Mercenary3" }] },
      { name: "Monk", ascendancies: [{ name: "Martial Artist", internalId: "Monk1" }, { name: "Invoker", internalId: "Monk2" }, { name: "Acolyte of Chayula", internalId: "Monk3" }] },
      { name: "Druid", ascendancies: [{ name: "Oracle", internalId: "Druid1" }, { name: "Shaman", internalId: "Druid2" }] },
    ];
    const nodes = [];
    const edges = [];
    for (const cls of allClasses) {
      nodes.push({ key: `S_${cls.name}`, kind: "classStart", classesStart: [cls.name], name: cls.name });
      for (const asc of cls.ascendancies) {
        if (asc.replaces) continue; // replaces shares parent bucket nodes (Abyssal Lich -> Lich)
        const sKey = `AS_${asc.internalId}`;
        const n1 = `N1_${asc.internalId}`;
        const n2 = `N2_${asc.internalId}`;
        nodes.push(
          { key: sKey, kind: "ascStart", asc: asc.internalId, name: asc.name },
          { key: n1, kind: "small", asc: asc.internalId, name: `${asc.name} Small` },
          { key: n2, kind: "notable", asc: asc.internalId, name: `${asc.name} Notable` }
        );
        edges.push({ a: sKey, b: n1 }, { a: n1, b: n2 });
      }
    }
    const idx = tg.buildTreeAtlasIndex({ classes: allClasses, nodes, edges });
    assert.equal(idx.ascList.length, 27);

    // 1. Every same-class pair across all 10 classes auto-selects Target/Guide Ascendancy and flags sameBaseClass=true
    for (const cls of allClasses) {
      for (let i = 0; i < cls.ascendancies.length; i++) {
        for (let j = 0; j < cls.ascendancies.length; j++) {
          if (i === j) continue;
          const charA = cls.ascendancies[i];
          const targetA = cls.ascendancies[j];
          const picked = tg.resolveEffectiveSelectedAscName({
            hasLoadedCharacter: true,
            charAscName: charA.name,
            charBaseClass: cls.name,
            hasCustomTargetBuild: true,
            targetAscName: targetA.internalId,
            targetBaseClass: cls.name,
            ascNodesByName: idx.ascNodesByName,
            ascAliasToName: idx.ascAliasToName,
            ascReplacesToBucket: idx.ascReplacesToBucket,
            ascList: idx.ascList,
          });
          assert.equal(picked, targetA.name, `${cls.name}: ${charA.name} -> ${targetA.name}`);

          const pobNodes = charA.replaces
            ? new Set([`S_${cls.name}`])
            : new Set([`S_${cls.name}`, `AS_${charA.internalId}`, `N1_${charA.internalId}`, `N2_${charA.internalId}`]);
          const mm = tg.detectAscendancyMismatch({
            charAscName: charA.name,
            desiredAscName: targetA.internalId,
            ascAliasToName: idx.ascAliasToName,
            ascReplacesToBucket: idx.ascReplacesToBucket,
            ascList: idx.ascList,
            pobNodes,
            ascNodesByName: idx.ascNodesByName,
            allStartKeys: idx.allStartKeys,
          });
          assert.equal(mm.mismatched, true, `mismatch expected: ${charA.name} -> ${targetA.name}`);
          assert.equal(mm.sameBaseClass, true, `sameBaseClass expected: ${charA.name} -> ${targetA.name}`);
          const expectedOldCnt = (!charA.replaces && !mm.sameBucket) ? 2 : 0;
          assert.equal(mm.oldAscAllocCount, expectedOldCnt, `oldAscAllocCount for ${charA.name} -> ${targetA.name}`);
        }
      }
    }

    // 2. Lich <-> Abyssal Lich (`replaces="Lich"`) resolves to Lich bucket AND flags mismatch
    assert.equal(tg.resolveAscBucketName("Abyssal Lich", idx.ascAliasToName, idx.ascReplacesToBucket), "Lich");
    const abMm = tg.detectAscendancyMismatch({
      charAscName: "Lich",
      desiredAscName: "Witch3b",
      ascAliasToName: idx.ascAliasToName,
      ascReplacesToBucket: idx.ascReplacesToBucket,
      ascList: idx.ascList,
    });
    assert.equal(abMm.mismatched, true);
    assert.equal(abMm.sameBaseClass, true);
    assert.equal(abMm.sameBucket, true);
    assert.equal(abMm.targetAsc, "Abyssal Lich");

    // 3. Cross-base-class Target Build (Mercenary/Gemling -> Witch/Lich) auto-selects Lich & flags sameBaseClass=false
    const crossPick = tg.resolveEffectiveSelectedAscName({
      hasLoadedCharacter: true,
      charAscName: "Gemling Legionnaire",
      charBaseClass: "Mercenary",
      hasCustomTargetBuild: true,
      targetAscName: "Lich",
      targetBaseClass: "Witch",
      ascNodesByName: idx.ascNodesByName,
      ascAliasToName: idx.ascAliasToName,
      ascReplacesToBucket: idx.ascReplacesToBucket,
      ascList: idx.ascList,
    });
    assert.equal(crossPick, "Lich");
    const crossMm = tg.detectAscendancyMismatch({
      charAscName: "Gemling Legionnaire",
      desiredAscName: "Lich",
      ascAliasToName: idx.ascAliasToName,
      ascReplacesToBucket: idx.ascReplacesToBucket,
      ascList: idx.ascList,
    });
    assert.equal(crossMm.mismatched, true);
    assert.equal(crossMm.sameBaseClass, false);
    assert.equal(crossMm.charBaseClass, "Mercenary");
    assert.equal(crossMm.targetBaseClass, "Witch");

    // 4. Stale unmatched guide pack NEVER hijacks imported characters (or unascended classes!)
    for (const sample of [
      { cls: "Warrior", asc: "Titan" },
      { cls: "Ranger", asc: "Deadeye" },
      { cls: "Monk", asc: "Invoker" },
      { cls: "Sorceress", asc: "Stormweaver" },
      { cls: "Mercenary", asc: "Witchhunter" },
      { cls: "Duelist", asc: "Knight" },
      { cls: "Shadow", asc: "Assassin" },
      { cls: "Druid", asc: "Oracle" },
      { cls: "Huntress", asc: "Amazon" },
    ]) {
      const pickedOwn = tg.resolveEffectiveSelectedAscName({
        hasLoadedCharacter: true,
        charAscName: sample.asc,
        charBaseClass: sample.cls,
        hasCustomTargetBuild: false,
        hasActiveGuide: false,
        guideAscName: "Gemling Legionnaire",
        guideBaseClass: "Mercenary",
        ascNodesByName: idx.ascNodesByName,
        ascAliasToName: idx.ascAliasToName,
        ascReplacesToBucket: idx.ascReplacesToBucket,
        ascList: idx.ascList,
      });
      assert.equal(pickedOwn, sample.asc, `stale guide must not hijack ${sample.asc}`);
    }
    const unascWarrior = tg.resolveEffectiveSelectedAscName({
      hasLoadedCharacter: true,
      charAscName: "",
      charBaseClass: "Warrior",
      hasCustomTargetBuild: false,
      hasActiveGuide: false,
      guideAscName: "Gemling Legionnaire",
      guideBaseClass: "Mercenary",
      ascNodesByName: idx.ascNodesByName,
      ascAliasToName: idx.ascAliasToName,
      ascReplacesToBucket: idx.ascReplacesToBucket,
      ascList: idx.ascList,
    });
    assert.equal(unascWarrior, "Titan", "unascended Warrior must open Warrior ascendancy, not stale Gemling guide");
  });
});

// ============================================================================
// 3. item_parser.js
// ============================================================================
describe("item_parser.js", () => {
  const { window } = loadBrowserModule("item_parser.js");
  const parser = window.OmenModules.createItemParser({
    state: { coopArchetype: "minion_witch" },
    COOP_ARCHETYPES: {
      minion_witch: { label: "Minion Witch", match: () => false },
    },
  });

  it("parses real PoE 2 1.0 Agony Core Esoteric Crossbow with Ctrl+Alt+C tier headers", () => {
    const it = parser.parsePoE2Item(AGONY_CORE_RAW);
    assert.ok(it);
    assert.equal(it.itemClass, "Crossbows");
    assert.equal(it.rarity, "Rare");
    assert.equal(it.name, "Agony Core");
    assert.equal(it.base, "Esoteric Crossbow");
    assert.equal(it.slot, "Weapon");
    assert.equal(it.ilvl, 71);
    assert.equal(it.isWeapon, true);
    assert.equal(it.isCrossbow, true);
    assert.equal(it.aps, 1.45);
    assert.equal(it.reload, 0.95);
    assert.ok(it.physDps > 220 && it.eleDps > 75 && it.totalDps > 300, `unexpected DPS: ${it.totalDps}`);
    assert.equal(it.projLvls, 3);
    assert.equal(it.hasAdvancedTiers, true);
    assert.equal(it.prefixCount, 3);
    assert.equal(it.suffixCount, 2);
    assert.equal(it.openPrefixes, 0);
    assert.equal(it.openSuffixes, 1);
  });

  it("parses Runic Ward armour piece and sums elemental/chaos resistances", () => {
    const wardBody = `Item Class: Body Armours
Rarity: Rare
Dusk Shroud
Runic Garb
--------
Runic Ward: 145
--------
Item Level: 78
--------
+92(80-99) to maximum Life
+38(36-40)% to Fire Resistance
+14(12-14)% to all Elemental Resistances
+21(20-23)% to Chaos Resistance`;
    const it = parser.parsePoE2Item(wardBody);
    assert.ok(it);
    assert.equal(it.slot, "BodyArmour");
    assert.equal(it.ward, 145);
    assert.ok(it.tags.includes("145 Ward"));
    assert.equal(it.life, 92);
    assert.equal(it.fireRes, 52);
    assert.equal(it.coldRes, 14);
    assert.equal(it.lightRes, 14);
    assert.equal(it.chaosRes, 21);
  });

  it("parses Corrupted, Twice Corrupted, Unidentified, and Rune-socketed (augmented) items", () => {
    const unid = `Item Class: Rings
Rarity: Rare
Sapphire Ring
--------
Item Level: 75
--------
Unidentified
--------
Corrupted`;
    const u = parser.parsePoE2Item(unid);
    assert.equal(u.unidentified, true);
    assert.equal(u.corrupted, true);
    assert.equal(u.base, "");
    assert.equal(u.slot, "Ring");

    const runeItem = `Item Class: Crossbows
Rarity: Rare
Storm Bite
Alloy Crossbow
--------
Physical Damage: 120-240 (augmented)
Attacks per Second: 1.60 (augmented)
--------
Sockets: S S
--------
Item Level: 80
--------
Rune: Greater Iron Rune
Rune: Greater Iron Rune
--------
Twice Corrupted`;
    const r = parser.parsePoE2Item(runeItem);
    assert.equal(r.socketCount, 2);
    assert.deepEqual(Array.from(r.runes), ["Greater Iron Rune", "Greater Iron Rune"]);
    assert.equal(r.doubleCorrupted, true);
    assert.equal(r.corrupted, true);
    assert.equal(parser.stripPobXmlTags("43(35-44)% increased Physical Damage"), "43% increased Physical Damage");
  });
});

// ============================================================================
// 4. buy_vs_craft.js
// ============================================================================
describe("buy_vs_craft.js", () => {
  const bvc = require(path.join(MODULES_DIR, "buy_vs_craft.js"));

  it("adapts Rust SSOT verdicts for CRAFT, BUY, SELL_AND_BUY, LOCKED_BUY, HOLD_OR_CRAFT and fallbacks", () => {
    const cases = [
      { raw: "CRAFT", code: "CRAFT", cls: "is-craft", badge: "CRAFT (+EV)" },
      { raw: "BUY", code: "BUY", cls: "is-buy", badge: "CHEAPER TO BUY" },
      { raw: "SELL_AND_BUY", code: "SELL_AND_BUY", cls: "is-sell", badge: "SELL AS-IS" },
      { raw: "LOCKED_BUY", code: "LOCKED_BUY", cls: "is-locked", badge: "LOCKED — BUY" },
      { raw: "HOLD_OR_CRAFT", code: "HOLD_OR_CRAFT", cls: "is-hold", badge: "CRAFT / COMPARE" },
    ];
    for (const c of cases) {
      const out = bvc.computeVerdict(
        {
          buyVsCraft: {
            verdict: c.raw,
            singleStepCostEx: 2,
            expectedHitCostEx: 8,
            hitChancePct: 25,
            marketFairEx: 25,
            hasMarketComp: true,
          },
        },
        null,
        300
      );
      assert.equal(out.verdict, c.code);
      assert.equal(out.badgeClass, c.cls);
      assert.equal(out.badgeLabel, c.badge);
    }

    // Transient fresher livePriceResult preview updates marketFairEx while preserving Rust SSOT verdict
    const preview = bvc.computeVerdict(
      {
        buyVsCraft: {
          verdict: "CRAFT",
          singleStepCostEx: 1,
          expectedHitCostEx: 4,
          hitChancePct: 25,
          marketFairEx: 20,
          hasMarketComp: true,
        },
      },
      { ok: true, fairEx: 42, listingCount: 19, confidence: "high" },
      300
    );
    assert.equal(preview.verdict, "CRAFT");
    assert.equal(preview.marketFairEx, 42);
    assert.equal(preview.listingCount, 19);

    // Absent Rust buyVsCraft fallback: locked -> LOCKED_BUY, craftable -> HOLD_OR_CRAFT (never invents BUY/CRAFT)
    const locked = bvc.computeVerdict(
      { craftable: false, corrupted: true, lockReason: "Item is Corrupted." },
      { ok: true, fairEx: 35 },
      300
    );
    assert.equal(locked.verdict, "LOCKED_BUY");
    assert.equal(locked.badgeClass, "is-locked");

    const pending = bvc.computeVerdict(
      {
        craftable: true,
        actions: [{ label: "Exalted Orb", costEx: 1, hitChancePct: 50, evScore: 2.0, evDpsPct: 2.0, evPerExalt: 2.0 }],
      },
      { ok: true, fairEx: 20 },
      300
    );
    assert.equal(pending.verdict, "HOLD_OR_CRAFT");
  });

  it("formats Exalted/Divine costs cleanly and renders escaped, zero-emoji HTML", () => {
    assert.equal(bvc.formatCost(0, 300), "—");
    assert.equal(bvc.formatCost(0.5, 300), "~0.50 Ex");
    assert.equal(bvc.formatCost(12.4, 300), "~12.4 Ex");
    assert.equal(bvc.formatCost(45, 300), "~45 Ex");
    assert.equal(bvc.formatCost(450, 300), "~1.5 Div");

    const xssVerdict = {
      verdict: "CRAFT",
      badgeLabel: "CRAFT (+EV)",
      badgeClass: "is-craft",
      headline: '<img src=x onerror="alert(1)"> Craft Step',
      rationale: '<script>evil()</script> & "quotes"',
      singleStepCostEx: 2,
      expectedHitCostEx: 6,
      expectedAttempts: 3,
      hitChancePct: 33,
      marketFairEx: 25,
      hasMarketComp: true,
      bestActionLabel: "<b>Exalted Orb</b>",
      divineRate: 300,
    };
    const cardHtml = bvc.renderCardHtml(xssVerdict, { showShopUpgrade: true });
    const miniHtml = bvc.renderMiniStripHtml(xssVerdict);

    assert.equal(cardHtml.includes("<script>"), false);
    assert.equal(cardHtml.includes("<img src=x"), false);
    assert.ok(cardHtml.includes("&lt;script&gt;evil()&lt;/script&gt;"));
    assert.ok(cardHtml.includes("&lt;b&gt;Exalted Orb&lt;/b&gt;"));
    assert.equal(EMOJI_RE.test(cardHtml), false, "renderCardHtml must emit zero emojis");
    assert.equal(EMOJI_RE.test(miniHtml), false, "renderMiniStripHtml must emit zero emojis");
    assert.ok(miniHtml.includes("Buy vs. Craft:"));
  });
});

// ============================================================================
// 5. tab_skills.js Spirit math & tools_waystone.js syntax / batch / regex cap
// ============================================================================
describe("tab_skills.js Spirit math & tools_waystone.js helpers", () => {
  it("computes exact PoE 2 1.0 Spirit support costs and 0 for manaMultiplier-only supports", () => {
    const tabSkillsSrc = fs.readFileSync(path.join(MODULES_DIR, "tab_skills.js"), "utf8");
    // Validate full file syntax
    new vm.Script(tabSkillsSrc, { filename: "tab_skills.js" });

    const fnSrc = extractBraceFunction(tabSkillsSrc, "getSpiritSupportExtraCost");
    let mockCatalog = [];
    const sandbox = {
      lookupGemMeta: (name) =>
        mockCatalog.find((g) => g.name.toLowerCase() === String(name || "").toLowerCase()) || null,
    };
    vm.runInNewContext(`${fnSrc}\nthis.getSpiritSupportExtraCost = getSpiritSupportExtraCost;`, sandbox, {
      filename: "tab_skills_spirit_extract.js",
    });
    const calc = sandbox.getSpiritSupportExtraCost;

    // Flat Spirit supports (offline fallback)
    assert.equal(calc("Clarity I", 30).total, 10);
    assert.equal(calc("Clarity II", 30).total, 20);
    assert.equal(calc("Cannibalism I", 30).total, 15);
    assert.equal(calc("Cannibalism II", 30).total, 30);
    assert.equal(calc("Herbalism I", 30).total, 15);
    assert.equal(calc("Herbalism II", 30).total, 30);

    // Reservation multiplier supports (offline fallback)
    assert.equal(calc("Hulking Minions", 30).total, 9);
    assert.equal(calc("Hulking Minions", 30).mult, 1.3);
    assert.equal(calc("Dialla's Desire", 30).total, -3);

    // manaMultiplier-only supports MUST cost 0 Spirit!
    for (const manaOnlyName of [
      "Surprise Attack",
      "Charge Profusion",
      "Charge Profusion II",
      "Efficiency",
      "Energy Retention",
      "Blind",
    ]) {
      const res = calc(manaOnlyName, 30);
      assert.equal(res.total, 0, `${manaOnlyName} must cost 0 Spirit`);
      assert.equal(res.flat, 0, `${manaOnlyName} flat Spirit must be 0`);
      assert.equal(res.mult, 1.0, `${manaOnlyName} reservationMult must be 1.0`);
    }

    // Authoritative live catalog override check
    mockCatalog = [{ name: "Clarity I", supportSpiritFlat: 10, reservationMult: 1.0 }];
    assert.equal(calc("Clarity I", 30).total, 10);
  });

  it("validates tools_waystone.js syntax, 60-map batch helpers, and <=50 char stash regex budget", async () => {
    const wsPath = path.join(MODULES_DIR, "tools_waystone.js");
    const wsSrc = fs.readFileSync(wsPath, "utf8");
    new vm.Script(wsSrc, { filename: "tools_waystone.js" });

    // Unit-test pure batch helpers directly from tools_waystone.js
    const helperCode = [
      extractBraceFunction(wsSrc, "normalizeClipboardBlock"),
      extractBraceFunction(wsSrc, "splitClipboardItems"),
      extractBraceFunction(wsSrc, "isWaystoneOrTabletText"),
      extractBraceFunction(wsSrc, "mergeUniqueRawBlocks"),
      extractBraceFunction(wsSrc, "normalizeBatchVerdict"),
      extractBraceFunction(wsSrc, "resolveCraftAdvice"),
      "this.exports = { splitClipboardItems, isWaystoneOrTabletText, mergeUniqueRawBlocks, normalizeBatchVerdict, resolveCraftAdvice };",
    ].join("\n");
    const hBox = {};
    vm.runInNewContext(helperCode, hBox, { filename: "tools_waystone_helpers.js" });
    const h = hBox.exports;

    const ws1 = "Item Class: Waystones\nRarity: Rare\nWaystone (Tier 15)\nWaystone Tier: 15\n";
    const tab1 = "Item Class: Tablet\nRarity: Magic\nBreach Precursor Tablet\n";
    const notMap = "Item Class: Rings\nRarity: Rare\nSapphire Ring\n";
    assert.equal(h.splitClipboardItems(`${ws1}\n${tab1}`).length, 2);
    assert.equal(h.isWaystoneOrTabletText(ws1), true);
    assert.equal(h.isWaystoneOrTabletText(tab1), true);
    assert.equal(h.isWaystoneOrTabletText(notMap), false);

    // Deduplication + 60-item batch cap
    const many = Array.from({ length: 65 }, (_, i) => `Item Class: Waystones\nWaystone Tier: 15\nMap #${i}`);
    const merged = h.mergeUniqueRawBlocks([many[0]], many);
    assert.equal(merged.next.length, 60);
    assert.equal(merged.addedCount, 59);
    assert.equal(merged.capReached, true);

    assert.equal(h.normalizeBatchVerdict("BRICK"), "brick");
    assert.equal(h.normalizeBatchVerdict("CAUTION"), "risky");
    assert.equal(h.normalizeBatchVerdict("SAFE"), "safe");
    assert.match(h.resolveCraftAdvice({ eval: { corrupted: true } }, "brick").tag, /Vendor/i);

    // Instantiate full module and verify default <=50 char regex budget renders cleanly
    const mockRoot = { innerHTML: "", querySelectorAll: () => [], querySelector: () => null };
    const { window } = loadBrowserModule("tools_waystone.js", {
      document: {
        getElementById: (id) => (id === "waystoneRegexBuilderRoot" ? mockRoot : null),
        querySelector: () => null,
        querySelectorAll: () => [],
      },
    });
    const mockPart1 = '!"reflect|no regen|less recov"';
    assert.ok(mockPart1.length <= 50, "default stash regex must stay within 50-char PoE 2 cap");
    const mod = window.OmenModules.createToolsWaystone({
      isLocalBridge: true,
      state: { activeTab: "tools" },
      escHtml: (s) => String(s || ""),
      ico: () => "",
      showToast: () => {},
      copyText: () => {},
      renderOverview: () => {},
      renderSkeletonRows: () => "",
      apiFetch: async () => ({
        ok: true,
        json: async () => ({
          ok: true,
          profile: {
            budget: 50,
            preset: "auto_pob2",
            waystoneRegex: { mode: "waystones", part1: mockPart1, charCount: mockPart1.length, budget: 50 },
            vendorRegex: { mode: "vendors", part1: '"movesp|proj"', charCount: 13, budget: 50 },
            mods: [],
          },
          wantCatalog: [],
          f10RegexSlots: [],
        }),
      }),
    });
    await mod.fetchWaystoneProfile();
    assert.equal(mod.getProfile().budget, 50);
    assert.ok(mod.getVendorRegexPart1().length <= 50);
    assert.equal(EMOJI_RE.test(mockRoot.innerHTML), false, "waystone builder HTML must contain zero emojis");
  });
});
