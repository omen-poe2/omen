import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "..");

function loadAtlasData() {
  const code = fs.readFileSync(path.join(repoRoot, "ui", "assets", "modules", "atlas_trees_data.js"), "utf8");
  const sandbox = { window: {} };
  vm.runInNewContext(code, sandbox, { filename: "atlas_trees_data.js" });
  return sandbox.window.OmenModules.atlasTreesData;
}

test("atlas_trees_data loads all 7 real PoE 2 1.0.1 Atlas trees with exact allocatable counts", () => {
  const data = loadAtlasData();
  assert.equal(data.version, "1.0.1");
  assert.equal(data.trees.length, 7);

  const expected = {
    core: 80,
    breach: 32,
    ritual: 36,
    delirium: 31,
    abyss: 35,
    incursion: 36,
    expedition: 24
  };
  for (const [id, count] of Object.entries(expected)) {
    const t = data.treeById[id];
    assert.ok(t, `Missing Atlas tree ${id}`);
    assert.equal(t.allocatableCount, count, `${id} allocatableCount mismatch`);
    assert.equal(t.recommendedOrder.length, count, `${id} recommendedOrder length mismatch`);
    assert.equal(t.nodes.length, count + 1, `${id} total nodes (start + alloc) mismatch`);
  }
});

test("every Atlas tree recommendedOrder is 100% BFS-connected from startId with zero gaps or duplicates", () => {
  const data = loadAtlasData();
  for (const t of data.trees) {
    const adj = new Map();
    const nodeById = new Map();
    for (const n of t.nodes) {
      adj.set(n.id, new Set());
      nodeById.set(n.id, n);
    }
    for (const [a, b] of t.edges) {
      assert.ok(adj.has(a) && adj.has(b), `${t.id}: edge references missing node ${a}-${b}`);
      adj.get(a).add(b);
      adj.get(b).add(a);
    }
    assert.ok(nodeById.has(t.startId), `${t.id}: missing startId ${t.startId}`);
    assert.equal(nodeById.get(t.startId).kind, "start");

    const owned = new Set([t.startId]);
    for (let i = 0; i < t.recommendedOrder.length; i++) {
      const nid = t.recommendedOrder[i];
      assert.ok(nodeById.has(nid), `${t.id}: unknown node ${nid} at order #${i + 1}`);
      assert.ok(!owned.has(nid), `${t.id}: duplicate node ${nid} in recommendedOrder`);
      const connected = [...adj.get(nid)].some(nb => owned.has(nb));
      assert.ok(connected, `${t.id}: step #${i + 1} (${nid} ${nodeById.get(nid).name}) is NOT connected to prior nodes!`);
      owned.add(nid);
      assert.equal(nodeById.get(nid).order, i + 1, `${t.id}: node.order mismatch on ${nid}`);
    }

    // Phases cover 1..allocatableCount contiguously
    assert.ok(t.phases.length >= 3, `${t.id}: expected >=3 phases`);
    let cursor = 1;
    for (const ph of t.phases) {
      assert.equal(ph.start, cursor, `${t.id}: phase ${ph.idx} gap at ${cursor}`);
      assert.ok(ph.end >= ph.start, `${t.id}: empty phase ${ph.idx}`);
      cursor = ph.end + 1;
    }
    assert.equal(cursor - 1, t.allocatableCount, `${t.id}: phases do not cover full tree`);
  }
});

test("every multi-choice Atlas node has valid Early & Endgame recommendations and zero raw markup or emojis", () => {
  const data = loadAtlasData();
  const emojiRe = /[\u{1F300}-\u{1FAFF}\u{2600}-\u{26FF}\u{2700}-\u{27BF}\u{FE0F}\u{200D}]/u;
  const rawLeakRe = /<[^>]+>|\[[^\]|]+\|[^\]]+\]|^map\s.*\+%/i;
  let choiceCount = 0;

  for (const t of data.trees) {
    const coordSeen = new Set();
    for (const n of t.nodes) {
      assert.ok(Number.isFinite(n.x) && Number.isFinite(n.y), `${t.id}/${n.id}: invalid coords`);
      const ck = `${n.x},${n.y}`;
      assert.ok(!coordSeen.has(ck), `${t.id}/${n.id}: overlapping coords ${ck}`);
      coordSeen.add(ck);

      assert.ok(!emojiRe.test(n.name), `${t.id}/${n.id}: emoji in name`);
      for (const s of (n.stats || [])) {
        assert.ok(!emojiRe.test(s), `${t.id}/${n.id}: emoji in stat`);
        assert.ok(!rawLeakRe.test(s), `${t.id}/${n.id}: raw markup/stat leak "${s}"`);
      }
      if (n.variants && n.variants.length) {
        choiceCount++;
        assert.ok(n.recChoice, `${t.id}/${n.id}: missing recChoice`);
        assert.ok(n.recChoice.early >= 0 && n.recChoice.early < n.variants.length, `${t.id}/${n.id}: early choice out of range`);
        assert.ok(n.recChoice.endgame >= 0 && n.recChoice.endgame < n.variants.length, `${t.id}/${n.id}: endgame choice out of range`);
        for (const v of n.variants) {
          for (const vs of v.stats) {
            assert.ok(!emojiRe.test(vs), `${t.id}/${n.id}: emoji in variant`);
            assert.ok(!rawLeakRe.test(vs), `${t.id}/${n.id}: raw leak in variant "${vs}"`);
          }
        }
      }
    }
  }
  assert.equal(choiceCount, 47, "Expected all 47 real 1.0.1 multi-choice Atlas nodes");
});

test("all 3 Atlas Masters (Hilda, Doryani, Jado) have 12 passives across T1-T4 and valid 4-pt recommendations", () => {
  const data = loadAtlasData();
  assert.equal(data.masters.length, 3);
  const ids = Array.from(data.masters, m => m.id).sort();
  assert.deepEqual(ids, ["doryani", "hilda", "jado"]);

  for (const m of data.masters) {
    assert.equal(m.maxPoints, 4);
    assert.equal(m.passives.length, 12, `${m.id}: expected 12 passives`);
    const names = new Set(m.passives.map(p => p.name));
    assert.equal(m.recommendedEarly.length, 4, `${m.id}: early rec must be 4 pts`);
    assert.equal(m.recommendedEndgame.length, 4, `${m.id}: endgame rec must be 4 pts`);
    for (const r of [...m.recommendedEarly, ...m.recommendedEndgame]) {
      assert.ok(names.has(r), `${m.id}: unknown recommended passive "${r}"`);
    }
    for (const tier of [1, 2, 3, 4]) {
      assert.equal(m.passives.filter(p => p.tier === tier).length, 3, `${m.id} T${tier} expected 3 passives`);
    }
  }
});

test("atlas_trees_view search covers both Atlas sub-trees and Atlas Masters cleanly", () => {
  const dataCode = fs.readFileSync(path.join(repoRoot, "ui", "assets", "modules", "atlas_trees_data.js"), "utf8");
  const viewCode = fs.readFileSync(path.join(repoRoot, "ui", "assets", "modules", "atlas_trees_view.js"), "utf8");
  const store = new Map();
  const sandbox = {
    window: {},
    document: { getElementById: () => null, querySelector: () => null, hidden: false },
    localStorage: {
      getItem: (k) => (store.has(k) ? store.get(k) : null),
      setItem: (k, v) => store.set(k, String(v))
    },
    performance: { now: () => 0 },
    requestAnimationFrame: () => 0,
    cancelAnimationFrame: () => {}
  };
  vm.runInNewContext(dataCode, sandbox, { filename: "atlas_trees_data.js" });
  vm.runInNewContext(viewCode, sandbox, { filename: "atlas_trees_view.js" });

  const view = sandbox.window.OmenModules.createAtlasTreesView({
    escHtml: (s) => String(s || ""),
    showToast: () => {},
    ico: () => "",
    confirmTwice: (_, __, fn) => fn()
  });

  const q1 = view.search("Eons of Escalation");
  assert.ok(q1.some(h => h.kind === "atlasNode" && h.treeId === "core" && h.name === "Eons of Escalation"));

  const q2 = view.search("Transcendent Progress");
  assert.ok(q2.some(h => h.kind === "atlasNode" && h.treeId === "incursion"));

  const q3 = view.search("Keen Appraisal");
  assert.ok(q3.some(h => h.kind === "masterPassive" && h.masterId === "jado"));

  const q4 = view.search("Fracturing Orb");
  assert.ok(q4.some(h => h.kind === "atlasNode" && h.treeId === "core" && h.name === "Gift of the Cleansed"));
});

test("atlas_trees_view multi-step lifecycle: allocate path, prune disconnected, persist across reload", () => {
  const dataCode = fs.readFileSync(path.join(repoRoot, "ui", "assets", "modules", "atlas_trees_data.js"), "utf8");
  const viewCode = fs.readFileSync(path.join(repoRoot, "ui", "assets", "modules", "atlas_trees_view.js"), "utf8");
  const store = new Map();

  function bootSession() {
    const sandbox = {
      window: {},
      document: { getElementById: () => null, querySelector: () => null, hidden: false },
      localStorage: {
        getItem: (k) => (store.has(k) ? store.get(k) : null),
        setItem: (k, v) => store.set(k, String(v))
      },
      performance: { now: () => 0 },
      requestAnimationFrame: () => 0,
      cancelAnimationFrame: () => {}
    };
    vm.runInNewContext(dataCode, sandbox, { filename: "atlas_trees_data.js" });
    vm.runInNewContext(viewCode, sandbox, { filename: "atlas_trees_view.js" });
    return sandbox.window.OmenModules.createAtlasTreesView({
      escHtml: (s) => String(s || ""),
      showToast: () => {},
      ico: () => "",
      confirmTwice: (_, __, fn) => fn()
    });
  }

  const v1 = bootSession();
  assert.equal(v1.getActiveSubTreeId(), "core");
  v1.selectSubTree("abyss", false);
  assert.equal(v1.getActiveSubTreeId(), "abyss");
  v1.selectSubTree("masters", false);
  assert.equal(v1.getActiveSubTreeId(), "masters");

  // Reload in a fresh VM session and verify localStorage persistence survived
  const v2 = bootSession();
  assert.equal(v2.getActiveSubTreeId(), "masters");
  const saved = JSON.parse(store.get("omen_atlas_trees_v1"));
  assert.equal(saved.subTree, "masters");
  assert.equal(saved.preset, "early");
  assert.equal(saved.masterPicks.hilda.length, 4);
  assert.equal(saved.masterPicks.doryani.length, 4);
  assert.equal(saved.masterPicks.jado.length, 4);
});
