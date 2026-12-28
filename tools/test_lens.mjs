#!/usr/bin/env node
// Omen v8.8.0 — Stash & Reward Lens + Currency Exchange Unit & Lifecycle Tests
// Zero external dependencies (node:test + node:assert/strict).
// Run with: node --test tools/test_lens.mjs

import assert from "node:assert/strict";
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { describe, it } from "node:test";
import { fileURLToPath } from "node:url";
import vm from "node:vm";

const require = createRequire(import.meta.url);

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "..");
const LENS_MOD_PATH = path.join(REPO_ROOT, "ui", "assets", "modules", "tools_lens.js");
const ECON_MOD_PATH = path.join(REPO_ROOT, "ui", "assets", "modules", "tools_economy.js");
const SELF_TEST_PATH = path.join(REPO_ROOT, "tools", "test_lens.mjs");

// Gate 05 Forbidden Emoji/Dingbat Regex (matches Omen QA spec)
const EMOJI_RE = /[\u{1F300}-\u{1FAFF}\u{2600}-\u{26FF}\u{2700}-\u{27BF}\u{FE0F}\u{200D}]/u;

// ---------------------------------------------------------------------------
// Minimal Mock DOM Harness for Multi-Step Controller Lifecycle Testing
// ---------------------------------------------------------------------------

function makeClassList(initial = "") {
  const set = new Set(String(initial || "").split(/\s+/).filter(Boolean));
  return {
    add: (...cls) => cls.forEach((c) => set.add(c)),
    remove: (...cls) => cls.forEach((c) => set.delete(c)),
    toggle: (c, force) => {
      if (force === undefined) {
        if (set.has(c)) { set.delete(c); return false; }
        set.add(c); return true;
      }
      if (force) set.add(c);
      else set.delete(c);
      return Boolean(force);
    },
    contains: (c) => set.has(c),
    toString: () => Array.from(set).join(" ")
  };
}

function kebabToCamel(s) {
  return String(s || "").replace(/-([a-z0-9])/gi, (_, ch) => ch.toUpperCase());
}

function parseAttributes(attrStr) {
  const attrs = {};
  const re = /([a-zA-Z0-9_:-]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'))?/g;
  let m;
  while ((m = re.exec(attrStr))) {
    attrs[m[1].toLowerCase()] = m[2] ?? m[3] ?? "";
  }
  return attrs;
}

function createMockElement(tagName, attrs = {}, doc = null) {
  let _innerHTML = "";
  const el = {
    tagName: String(tagName || "DIV").toUpperCase(),
    id: attrs.id || "",
    className: attrs.class || "",
    classList: makeClassList(attrs.class || ""),
    style: {},
    value: attrs.value ?? "",
    textContent: "",
    dataset: {},
    attrs: { ...attrs },
    children: [],
    parentNode: null,
    onclick: null,
    oninput: null,
    onchange: null,
    onmouseenter: null,
    onmouseleave: null,
    ondrop: null,
    ondragover: null,
    ondragenter: null,
    ondragleave: null,
    setAttribute(k, v) {
      this.attrs[String(k).toLowerCase()] = String(v);
      if (k === "id") this.id = String(v);
      if (k === "class") {
        this.className = String(v);
        this.classList = makeClassList(v);
      }
    },
    getAttribute(k) {
      return this.attrs[String(k).toLowerCase()] ?? null;
    },
    appendChild(child) {
      child.parentNode = this;
      this.children.push(child);
      if (doc && child.id) doc._byId.set(child.id, child);
      return child;
    },
    insertBefore(child, refNode) {
      child.parentNode = this;
      const idx = this.children.indexOf(refNode);
      if (idx >= 0) this.children.splice(idx, 0, child);
      else this.children.unshift(child);
      if (doc && child.id) doc._byId.set(child.id, child);
      return child;
    },
    querySelectorAll(sel) {
      const results = [];
      const visit = (node) => {
        for (const ch of node.children) {
          if (matchesSimpleSelector(ch, sel)) results.push(ch);
          visit(ch);
        }
      };
      visit(this);
      return results;
    },
    click() {
      if (typeof this.onclick === "function") this.onclick({ target: this, preventDefault() {}, stopPropagation() {} });
    },
    get innerHTML() {
      return _innerHTML;
    },
    set innerHTML(html) {
      _innerHTML = String(html || "");
      // Unregister previous descendants from doc._byId
      const unregister = (node) => {
        for (const ch of node.children) {
          if (doc && ch.id && doc._byId.get(ch.id) === ch) doc._byId.delete(ch.id);
          unregister(ch);
        }
      };
      unregister(this);
      this.children = [];
      // Parse tags with id, class, or data-* attributes into flat-ish queryable nodes
      const tagRe = /<(button|input|div|span|select|img|details|summary|strong|a)\b([^>]*)>/gi;
      let m;
      while ((m = tagRe.exec(_innerHTML))) {
        const t = m[1];
        const parsed = parseAttributes(m[2]);
        const child = createMockElement(t, parsed, doc);
        child.parentNode = this;
        this.children.push(child);
        if (doc && child.id) doc._byId.set(child.id, child);
      }
    }
  };
  for (const [k, v] of Object.entries(attrs)) {
    if (k.startsWith("data-")) {
      el.dataset[kebabToCamel(k.slice(5))] = v;
    }
  }
  return el;
}

function matchesSimpleSelector(el, sel) {
  const s = String(sel || "").trim();
  if (s.startsWith("#")) return el.id === s.slice(1);
  if (s.startsWith(".")) return el.classList.contains(s.slice(1));
  const dm = s.match(/^\[([a-z0-9_-]+)(?:="([^"]*)")?\]$/i);
  if (dm) {
    const attrKey = dm[1].toLowerCase();
    if (!(attrKey in el.attrs)) return false;
    return dm[2] === undefined ? true : el.attrs[attrKey] === dm[2];
  }
  return false;
}

function createMockDom(initialIds = []) {
  const doc = {
    _byId: new Map(),
    createElement(tag) {
      return createMockElement(tag, {}, doc);
    },
    getElementById(id) {
      return doc._byId.get(id) || null;
    }
  };
  for (const id of initialIds) {
    const el = createMockElement("div", { id }, doc);
    doc._byId.set(id, el);
  }
  return doc;
}

function loadLensSandbox(initialIds = ["lensRoot"]) {
  const doc = createMockDom(initialIds);
  const listeners = new Map();
  const win = {
    OmenModules: {},
    ARC_ICONS: {
      coin: "<svg/>",
      sparklineSvg: (pts, up) => `<svg class="sparkline-svg" data-up="${up}" data-pts="${(pts || []).length}"></svg>`
    },
    addEventListener(evt, fn) {
      if (!listeners.has(evt)) listeners.set(evt, new Set());
      listeners.get(evt).add(fn);
    },
    removeEventListener(evt, fn) {
      if (listeners.has(evt)) listeners.get(evt).delete(fn);
    },
    dispatchEvent(evt, payload) {
      const set = listeners.get(evt);
      if (!set) return;
      for (const fn of Array.from(set)) fn(payload);
    },
    _listeners: listeners
  };
  const sandbox = {
    window: win,
    globalThis: win,
    document: doc,
    console,
    navigator: {},
    setTimeout,
    clearTimeout,
    Buffer
  };
  const src = fs.readFileSync(LENS_MOD_PATH, "utf8");
  vm.runInNewContext(src, sandbox, { filename: "tools_lens.js" });
  return { window: win, document: doc, helpers: win.OmenLensHelpers, createToolsLens: win.OmenModules.createToolsLens };
}

function loadEconomySandbox(initialIds = ["economyPopover", "econRatesList", "econRatioStrip", "econCategoryTabs", "leaguePill", "diagEconomyRoot"]) {
  const doc = createMockDom(initialIds);
  const pop = doc.getElementById("economyPopover");
  const list = doc.getElementById("econRatesList");
  pop.appendChild(list);

  const win = {
    OmenModules: {},
    ARC_ICONS: {
      coin: "<svg/>",
      sparklineSvg: (pts, up) => `<svg class="sparkline-svg" data-up="${up}" data-pts="${(pts || []).length}"></svg>`
    }
  };
  const sandbox = {
    window: win,
    globalThis: win,
    document: doc,
    console,
    navigator: {},
    setTimeout,
    clearTimeout
  };
  // Load lens helpers first (just like browser) then tools_economy.js
  vm.runInNewContext(fs.readFileSync(LENS_MOD_PATH, "utf8"), sandbox, { filename: "tools_lens.js" });
  vm.runInNewContext(fs.readFileSync(ECON_MOD_PATH, "utf8"), sandbox, { filename: "tools_economy.js" });
  return { window: win, document: doc, createToolsEconomy: win.OmenModules.createToolsEconomy };
}

function makeMockCtx(apiRoutes = {}) {
  const calls = {
    api: [],
    toasts: [],
    externalUrls: [],
    copied: [],
    drawerCalls: [],
    roiRefreshes: 0,
    lensSubViews: []
  };
  const ctx = {
    state: { activeTab: "overview", level: 88 },
    isLocalBridge: true,
    API_BASE: "http://127.0.0.1:8765",
    liveDivinePrice: 300,
    syncCenterOpen: false,
    toolsDrawerOpen: false,
    pobConfigOpen: false,
    escHtml: (s) =>
      String(s == null ? "" : s)
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;"),
    ico: (name) => `<i data-ico="${name}"></i>`,
    shortTime: () => "12:30",
    renderSkeletonRows: (n) => `<div class="skel-${n}"></div>`,
    showToast: (msg) => calls.toasts.push(String(msg)),
    copyText: (txt) => calls.copied.push(String(txt)),
    openExternalUrl: (u) => calls.externalUrls.push(String(u)),
    openSyncCenter: () => {},
    openToolsDrawer: (open, tab) => calls.drawerCalls.push({ open, tab }),
    renderPobConfigBar: () => {},
    invalidatePobCaches: () => {},
    renderUpgradeAdvisor: () => {},
    computeGearSummary: () => ({}),
    renderOverview: () => {},
    roiMod: {
      fetchRoiSession: () => { calls.roiRefreshes += 1; }
    },
    lensMod: {
      openSubView: (v) => calls.lensSubViews.push(v)
    },
    apiFetch: async (url, opts = {}) => {
      const method = (opts && opts.method) || "GET";
      let body = null;
      if (opts && typeof opts.body === "string") {
        try { body = JSON.parse(opts.body); } catch (_) { body = opts.body; }
      }
      calls.api.push({ url, method, body });
      const key = `${method} ${url.split("?")[0]}`;
      const handler = apiRoutes[key] || apiRoutes[url];
      if (!handler) {
        return { ok: false, status: 404, json: async () => ({ ok: false, error: `Unmocked ${key}` }) };
      }
      const payload = typeof handler === "function" ? await handler({ url, method, body }) : handler;
      return {
        ok: payload && payload.ok !== false,
        status: payload && payload._status ? payload._status : 200,
        json: async () => payload
      };
    }
  };
  return { ctx, calls };
}

// ===========================================================================
// 1. GATE 05 STATIC AUDIT — ZERO UNICODE EMOJIS OR DINGBATS
// ===========================================================================

describe("Gate 05: Zero Unicode Emojis & Dingbats Audit", () => {
  for (const [label, filePath] of [
    ["ui/assets/modules/tools_lens.js", LENS_MOD_PATH],
    ["ui/assets/modules/tools_economy.js", ECON_MOD_PATH],
    ["tools/test_lens.mjs", SELF_TEST_PATH]
  ]) {
    it(`${label} contains zero forbidden Unicode emoji or dingbat characters`, () => {
      const src = fs.readFileSync(filePath, "utf8");
      const m = src.match(EMOJI_RE);
      assert.equal(m, null, `Found forbidden Unicode character "${m && m[0]}" in ${label}`);
    });
  }
});

// ===========================================================================
// 2. PURE HELPER UNIT TESTS (OmenLensHelpers)
// ===========================================================================

describe("OmenLensHelpers pure unit tests", () => {
  const { helpers } = loadLensSandbox();

  it("convertCurrencyAmount converts Divine <-> Chaos <-> Exalted accurately", () => {
    const d1 = helpers.convertCurrencyAmount(1, "div", 300, 20);
    assert.equal(d1.div, 1);
    assert.equal(d1.chaos, 20);
    assert.equal(d1.ex, 300);

    const d5 = helpers.convertCurrencyAmount(5, "Divine", 300, 20);
    assert.equal(d5.div, 5);
    assert.equal(d5.chaos, 100);
    assert.equal(d5.ex, 1500);

    const c100 = helpers.convertCurrencyAmount(100, "chaos", 300, 20);
    assert.equal(c100.div, 5);
    assert.equal(c100.chaos, 100);
    assert.equal(c100.ex, 1500);

    const e150 = helpers.convertCurrencyAmount(150, "exalted", 300, 20);
    assert.equal(e150.div, 0.5);
    assert.equal(e150.chaos, 10);
    assert.equal(e150.ex, 150);
  });

  it("convertCurrencyAmount safely handles 0, negative, NaN, and bad rates", () => {
    for (const bad of [0, -10, NaN, "", null, undefined, "abc"]) {
      const r = helpers.convertCurrencyAmount(bad, "div", 300, 20);
      assert.equal(r.div, 0);
      assert.equal(r.chaos, 0);
      assert.equal(r.ex, 0);
    }
    const fallback = helpers.convertCurrencyAmount(1, "div", 0, -5);
    assert.equal(fallback.divEx, 300);
    assert.equal(fallback.chaosPerDiv, 20);
    assert.equal(fallback.ex, 300);
    assert.equal(fallback.chaos, 20);
  });

  it("filterLensItems filters across all thresholds, build matches, and search text", () => {
    const sample = [
      { id: "a", name: "Omen of Whittling", category: "ritual", panelLabel: "Ritual", totalEx: 900, totalChaos: 60, totalDiv: 3.0, buildRelevant: true, buildNote: "BIS suffix reroll" },
      { id: "b", name: "Divine Orb", category: "currency", panelLabel: "Stash", totalEx: 300, totalChaos: 20, totalDiv: 1.0, buildRelevant: false },
      { id: "c", name: "Chaos Orb", category: "currency", panelLabel: "Stash", totalEx: 15, totalChaos: 1.0, totalDiv: 0.05, buildRelevant: false },
      { id: "d", name: "Exalted Orb", category: "currency", panelLabel: "Inventory", totalEx: 3, totalChaos: 0.2, totalDiv: 0.01, buildRelevant: false },
      { id: "e", name: "Regal Shard", category: "currency", panelLabel: "Stash", totalEx: 0.4, totalChaos: 0.03, totalDiv: 0.001, buildRelevant: false }
    ];

    assert.equal(helpers.filterLensItems(sample, "all", "").length, 5);
    assert.deepEqual(helpers.filterLensItems(sample, "1ex", "").map((x) => x.id), ["a", "b", "c", "d"]);
    assert.deepEqual(helpers.filterLensItems(sample, "1chaos", "").map((x) => x.id), ["a", "b", "c"]);
    assert.deepEqual(helpers.filterLensItems(sample, "0.1div", "").map((x) => x.id), ["a", "b"]);
    assert.deepEqual(helpers.filterLensItems(sample, "build", "").map((x) => x.id), ["a"]);
    assert.deepEqual(helpers.filterLensItems(sample, "all", "whittling").map((x) => x.id), ["a"]);
    assert.deepEqual(helpers.filterLensItems(sample, "all", "inventory").map((x) => x.id), ["d"]);
    assert.deepEqual(helpers.filterLensItems(sample, "1chaos", "orb").map((x) => x.id), ["b", "c"]);
  });

  it("computePanelTotals and selectBestPick aggregate multi-panel Stash + Inventory + Reward items", () => {
    const items = [
      { id: "s1", name: "Divine Orb", panel: "stash", count: 2, unitEx: 300, totalEx: 600, confidence: 0.98, buildRelevant: false },
      { id: "s2", name: "Exalted Orb", panel: "stash", count: 100, unitEx: 1, totalEx: 100, confidence: 0.99, buildRelevant: false },
      { id: "i1", name: "Fracturing Orb", panel: "inventory", count: 1, unitEx: 450, totalEx: 450, confidence: 0.94, buildRelevant: true },
      { id: "r1", name: "Omen of Whittling", panel: "reward", count: 1, unitEx: 900, totalEx: 900, confidence: 0.96, buildRelevant: true }
    ];

    const totals = helpers.computePanelTotals(items, 300, 20);
    assert.equal(totals.stashEx, 700);
    assert.equal(totals.inventoryEx, 450);
    assert.equal(totals.rewardEx, 900);
    assert.equal(totals.grandTotalEx, 2050);
    assert.equal(totals.nonZeroPanels.length, 3);
    assert.equal(totals.panels.stash.slotCount, 2);
    assert.equal(totals.panels.stash.itemCount, 102);
    assert.equal(totals.buildMatchCount, 2);

    const best = helpers.selectBestPick(items);
    assert.equal(best.id, "r1");

    // Explicit isBestPick wins when backend sets it
    const tagged = items.map((x) => ({ ...x, isBestPick: x.id === "i1" }));
    assert.equal(helpers.selectBestPick(tagged).id, "i1");
    assert.equal(helpers.selectBestPick([]), null);
  });

  it("groupLensItems merges duplicate items across slots and sorts by totalEx desc", () => {
    const items = [
      { id: "s1", name: "Exalted Orb", panel: "stash", panelLabel: "Stash", count: 20, unitEx: 1, totalEx: 20 },
      { id: "i1", name: "Exalted Orb", panel: "inventory", panelLabel: "Inventory", count: 15, unitEx: 1, totalEx: 15 },
      { id: "s2", name: "Divine Orb", panel: "stash", panelLabel: "Stash", count: 1, unitEx: 300, totalEx: 300 }
    ];
    const grouped = helpers.groupLensItems(items, 300, 20);
    assert.equal(grouped.length, 2);
    assert.equal(grouped[0].name, "Divine Orb");
    assert.equal(grouped[1].name, "Exalted Orb");
    assert.equal(grouped[1].count, 35);
    assert.equal(grouped[1].totalEx, 35);
    assert.equal(grouped[1].slotCount, 2);
    assert.deepEqual(Array.from(grouped[1].slotIds), ["s1", "i1"]);
    assert.equal(grouped[1].panelLabel, "Stash + Inventory");
  });

  it("exports OmenLensHelpers and createToolsLens cleanly via Node module.exports", () => {
    const cjs = require(LENS_MOD_PATH);
    assert.equal(typeof cjs.createToolsLens, "function");
    assert.equal(typeof cjs.OmenLensHelpers.convertCurrencyAmount, "function");
    const conv = cjs.OmenLensHelpers.convertCurrencyAmount(2, "div", 306, 18);
    assert.equal(conv.div, 2);
    assert.equal(conv.chaos, 36);
    assert.equal(conv.ex, 612);
  });

  it("validateImageFile accepts valid PNG/JPG/WebP <= 20MB and rejects invalid inputs", () => {
    assert.equal(helpers.validateImageFile({ type: "image/png", size: 512000, name: "stash.png" }).ok, true);
    assert.equal(helpers.validateImageFile({ type: "image/jpeg", size: 1024, name: "ritual.jpg" }).ok, true);
    assert.equal(helpers.validateImageFile({ type: "image/webp", size: 2048, name: "quad.webp" }).ok, true);
    assert.equal(helpers.validateImageFile({ type: "", size: 2048, name: "dragged.png" }).ok, true);

    assert.equal(helpers.validateImageFile(null).ok, false);
    assert.equal(helpers.validateImageFile({ type: "image/svg+xml", size: 500, name: "x.svg" }).ok, false);
    assert.equal(helpers.validateImageFile({ type: "application/pdf", size: 500, name: "x.pdf" }).ok, false);
    assert.equal(helpers.validateImageFile({ type: "image/png", size: 0, name: "empty.png" }).ok, false);
    assert.equal(helpers.validateImageFile({ type: "image/png", size: 21 * 1024 * 1024, name: "huge.png" }).ok, false);
  });

  it("normalizeCheatSheetSearch supports tab scope and cross-mechanic global search", () => {
    const mechanics = [
      {
        id: "currency",
        label: "Currency",
        subtitle: "Core orbs",
        items: [
          { name: "Divine Orb", unitEx: 300, category: "currency" },
          { name: "Chaos Orb", unitEx: 15, category: "currency" }
        ]
      },
      {
        id: "ritual",
        label: "Ritual Omens",
        subtitle: "Omens",
        items: [
          { name: "Omen of Whittling", unitEx: 1200, category: "ritual" },
          { name: "Audience with the King", unitEx: 420, category: "ritual" }
        ]
      },
      {
        id: "uniques",
        label: "Top Uniques",
        subtitle: "Uniques",
        items: [
          { name: "Astramentis", baseType: "Stellar Amulet", unitEx: 9000, category: "uniques" }
        ]
      }
    ];

    const tabRes = helpers.normalizeCheatSheetSearch(mechanics, "currency", "");
    assert.equal(tabRes.isGlobalSearch, false);
    assert.equal(tabRes.activeMechanic.id, "currency");
    assert.equal(tabRes.items.length, 2);

    const globalRes = helpers.normalizeCheatSheetSearch(mechanics, "currency", "whittling");
    assert.equal(globalRes.isGlobalSearch, true);
    assert.equal(globalRes.totalMatches, 1);
    assert.equal(globalRes.items[0].name, "Omen of Whittling");
    assert.equal(globalRes.items[0]._mechLabel, "Ritual Omens");

    const baseRes = helpers.normalizeCheatSheetSearch(mechanics, "currency", "stellar");
    assert.equal(baseRes.totalMatches, 1);
    assert.equal(baseRes.items[0].name, "Astramentis");
  });

  it("buildDemoScanFixture produces valid SVG data URL and normalized multi-panel items", () => {
    const { scan, imgDataUrl } = helpers.buildDemoScanFixture(320, 16, "Test League");
    assert.ok(imgDataUrl.startsWith("data:image/svg+xml;charset=utf-8,"));
    assert.equal(scan.isDemo, true);
    assert.equal(scan.divinePrice, 320);
    assert.equal(scan.chaosPerDiv, 16);
    assert.ok(scan.items.length >= 16);
    assert.ok(scan.bestPick);
    assert.equal(scan.bestPick.isBestPick, true);
    assert.equal(scan.totals.nonZeroPanels.length, 3);
    for (const it of scan.items) {
      assert.equal(it.rectNorm.length, 4);
      assert.ok(it.rectNorm[0] >= 0 && it.rectNorm[0] <= 1);
      assert.ok(it.rectNorm[1] >= 0 && it.rectNorm[1] <= 1);
    }
  });
});

// ===========================================================================
// 3. MULTI-STEP UI CONTROLLER LIFECYCLE TEST (createToolsLens)
// ===========================================================================

describe("createToolsLens full multi-step UI lifecycle", () => {
  it("runs activate -> sync -> paste/scan -> filter/select -> ROI log -> cheatsheet -> deactivate", async () => {
    const sb = loadLensSandbox(["lensRoot"]);
    const mockScanResp = {
      ok: true,
      league: "Conquerors of Wraeclast",
      mode: "auto",
      imageWidth: 1920,
      imageHeight: 1080,
      divinePrice: 300,
      chaosPerDiv: 20,
      elapsedMs: 118,
      templateCount: 1050,
      matchedCount: 3,
      totalSlots: 4,
      items: [
        {
          id: "slot-0",
          name: "Omen of Whittling",
          category: "ritual",
          panel: "reward",
          panelLabel: "Ritual",
          count: 1,
          unitEx: 900,
          totalEx: 900,
          confidence: 0.95,
          isBestPick: true,
          buildRelevant: true,
          buildNote: "Craft Studio BIS omen",
          change7dPct: 6.4,
          volume: 180,
          tradeUrl: "https://www.pathofexile.com/trade2/search/poe2/Test?omen=whittling",
          rectNorm: [0.62, 0.14, 0.08, 0.11]
        },
        {
          id: "slot-1",
          name: "Divine Orb",
          category: "currency",
          panel: "stash",
          panelLabel: "Stash",
          count: 2,
          unitEx: 300,
          totalEx: 600,
          confidence: 0.99,
          buildRelevant: false,
          change7dPct: 1.5,
          volume: 4100,
          rectNorm: [0.12, 0.20, 0.05, 0.08]
        },
        {
          id: "slot-2",
          name: "Regal Orb",
          category: "currency",
          panel: "inventory",
          panelLabel: "Inventory",
          count: 4,
          unitEx: 0.2,
          totalEx: 0.8,
          confidence: 0.91,
          buildRelevant: false,
          rectNorm: [0.75, 0.65, 0.05, 0.08]
        }
      ]
    };

    const mockCheatResp = {
      ok: true,
      stale: false,
      league: "Conquerors of Wraeclast",
      updatedAt: "2026-12-28T12:00:00Z",
      divinePrice: 300,
      chaosPerDiv: 20,
      exPerChaos: 15,
      exchangeHelper: {
        whatOneDivBuys: [
          { name: "Chaos Orb", unitsPerDiv: 20, unitsLabel: "20.0", unitEx: 15, priceLabel: "1.0 Chaos" },
          { name: "Exalted Orb", unitsPerDiv: 300, unitsLabel: "300", unitEx: 1, priceLabel: "1.0 Ex" }
        ],
        topLiquidations: [
          { name: "Omen of Whittling", unitEx: 900, priceLabel: "3 Div", change7dPct: 6.4, volume: 180 }
        ]
      },
      mechanics: [
        {
          id: "currency",
          label: "Currency",
          subtitle: "Core orbs",
          count: 2,
          items: [
            { name: "Divine Orb", unitEx: 300, unitChaos: 20, unitDiv: 1, priceLabel: "1 Div", change7dPct: 1.5, sparkline7d: [290, 295, 300], volume: 4100, tradeUrl: "https://trade.test/div" },
            { name: "Chaos Orb", unitEx: 15, unitChaos: 1, unitDiv: 0.05, priceLabel: "1.0 Chaos", change7dPct: -0.5, sparkline7d: [16, 15.5, 15], volume: 9000, tradeUrl: "https://trade.test/chaos" }
          ]
        },
        {
          id: "ritual",
          label: "Ritual Omens",
          subtitle: "Omens & Sagas",
          count: 1,
          items: [
            { name: "Omen of Whittling", unitEx: 900, unitChaos: 60, unitDiv: 3, priceLabel: "3 Div", change7dPct: 6.4, sparkline7d: [820, 860, 900], volume: 180, tradeUrl: "https://trade.test/whittling" }
          ]
        }
      ]
    };

    const { ctx, calls } = makeMockCtx({
      "GET /api/lens/status": {
        ok: true,
        ready: false,
        syncing: false,
        templateCount: 0,
        catalogCount: 1050,
        league: "Conquerors of Wraeclast",
        divinePrice: 300,
        chaosPerDiv: 20
      },
      "POST /api/lens/sync-templates": {
        ok: true,
        templateCount: 1050,
        catalogCount: 1050,
        synced: 1050
      },
      "POST /api/lens/scan": mockScanResp,
      "POST /api/lens/log-to-roi": ({ body }) => ({
        ok: true,
        loggedCount: body.items.length,
        totalEx: body.items.reduce((a, b) => a + Number(b.totalEx || 0), 0)
      }),
      "GET /api/economy/cheatsheet": mockCheatResp
    });

    const lens = sb.createToolsLens(ctx);
    const root = sb.document.getElementById("lensRoot");

    // Step 1: onTabActivated attaches paste listener & fetches status
    await lens.onTabActivated();
    assert.equal(lens.getState().isActive, true);
    assert.equal(sb.window._listeners.get("paste").size, 1);
    assert.ok(calls.api.some((c) => c.url === "/api/lens/status"));
    assert.ok(root.innerHTML.includes("Templates Not Synced"));

    // Step 2: syncTemplates calls POST /api/lens/sync-templates
    await lens.syncTemplates();
    assert.ok(calls.api.some((c) => c.method === "POST" && c.url === "/api/lens/sync-templates"));
    assert.equal(lens.getState().dbStatus.templateCount, 1050);
    assert.ok(root.innerHTML.includes("1,050 Icons Ready"));

    // Step 3a: Paste inside INPUT must be IGNORED
    const scanCallsBefore = calls.api.filter((c) => c.url === "/api/lens/scan").length;
    sb.window.dispatchEvent("paste", {
      target: { tagName: "INPUT" },
      clipboardData: {
        items: [{ type: "image/png", getAsFile: () => ({ type: "image/png", size: 1200, _mockDataUrl: "data:image/png;base64,AAAA" }) }]
      }
    });
    await new Promise((r) => setTimeout(r, 15));
    assert.equal(calls.api.filter((c) => c.url === "/api/lens/scan").length, scanCallsBefore);

    // Step 3b: Paste screenshot onto active Stash Lens tab triggers POST /api/lens/scan
    let prevented = false;
    sb.window.dispatchEvent("paste", {
      target: { tagName: "DIV" },
      preventDefault: () => { prevented = true; },
      clipboardData: {
        items: [{ type: "image/png", getAsFile: () => ({ type: "image/png", size: 4096, _mockDataUrl: "data:image/png;base64,iVBORw0KGgo=" }) }]
      }
    });
    await new Promise((r) => setTimeout(r, 25));
    assert.equal(prevented, true);
    const scanCall = calls.api.find((c) => c.url === "/api/lens/scan");
    assert.ok(scanCall, "Expected POST /api/lens/scan call");
    assert.equal(scanCall.body.imageBase64, "iVBORw0KGgo=", "Should strip data URL prefix for clean base64 payload");
    assert.equal(scanCall.body.mode, "auto");
    assert.equal(lens.getState().selectedSlotId, "slot-0", "Inspector should default to bestPick");
    assert.ok(root.innerHTML.includes("Omen of Whittling"));
    assert.ok(root.innerHTML.includes("BEST PICK"));
    assert.ok(root.innerHTML.includes("BUILD MATCH"));

    // Step 4: Filter items ("build"), then select Divine Orb and invoke Trade 2 & Copy Name
    const buildFilterBtn = root.querySelectorAll("[data-lens-filter]").find((b) => b.dataset.lensFilter === "build");
    assert.ok(buildFilterBtn);
    buildFilterBtn.click();
    assert.equal(lens.getState().filterMode, "build");
    assert.equal(sb.document.getElementById("lensShownCount").textContent, "1 shown");

    // Reset filter to all & select slot-1
    root.querySelectorAll("[data-lens-filter]").find((b) => b.dataset.lensFilter === "all").click();
    lens.selectSlot("slot-1", true);
    assert.equal(lens.getState().selectedSlotId, "slot-1");
    sb.document.getElementById("lensInspCopyBtn").click();
    assert.equal(calls.copied.at(-1), "Divine Orb");
    sb.document.getElementById("lensInspTradeBtn").click();
    assert.ok(calls.externalUrls.at(-1).includes("pathofexile.com/trade2"));

    // Step 5: Log single item and Log All to ROI Ledger
    sb.document.getElementById("lensInspRoiBtn").click();
    await new Promise((r) => setTimeout(r, 15));
    sb.document.getElementById("lensLogAllRoiBtn").click();
    await new Promise((r) => setTimeout(r, 15));
    const roiCalls = calls.api.filter((c) => c.url === "/api/lens/log-to-roi");
    assert.equal(roiCalls.length, 2);
    assert.equal(roiCalls[0].body.items.length, 1);
    assert.equal(roiCalls[1].body.items.length, 3);
    assert.ok(calls.roiRefreshes >= 2);

    // Step 6: Switch to Exchange & Mechanics sub-view, search mechanic & convert currency
    lens.openSubView("cheatsheet");
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(lens.getState().activeSubView, "cheatsheet");
    assert.ok(calls.api.some((c) => c.url.startsWith("/api/economy/cheatsheet")));
    assert.ok(root.innerHTML.includes("Currency Exchange Calculator"));
    assert.ok(root.innerHTML.includes("1 Div Buys"));

    // Click "5 Div" preset & verify live readout updates to 100 Chaos / 1,500 Ex
    const preset5 = root.querySelectorAll(".lens-preset-btn").find((b) => b.dataset.presetAmt === "5");
    assert.ok(preset5);
    preset5.click();
    const convHtml = sb.document.getElementById("lensConvReadout").innerHTML;
    assert.ok(convHtml.includes("5 Div"));
    assert.ok(convHtml.includes("100 Chaos"));
    assert.ok(convHtml.includes("1,500 Ex"));

    // Search across mechanics for "whittling"
    const mSearch = sb.document.getElementById("lensMechSearch");
    mSearch.value = "whittling";
    mSearch.oninput();
    const mechListHtml = sb.document.getElementById("lensMechListWrap").innerHTML;
    assert.ok(mechListHtml.includes("Omen of Whittling"));
    assert.ok(!mechListHtml.includes("Chaos Orb"));

    // Step 7: onTabDeactivated removes paste listener cleanly
    lens.onTabDeactivated();
    assert.equal(lens.getState().isActive, false);
    assert.equal(sb.window._listeners.get("paste").size, 0);

    const scansAfterDeactivate = calls.api.filter((c) => c.url === "/api/lens/scan").length;
    sb.window.dispatchEvent("paste", {
      target: { tagName: "DIV" },
      clipboardData: {
        items: [{ type: "image/png", getAsFile: () => ({ type: "image/png", size: 2048, _mockDataUrl: "data:image/png;base64,BBBB" }) }]
      }
    });
    await new Promise((r) => setTimeout(r, 15));
    assert.equal(calls.api.filter((c) => c.url === "/api/lens/scan").length, scansAfterDeactivate, "Deactivated Lens tab must not intercept Ctrl+V paste");
  });
});

// ===========================================================================
// 4. UPGRADED LIVE ECONOMY POPOVER TEST (tools_economy.js)
// ===========================================================================

describe("tools_economy.js upgraded popover compatibility & Lens launch", () => {
  it("preserves all legacy exports, renders quick converter, Trade links, and opens Stash Lens", async () => {
    const sb = loadEconomySandbox();
    const { ctx, calls } = makeMockCtx({
      "GET /api/leagues": { leagues: ["Conquerors of Wraeclast", "Standard"], leagueOverride: "" },
      "GET /api/economy/rates": {
        ok: true,
        league: "Conquerors of Wraeclast",
        divinePrice: 320,
        chaosPerDiv: 16,
        updatedAt: "2026-12-28T12:00:00Z",
        items: [
          { name: "Divine Orb", unitEx: 320, unitDiv: 1.0, unitChaos: 16, change7dPct: 2.1, sparkline7d: [300, 310, 320], volume: 4000, source: "poe2scout" },
          { name: "Chaos Orb", unitEx: 20, unitDiv: 0.0625, unitChaos: 1, change7dPct: -1.0, sparkline7d: [21, 20.5, 20], volume: 9200, source: "poe2scout" }
        ]
      }
    });

    const econ = sb.createToolsEconomy(ctx);

    // Verify all legacy exported methods remain intact
    for (const fnName of [
      "renderLeagueOverrideSelect",
      "fetchLeaguesList",
      "switchLeagueOverride",
      "openEconomyPopover",
      "fetchEconomyRates",
      "renderEconomyItemsHtml",
      "renderEconomyPopover",
      "renderDiagEconomyTicker",
      "isOpen",
      "getActiveCat",
      "setActiveCat"
    ]) {
      assert.equal(typeof econ[fnName], "function", `Missing legacy export ${fnName}`);
    }

    econ.openEconomyPopover(true);
    await new Promise((r) => setTimeout(r, 25));
    assert.equal(econ.isOpen(), true);

    // Quick converter was injected and calculated 1 Div = 16 Chaos = 320 Ex
    const convOut = sb.document.getElementById("econQuickConvOut");
    assert.ok(convOut, "Expected #econQuickConverter readout in popover");
    assert.ok(convOut.innerHTML.includes("16 Chaos"));
    assert.ok(convOut.innerHTML.includes("320 Ex"));

    // Typing "2" in quick converter updates readout live
    const convInp = sb.document.getElementById("econQuickConvInput");
    convInp.value = "2";
    convInp.oninput();
    assert.ok(convOut.innerHTML.includes("32 Chaos"));
    assert.ok(convOut.innerHTML.includes("640 Ex"));

    // Trade 2 button opens external trade URL
    const listEl = sb.document.getElementById("econRatesList");
    const tradeBtn = listEl.querySelectorAll(".econ-trade-btn")[0];
    assert.ok(tradeBtn);
    tradeBtn.click();
    assert.ok(calls.externalUrls.at(-1).includes("pathofexile.com/trade2"));

    // Clicking "Stash Lens & Mechanic Cheat-Sheets" closes popover and opens Lens drawer -> cheatsheet
    const cheatBtn = sb.document.getElementById("econOpenCheatSheetBtn");
    assert.ok(cheatBtn);
    cheatBtn.click();
    assert.equal(econ.isOpen(), false);
    assert.deepEqual(calls.drawerCalls.at(-1), { open: true, tab: "lens" });
    assert.equal(calls.lensSubViews.at(-1), "cheatsheet");
  });
});

// ===========================================================================
// 5. RUST-EXACT DTO CONTRACT VERIFICATION (Gate 3 Post-Swarm Audit)
// ===========================================================================

describe("Rust stash_lens DTO contract fidelity", () => {
  it("maps Rust unitPriceLabel, priceLabel (stack total), detectedScene, matchedCells, occupiedCells, warnings, lastError & loggedEx accurately", async () => {
    const sb = loadLensSandbox();
    const rustScanResp = {
      ok: true,
      elapsedMs: 112,
      imageWidth: 3440,
      imageHeight: 1440,
      mode: "auto",
      detectedScene: "stash_and_inventory",
      league: "Conquerors of Wraeclast",
      divinePrice: 345,
      chaosPerDiv: 20.7,
      templateCount: 1088,
      occupiedCells: 42,
      matchedCells: 35,
      unmatchedCells: 7,
      stashTotalEx: 1320,
      stashTotalDiv: 3.83,
      stashTotalLabel: "3.83 Div",
      inventoryTotalEx: 124,
      inventoryTotalDiv: 0.36,
      inventoryTotalLabel: "7.4 Chaos",
      rewardTotalEx: 0,
      rewardTotalDiv: 0,
      rewardTotalLabel: "",
      grandTotalEx: 1444,
      grandTotalDiv: 4.19,
      grandTotalLabel: "4.19 Div",
      bestPick: { id: "slot_0", panel: "stash", name: "Exalted Orb", count: 337, totalEx: 337, totalDiv: 0.98, priceLabel: "20 Chaos" },
      items: [
        {
          id: "slot_0",
          panel: "stash",
          name: "Exalted Orb",
          baseType: "",
          category: "currency",
          isUnique: false,
          count: 337,
          unitEx: 1.0,
          unitChaos: 0.06,
          unitDiv: 0.0029,
          totalEx: 337.0,
          totalChaos: 20.22,
          totalDiv: 0.9768,
          priceLabel: "20 Chaos",
          unitPriceLabel: "1.0 Ex",
          tier: "chaos",
          isBestPick: true,
          score: 0.94,
          rectPx: [112, 418, 70, 68],
          rectNorm: [0.032, 0.29, 0.02, 0.047],
          iconUrl: "https://assets.poe.ninja/poe2/items/ex.webp",
          tradeUrl: "https://www.pathofexile.com/trade2/search/poe2/Conquerors",
          change7dPct: 1.2,
          volume: 950,
          buildRelevant: false,
          buildNote: null
        }
      ],
      aggregated: [],
      warnings: ["Cropped aspect detected — scanned full panel"]
    };

    const norm = sb.helpers.normalizeScanPayload(rustScanResp);
    assert.equal(norm.detectedMode, "stash_and_inventory");
    assert.equal(norm.matchedCount, 35);
    assert.equal(norm.totalSlots, 42);
    assert.equal(norm.warnings.length, 1);
    assert.equal(norm.items[0].priceLabel, "1.0 Ex", "Unit price must come from Rust unitPriceLabel");
    assert.equal(norm.items[0].totalPriceLabel, "20 Chaos", "Stack total must come from Rust priceLabel");
    assert.equal(norm.items[0].confidence, 0.94, "Confidence must map from Rust score");

    // Verify lastError & loggedEx handling in controller
    const { ctx, calls } = makeMockCtx({
      "GET /api/lens/status": {
        ok: true,
        ready: false,
        syncing: false,
        syncDone: 0,
        syncTotal: 0,
        templateCount: 0,
        stackableCount: 0,
        uniqueCount: 0,
        league: "Conquerors of Wraeclast",
        divinePrice: 345,
        chaosPerDiv: 20.7,
        lastError: "Upstream timeout"
      },
      "POST /api/lens/log-to-roi": {
        ok: true,
        loggedCount: 1,
        loggedEx: 337
      }
    });
    const lens = sb.createToolsLens(ctx);
    await lens.fetchStatus();
    assert.equal(lens.getState().dbStatus.error, "Upstream timeout");
    await lens.logItemsToRoi(norm.items, "Stash");
    assert.ok(calls.toasts.at(-1).includes("Logged 1 item"), `Expected ROI toast, got: ${calls.toasts.at(-1)}`);
  });
});
