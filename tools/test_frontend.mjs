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
  let inRegex = false;
  let inRegexClass = false;
  let prevNonWs = "{";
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
    if (inRegex) {
      if (ch === "\\") {
        i++;
        continue;
      }
      if (ch === "[") inRegexClass = true;
      else if (ch === "]") inRegexClass = false;
      else if (ch === "/" && !inRegexClass) {
        inRegex = false;
        prevNonWs = "/";
      }
      continue;
    }
    if (inStr) {
      if (ch === "\\") i++;
      else if (ch === strCh) {
        inStr = false;
        prevNonWs = ch;
      }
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
    if (ch === "/" && "(=,:[!&|?{};\n".includes(prevNonWs)) {
      inRegex = true;
      inRegexClass = false;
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
    if (!/\s/.test(ch)) prevNonWs = ch;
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
      "normalizeCartSlotKey",
      "upsertVirtualCartItem",
      "removeVirtualCartItem",
      "summarizeVirtualCartCost",
      "buildUnlockWantedMod",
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
    assert.equal(cs.isDpsWeaponSlot("Weapon 2", { itemClass: "Quivers" }), true);
    assert.equal(cs.isDpsWeaponSlot("Weapon 2", { baseName: "Broadhead Quiver" }), true);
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

    // Relaxed grade_delta parity: valid DPS_UPGRADE/SURVIVAL_UPGRADE with compositeScore >= -3.0 auto-enables Fair view
    assert.equal(
      cs.shouldAutoEnableFairView(
        { slotName: "Body Armour", verdict: "SIDEGRADE", clearDpsPct: -5, ehpPct: 2 },
        { slotName: "Body Armour", delta: { verdict: "SURVIVAL_UPGRADE", compositeScore: -2.0, clearDpsPct: -5, ehpPct: 14 } },
        { itemClass: "Body Armours" }
      ),
      true
    );
    assert.equal(
      cs.shouldAutoEnableFairView(
        { slotName: "Body Armour", verdict: "SIDEGRADE", clearDpsPct: -8, ehpPct: 2 },
        { slotName: "Body Armour", delta: { verdict: "SURVIVAL_UPGRADE", compositeScore: -3.5, clearDpsPct: -8, ehpPct: 14 } },
        { itemClass: "Body Armours" }
      ),
      false
    );
    assert.equal(
      cs.shouldAutoEnableFairView(
        { slotName: "Weapon 1", verdict: "SIDEGRADE", clearDpsPct: -3, bossDpsPct: -3, ehpPct: 0 },
        { slotName: "Weapon 1", delta: { verdict: "UPGRADE", compositeScore: 6, clearDpsPct: -1.0, bossDpsPct: -1.0, ehpPct: 18 } },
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

  it("manages Virtual Swap Cart slots, cost summaries, and 2-Step Unlock wantedMods", () => {
    assert.equal(cs.normalizeCartSlotKey("Weapon"), "Weapon 1");
    assert.equal(cs.normalizeCartSlotKey("Offhand"), "Weapon 2");
    assert.equal(cs.normalizeCartSlotKey("Ring2"), "Ring 2");
    assert.equal(cs.normalizeCartSlotKey("BodyArmour"), "Body Armour");
    assert.equal(cs.normalizeCartSlotKey("Helm"), "Helmet");
    assert.equal(cs.normalizeCartSlotKey("jewel 2"), "Jewel 2");

    let cart = [];
    cart = cs.upsertVirtualCartItem(cart, {
      slotName: "Gloves",
      itemName: "DPS Gloves",
      rawText: "Item Class: Gloves\nRarity: Rare\nDPS Gloves",
      priceEx: 40,
    });
    assert.equal(cart.length, 1);
    assert.equal(cart[0].slotName, "Gloves");

    // Same slot replaces in place (1 item per slot)
    cart = cs.upsertVirtualCartItem(cart, {
      slotName: "gloves",
      itemName: "Better DPS Gloves",
      rawText: "Item Class: Gloves\nRarity: Rare\nBetter DPS Gloves",
      priceEx: 60,
    });
    assert.equal(cart.length, 1);
    assert.equal(cart[0].itemName, "Better DPS Gloves");

    // Second slot appends
    cart = cs.upsertVirtualCartItem(cart, {
      slotName: "Ring2",
      itemName: "Fire Res Ring",
      rawText: "Item Class: Rings\nRarity: Rare\nFire Res Ring",
      priceDiv: 1.5,
    });
    assert.equal(cart.length, 2);
    assert.equal(cart[1].slotName, "Ring 2");

    const cost = cs.summarizeVirtualCartCost(cart, 300);
    assert.equal(cost.pricedCount, 2);
    assert.equal(cost.unpricedCount, 0);
    assert.equal(cost.totalEx, 510);
    assert.equal(cost.totalDiv, 1.7);
    assert.equal(cost.display, "~1.7 Div (510 ex)");

    // Unpriced item increments unpricedCount
    cart = cs.upsertVirtualCartItem(cart, {
      slotName: "Belt",
      itemName: "Crafted Belt",
      rawText: "Item Class: Belts\nRarity: Rare\nCrafted Belt",
    });
    const costWithUnpriced = cs.summarizeVirtualCartCost(cart, 300);
    assert.equal(costWithUnpriced.pricedCount, 2);
    assert.equal(costWithUnpriced.unpricedCount, 1);
    assert.match(costWithUnpriced.display, /\+ 1 unpriced$/);

    // Removal by alias works cleanly
    cart = cs.removeVirtualCartItem(cart, "ring2");
    assert.equal(cart.length, 2);
    assert.ok(!cart.some((x) => x.slotName === "Ring 2"));

    // 2-Step Unlock wantedMod builder
    const wm = cs.buildUnlockWantedMod({
      statId: "explicit.stat_3372524247",
      statLabel: "Fire Res",
      searchMin: 28.2,
      rawTerm: "fire res",
    });
    assert.deepEqual(wm, {
      statId: "explicit.stat_3372524247",
      label: "Fire Res",
      min: 29,
      max: null,
      rawTerm: "fire res",
    });

    // Sceptre Spirit equipment.spirit unlock step builds cleanly with minSpirit
    const spStep = cs.buildUnlockWantedMod({
      statId: "equipment.spirit",
      statLabel: "Sceptre Spirit",
      searchMin: 145.2,
      rawTerm: "spirit",
    });
    assert.deepEqual(spStep, {
      statId: "equipment.spirit",
      label: "Sceptre Spirit",
      min: 146,
      max: null,
      rawTerm: "spirit",
      minSpirit: 146,
    });
    assert.equal(cs.buildUnlockWantedMod({}), null);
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

  it("v8.7.0 Lee Lv 86 Lich diff: 99 matched, 9 refunds, 1 main next (55420), 6 asc matched, 2 asc left (62797/23352), & Crystalline Phylactery jewel socket", () => {
    const nodes = [
      { key: "54447", kind: "classStart", classesStart: ["Witch", "Sorceress"], name: "Witch" },
    ];
    const edges = [];
    const matchedMain = [];
    for (let i = 1; i <= 99; i++) {
      const k = `M${i}`;
      matchedMain.push(k);
      nodes.push({ key: k, kind: i % 10 === 0 ? "notable" : "small", name: `Main ${i}`, build: { isAsc: false, order: i, weaponSet: 0 } });
      edges.push({ a: i === 1 ? "54447" : `M${i - 1}`, b: k });
    }
    // 1 remaining main node: 55420 attached to M99
    nodes.push({ key: "55420", kind: "notable", name: "Lich Main Target", build: { isAsc: false, order: 100, weaponSet: 0 } });
    edges.push({ a: "M99", b: "55420" });
    // 9 off-guide/off-target main nodes to refund
    const refundMain = [];
    for (let i = 1; i <= 9; i++) {
      const k = `R${i}`;
      refundMain.push(k);
      nodes.push({ key: k, kind: "small", name: `Off-Path ${i}` });
      edges.push({ a: i === 1 ? "M5" : `R${i - 1}`, b: k });
    }
    // Lich Ascendancy (6 matched + 2 left: 62797 -> 23352) + 17788 Crystalline Phylactery (containJewelSocket)
    nodes.push(
      { key: "LICH_S", kind: "ascStart", asc: "Witch3", name: "Lich" },
      { key: "33141", kind: "small", asc: "Witch3", name: "Max Life 1", build: { isAsc: true, order: 1, weaponSet: 0 } },
      { key: "33570", kind: "notable", asc: "Witch3", name: "Soulless Form", build: { isAsc: true, order: 2, weaponSet: 0 } },
      { key: "36696", kind: "small", asc: "Witch3", name: "Max Life 2", build: { isAsc: true, order: 3, weaponSet: 0 } },
      { key: "28431", kind: "notable", asc: "Witch3", name: "Eternal Life", build: { isAsc: true, order: 4, weaponSet: 0 } },
      { key: "39241", kind: "small", asc: "Witch3", name: "Max ES 1", build: { isAsc: true, order: 5, weaponSet: 0 } },
      { key: "58932", kind: "notable", asc: "Witch3", name: "Eldritch Empowerment", build: { isAsc: true, order: 6, weaponSet: 0 } },
      { key: "62797", kind: "small", asc: "Witch3", name: "Curse AoE 1", build: { isAsc: true, order: 7, weaponSet: 0 } },
      { key: "23352", kind: "notable", asc: "Witch3", name: "Rupture the Soul", build: { isAsc: true, order: 8, weaponSet: 0 } },
      { key: "17788", kind: "notable", asc: "Witch3", name: "Crystalline Phylactery", containJewelSocket: true }
    );
    edges.push(
      { a: "LICH_S", b: "33141" },
      { a: "33141", b: "33570" },
      { a: "33570", b: "36696" },
      { a: "36696", b: "28431" },
      { a: "LICH_S", b: "39241" },
      { a: "39241", b: "58932" },
      { a: "LICH_S", b: "62797" },
      { a: "62797", b: "23352" },
      { a: "LICH_S", b: "17788" }
    );

    const idx = tg.buildTreeAtlasIndex({
      classes: [{ name: "Witch", ascendancies: [{ name: "Lich", internalId: "Witch3" }] }],
      nodes,
      edges,
    });

    const leePob = new Set([
      "54447", ...matchedMain, ...refundMain,
      "LICH_S", "33141", "33570", "36696", "28431", "39241", "58932",
    ]);

    const mainDiff = tg.computeGuidePackDiff({
      forMode: "main",
      activeNodes: idx.mainNodes,
      otherNodes: idx.ascNodesByName["Lich"],
      allStartKeys: idx.allStartKeys,
      pobNodes: leePob,
      adj: idx.mainAdj,
      activeStartKeys: ["54447"],
      nodeByKey: idx.nodeByKey,
    });
    assert.equal(mainDiff.matched.length, 99);
    assert.equal(mainDiff.refunds.length, 9);
    assert.deepEqual(mainDiff.remaining, ["55420"]);
    assert.equal(mainDiff.guided.guidedNextKey, "55420");
    assert.equal(mainDiff.otherRefundCount, 0);

    const ascDiff = tg.computeGuidePackDiff({
      forMode: "asc",
      activeNodes: idx.ascNodesByName["Lich"],
      otherNodes: idx.mainNodes,
      allStartKeys: idx.allStartKeys,
      pobNodes: leePob,
      adj: idx.ascAdjByName["Lich"],
      activeStartKeys: ["LICH_S"],
      nodeByKey: idx.nodeByKey,
    });
    assert.equal(ascDiff.matched.length, 6);
    assert.equal(ascDiff.refunds.length, 0);
    assert.deepEqual(ascDiff.remaining, ["62797", "23352"]);
    assert.equal(ascDiff.guided.guidedNextKey, "62797");

    // BUG-10: Crystalline Phylactery (17788) with containJewelSocket is prioritized as a Target Jewel goal
    const jewelGuided = tg.computeGuidedNextPath({
      mode: "asc",
      ownedSet: new Set(["LICH_S"]),
      remainingSet: new Set(["62797", "17788"]),
      activeStartKeys: ["LICH_S"],
      adj: idx.ascAdjByName["Lich"],
      nodeByKey: idx.nodeByKey,
      targetJewelsMap: { "17788": { title: "Target Sapphire" } },
    });
    assert.equal(jewelGuided.guidedNextKey, "17788");
  });

  it("v8.7.0 Kyle Duelist Master at Arms free/choice/WS-mastery asc nodes (1718, 13437) NOT marked as Refund and excluded from 8/8 count", () => {
    const paidKeys = ["MA1", "MA2", "MA3", "MA4", "MA5", "MA6", "MA7", "MA8"];
    const nodes = [
      { key: "S_DUEL", kind: "classStart", classesStart: ["Duelist"], name: "Duelist" },
      { key: "MA_S", kind: "ascStart", asc: "Duelist1", name: "Master at Arms" },
      ...paidKeys.map((k, i) => ({
        key: k,
        kind: i % 2 === 1 ? "notable" : "small",
        asc: "Duelist1",
        name: `MaA Paid ${i + 1}`,
        build: { isAsc: true, order: i + 1, weaponSet: 0 },
      })),
      { key: "1718", kind: "notable", asc: "Duelist1", name: "Vaal Artefacts", isMultipleChoiceOption: true },
      { key: "13437", kind: "notable", asc: "Duelist1", name: "Conviction", isFreeAllocate: true, isOnlyWeaponSet: true },
    ];
    const edges = [
      { a: "MA_S", b: "MA1" },
      { a: "MA1", b: "MA2" },
      { a: "MA2", b: "MA3" },
      { a: "MA3", b: "MA4" },
      { a: "MA4", b: "MA5" },
      { a: "MA5", b: "MA6" },
      { a: "MA6", b: "MA7" },
      { a: "MA7", b: "MA8" },
      { a: "MA2", b: "1718" },
      { a: "MA_S", b: "13437" },
    ];
    const idx = tg.buildTreeAtlasIndex({
      classes: [{ name: "Duelist", ascendancies: [{ name: "Master at Arms", internalId: "Duelist1" }] }],
      nodes,
      edges,
    });
    const kylePob = new Set(["S_DUEL", "MA_S", ...paidKeys, "1718", "13437"]);
    const bundleSpecNodes = new Set(["S_DUEL", "MA_S", ...paidKeys, "1718", "13437"]);

    // Guide Pack Diff: 8/8 matched, 0 refunds (neither 1718 nor 13437 flagged!)
    const gDiff = tg.computeGuidePackDiff({
      forMode: "asc",
      activeNodes: idx.ascNodesByName["Master at Arms"],
      otherNodes: idx.mainNodes,
      allStartKeys: idx.allStartKeys,
      bundleSpecNodes,
      pobNodes: kylePob,
      adj: idx.ascAdjByName["Master at Arms"],
      activeStartKeys: ["MA_S"],
      nodeByKey: idx.nodeByKey,
    });
    assert.equal(gDiff.matched.length, 8);
    assert.equal(gDiff.totalTarget, 8);
    assert.equal(gDiff.refunds.length, 0);
    assert.equal(gDiff.refunds.includes("1718"), false);
    assert.equal(gDiff.refunds.includes("13437"), false);

    // Universal Target Diff: 8/8 paid matched, 2 freeMatchedCount, 0 refunds
    const tDiff = tg.computeUniversalTargetDiff({
      forMode: "asc",
      curAlloc: kylePob,
      targetSet: bundleSpecNodes,
      allStartKeys: idx.allStartKeys,
      activeNodes: idx.ascNodesByName["Master at Arms"],
      adj: idx.ascAdjByName["Master at Arms"],
      activeStartKeys: ["MA_S"],
      nodeByKey: idx.nodeByKey,
    });
    assert.equal(tDiff.matched.length, 8);
    assert.equal(tDiff.remaining.length, 0);
    assert.equal(tDiff.refunds.length, 0);
    assert.equal(tDiff.freeMatchedCount, 2);
  });

  it("v8.7.0 Blood Mage 8415 (Sanguimancy) mandatory free asc node is NEVER marked as Refund", () => {
    const idx = tg.buildTreeAtlasIndex({
      classes: [{ name: "Witch", ascendancies: [{ name: "Blood Mage", internalId: "Witch2" }] }],
      nodes: [
        { key: "54447", kind: "classStart", classesStart: ["Witch"], name: "Witch" },
        { key: "BM_S", kind: "ascStart", asc: "Witch2", name: "Blood Mage" },
        { key: "8415", kind: "notable", asc: "Witch2", name: "Sanguimancy", isFreeAllocate: true, isOnlyWeaponSet: false },
        { key: "BM1", kind: "small", asc: "Witch2", name: "Life 1", build: { isAsc: true, order: 1, weaponSet: 0 } },
        { key: "BM2", kind: "notable", asc: "Witch2", name: "Vitality Siphon", build: { isAsc: true, order: 2, weaponSet: 0 } },
      ],
      edges: [
        { a: "BM_S", b: "8415" },
        { a: "8415", b: "BM1" },
        { a: "BM1", b: "BM2" },
      ],
    });
    const bmPob = new Set(["54447", "BM_S", "8415", "BM1", "BM2"]);

    // Guide diff where 8415 is NOT listed in guide pack's build nodes
    const gDiff = tg.computeGuidePackDiff({
      forMode: "asc",
      activeNodes: idx.ascNodesByName["Blood Mage"],
      otherNodes: idx.mainNodes,
      allStartKeys: idx.allStartKeys,
      pobNodes: bmPob,
      adj: idx.ascAdjByName["Blood Mage"],
      activeStartKeys: ["BM_S"],
      nodeByKey: idx.nodeByKey,
    });
    assert.equal(gDiff.refunds.includes("8415"), false);
    assert.equal(gDiff.refunds.length, 0);
    assert.equal(gDiff.matched.length, 2);

    // Universal Target diff where target omits mandatory free 8415
    const tDiff = tg.computeUniversalTargetDiff({
      forMode: "asc",
      curAlloc: bmPob,
      targetSet: new Set(["54447", "BM_S", "BM1", "BM2"]),
      allStartKeys: idx.allStartKeys,
      activeNodes: idx.ascNodesByName["Blood Mage"],
      adj: idx.ascAdjByName["Blood Mage"],
      activeStartKeys: ["BM_S"],
      nodeByKey: idx.nodeByKey,
    });
    assert.equal(tDiff.refunds.includes("8415"), false);
    assert.equal(tDiff.refunds.length, 0);
    assert.equal(tDiff.matched.length, 2);
  });

  it("v8.8.1 cross-class Guide Pack Ascendancy preview: Duelist import + Lee Lich guide highlights all 8 Lich nodes + Next (33141) with 0/2 Trial leak & neutral non-guide Ascendancies", () => {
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
      performance: { now: () => 0 },
      requestAnimationFrame: () => 0,
      cancelAnimationFrame: () => {},
    };
    const ctx = vm.createContext(sandbox);
    vm.runInContext(fs.readFileSync(path.join(MODULES_DIR, "tree_graph.js"), "utf8"), ctx, { filename: "tree_graph.js" });
    vm.runInContext(fs.readFileSync(path.join(MODULES_DIR, "tab_tree.js"), "utf8"), ctx, { filename: "tab_tree.js" });
    const w2 = win;

    const lichKeys = ["33141", "33570", "36696", "28431", "39241", "58932", "62797", "23352"];
    const atlas = {
      ok: true,
      fullAtlas: true,
      classes: [
        { name: "Duelist", ascendancies: [{ name: "Master at Arms", internalId: "Duelist1" }] },
        {
          name: "Witch",
          ascendancies: [
            { name: "Infernalist", internalId: "Witch1" },
            { name: "Lich", internalId: "Witch3" },
          ],
        },
      ],
      nodes: [
        { key: "S_DUEL", kind: "classStart", classesStart: ["Duelist"], name: "Duelist", x: 0, y: 0 },
        { key: "S_WITCH", kind: "classStart", classesStart: ["Witch"], name: "Witch", x: 100, y: 0 },
        { key: "DUEL_M1", kind: "small", name: "Duelist Main 1", x: 10, y: 0 },
        { key: "MA_S", kind: "ascStart", asc: "Duelist1", name: "Master at Arms", x: 0, y: 0 },
        { key: "MA_1", kind: "small", asc: "Duelist1", name: "MaA Small 1", x: 10, y: 0 },
        { key: "MA_2", kind: "notable", asc: "Duelist1", name: "MaA Notable 1", x: 20, y: 0 },
        { key: "INF_S", kind: "ascStart", asc: "Witch1", name: "Infernalist", x: 0, y: 0 },
        { key: "INF_1", kind: "notable", asc: "Witch1", name: "Loyal Hellhound", x: 10, y: 0 },
        { key: "LICH_S", kind: "ascStart", asc: "Witch3", name: "Lich", x: 0, y: 0 },
        { key: "33141", kind: "small", asc: "Witch3", name: "Max Life 1", x: 10, y: 0, build: { isAsc: true, order: 1, weaponSet: 0 } },
        { key: "33570", kind: "notable", asc: "Witch3", name: "Soulless Form", x: 20, y: 0, build: { isAsc: true, order: 2, weaponSet: 0 } },
        { key: "36696", kind: "small", asc: "Witch3", name: "Max Life 2", x: 30, y: 0, build: { isAsc: true, order: 3, weaponSet: 0 } },
        { key: "28431", kind: "notable", asc: "Witch3", name: "Eternal Life", x: 40, y: 0, build: { isAsc: true, order: 4, weaponSet: 0 } },
        { key: "39241", kind: "small", asc: "Witch3", name: "Max ES 1", x: 10, y: 20, build: { isAsc: true, order: 5, weaponSet: 0 } },
        { key: "58932", kind: "notable", asc: "Witch3", name: "Eldritch Empowerment", x: 20, y: 20, build: { isAsc: true, order: 6, weaponSet: 0 } },
        { key: "62797", kind: "small", asc: "Witch3", name: "Curse AoE 1", x: 10, y: -20, build: { isAsc: true, order: 7, weaponSet: 0 } },
        { key: "23352", kind: "notable", asc: "Witch3", name: "Rupture the Soul", x: 20, y: -20, build: { isAsc: true, order: 8, weaponSet: 0 } },
        { key: "17788", kind: "notable", asc: "Witch3", name: "Crystalline Phylactery", x: -10, y: 0 },
      ],
      edges: [
        { a: "S_DUEL", b: "DUEL_M1" },
        { a: "MA_S", b: "MA_1" },
        { a: "MA_1", b: "MA_2" },
        { a: "INF_S", b: "INF_1" },
        { a: "LICH_S", b: "33141" },
        { a: "33141", b: "33570" },
        { a: "33570", b: "36696" },
        { a: "36696", b: "28431" },
        { a: "LICH_S", b: "39241" },
        { a: "39241", b: "58932" },
        { a: "LICH_S", b: "62797" },
        { a: "62797", b: "23352" },
        { a: "LICH_S", b: "17788" },
      ],
    };

    const mockOmen = {
      liveTreeData: null,
      liveServerState: { character: { class: "Duelist" } },
      state: { ascAllocatedCount: 4, activeTab: "tree", onboardingClass: "" },
      pobSheet: { className: "Duelist", ascendancyName: "Master at Arms" },
      pobImportState: {
        className: "Duelist",
        ascendClassName: "Master at Arms",
        nodes: new Set(["S_DUEL", "DUEL_M1", "MA_S", "MA_1", "MA_2"]),
        passiveWeaponSets: {},
        attributeOverrides: {},
        variantOverrides: {},
      },
      targetBuildState: null,
      activeGuidePack: {
        id: "oops_lich_ed_contagion_1_0",
        name: "Oops Lich ED/Contagion",
        class: { baseClass: "Witch", ascendancy: "Lich" },
      },
      activeGuideTargetBundle: null,
      guideSelectedSpecIndex: null,
      ASC_TREE_STEPS: [
        { idx: 1, title: "Trial 1", start: 1, end: 2 },
        { idx: 2, title: "Trial 2", start: 3, end: 4 },
        { idx: 3, title: "Trial 3", start: 5, end: 6 },
        { idx: 4, title: "Trial 4", start: 7, end: 8 },
      ],
      MAIN_TREE_STEPS: [],
      hasLoadedCharacter: () => true,
      hasCustomTargetBuild: () => false,
      isPobImportMatchingActiveGuide: () => false,
      hasActiveTreeGuide: () => true,
      isCustomGuidePackActive: () => true,
      isArcMercBuild: () => false,
      getActiveGuideAscName: () => "Lich",
      getActiveGuideStartKey: (m) => (m === "asc" ? "LICH_S" : "S_WITCH"),
      getActiveTargetIntel: () => ({ passiveWeaponSets: {}, attributeOverrides: {}, variantOverrides: {}, targetJewels: {} }),
      getAllocatedOrderSet: () => new Set(),
      getFreeformNodeSet: () => new Set(),
      getMainTargetCount: () => 0,
      findSpecByIndex: () => null,
      escHtml: (s) => String(s || ""),
    };

    const treeTab = w2.OmenModules.createTreeTab(mockOmen);
    treeTab.applyTreeAtlasData(atlas);
    treeTab.treeState.mode = "asc";
    treeTab.treeState.selectedAscName = "Lich";

    // 1. Cross-class Ascendancy preview is active on Lich
    assert.equal(treeTab.isCrossClassAscGuidePreview("asc"), true);
    const fctx = treeTab.buildNodeStateFrameCtx();
    assert.equal(fctx.showAscGuidePreview, true);
    assert.equal(fctx.showGuide, true);
    assert.equal(fctx.ascDone, 0, "must NOT leak Duelist state.ascAllocatedCount=4 into Lich preview");
    assert.equal(fctx.guidedNextKey, "33141");

    // 2. All 8 Lich Trial nodes highlight cleanly: 33141 -> next, other 7 -> planned, non-guide -> bg, 0 refunds
    assert.equal(treeTab.getNodeState(treeTab.treeState.nodeByKey["33141"], fctx), "next");
    for (const k of lichKeys.slice(1)) {
      assert.equal(treeTab.getNodeState(treeTab.treeState.nodeByKey[k], fctx), "planned", `Lich guide node ${k} must be planned`);
    }
    assert.equal(treeTab.getNodeState(treeTab.treeState.nodeByKey["17788"], fctx), "bg", "non-guide Lich node must stay bg");
    for (const n of treeTab.treeState.ascNodesByName["Lich"]) {
      assert.notEqual(treeTab.getNodeState(n, fctx), "refund", `Lich preview node ${n.key} must never be refund`);
    }

    // 3. Step completion reports 0/2 (incomplete), NOT 2/2 from Duelist's 4 Asc points
    const t1Comp = treeTab.getStepCompletion({ idx: 1, start: 1, end: 2 }, "asc");
    assert.deepEqual({ ...t1Comp }, { done: 0, total: 2, complete: false });

    // 4. Non-guide Ascendancy (Infernalist) stays strictly neutral bg
    treeTab.treeState.selectedAscName = "Infernalist";
    assert.equal(treeTab.isCrossClassAscGuidePreview("asc"), false);
    const infCtx = treeTab.buildNodeStateFrameCtx();
    assert.equal(infCtx.showAscGuidePreview, false);
    assert.equal(treeTab.getNodeState(treeTab.treeState.nodeByKey["INF_1"], infCtx), "bg");

    // 5. Imported character's own Ascendancy (Master at Arms) renders allocated gold, 0 refunds
    treeTab.treeState.selectedAscName = "Master at Arms";
    assert.equal(treeTab.isCrossClassAscGuidePreview("asc"), false);
    const maaCtx = treeTab.buildNodeStateFrameCtx();
    assert.equal(treeTab.getNodeState(treeTab.treeState.nodeByKey["MA_1"], maaCtx), "allocated");
    assert.equal(treeTab.getNodeState(treeTab.treeState.nodeByKey["MA_2"], maaCtx), "allocated");

    // 6. Verify app.js explicitly focuses selected guide Ascendancy on manual guide import/select while preserving PoB import reset
    const appSrc = fs.readFileSync(path.join(REPO_ROOT, "ui", "assets", "app.js"), "utf8");
    const focusMatches = appSrc.match(/treeState\.selectedAscName\s*=\s*treeTabMod\.normalizeAscName\(res\.guide\.class\.ascendancy\)/g) || [];
    assert.equal(focusMatches.length, 2, "app.js must auto-focus selected guide Ascendancy in both importGuidePackJson and gpSel.onchange");
  });

  it("v8.7.0 Oracle unlockAsc (Unseen Path) nodes are skipped by BFS for non-Oracle classes and allowed for Oracle", () => {
    const idx = tg.buildTreeAtlasIndex({
      classes: [
        { name: "Witch", ascendancies: [{ name: "Lich", internalId: "Witch3" }] },
        { name: "Druid", ascendancies: [{ name: "Oracle", internalId: "Druid1" }] },
      ],
      nodes: [
        { key: "S_WITCH", kind: "classStart", classesStart: ["Witch"], name: "Witch" },
        { key: "S_DRUID", kind: "classStart", classesStart: ["Druid"], name: "Druid" },
        { key: "P1", kind: "small", name: "Legal 1" },
        { key: "P2", kind: "small", name: "Legal 2" },
        { key: "U_ORACLE", kind: "small", name: "Unseen Shortcut", unlockAsc: "Oracle", unlockNodes: ["5571"] },
        { key: "GOAL", kind: "notable", name: "Target Notable" },
      ],
      edges: [
        { a: "S_WITCH", b: "P1" },
        { a: "P1", b: "P2" },
        { a: "P2", b: "GOAL" },
        { a: "S_WITCH", b: "U_ORACLE" },
        { a: "U_ORACLE", b: "GOAL" },
      ],
    });

    // Non-Oracle (Lich): MUST skip U_ORACLE and route P1 -> P2 -> GOAL
    const lichPath = tg.computeUniversalShortestPath(idx.nodeByKey["GOAL"], new Set(), {
      adj: idx.mainAdj,
      nodeByKey: idx.nodeByKey,
      startKeys: ["S_WITCH"],
      activeAscNames: ["Lich"],
      ascAliasToName: idx.ascAliasToName,
    });
    assert.deepEqual(lichPath.map((n) => n.key), ["P1", "P2", "GOAL"]);
    assert.equal(lichPath.some((n) => n.key === "U_ORACLE"), false);

    const lichGuided = tg.computeGuidedNextPath({
      mode: "main",
      ownedSet: new Set(["S_WITCH"]),
      remainingSet: new Set(["P1", "P2", "GOAL"]),
      activeStartKeys: ["S_WITCH"],
      adj: idx.mainAdj,
      nodeByKey: idx.nodeByKey,
      activeAscNames: ["Lich"],
      ascAliasToName: idx.ascAliasToName,
    });
    assert.equal(lichGuided.guidedNextKey, "P1");
    assert.equal(lichGuided.guidedTrailKeys.includes("U_ORACLE"), false);

    // Oracle class: U_ORACLE IS unlocked and allowed as 2-hop shortcut
    const oraclePath = tg.computeUniversalShortestPath(idx.nodeByKey["GOAL"], new Set(), {
      adj: idx.mainAdj,
      nodeByKey: idx.nodeByKey,
      startKeys: ["S_WITCH"],
      activeAscNames: ["Oracle"],
      ascAliasToName: idx.ascAliasToName,
    });
    assert.deepEqual(oraclePath.map((n) => n.key), ["U_ORACLE", "GOAL"]);
  });

  it("v8.7.0 Pathfinder 12795 (Path of the Sorceress -> 54447) and 57253 (Path of the Warrior -> 47175) extra starts preserved on prune & BFS", () => {
    const idx = tg.buildTreeAtlasIndex({
      classes: [
        { name: "Ranger", ascendancies: [{ name: "Pathfinder", internalId: "Ranger3" }] },
        { name: "Witch", ascendancies: [{ name: "Lich", internalId: "Witch3" }] },
        { name: "Warrior", ascendancies: [{ name: "Titan", internalId: "Warrior1" }] },
      ],
      nodes: [
        { key: "S_RANGER", kind: "classStart", classesStart: ["Ranger"], name: "Ranger" },
        { key: "54447", kind: "classStart", classesStart: ["Witch", "Sorceress"], name: "Sorceress/Witch" },
        { key: "47175", kind: "classStart", classesStart: ["Warrior"], name: "Warrior" },
        { key: "R1", kind: "small", name: "Ranger Step" },
        { key: "SORC_N1", kind: "small", name: "Sorc Bridge 1" },
        { key: "SORC_N2", kind: "notable", name: "Sorc Notable" },
        { key: "WAR_N1", kind: "small", name: "Warrior Bridge 1" },
        { key: "WAR_N2", kind: "notable", name: "Warrior Notable" },
      ],
      edges: [
        { a: "S_RANGER", b: "R1" },
        { a: "54447", b: "SORC_N1" },
        { a: "SORC_N1", b: "SORC_N2" },
        { a: "47175", b: "WAR_N1" },
        { a: "WAR_N1", b: "WAR_N2" },
      ],
    });

    // 1. Pathfinder with 12795 (Path of the Sorceress) seeds 54447
    const probeSorc = new Set(["R1", "12795", "SORC_N1"]);
    const startsSorc = tg.getActiveModeStartKeys({
      forMode: "main",
      activeNodes: idx.mainNodes,
      mainNodes: idx.mainNodes,
      mainAdj: idx.mainAdj,
      ascList: idx.ascList,
      rawClass: "Ranger",
      probeSet: probeSorc,
    });
    assert.ok(startsSorc.includes("S_RANGER"));
    assert.ok(startsSorc.includes("54447"));
    assert.equal(startsSorc.includes("47175"), false);

    // Prune preserves SORC_N1 (attached to 54447) and drops disconnected WAR_N1
    const allocSorc = new Set(["R1", "SORC_N1", "WAR_N1"]);
    const prunedSorc = tg.pruneDisconnectedUniversal(allocSorc, {
      adj: idx.mainAdj,
      activeNodes: idx.mainNodes,
      startKeys: startsSorc,
    });
    assert.equal(prunedSorc, 1);
    assert.ok(allocSorc.has("R1"));
    assert.ok(allocSorc.has("SORC_N1"));
    assert.equal(allocSorc.has("WAR_N1"), false);

    // BFS reaches SORC_N2 cleanly from 54447
    const bfsSorc = tg.computeUniversalShortestPath(idx.nodeByKey["SORC_N2"], new Set(["R1"]), {
      adj: idx.mainAdj,
      nodeByKey: idx.nodeByKey,
      startKeys: startsSorc,
    });
    assert.deepEqual(bfsSorc.map((n) => n.key), ["SORC_N1", "SORC_N2"]);

    // 2. Pathfinder with 57253 (Path of the Warrior) seeds 47175
    const probeWar = new Set(["R1", "57253", "WAR_N1"]);
    const startsWar = tg.getActiveModeStartKeys({
      forMode: "main",
      activeNodes: idx.mainNodes,
      mainNodes: idx.mainNodes,
      mainAdj: idx.mainAdj,
      ascList: idx.ascList,
      rawClass: "Ranger",
      probeSet: probeWar,
    });
    assert.ok(startsWar.includes("S_RANGER"));
    assert.ok(startsWar.includes("47175"));
    assert.equal(startsWar.includes("54447"), false);

    const allocWar = new Set(["R1", "WAR_N1", "SORC_N1"]);
    const prunedWar = tg.pruneDisconnectedUniversal(allocWar, {
      adj: idx.mainAdj,
      activeNodes: idx.mainNodes,
      startKeys: startsWar,
    });
    assert.equal(prunedWar, 1);
    assert.ok(allocWar.has("WAR_N1"));
    assert.equal(allocWar.has("SORC_N1"), false);

    const bfsWar = tg.computeUniversalShortestPath(idx.nodeByKey["WAR_N2"], new Set(["R1"]), {
      adj: idx.mainAdj,
      nodeByKey: idx.nodeByKey,
      startKeys: startsWar,
    });
    assert.deepEqual(bfsWar.map((n) => n.key), ["WAR_N1", "WAR_N2"]);
  });

  it("v8.7.0 resolvePrimaryAttrForClass covers Spirit Walker, Infiltrator, Martial Artist, Knight, Master at Arms and WS checks scan ascNodes", () => {
    assert.equal(tg.resolvePrimaryAttrForClass("", "Spirit Walker"), "Dexterity");
    assert.equal(tg.resolvePrimaryAttrForClass("", "Infiltrator"), "Dexterity");
    assert.equal(tg.resolvePrimaryAttrForClass("", "Martial Artist"), "Dexterity");
    assert.equal(tg.resolvePrimaryAttrForClass("", "Knight"), "Strength");
    assert.equal(tg.resolvePrimaryAttrForClass("", "Master at Arms"), "Strength");

    // hasAnyWeaponSetPassives & hasWeaponSet3Passives scan ascNodes
    assert.equal(
      tg.hasAnyWeaponSetPassives({
        hasActiveTreeGuide: true,
        mainNodes: [{ key: "1", build: { weaponSet: 0 } }],
        ascNodes: [{ key: "13437", build: { isAsc: true, weaponSet: 1 } }],
      }),
      true
    );
    assert.equal(
      tg.hasAnyWeaponSetPassives({
        hasActiveTreeGuide: true,
        mainNodes: [{ key: "1", build: { weaponSet: 0 } }],
        ascNodes: [{ key: "13437", build: { isAsc: true, weaponSet: 0 } }],
      }),
      false
    );
    assert.equal(
      tg.hasWeaponSet3Passives({
        hasActiveTreeGuide: true,
        mainNodes: [{ key: "1", build: { weaponSet: 0 } }],
        ascNodes: [{ key: "49122", build: { isAsc: true, weaponSet: 3 } }],
      }),
      true
    );
  });

  it("countEffectiveMainPassives computes main + max(ws1, ws2, ws3) and tallyNodesStats avoids double-counting damage lines", () => {
    const mainNodes = [
      { key: "START", kind: "classStart", name: "Start" },
      { key: "ASC1", kind: "notable", asc: "Mercenary3", name: "Asc Node" },
      { key: "FREE1", kind: "notable", isFreeAllocate: true, name: "Free Node" },
    ];
    const alloc = new Set(["START", "ASC1", "FREE1"]);
    const wsMap = {};
    for (let i = 1; i <= 96; i++) {
      const k = `M${i}`;
      mainNodes.push({ key: k, kind: "small", name: k });
      alloc.add(k);
    }
    for (let i = 1; i <= 20; i++) {
      const k1 = `W1_${i}`;
      const k2 = `W2_${i}`;
      mainNodes.push({ key: k1, kind: "small", name: k1 }, { key: k2, kind: "small", name: k2 });
      alloc.add(k1);
      alloc.add(k2);
      wsMap[k1] = 1;
      wsMap[k2] = 2;
    }

    const res = tg.countEffectiveMainPassives(alloc, wsMap, mainNodes, new Set(["START"]));
    assert.equal(res.mainCount, 96);
    assert.equal(res.ws1, 20);
    assert.equal(res.ws2, 20);
    assert.equal(res.ws3, 0);
    assert.equal(res.effective, 116, "96 shared + max(20, 20) = 116, NOT 136");

    // WS3 branch dominates when larger than WS1/WS2
    const ws3Res = tg.countEffectiveMainPassives(
      new Set(["M1", "W1_1", "W2_1", "W3_1", "W3_2", "W3_3"]),
      { W1_1: 1, W2_1: 2, W3_1: 3, W3_2: 3, W3_3: 3 },
      [
        { key: "M1", kind: "small" },
        { key: "W1_1", kind: "small" },
        { key: "W2_1", kind: "small" },
        { key: "W3_1", kind: "small" },
        { key: "W3_2", kind: "small" },
        { key: "W3_3", kind: "small" },
      ],
      new Set()
    );
    assert.equal(ws3Res.effective, 4);
    assert.equal(ws3Res.ws3, 3);

    // tallyNodesStats: mutually exclusive damage buckets (ZERO double-counting!)
    const tEleAtk = tg.tallyNodesStats([{ stats: ["12% increased Elemental Damage with Attacks"] }]);
    assert.equal(tEleAtk.crossbowDmg, 12);
    assert.equal(tEleAtk.spellDmg, 0);
    assert.equal(tEleAtk.genericDmg, 0);

    const tXbow = tg.tallyNodesStats([{ stats: ["12% increased Damage with Crossbows"] }]);
    assert.equal(tXbow.crossbowDmg, 12);
    assert.equal(tXbow.spellDmg, 0);
    assert.equal(tXbow.genericDmg, 0);

    const tSpell = tg.tallyNodesStats([{ stats: ["15% increased Elemental Damage"] }]);
    assert.equal(tSpell.crossbowDmg, 0);
    assert.equal(tSpell.spellDmg, 15);
    assert.equal(tSpell.genericDmg, 0);

    const tGen = tg.tallyNodesStats([{ stats: ["10% increased Damage"] }]);
    assert.equal(tGen.crossbowDmg, 0);
    assert.equal(tGen.spellDmg, 0);
    assert.equal(tGen.genericDmg, 10);
  });
});

// ============================================================================
// 2b. v8.7.0 Item Shopper Bug Fixes & Frontend Module Syntax / Zero-Emoji Gate
// ============================================================================
describe("v8.7.0 tab_gear.js Shopper fixes & UI invariants", () => {
  it("excludes unpriced items under explicit budget cap (Bug 8) and checks strict Spirit in Quick Shop chips (Bug 10)", () => {
    const gearSrc = fs.readFileSync(path.join(MODULES_DIR, "tab_gear.js"), "utf8");
    new vm.Script(gearSrc, { filename: "tab_gear.js" });

    // Extract matchesAdvisorBudget + getAdvisorBudgetCapEx
    const budgetCode = [
      "let advisorMaxBudgetKey = 'all';",
      "const ctx = { liveDivinePrice: 300 };",
      extractBraceFunction(gearSrc, "getAdvisorBudgetCapEx"),
      extractBraceFunction(gearSrc, "matchesAdvisorBudget"),
      "this.setCap = (k) => { advisorMaxBudgetKey = k; };",
      "this.matchesAdvisorBudget = matchesAdvisorBudget;",
    ].join("\n");
    const bBox = {};
    vm.runInNewContext(budgetCode, bBox, { filename: "tab_gear_budget_extract.js" });

    bBox.setCap("all");
    assert.equal(bBox.matchesAdvisorBudget(null), true);
    assert.equal(bBox.matchesAdvisorBudget(5000), true);

    bBox.setCap("50ex");
    assert.equal(bBox.matchesAdvisorBudget(null), false, "unpriced unique must be excluded under explicit <=50ex cap");
    assert.equal(bBox.matchesAdvisorBudget(undefined), false);
    assert.equal(bBox.matchesAdvisorBudget(0), false);
    assert.equal(bBox.matchesAdvisorBudget(35), true);
    assert.equal(bBox.matchesAdvisorBudget(65), false);

    // Extract computeLiveShopperChips and verify spiritUnreservedStrict precedence
    const chipCode = [
      "let marketScanBudget = '15ex';",
      "let marketScanSlot = 'Body Armour';",
      "let pobSlotAdvisor = null;",
      "const ctx = { pobSheet: { metrics: { fireRes: 75, coldRes: 75, lightRes: 75, chaosRes: 40, moveSpeedPct: 30, spiritUnreserved: 40, spiritUnreservedStrict: -19, manaSustainNet: 20 } }, getManaSustainInfo: () => ({ net: 20 }), detectVendorArchetype: () => 'caster' };",
      extractBraceFunction(gearSrc, "computeLiveShopperChips"),
      "this.computeLiveShopperChips = computeLiveShopperChips;",
      "this.ctx = ctx;",
    ].join("\n");
    const cBox = {};
    vm.runInNewContext(chipCode, cBox, { filename: "tab_gear_chips_extract.js" });

    const chipsStrictNeg = cBox.computeLiveShopperChips();
    assert.ok(chipsStrictNeg.some((c) => /\+Spirit/i.test(c.label)), "negative spiritUnreservedStrict must trigger +Spirit chip even when legacy spiritUnreserved is +40");

    cBox.ctx.pobSheet.metrics.spiritUnreservedStrict = 35;
    const chipsStrictOk = cBox.computeLiveShopperChips();
    assert.equal(chipsStrictOk.some((c) => /\+Spirit/i.test(c.label)), false, "healthy spiritUnreservedStrict (+35) must not show +Spirit chip");

    // parseBudgetSpec preserves fractional Divines, guards divRate > 1, and drops 50ex floor
    const parseCode = [
      "const ctx = { liveDivinePrice: 300 };",
      extractBraceFunction(gearSrc, "parseBudgetSpec"),
      extractBraceFunction(gearSrc, "splitUnlockFiltersForPayload"),
      "this.parseBudgetSpec = parseBudgetSpec;",
      "this.splitUnlockFiltersForPayload = splitUnlockFiltersForPayload;",
      "this.ctx = ctx;",
    ].join("\n");
    const pBox = {};
    vm.runInNewContext(parseCode, pBox, { filename: "tab_gear_parse_budget_extract.js" });

    const halfDiv = pBox.parseBudgetSpec("0.5div");
    assert.equal(halfDiv.amount, 0.5);
    assert.equal(halfDiv.currency, "divine");
    assert.equal(halfDiv.maxPriceEx, 150);
    assert.equal(halfDiv.key, "0.5div");

    const tenthDiv = pBox.parseBudgetSpec("0.1div");
    assert.equal(tenthDiv.amount, 0.1);
    assert.equal(tenthDiv.maxPriceEx, 30, "0.1div must not clamp up to a 50ex floor");

    const tinyDiv = pBox.parseBudgetSpec("0.01div");
    assert.equal(tinyDiv.amount, 0.05);
    assert.equal(tinyDiv.maxPriceEx, 15);

    pBox.ctx.liveDivinePrice = 1;
    assert.equal(pBox.parseBudgetSpec("0.5div").maxPriceEx, 150, "degenerate divRate <= 1 must fall back to 300");

    // splitUnlockFiltersForPayload extracts equipment.spirit -> minSpirit while preserving stat wantedMods
    const splitRes = pBox.splitUnlockFiltersForPayload([
      { statId: "equipment.spirit", label: "Sceptre Spirit", min: 146, minSpirit: 146, max: null, rawTerm: "spirit" },
      { statId: "explicit.stat_3372524247", label: "Fire Res", min: 30, max: null, rawTerm: "fire res" },
    ]);
    assert.equal(splitRes.minSpirit, 146);
    assert.equal(splitRes.wantedMods.length, 1);
    assert.equal(splitRes.wantedMods[0].statId, "explicit.stat_3372524247");

    // Virtual Cart card subtitle uses simInfo.fairNotes (not nonexistent fairSummary)
    assert.equal(gearSrc.includes("simInfo.fairSummary"), false, "tab_gear.js must not reference nonexistent simInfo.fairSummary");
    assert.ok(gearSrc.includes("simInfo.fairNotes"), "tab_gear.js must read simInfo.fairNotes");

    // app.js formatExDivPrice handles sub-1 Divines without dropping costEx to null and guards divRate > 1
    const appSrc = fs.readFileSync(path.join(REPO_ROOT, "ui", "assets", "app.js"), "utf8");
    const fmtBox = {};
    vm.runInNewContext(
      [
        "let liveDivinePrice = 300;",
        extractBraceFunction(appSrc, "formatExDivPrice"),
        "this.setRate = (r) => { liveDivinePrice = r; };",
        "this.formatExDivPrice = formatExDivPrice;",
      ].join("\n"),
      fmtBox,
      { filename: "app_format_price_extract.js" }
    );
    const subDiv = fmtBox.formatExDivPrice(null, 0.5);
    assert.equal(subDiv.costEx, 150);
    assert.equal(subDiv.short, "0.5 Div");
    assert.equal(subDiv.full, "0.5 Div (150 Ex)");

    fmtBox.setRate(1);
    assert.equal(fmtBox.formatExDivPrice(null, 0.5).costEx, 150, "divRate <= 1 must fall back to 300");
    fmtBox.setRate(300);
    assert.equal(fmtBox.formatExDivPrice(null, 2.5).costEx, 750);
    assert.equal(fmtBox.formatExDivPrice(null, 2.5).full, "2.5 Div (750 Ex)");
  });

  it("validates syntax and zero Unicode emojis across all v8.7.0 edited frontend assets", () => {
    const jsRelPaths = [
      path.join("ui", "assets", "icons.js"),
      path.join("ui", "assets", "astrolabe_canvas.js"),
      path.join("ui", "assets", "app.js"),
      path.join("ui", "assets", "modules", "tree_graph.js"),
      path.join("ui", "assets", "modules", "tab_tree.js"),
      path.join("ui", "assets", "modules", "tab_gear.js"),
    ];
    for (const rel of jsRelPaths) {
      const full = path.join(REPO_ROOT, rel);
      const src = fs.readFileSync(full, "utf8");
      new vm.Script(src, { filename: rel });
      assert.equal(EMOJI_RE.test(src), false, `Zero Unicode emojis allowed in ${rel}`);
    }
    const cssSrc = fs.readFileSync(path.join(REPO_ROOT, "ui", "assets", "app.css"), "utf8");
    assert.equal(EMOJI_RE.test(cssSrc), false, "Zero Unicode emojis allowed in ui/assets/app.css");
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

  it("reads backend chaosRate/chaosDivinePrice and treats only deterministic (Magic) Essences as 1 attempt", () => {
    // 1. Direct chaosRate from livePriceResult / craftData overrides divRate / 20 fallback
    const mktDirect = bvc.extractMarketInfo(
      { ok: true, chaosRate: 10, listings: [{ price: 10, currency: "chaos" }] },
      300
    );
    assert.equal(mktDirect.fairEx, 100, "10 chaos * 10 ex/c = 100 ex (not 150 ex from divRate/20)");

    const mktDivChaos = bvc.extractMarketInfo(
      { ok: true, chaosDivinePrice: 25, fairDisplay: "10 Chaos" },
      300
    );
    assert.equal(mktDivChaos.fairEx, 120, "10 chaos * (300/25) = 120 ex");

    // 2. Magic Essence -> deterministic expectedAttempts === 1
    const magicEss = bvc.computeVerdict(
      {
        rarity: "MAGIC",
        buyVsCraft: {
          verdict: "CRAFT",
          singleStepCostEx: 5,
          hitChancePct: 50,
          bestCraftAction: {
            id: "essence_greater_essence_of_electricity",
            name: "Greater Essence of Electricity",
            category: "essence",
            poolSize: 1,
            hitChancePct: 50,
          },
        },
      },
      null,
      300
    );
    assert.equal(magicEss.expectedAttempts, 1);
    assert.equal(magicEss.expectedHitCostEx, 5);

    // 3. Rare Essence (removes 1 random mod) -> NOT deterministic; expectedAttempts reflects hitChancePct
    const rareEss = bvc.computeVerdict(
      {
        rarity: "RARE",
        buyVsCraft: {
          verdict: "CRAFT",
          singleStepCostEx: 20,
          hitChancePct: 50,
          bestCraftAction: {
            id: "essence_perfect_essence_of_speed",
            name: "Perfect Essence of Speed",
            category: "essence",
            poolSize: 1,
            hitChancePct: 50,
            warning: "Removes 1 random non-fractured modifier",
          },
        },
      },
      null,
      300
    );
    assert.equal(rareEss.expectedAttempts, 2, "Rare Essence at 50% hit must take 2 expected attempts, not 1");
    assert.equal(rareEss.expectedHitCostEx, 40);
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

    // Cross-term ghost-socket delta with Math.round (matching PoB2 core.lua:729-731)
    assert.equal(calc("Hulking Minions", 30, 20, 1.0).total, 15, "Math.round((30+20)*1.3) - 50 = 15 (preserves flat*mult cross-term)");
    assert.equal(calc("Clarity II", 30, 0, 1.3).total, 26, "Math.round((30+20)*1.3) - Math.round(30*1.3) = 65 - 39 = 26");
    assert.equal(calc("Durability", 31, 0, 1.0).total, 3, "Math.round(31*1.1=34.1) - 31 = 3 (not 4 from Math.ceil)");

    // Raging Spirits stays flat 30 Sp regardless of count; Skeletal Brute scales with gem level curve
    const fullSpiritSandbox = {
      ctx: { pobSheet: { level: 85 }, state: { level: 85 } },
      lookupGemMeta: () => null,
    };
    const spiritCode = [
      "const POE2_GEM_REQ_LEVELS = [0, 3, 6, 10, 14, 18, 22, 26, 31, 36, 41, 46, 52, 58, 64, 66, 72, 78, 84, 90];",
      extractBraceFunction(tabSkillsSrc, "normGemNameGlobal"),
      extractBraceFunction(tabSkillsSrc, "isSpectreSkillNameGlobal"),
      extractBraceFunction(tabSkillsSrc, "isMultiReservationSpiritSkill"),
      extractBraceFunction(tabSkillsSrc, "maxGemLvlForChar"),
      extractBraceFunction(tabSkillsSrc, "getDefaultEffectiveGemLevel"),
      extractBraceFunction(tabSkillsSrc, "getBaseSpiritCostForSkillName"),
      extractBraceFunction(tabSkillsSrc, "getEffectiveBaseSpiritCost"),
      extractBraceFunction(tabSkillsSrc, "getSpiritSupportExtraCost"),
      extractBraceFunction(tabSkillsSrc, "computeSkillGroupSpiritSummary"),
      "this.getBaseSpiritCostForSkillName = getBaseSpiritCostForSkillName;",
      "this.computeSkillGroupSpiritSummary = computeSkillGroupSpiritSummary;",
      "this.isMultiReservationSpiritSkill = isMultiReservationSpiritSkill;",
    ].join("\n");
    vm.runInNewContext(spiritCode, fullSpiritSandbox, { filename: "tab_skills_full_spirit_extract.js" });

    assert.equal(fullSpiritSandbox.isMultiReservationSpiritSkill("Raging Spirits"), false);
    assert.equal(fullSpiritSandbox.isMultiReservationSpiritSkill("Skeletal Brute"), true);

    const srsSum = fullSpiritSandbox.computeSkillGroupSpiritSummary(
      { name: "Raging Spirits", level: 16, count: 12 },
      []
    );
    assert.equal(srsSum.countN, 1);
    assert.equal(srsSum.totalSp, 30, "Raging Spirits must stay flat 30 Sp regardless of count=12");

    const bruteLv19 = fullSpiritSandbox.computeSkillGroupSpiritSummary(
      { name: "Skeletal Brute", level: 19, count: 3 },
      []
    );
    assert.equal(bruteLv19.baseSp, 48, "Lv 19 Skeletal Brute must cost 48 Sp (not Lv 1 165 Sp)");
    assert.equal(bruteLv19.totalSp, 144, "3x Lv 19 Skeletal Brutes = 144 Sp");
    assert.equal(fullSpiritSandbox.getBaseSpiritCostForSkillName("Skeletal Brute"), 48, "Char Lv 85 defaults to Lv 19 Brute = 48 Sp");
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

    // Batch average fallback filters ev.isWaystone !== false && !ev.isTablet and divides by total waystone count
    assert.ok(wsSrc.includes("ev.isWaystone !== false && !ev.isTablet"), "tools_waystone.js must filter waystones cleanly");
    assert.ok(wsSrc.includes("calcBatchAvg(dropSum, waystoneCnt)"), "tools_waystone.js must divide dropSum by total waystoneCnt");
    assert.ok(wsSrc.includes("calcBatchAvg(packSum, waystoneCnt)"), "tools_waystone.js must divide packSum by total waystoneCnt");
  });
});

describe("craft_studio.js & craft_studio_sim.js (Tab 5 Craft Studio)", () => {
  it("boots Craft Studio Workbench, renders 9 method categories, Omens, Calculator & zero emojis", async () => {
    const mockRoot = { innerHTML: "", querySelectorAll: () => [], querySelector: () => null };
    const doc = {
      getElementById: (id) => (id === "craftStudioRoot" ? mockRoot : null),
      querySelector: () => null,
      querySelectorAll: () => [],
    };
    const { window: w1 } = loadBrowserModule("craft_studio_sim.js", { document: doc });
    const { window: w2 } = loadBrowserModule("craft_studio.js", {
      document: doc,
      window: { OmenModules: w1.OmenModules },
    });
    assert.equal(typeof w2.OmenModules.createCraftStudio, "function");
    assert.equal(typeof w1.OmenModules.createCraftStudioSim, "function");

    const mockCatalog = {
      ok: true,
      gamePatch: "1.0.1.1",
      weightSource: "poe2db-empirical-v2",
      weightCount: 1136,
      overrideCount: 106,
      divineEx: 150,
      pricesEx: { "exalted orb": 1, "orb of transmutation": 0.05 },
      bases: [{ name: "Desolate Crossbow", itemType: "Crossbow", group: "Two-Handed Weapon", reqLevel: 72, socketLimit: 2, implicit: "" }],
      essences: [],
      methods: [
        { id: "transmute", name: "Orb of Transmutation", category: "Currencies", shortDesc: "Normal -> Magic", currencyName: "Orb of Transmutation", compatibleOmens: [] },
        { id: "exalt", name: "Exalted Orb", category: "Currencies", shortDesc: "Add 1 Rare mod", currencyName: "Exalted Orb", compatibleOmens: ["Omen of Sinistral Exaltation"] }
      ],
      omens: [
        { name: "Omen of Sinistral Exaltation", group: "Exalt", shortDesc: "Prefix only", appliesTo: ["exalt"], isSaga: false },
        { name: "Aldur's Saga", group: "Saga", shortDesc: "Lucky tier", appliesTo: ["transmute"], isSaga: true }
      ]
    };
    const mockPool = {
      ok: true,
      base: mockCatalog.bases[0],
      pool: {
        ok: true, baseName: "Desolate Crossbow", itemType: "Crossbow", itemLevel: 82,
        maxPrefixes: 3, maxSuffixes: 3, socketLimit: 2, preservedBone: "Preserved Jawbone",
        weightMode: "weighted", weightSource: "poe2db-empirical-v2", totalPrefixWeight: 1000, totalSuffixWeight: 1000,
        pobScored: true,
        groups: [{
          group: "LocalPhysicalDamagePercent", kind: "Prefix", pool: "normal", label: "Phys %",
          topModId: "LocalIncreasedPhysicalDamagePercent8", topText: "(155-169)% increased Physical Damage",
          topLevel: 82, totalBaseTiers: 8, eligibleTierCount: 8, groupWeight: 3200, oddsPct: 12.5,
          maxDeltaDpsPct: 38.4, maxDeltaEhpPct: 0, maxDeltaScore: 38.4, modTags: ["physical", "damage", "attack"],
          tiers: [{ modId: "LocalIncreasedPhysicalDamagePercent8", affix: "Merciless", text: "(155-169)% increased Physical Damage", lines: ["(155-169)% increased Physical Damage"], ranges: [{ lo: 155, hi: 169 }], level: 82, tierRank: 1, totalTiers: 8, weight: 25, oddsPct: 0.4, deltaDpsPct: 38.4, deltaEhpPct: 0, deltaScore: 38.4, modTags: ["physical"] }]
        }],
        essences: [], augments: []
      },
      freshItem: {
        name: "Desolate Crossbow", baseName: "Desolate Crossbow", itemType: "Crossbow",
        rarity: "NORMAL", itemLevel: 82, quality: 0, sockets: 0, socketedRunes: [],
        maxPrefixes: 3, maxSuffixes: 3, implicits: [], enchants: [], affixes: []
      },
      freshLocalStats: { pdps: 120, edps: 0, totalDps: 120 },
      freshRawText: "Rarity: Normal\nDesolate Crossbow\nItem Level: 82"
    };

    const studio = w2.OmenModules.createCraftStudio({
      isLocalBridge: true,
      state: { activeTab: "craft" },
      pobEngineStatus: { ready: true },
      escHtml: (s) => String(s || ""),
      ico: () => "",
      fmtPobPct: (v) => `${v >= 0 ? "+" : ""}${Number(v || 0).toFixed(1)}%`,
      pobVerdictColor: () => "#c89e4f",
      showToast: () => {},
      copyText: () => {},
      openExternalUrl: () => {},
      setTab: () => {},
      getEffectiveGearMap: () => ({}),
      apiFetch: async (url) => ({
        ok: true,
        json: async () => {
          if (url === "/api/craft/catalog") return mockCatalog;
          if (url === "/api/craft/stash") return { ok: true, items: [] };
          if (url === "/api/craft/pool") return mockPool;
          if (url === "/api/craft/eval") return { ok: true, compare: null, tradeUrl: "" };
          return { ok: true };
        }
      })
    });
    await studio.ensureBooted();
    assert.match(mockRoot.innerHTML, /Desolate Crossbow/);
    assert.match(mockRoot.innerHTML, /Goal Calculator/);
    assert.match(mockRoot.innerHTML, /Currencies/);
    assert.match(mockRoot.innerHTML, /Desecrate/);
    assert.match(mockRoot.innerHTML, /poe2db-empirical-v2/);
    assert.equal(EMOJI_RE.test(mockRoot.innerHTML), false, "Craft Studio Workbench HTML must contain zero emojis");

    // Verify Magic asymmetric ring caps (Dusk 4P/2S -> 2P/0S, Gloam 2P/4S -> 0P/2S, Jewel 2P/2S -> 1P/1S) & 300 fallback divRate
    const csSrc = fs.readFileSync(path.join(MODULES_DIR, "craft_studio.js"), "utf8");
    const capBox = {};
    vm.runInNewContext(
      `${extractBraceFunction(csSrc, "getEffectiveAffixLimits")}\nthis.getEffectiveAffixLimits = getEffectiveAffixLimits;`,
      capBox,
      { filename: "craft_studio_limits_extract.js" }
    );
    const limDusk = capBox.getEffectiveAffixLimits({ rarity: "MAGIC", itemType: "Ring", maxPrefixes: 4, maxSuffixes: 2 });
    assert.deepEqual({ maxP: limDusk.maxP, maxS: limDusk.maxS }, { maxP: 2, maxS: 0 });
    const limGloam = capBox.getEffectiveAffixLimits({ rarity: "MAGIC", itemType: "Ring", maxPrefixes: 2, maxSuffixes: 4 });
    assert.deepEqual({ maxP: limGloam.maxP, maxS: limGloam.maxS }, { maxP: 0, maxS: 2 });
    const limStd = capBox.getEffectiveAffixLimits({ rarity: "MAGIC", itemType: "Ring", maxPrefixes: 3, maxSuffixes: 3 });
    assert.deepEqual({ maxP: limStd.maxP, maxS: limStd.maxS }, { maxP: 1, maxS: 1 });
    const limJewel = capBox.getEffectiveAffixLimits({ rarity: "MAGIC", itemType: "Jewel", maxPrefixes: 2, maxSuffixes: 2 });
    assert.deepEqual({ maxP: limJewel.maxP, maxS: limJewel.maxS }, { maxP: 1, maxS: 1 });
    assert.ok(!csSrc.includes("st.catalog.divineEx) || 150"), "craft_studio.js fallback divineEx must be unified to 300");

    // Verify Desecrated tab computes non-zero odds from basePool weights (NOT st.pool.totalPrefixWeight)
    const desPool = {
      ...mockPool,
      pool: {
        ...mockPool.pool,
        totalPrefixWeight: 100000,
        totalSuffixWeight: 100000,
        groups: [
          ...mockPool.pool.groups,
          {
            group: "DesecratedPhys", kind: "Prefix", pool: "desecrated", label: "Desecrated Phys",
            topModId: "DesPhys1", topText: "(80-99)% increased Physical Damage",
            topLevel: 82, totalBaseTiers: 1, eligibleTierCount: 1, groupWeight: 1, oddsPct: 0,
            maxDeltaDpsPct: 15, maxDeltaEhpPct: 0, maxDeltaScore: 15, modTags: ["physical"],
            tiers: [{ modId: "DesPhys1", affix: "Abyssal", text: "(80-99)% increased Physical Damage", lines: ["(80-99)% increased Physical Damage"], ranges: [{ lo: 80, hi: 99 }], level: 82, tierRank: 1, totalTiers: 1, weight: 1, oddsPct: 0, deltaDpsPct: 15, deltaEhpPct: 0, deltaScore: 15, modTags: ["physical"] }]
          },
          {
            group: "DesecratedCold", kind: "Prefix", pool: "desecrated", label: "Desecrated Cold",
            topModId: "DesCold1", topText: "Adds Cold Damage",
            topLevel: 82, totalBaseTiers: 1, eligibleTierCount: 1, groupWeight: 1, oddsPct: 0,
            maxDeltaDpsPct: 10, maxDeltaEhpPct: 0, maxDeltaScore: 10, modTags: ["cold"],
            tiers: [{ modId: "DesCold1", affix: "Abyssal", text: "Adds Cold Damage", lines: ["Adds Cold Damage"], ranges: [], level: 82, tierRank: 1, totalTiers: 1, weight: 1, oddsPct: 0, deltaDpsPct: 10, deltaEhpPct: 0, deltaScore: 10, modTags: ["cold"] }]
          }
        ]
      }
    };
    const desRoot = { innerHTML: "", querySelectorAll: () => [], querySelector: () => null };
    const desDoc = {
      getElementById: (id) => (id === "craftStudioRoot" ? desRoot : null),
      querySelector: () => null,
      querySelectorAll: () => [],
    };
    let capturedPoolTabHandlers = {};
    desRoot.querySelectorAll = (sel) => {
      if (sel === "[data-cs-pooltab]") {
        const btn = { dataset: { csPooltab: "desecrated" }, onclick: null };
        capturedPoolTabHandlers.desecrated = btn;
        return [btn];
      }
      return [];
    };
    const { window: dw1 } = loadBrowserModule("craft_studio_sim.js", { document: desDoc });
    const { window: dw2 } = loadBrowserModule("craft_studio.js", {
      document: desDoc,
      window: { OmenModules: dw1.OmenModules },
    });
    const desStudio = dw2.OmenModules.createCraftStudio({
      isLocalBridge: true,
      state: { activeTab: "craft" },
      pobEngineStatus: { ready: true },
      escHtml: (s) => String(s || ""),
      ico: () => "",
      fmtPobPct: (v) => `${v >= 0 ? "+" : ""}${Number(v || 0).toFixed(1)}%`,
      pobVerdictColor: () => "#c89e4f",
      showToast: () => {},
      copyText: () => {},
      openExternalUrl: () => {},
      setTab: () => {},
      getEffectiveGearMap: () => ({}),
      apiFetch: async (url) => ({
        ok: true,
        json: async () => {
          if (url === "/api/craft/catalog") return mockCatalog;
          if (url === "/api/craft/stash") return { ok: true, items: [] };
          if (url === "/api/craft/pool") return desPool;
          if (url === "/api/craft/eval") return { ok: true, compare: null, tradeUrl: "" };
          return { ok: true };
        }
      })
    });
    await desStudio.ensureBooted();
    assert.ok(capturedPoolTabHandlers.desecrated && typeof capturedPoolTabHandlers.desecrated.onclick === "function");
    capturedPoolTabHandlers.desecrated.onclick();
    assert.match(desRoot.innerHTML, /50\.00%/, "Desecrated tab with two equal-weight prefixes must show 50.00%, not 0.00%");
    assert.equal(desRoot.innerHTML.includes(">0.00%<"), false, "Desecrated tab must not show 0.00% odds");
  });
});
