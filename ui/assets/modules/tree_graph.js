/* ==========================================================================
   Omen — Pure Passive-Tree Graph, Atlas Index, Pathfinding & Diff Engine
   Zero DOM / window coupling — exported on window.OmenModules.treeGraph
   and module.exports for Node unit testing.
   ========================================================================== */
(() => {
  "use strict";

  const DEFAULT_ASC_ALIASES = {
    Mercenary3: "Gemling Legionnaire",
    mercenary3: "Gemling Legionnaire",
    gemling: "Gemling Legionnaire"
  };

  function defaultNormalizeAttrOverrideName(v) {
    const s = String(v || "").trim().toLowerCase();
    if (!s) return "";
    if (s === "str" || s === "strength") return "Strength";
    if (s === "dex" || s === "dexterity") return "Dexterity";
    if (s === "int" || s === "intelligence") return "Intelligence";
    return String(v).trim();
  }

  function toStringSet(val) {
    if (val instanceof Set) {
      let allStr = true;
      for (const k of val) {
        if (typeof k !== "string") { allStr = false; break; }
      }
      if (allStr) return val;
      const out = new Set();
      for (const k of val) out.add(String(k));
      return out;
    }
    if (Array.isArray(val)) return new Set(val.map(String));
    return new Set();
  }

  function canonEdgeKey(a, b) {
    const sa = String(a);
    const sb = String(b);
    return sa < sb ? `${sa}|${sb}` : `${sb}|${sa}`;
  }

  function treeClamp(v, lo, hi) {
    return v < lo ? lo : (v > hi ? hi : v);
  }

  function treeSmoothstep(e0, e1, x) {
    const t = treeClamp((x - e0) / Math.max(1e-6, e1 - e0), 0, 1);
    return t * t * (3 - 2 * t);
  }

  function normalizeAscName(raw, ascAliasToName = null) {
    if (!raw) return "";
    const s = String(raw).trim();
    if (!s) return "";
    const aliases = (ascAliasToName && typeof ascAliasToName === "object")
      ? ascAliasToName
      : DEFAULT_ASC_ALIASES;
    return aliases[s] || aliases[s.toLowerCase()] || s;
  }

  function resolveAscBucketName(displayName, ascAliasToName = null, ascReplacesToBucket = null) {
    const norm = normalizeAscName(displayName, ascAliasToName);
    if (!norm) return "";
    return (ascReplacesToBucket && ascReplacesToBucket[norm]) || norm;
  }

  function isNodeUnlockAllowed(node, opts = {}) {
    if (!node || !node.unlockAsc) return true;
    const reqAsc = normalizeAscName(node.unlockAsc, opts.ascAliasToName || null).toLowerCase();
    if (!reqAsc) return true;
    const ascCandidates = Array.isArray(opts.activeAscNames) ? opts.activeAscNames : [];
    for (let i = 0; i < ascCandidates.length; i++) {
      const rawA = ascCandidates[i];
      if (!rawA) continue;
      if (normalizeAscName(rawA, opts.ascAliasToName || null).toLowerCase() === reqAsc) return true;
    }
    const allocSet = opts.allocatedSet ? toStringSet(opts.allocatedSet) : null;
    if (allocSet && allocSet.size) {
      if (node.key != null && allocSet.has(String(node.key))) return true;
      if (Array.isArray(node.unlockNodes) && node.unlockNodes.some(uk => allocSet.has(String(uk)))) return true;
    }
    const tgtSet = opts.targetSet ? toStringSet(opts.targetSet) : null;
    if (tgtSet && tgtSet.size) {
      if (node.key != null && tgtSet.has(String(node.key))) return true;
      if (Array.isArray(node.unlockNodes) && node.unlockNodes.some(uk => tgtSet.has(String(uk)))) return true;
    }
    return false;
  }

  function resolveEffectiveSelectedAscName(params) {
    const {
      manualSelectedAscName = "",
      hasLoadedCharacter = false,
      charAscName = "",
      charBaseClass = "",
      hasCustomTargetBuild = false,
      targetAscName = "",
      targetBaseClass = "",
      hasActiveGuide = false,
      guideAscName = "",
      guideBaseClass = "",
      onboardingClass = "",
      isArcMercBuild = false,
      ascNodesByName = {},
      ascAliasToName = null,
      ascReplacesToBucket = null,
      ascList = []
    } = params || {};

    const hasValidBucket = (displayName) => {
      const b = resolveAscBucketName(displayName, ascAliasToName, ascReplacesToBucket);
      return Boolean(b && ascNodesByName && ascNodesByName[b] && ascNodesByName[b].length);
    };

    // 1. Respect explicit user dropdown override
    if (manualSelectedAscName && hasValidBucket(manualSelectedAscName)) {
      return manualSelectedAscName;
    }

    // 2. Prefer Target Build Ascendancy over mismatched imported character Ascendancy
    if (hasCustomTargetBuild) {
      const tAsc = normalizeAscName(targetAscName, ascAliasToName);
      if (tAsc && hasValidBucket(tAsc)) return tAsc;
    }

    // 3. Prefer Active Guide Pack Ascendancy over mismatched imported Ascendancy (e.g. Infernalist -> Lich)
    if (hasActiveGuide) {
      const gAsc = normalizeAscName(guideAscName, ascAliasToName);
      if (gAsc && hasValidBucket(gAsc)) return gAsc;
    }

    // 4. Imported / live character Ascendancy
    if (hasLoadedCharacter) {
      const cAsc = normalizeAscName(charAscName, ascAliasToName);
      if (cAsc && hasValidBucket(cAsc)) return cAsc;
    }

    // 5. Fallback target / guide Ascendancy (only when active — never let an unmatched guide hijack an unascended class)
    const fallbackAsc = normalizeAscName(
      (hasCustomTargetBuild ? targetAscName : "") ||
      (hasActiveGuide ? guideAscName : "") ||
      "",
      ascAliasToName
    );
    if (fallbackAsc && hasValidBucket(fallbackAsc)) return fallbackAsc;

    // 6. Base class match (target -> guide -> character -> onboarding)
    const baseCls = String(
      (hasCustomTargetBuild && targetBaseClass) ||
      (hasActiveGuide && guideBaseClass) ||
      (hasLoadedCharacter && charBaseClass) ||
      (hasCustomTargetBuild ? targetBaseClass : "") ||
      (hasActiveGuide ? guideBaseClass : "") ||
      onboardingClass ||
      ""
    ).trim().toLowerCase();
    if (baseCls && Array.isArray(ascList) && ascList.length) {
      const byClass = ascList.find(a =>
        a && a.className && a.className.trim().toLowerCase() === baseCls &&
        hasValidBucket(a.name)
      );
      if (byClass) return byClass.name;
    }

    if (isArcMercBuild && hasValidBucket("Gemling Legionnaire")) return "Gemling Legionnaire";
    const firstKey = Object.keys(ascNodesByName || {}).find(k => ascNodesByName[k] && ascNodesByName[k].length);
    return firstKey || (isArcMercBuild ? "Gemling Legionnaire" : "");
  }

  function detectAscendancyMismatch(params) {
    const {
      charAscName = "",
      desiredAscName = "",
      charBaseClass = "",
      desiredBaseClass = "",
      ascAliasToName = null,
      ascReplacesToBucket = null,
      ascList = [],
      pobNodes = null,
      ascNodesByName = null,
      allStartKeys = null
    } = params || {};
    const charAsc = normalizeAscName(charAscName, ascAliasToName);
    const targetAsc = normalizeAscName(desiredAscName, ascAliasToName);
    const findBaseClassForAsc = (ascDisplay, fallbackBase) => {
      const fb = String(fallbackBase || "").trim();
      if (ascDisplay && Array.isArray(ascList) && ascList.length) {
        const lo = ascDisplay.toLowerCase();
        const hit = ascList.find(a => a && a.name && String(a.name).trim().toLowerCase() === lo);
        if (hit && hit.className) return String(hit.className).trim();
      }
      return fb;
    };
    const charBase = findBaseClassForAsc(charAsc, charBaseClass);
    const targetBase = findBaseClassForAsc(targetAsc, desiredBaseClass);
    const sameBaseClass = !charBase || !targetBase || charBase.toLowerCase() === targetBase.toLowerCase();
    if (!charAsc || !targetAsc) {
      return {
        mismatched: false,
        charAsc,
        targetAsc,
        charBaseClass: charBase,
        targetBaseClass: targetBase,
        sameBaseClass,
        sameBucket: false,
        oldAscAllocCount: 0
      };
    }
    const charBucket = resolveAscBucketName(charAsc, ascAliasToName, ascReplacesToBucket);
    const targetBucket = resolveAscBucketName(targetAsc, ascAliasToName, ascReplacesToBucket);
    const sameName = charAsc.toLowerCase() === targetAsc.toLowerCase();
    const sameBucket = Boolean(charBucket && targetBucket && charBucket.toLowerCase() === targetBucket.toLowerCase());
    if (sameName) {
      return {
        mismatched: false,
        charAsc,
        targetAsc,
        charBaseClass: charBase,
        targetBaseClass: targetBase,
        sameBaseClass,
        sameBucket: true,
        oldAscAllocCount: 0
      };
    }
    let oldAscAllocCount = 0;
    if (!sameBucket && charBucket && pobNodes && ascNodesByName && Array.isArray(ascNodesByName[charBucket])) {
      const pobSet = toStringSet(pobNodes);
      const startSet = toStringSet(allStartKeys);
      for (const n of ascNodesByName[charBucket]) {
        if (!n || n.key == null || n.kind === "ascStart" || n.kind === "classStart") continue;
        if (n.isFreeAllocate || n.isMultipleChoiceOption) continue;
        const nk = String(n.key);
        if (!startSet.has(nk) && pobSet.has(nk)) oldAscAllocCount++;
      }
    }
    return {
      mismatched: true,
      charAsc,
      targetAsc,
      charBaseClass: charBase,
      targetBaseClass: targetBase,
      sameBaseClass,
      sameBucket,
      oldAscAllocCount
    };
  }

  function buildTreeAtlasIndex(treeRes) {
    const nodeByKey = {};
    const mainNodes = [];
    const ascNodesByName = {};
    const ascAliasToName = { ...DEFAULT_ASC_ALIASES };
    const ascReplacesToBucket = {};
    const ascList = [];
    const allStartKeys = new Set();
    const mainEdges = [];
    const ascEdgesByName = {};
    const mainAdj = {};
    const ascAdjByName = {};
    const mainGroups = [];
    const ascGroupsByName = {};

    if (!treeRes || !Array.isArray(treeRes.nodes)) {
      return {
        nodeByKey,
        mainNodes,
        ascNodes: [],
        ascNodesByName,
        ascAliasToName,
        ascReplacesToBucket,
        ascList,
        allStartKeys,
        mainEdges,
        ascEdgesByName,
        mainAdj,
        ascAdjByName,
        mainGroups,
        ascGroupsByName
      };
    }

    if (treeRes.mercStartKey) allStartKeys.add(String(treeRes.mercStartKey));
    if (treeRes.gemlingStartKey) allStartKeys.add(String(treeRes.gemlingStartKey));

    // Build ascendancy metadata maps (internalId + Abyssal Lich replaces="Lich")
    if (Array.isArray(treeRes.classes)) {
      for (const cls of treeRes.classes) {
        const clsName = cls && cls.name ? String(cls.name) : "";
        for (const asc of (cls && Array.isArray(cls.ascendancies) ? cls.ascendancies : [])) {
          if (!asc || !asc.name) continue;
          const nm = String(asc.name);
          ascAliasToName[nm] = nm;
          ascAliasToName[nm.toLowerCase()] = nm;
          if (asc.internalId) {
            ascAliasToName[String(asc.internalId)] = nm;
            ascAliasToName[String(asc.internalId).toLowerCase()] = nm;
          }
          if (asc.replaces) {
            ascReplacesToBucket[nm] = String(asc.replaces);
          }
          ascList.push({
            className: clsName,
            name: nm,
            internalId: asc.internalId || "",
            replaces: asc.replaces || ""
          });
        }
      }
    }

    for (const n of treeRes.nodes) {
      if (!n || n.key == null) continue;
      nodeByKey[n.key] = n;
      if (n.kind === "classStart" || n.kind === "ascStart") {
        allStartKeys.add(String(n.key));
      }
      if (n.asc) {
        const ascNorm = normalizeAscName(n.asc, ascAliasToName);
        if (!ascNodesByName[ascNorm]) ascNodesByName[ascNorm] = [];
        ascNodesByName[ascNorm].push(n);
      } else {
        mainNodes.push(n);
      }
    }

    const ascNodes = ascNodesByName["Gemling Legionnaire"]
      || Object.values(ascNodesByName)[0]
      || [];

    for (const e of (treeRes.edges || [])) {
      const na = nodeByKey[e.a];
      const nb = nodeByKey[e.b];
      if (!na || !nb) continue;
      if (na.asc || nb.asc) {
        const ascA = normalizeAscName(na.asc, ascAliasToName);
        const ascB = normalizeAscName(nb.asc, ascAliasToName);
        if (ascA && ascA === ascB) {
          if (!ascEdgesByName[ascA]) ascEdgesByName[ascA] = [];
          ascEdgesByName[ascA].push({ na, nb, e });
          if (!ascAdjByName[ascA]) ascAdjByName[ascA] = {};
          const aa = ascAdjByName[ascA];
          if (!aa[e.a]) aa[e.a] = [];
          if (!aa[e.b]) aa[e.b] = [];
          aa[e.a].push(e.b);
          aa[e.b].push(e.a);
        }
      } else {
        mainEdges.push({ na, nb, e });
        if (!mainAdj[e.a]) mainAdj[e.a] = [];
        if (!mainAdj[e.b]) mainAdj[e.b] = [];
        mainAdj[e.a].push(e.b);
        mainAdj[e.b].push(e.a);
      }
    }

    for (const g of (treeRes.groups || [])) {
      if (g.isAsc) {
        const gAsc = normalizeAscName(g.asc || "", ascAliasToName);
        const bucket = gAsc || "Gemling Legionnaire";
        if (!ascGroupsByName[bucket]) ascGroupsByName[bucket] = [];
        ascGroupsByName[bucket].push(g);
      } else {
        mainGroups.push(g);
      }
    }

    return {
      nodeByKey,
      mainNodes,
      ascNodes,
      ascNodesByName,
      ascAliasToName,
      ascReplacesToBucket,
      ascList,
      allStartKeys,
      mainEdges,
      ascEdgesByName,
      mainAdj,
      ascAdjByName,
      mainGroups,
      ascGroupsByName
    };
  }

  function buildMainGraphAdjacency(edgesOrOpts, mainNodesArg = null, nodeByKeyArg = null, startKeyArg = null) {
    let edges = edgesOrOpts;
    let mainNodes = mainNodesArg;
    let nodeByKey = nodeByKeyArg;
    let startKey = startKeyArg;
    if (edgesOrOpts && !Array.isArray(edgesOrOpts) && typeof edgesOrOpts === "object") {
      edges = edgesOrOpts.edges;
      mainNodes = edgesOrOpts.mainNodes;
      nodeByKey = edgesOrOpts.nodeByKey;
      startKey = edgesOrOpts.startKey;
    }
    const adj = {};
    if (!Array.isArray(edges) || !Array.isArray(mainNodes)) return adj;
    const byKey = nodeByKey || {};
    const valid = new Set();
    if (startKey) valid.add(String(startKey));
    for (const n of mainNodes) {
      if (n && n.build && !n.build.isAsc && n.build.weaponSet === 0) {
        valid.add(String(n.key));
      }
    }
    for (const e of edges) {
      const a = String(e.a);
      const b = String(e.b);
      if (!valid.has(a) || !valid.has(b)) continue;
      if (!adj[a]) adj[a] = [];
      if (!adj[b]) adj[b] = [];
      adj[a].push(b);
      adj[b].push(a);
    }
    for (const k of Object.keys(adj)) {
      adj[k].sort((a, b) => {
        const na = byKey[a];
        const nb = byKey[b];
        const oa = (na && na.build) ? na.build.order : 0;
        const ob = (nb && nb.build) ? nb.build.order : 0;
        return oa - ob;
      });
    }
    return adj;
  }

  function computePathToAllocateNode(targetNode, opts = {}) {
    if (!targetNode || !targetNode.build || targetNode.build.isAsc || targetNode.build.weaponSet !== 0) return [];
    const {
      edges = [],
      mainNodes = [],
      nodeByKey = {},
      startKey = null,
      allocSet = null,
      adj = null
    } = opts;
    if (!startKey) return [targetNode];
    const alloc = allocSet instanceof Set ? allocSet : new Set(allocSet || []);
    if (alloc.has(targetNode.build.order)) return [];

    const graphAdj = adj || buildMainGraphAdjacency(edges, mainNodes, nodeByKey, startKey);
    const startStr = String(startKey);
    const targetStr = String(targetNode.key);
    const seeds = [startStr];
    for (const n of mainNodes) {
      if (n && n.build && !n.build.isAsc && n.build.weaponSet === 0 && alloc.has(n.build.order)) {
        seeds.push(String(n.key));
      }
    }
    const parent = Object.create(null);
    const visited = new Set(seeds);
    const queue = seeds.slice();
    let head = 0;
    let found = false;
    while (head < queue.length) {
      const cur = queue[head++];
      if (cur === targetStr) { found = true; break; }
      const nbrs = graphAdj[cur] || [];
      for (let i = 0; i < nbrs.length; i++) {
        const nb = nbrs[i];
        if (!visited.has(nb)) {
          visited.add(nb);
          parent[nb] = cur;
          queue.push(nb);
        }
      }
    }
    if (!found) return [targetNode];
    const path = [];
    let walk = targetStr;
    while (walk && parent[walk] !== undefined) {
      const nObj = nodeByKey[walk];
      if (nObj && nObj.build && !alloc.has(nObj.build.order)) path.push(nObj);
      walk = parent[walk];
    }
    path.reverse();
    return path.length ? path : [targetNode];
  }

  function pruneDisconnectedAllocatedOrders(orderSet, opts = {}) {
    const orders = orderSet instanceof Set ? orderSet : new Set(orderSet || []);
    const {
      edges = [],
      mainNodes = [],
      nodeByKey = {},
      startKey = null,
      adj = null
    } = opts;
    if (!startKey || !orders.size) return orders;

    const graphAdj = adj || buildMainGraphAdjacency(edges, mainNodes, nodeByKey, startKey);
    const startStr = String(startKey);
    const allocKeys = new Set([startStr]);
    for (const n of mainNodes) {
      if (n && n.build && !n.build.isAsc && n.build.weaponSet === 0 && orders.has(n.build.order)) {
        allocKeys.add(String(n.key));
      }
    }
    const reachable = new Set([startStr]);
    const queue = [startStr];
    let head = 0;
    while (head < queue.length) {
      const cur = queue[head++];
      const nbrs = graphAdj[cur] || [];
      for (let i = 0; i < nbrs.length; i++) {
        const nb = nbrs[i];
        if (allocKeys.has(nb) && !reachable.has(nb)) {
          reachable.add(nb);
          queue.push(nb);
        }
      }
    }
    const kept = new Set();
    for (const n of mainNodes) {
      if (n && n.build && !n.build.isAsc && n.build.weaponSet === 0 && orders.has(n.build.order) && reachable.has(String(n.key))) {
        kept.add(n.build.order);
      }
    }
    return kept;
  }

  function getNextUnallocatedOrders(count, allocSet, cap) {
    const s = allocSet instanceof Set ? allocSet : new Set(allocSet || []);
    const limit = Math.max(0, Number(cap) || 0);
    const want = Math.max(0, Number(count) || 0);
    const out = [];
    for (let o = 1; o <= limit && out.length < want; o++) {
      if (!s.has(o)) out.push(o);
    }
    return out;
  }

  function getStepCompletion(step, opts = {}) {
    if (!step) return { done: 0, total: 1, complete: true };
    const {
      forMode = "main",
      isPobMatchingGuide = false,
      pobNodes = null,
      ascNodes = null,
      mainNodes = null,
      ascAllocatedCount = 0,
      allocOrderSet = null
    } = opts;
    const total = Math.max(1, step.end - step.start + 1);
    if (isPobMatchingGuide && pobNodes) {
      const src = forMode === "asc" ? (ascNodes || []) : (mainNodes || []);
      const pobSet = toStringSet(pobNodes);
      let done = 0;
      let stepNodeCount = 0;
      for (const n of src) {
        if (!n || !n.build) continue;
        if (forMode === "asc" ? !n.build.isAsc : (n.build.isAsc || n.build.weaponSet !== 0)) continue;
        if (n.build.order >= step.start && n.build.order <= step.end) {
          stepNodeCount++;
          if (pobSet.has(String(n.key))) done++;
        }
      }
      const effTotal = stepNodeCount > 0 ? stepNodeCount : total;
      return { done, total: effTotal, complete: done >= effTotal };
    }
    if (forMode === "asc") {
      const ascDone = Number(ascAllocatedCount) || 0;
      const done = Math.max(0, Math.min(total, ascDone - (step.start - 1)));
      return { done, total, complete: done >= total };
    }
    const s = allocOrderSet instanceof Set ? allocOrderSet : new Set(allocOrderSet || []);
    let done = 0;
    for (let o = step.start; o <= step.end; o++) {
      if (s.has(o)) done++;
    }
    return { done, total, complete: done >= total };
  }

  function getActiveModeStartKeys(opts = {}) {
    const {
      forMode = "main",
      activeNodes = [],
      mainNodes = [],
      mainAdj = null,
      ascList = [],
      rawClass = "",
      probeSet = null
    } = opts;
    const out = [];
    if (forMode === "asc") {
      for (const n of activeNodes) {
        if (n && n.kind === "ascStart") out.push(String(n.key));
      }
      return out;
    }
    let cls = String(rawClass || "").trim().toLowerCase();
    // Map ascendancy name -> base class if class holds an ascendancy (e.g. "Gemling Legionnaire" -> "mercenary")
    if (cls && Array.isArray(ascList) && ascList.length) {
      const ascHit = ascList.find(a =>
        a && (String(a.name || "").toLowerCase() === cls || String(a.internalId || "").toLowerCase() === cls)
      );
      if (ascHit && ascHit.className) cls = String(ascHit.className).trim().toLowerCase();
    }
    const matched = [];
    const allMainStarts = [];
    for (const n of mainNodes) {
      if (!n || n.kind !== "classStart") continue;
      allMainStarts.push(String(n.key));
      if (cls && Array.isArray(n.classesStart) && n.classesStart.some(c => {
        const cl = String(c || "").trim().toLowerCase();
        return cl === cls || cls.includes(cl);
      })) {
        matched.push(String(n.key));
      }
    }
    const probe = probeSet instanceof Set ? probeSet : (Array.isArray(probeSet) ? new Set(probeSet.map(String)) : null);
    const appendPathfinderStarts = (startsArr) => {
      if (!probe || !probe.size) return startsArr;
      const res = startsArr.slice();
      const addExtra = (sk) => {
        if (!res.includes(sk) && (!mainAdj || mainAdj[sk] || allMainStarts.includes(sk))) {
          res.push(sk);
        }
      };
      // PoE 2 Pathfinder: Path of the Sorceress (12795) unlocks Sorceress/Witch start (54447);
      // Path of the Warrior (57253) unlocks Warrior start (47175).
      if (probe.has("12795")) addExtra("54447");
      if (probe.has("57253")) addExtra("47175");
      return res;
    };
    if (matched.length) return appendPathfinderStarts(matched);
    // Fallback: infer start hub directly connected to allocated or target nodes (strictly 1 hub + Pathfinder extra starts)
    if (probe && probe.size && mainAdj) {
      const adjHits = [];
      for (const sk of allMainStarts) {
        const nbrs = mainAdj[sk] || [];
        if (nbrs.some(nb => probe.has(String(nb)))) adjHits.push(sk);
      }
      if (adjHits.length) return appendPathfinderStarts([adjHits[0]]);
    }
    return appendPathfinderStarts(allMainStarts.length ? [allMainStarts[0]] : []);
  }

  function computeUniversalShortestPath(targetNode, allocatedSet, opts = {}) {
    if (!targetNode || targetNode.kind === "classStart" || targetNode.kind === "ascStart") return [];
    const {
      adj = null,
      nodeByKey = {},
      startKeys = [],
      preferSet = null,
      activeAscNames = [],
      ascAliasToName = null,
      targetSet = null
    } = opts;
    const tKey = String(targetNode.key);
    const alloc = allocatedSet ? toStringSet(allocatedSet) : null;
    const unlockCtx = { activeAscNames, ascAliasToName, allocatedSet: alloc, targetSet: targetSet || preferSet };
    if (targetNode.unlockAsc && !isNodeUnlockAllowed(targetNode, unlockCtx)) return [];
    if (alloc && alloc.has(tKey)) return [];
    if (!adj || !adj[tKey]) return [targetNode];

    const seeds = [];
    const seedSet = new Set();
    for (const sk of (startKeys || [])) {
      const sks = String(sk);
      if (adj[sks] && !seedSet.has(sks)) { seedSet.add(sks); seeds.push(sks); }
    }
    if (alloc) {
      for (const k of alloc) {
        if (adj[k] && !seedSet.has(k)) { seedSet.add(k); seeds.push(k); }
      }
    }
    if (!seeds.length) return [targetNode];

    const pref = preferSet ? toStringSet(preferSet) : null;
    const isPreferred = (k) => {
      if (pref && pref.has(k)) return true;
      const nd = nodeByKey[k];
      return Boolean(nd && nd.build);
    };

    const parent = Object.create(null);
    const visited = new Set(seeds);
    const queue = seeds.slice();
    let head = 0;
    let found = false;
    while (head < queue.length) {
      const cur = queue[head++];
      if (cur === tKey) { found = true; break; }
      const nbrs = adj[cur];
      if (!nbrs) continue;
      // Tie-break equal-length shortest paths in favor of Target Build / Guide Pack nodes
      for (let pass = 0; pass < 2; pass++) {
        for (let i = 0; i < nbrs.length; i++) {
          const nb = String(nbrs[i]);
          if (visited.has(nb)) continue;
          const isPref = isPreferred(nb);
          if ((pass === 0) !== isPref) continue;
          const nbNode = nodeByKey[nb];
          // Never path through a classStart/ascStart hub into another class's side of the tree
          if (nb !== tKey && nbNode && (nbNode.kind === "classStart" || nbNode.kind === "ascStart")) continue;
          // Never path through locked Ascendancy-exclusive nodes (e.g. Oracle Unseen Path) for other classes
          if (nbNode && nbNode.unlockAsc && !isNodeUnlockAllowed(nbNode, unlockCtx)) continue;
          visited.add(nb);
          parent[nb] = cur;
          if (nb === tKey) { found = true; break; }
          queue.push(nb);
        }
        if (found) break;
      }
      if (found) break;
    }
    if (!found) return [targetNode];
    const path = [];
    let walk = tKey;
    while (walk && parent[walk] !== undefined) {
      const nObj = nodeByKey[walk];
      if (nObj && nObj.kind !== "classStart" && nObj.kind !== "ascStart" && !(alloc && alloc.has(walk))) {
        path.push(nObj);
      }
      walk = parent[walk];
    }
    path.reverse();
    return path.length ? path : [targetNode];
  }

  function pruneDisconnectedUniversal(allocatedSet, opts = {}) {
    if (!allocatedSet || !allocatedSet.size) return 0;
    const {
      adj = null,
      activeNodes = [],
      startKeys = []
    } = opts;
    if (!adj) return 0;
    const modeKeys = new Set();
    for (const n of activeNodes) {
      if (n && n.key != null && n.kind !== "classStart" && n.kind !== "ascStart") {
        modeKeys.add(String(n.key));
      }
    }
    let startSeeds = Array.isArray(startKeys) ? startKeys.map(String) : [];
    if (!startSeeds.length) {
      startSeeds = [];
      for (const n of activeNodes) {
        if (n && (n.kind === "classStart" || n.kind === "ascStart")) {
          startSeeds.push(String(n.key));
        }
      }
    }
    if (!startSeeds.length) return 0;
    const reachable = new Set(startSeeds);
    const q = startSeeds.slice();
    let head = 0;
    while (head < q.length) {
      const cur = q[head++];
      const nbrs = adj[cur];
      if (!nbrs) continue;
      for (let i = 0; i < nbrs.length; i++) {
        const nb = String(nbrs[i]);
        if (!reachable.has(nb) && modeKeys.has(nb) && allocatedSet.has(nb)) {
          reachable.add(nb);
          q.push(nb);
        }
      }
    }
    let pruned = 0;
    for (const k of [...allocatedSet]) {
      const ks = String(k);
      if (modeKeys.has(ks) && !reachable.has(ks)) {
        allocatedSet.delete(k);
        pruned++;
      }
    }
    return pruned;
  }

  function computeGuidedNextPath(opts = {}) {
    const {
      ownedSet = null,
      remainingSet = null,
      activeStartKeys = [],
      adj = null,
      orderedGuideNodes = null,
      nodeByKey = {},
      targetJewelsMap = null,
      getNodePowerForNode = null,
      activeAscNames = [],
      ascAliasToName = null,
      targetSet = null
    } = opts;
    const emptyRes = {
      guidedNextKey: null,
      guidedParentKey: null,
      guidedGoalKey: null,
      guidedTrailKeys: [],
      guidedNextEdgeKey: null,
      guidedTrailEdgeSet: new Set(),
      guidedStepNumByKey: new Map(),
      guidedHops: 0
    };
    const remSet = remainingSet instanceof Set ? toStringSet(remainingSet) : (Array.isArray(remainingSet) ? new Set(remainingSet.map(String)) : null);
    if (!remSet || remSet.size === 0) return emptyRes;

    const graphAdj = adj || {};
    const startKeysList = Array.isArray(activeStartKeys) ? activeStartKeys.map(String) : [];
    const owned = ownedSet ? toStringSet(ownedSet) : null;

    const ownedOrStart = new Set();
    const seeds = [];
    for (const sk of startKeysList) {
      if (graphAdj[sk] && !ownedOrStart.has(sk)) {
        ownedOrStart.add(sk);
        seeds.push(sk);
      }
    }
    if (owned) {
      for (const ok of owned) {
        if (graphAdj[ok] && !ownedOrStart.has(ok)) {
          ownedOrStart.add(ok);
          seeds.push(ok);
        }
      }
    }

    const finalizeTrail = (fullPath, rootParent) => {
      if (!Array.isArray(fullPath) || !fullPath.length) return emptyRes;
      const nextKey = String(fullPath[0]);
      const goalKey = String(fullPath[fullPath.length - 1]);
      const parentKey = rootParent ? String(rootParent) : null;
      const trailEdgeSet = new Set();
      const stepNumByKey = new Map();
      const capSteps = Math.min(6, fullPath.length);
      for (let i = 0; i < capSteps; i++) {
        stepNumByKey.set(String(fullPath[i]), i + 1);
        if (i + 1 < capSteps) {
          trailEdgeSet.add(canonEdgeKey(fullPath[i], fullPath[i + 1]));
        }
      }
      return {
        guidedNextKey: nextKey,
        guidedParentKey: parentKey,
        guidedGoalKey: goalKey,
        guidedTrailKeys: fullPath.map(String),
        guidedNextEdgeKey: parentKey ? canonEdgeKey(parentKey, nextKey) : null,
        guidedTrailEdgeSet: trailEdgeSet,
        guidedStepNumByKey: stepNumByKey,
        guidedHops: fullPath.length
      };
    };

    const isMajorMilestone = (nd) => Boolean(nd && (nd.kind === "keystone" || nd.kind === "notable" || nd.kind === "jewel" || nd.containJewelSocket));
    const unlockCtx = { activeAscNames, ascAliasToName, allocatedSet: owned, targetSet: targetSet || remSet };

    // Branch A: Sequential guide order exists (n.build.order & no specOverrideSet)
    const hasSeqOrder = Array.isArray(orderedGuideNodes) && orderedGuideNodes.length > 0 &&
      orderedGuideNodes.some(n => n && n.build && typeof n.build.order === "number");
    if (hasSeqOrder) {
      const seqList = orderedGuideNodes
        .filter(n => n && n.key != null && remSet.has(String(n.key)))
        .slice()
        .sort((a, b) => ((a.build && a.build.order) || 9999) - ((b.build && b.build.order) || 9999));
      if (!seqList.length) return emptyRes;

      let firstNode = null;
      let firstParent = null;
      for (const rn of seqList) {
        const nbrs = graphAdj[String(rn.key)] || [];
        let bestP = null;
        for (const nb of nbrs) {
          const nbs = String(nb);
          if (ownedOrStart.has(nbs)) {
            if (!bestP || (owned && owned.has(nbs))) bestP = nbs;
          }
        }
        if (bestP) {
          firstNode = rn;
          firstParent = bestP;
          break;
        }
      }
      if (!firstNode) firstNode = seqList[0];

      const trail = [String(firstNode.key)];
      const usedInTrail = new Set(trail);
      let tailKey = String(firstNode.key);
      if (!isMajorMilestone(firstNode)) {
        while (trail.length < 6) {
          let picked = null;
          const tailNbrs = new Set((graphAdj[tailKey] || []).map(String));
          for (const cand of seqList) {
            const ck = String(cand.key);
            if (!usedInTrail.has(ck) && tailNbrs.has(ck)) {
              picked = cand;
              break;
            }
          }
          if (!picked) {
            for (const cand of seqList) {
              const ck = String(cand.key);
              if (usedInTrail.has(ck)) continue;
              const cnbrs = graphAdj[ck] || [];
              if (cnbrs.some(nb => usedInTrail.has(String(nb)))) {
                picked = cand;
                break;
              }
            }
          }
          if (!picked) break;
          const pk = String(picked.key);
          trail.push(pk);
          usedInTrail.add(pk);
          tailKey = pk;
          if (isMajorMilestone(picked)) break;
        }
      }
      return finalizeTrail(trail, firstParent);
    }

    // Branch B: Target Builds / Multi-Stage Specs — Multi-Source BFS restricted to owned U remainingSet
    const runBfs = (restrictToRemaining) => {
      const dist = Object.create(null);
      const parent = Object.create(null);
      const visited = new Set(seeds);
      const queue = seeds.slice();
      for (const s of seeds) dist[s] = 0;
      let head = 0;
      const reachedGoals = [];
      while (head < queue.length) {
        const cur = queue[head++];
        const curD = dist[cur];
        const nbrs = graphAdj[cur];
        if (!nbrs) continue;
        for (let i = 0; i < nbrs.length; i++) {
          const nb = String(nbrs[i]);
          if (visited.has(nb)) continue;
          const nbNode = nodeByKey[nb];
          if (nbNode && (nbNode.kind === "classStart" || nbNode.kind === "ascStart")) continue;
          if (nbNode && nbNode.unlockAsc && !isNodeUnlockAllowed(nbNode, unlockCtx)) continue;
          const inRem = remSet.has(nb);
          if (restrictToRemaining && !inRem) continue;
          visited.add(nb);
          dist[nb] = curD + 1;
          parent[nb] = cur;
          if (inRem) reachedGoals.push(nb);
          queue.push(nb);
        }
      }
      return { dist, parent, reachedGoals };
    };

    let bfs = runBfs(true);
    if (!bfs.reachedGoals.length) {
      bfs = runBfs(false);
    }
    if (!bfs.reachedGoals.length) {
      const fallbackKey = [...remSet][0];
      return fallbackKey ? finalizeTrail([fallbackKey], null) : emptyRes;
    }

    const jewelsMap = (targetJewelsMap && typeof targetJewelsMap === "object") ? targetJewelsMap : {};
    let bestGoal = null;
    let bestScore = -Infinity;
    let bestDist = Infinity;
    let bestKindW = -1;

    for (const gk of bfs.reachedGoals) {
      const nd = nodeByKey[gk];
      const d = bfs.dist[gk];
      let kindW = 20;
      if (nd) {
        const isJewelNode = nd.kind === "jewel" || Boolean(nd.containJewelSocket);
        if (nd.kind === "keystone") kindW = 105;
        else if (isJewelNode && jewelsMap[gk]) kindW = 95;
        else if (nd.kind === "notable") kindW = 88;
        else if (isJewelNode) kindW = 78;
      }
      let powerBonus = 0;
      const np = (nd && typeof getNodePowerForNode === "function") ? getNodePowerForNode(nd) : null;
      if (np) {
        const normP = Number(np.normalizedPower || 0);
        if (normP > 0) powerBonus = treeClamp(normP * 50, 0, 50);
        else if (Number(np.clearDpsPct || 0) > 0) powerBonus = treeClamp(Number(np.clearDpsPct) * 6, 0, 50);
      }
      const nbrs = graphAdj[gk] || [];
      let ownedNeighbors = 0;
      for (let i = 0; i < nbrs.length; i++) {
        if (ownedOrStart.has(String(nbrs[i]))) ownedNeighbors++;
      }
      const score = kindW + powerBonus - d * 18 + 6 * ownedNeighbors;
      if (
        score > bestScore + 1e-6 ||
        (Math.abs(score - bestScore) <= 1e-6 && (d < bestDist || (d === bestDist && (kindW > bestKindW || (kindW === bestKindW && gk < String(bestGoal))))))
      ) {
        bestScore = score;
        bestDist = d;
        bestKindW = kindW;
        bestGoal = gk;
      }
    }

    // Reconstruct the single ordered path [p_1, ..., g*] from rootParent
    const path = [];
    let walk = bestGoal;
    let rootParent = null;
    let guard = 0;
    while (walk && guard++ < 256) {
      if (ownedOrStart.has(walk)) {
        rootParent = walk;
        break;
      }
      path.push(walk);
      const prev = bfs.parent[walk];
      if (!prev) break;
      if (ownedOrStart.has(prev)) {
        rootParent = prev;
        break;
      }
      walk = prev;
    }
    path.reverse();
    return finalizeTrail(path, rootParent);
  }

  function computeGuidePackDiff(opts = {}) {
    const {
      forMode = "main",
      activeNodes = [],
      otherNodes = [],
      allStartKeys = null,
      specOverrideSet = null,
      bundleSpecNodes = null,
      targetWs = null,
      pobNodes = null,
      adj = {},
      activeStartKeys = [],
      nodeByKey = {},
      targetJewelsMap = null,
      getNodePowerForNode = null,
      activeAscNames = [],
      ascAliasToName = null
    } = opts;
    if (!pobNodes) return null;
    const isAsc = forMode === "asc";
    const pobSet = toStringSet(pobNodes);
    const startKeys = toStringSet(allStartKeys);
    const specOv = specOverrideSet ? toStringSet(specOverrideSet) : null;
    const bundleSet = bundleSpecNodes ? toStringSet(bundleSpecNodes) : null;
    const wsMap = (targetWs && typeof targetWs === "object") ? targetWs : {};

    const validKeySet = new Set();
    const guideCoreKeys = new Set();
    const guideAnyKeys = new Set();
    const remainingNodes = [];
    for (const n of activeNodes) {
      if (!n || n.key == null || n.kind === "classStart" || n.kind === "ascStart") continue;
      const nk = String(n.key);
      validKeySet.add(nk);
      const isFreeOrChoiceAsc = isAsc && Boolean(n.isFreeAllocate || n.isOnlyWeaponSet || n.isMultipleChoiceOption);
      const isMandatoryFreeAsc = isAsc && Boolean(n.isFreeAllocate && !n.isOnlyWeaponSet);
      // Never flag mandatory free Ascendancy nodes (Sanguimancy, Smith's Masterwork, Sacred Unity) as RED refunds!
      if (isMandatoryFreeAsc) {
        guideAnyKeys.add(nk);
      }
      // Union any free / isOnlyWeaponSet / isMultipleChoiceOption Ascendancy nodes from activeGuideTargetBundle Spec 1
      if (isFreeOrChoiceAsc && bundleSet && bundleSet.has(nk)) {
        guideAnyKeys.add(nk);
      }
      if (specOv) {
        if (specOv.has(nk)) {
          guideAnyKeys.add(nk);
          const wsNum = Number(wsMap[nk] || 0);
          if (isAsc ? !isFreeOrChoiceAsc : !wsNum) {
            guideCoreKeys.add(nk);
            if (!pobSet.has(nk)) remainingNodes.push(n);
          }
        }
      } else if (n.build && (isAsc ? n.build.isAsc : !n.build.isAsc)) {
        guideAnyKeys.add(nk);
        if (isAsc ? !isFreeOrChoiceAsc : n.build.weaponSet === 0) {
          guideCoreKeys.add(nk);
          if (!pobSet.has(nk)) remainingNodes.push(n);
        }
      }
    }
    remainingNodes.sort((a, b) => ((a.build && a.build.order) || 9999) - ((b.build && b.build.order) || 9999));

    const matched = [];
    const refunds = [];
    for (const nk of pobSet) {
      if (startKeys.has(nk) || !validKeySet.has(nk)) continue;
      if (guideCoreKeys.has(nk)) matched.push(nk);
      else if (!guideAnyKeys.has(nk)) refunds.push(nk);
    }
    const remaining = remainingNodes.map(n => String(n.key));
    const remainingSet = new Set(remaining);

    // Count refunds on the OTHER mode so nothing is ever hidden
    const otherValid = new Set();
    const otherGuide = new Set();
    const otherIsAsc = !isAsc;
    for (const n of otherNodes) {
      if (!n || n.key == null || n.kind === "classStart" || n.kind === "ascStart") continue;
      const nk = String(n.key);
      otherValid.add(nk);
      const isOtherFreeOrChoice = otherIsAsc && Boolean(n.isFreeAllocate || n.isOnlyWeaponSet || n.isMultipleChoiceOption);
      const isOtherMandatoryFree = otherIsAsc && Boolean(n.isFreeAllocate && !n.isOnlyWeaponSet);
      if (isOtherMandatoryFree || (isOtherFreeOrChoice && bundleSet && bundleSet.has(nk))) {
        otherGuide.add(nk);
      }
      if (specOv) {
        if (specOv.has(nk)) otherGuide.add(nk);
      } else if (n.build && (isAsc ? !n.build.isAsc : n.build.isAsc)) {
        otherGuide.add(nk);
      }
    }
    let otherRefundCount = 0;
    for (const nk of pobSet) {
      if (!startKeys.has(nk) && otherValid.has(nk) && !otherGuide.has(nk)) otherRefundCount++;
    }

    const guided = computeGuidedNextPath({
      mode: forMode,
      ownedSet: pobSet,
      remainingSet,
      activeStartKeys,
      adj,
      orderedGuideNodes: specOv ? null : remainingNodes,
      nodeByKey,
      targetJewelsMap,
      getNodePowerForNode,
      activeAscNames,
      ascAliasToName,
      targetSet: guideAnyKeys
    });
    const nextKeys = guided.guidedNextKey ? new Set([guided.guidedNextKey]) : new Set();
    return {
      matched,
      refunds,
      remaining,
      remainingSet,
      nextKeys,
      guided,
      otherRefundCount,
      totalTarget: guideCoreKeys.size
    };
  }

  function computeTargetAttrMismatches(opts = {}) {
    const {
      forMode = "main",
      pobNodes = null,
      myAttrMap = null,
      targetAttrMap = null,
      targetNodeSet = null,
      nodeByKey = {},
      normalizeAttrName = defaultNormalizeAttrOverrideName
    } = opts;
    if (forMode === "asc") return [];
    const pobSet = pobNodes ? toStringSet(pobNodes) : null;
    if (!pobSet || !pobSet.size) return [];
    if (!myAttrMap || typeof myAttrMap !== "object") return [];
    if (!targetAttrMap || typeof targetAttrMap !== "object") return [];
    const tgtSet = targetNodeSet ? toStringSet(targetNodeSet) : null;
    if (!tgtSet || !tgtSet.size) return [];

    const normFn = typeof normalizeAttrName === "function" ? normalizeAttrName : defaultNormalizeAttrOverrideName;
    const out = [];
    for (const nk of pobSet) {
      if (!tgtSet.has(nk)) continue;
      const myAttr = normFn(myAttrMap[nk]);
      const targetAttr = normFn(targetAttrMap[nk]);
      if (myAttr && targetAttr && myAttr !== targetAttr) {
        out.push({ key: nk, myAttr, targetAttr, node: nodeByKey[nk] || null });
      }
    }
    return out;
  }

  function computeUniversalTargetDiff(opts = {}) {
    const {
      forMode = "main",
      curAlloc = null,
      targetSet = null,
      allStartKeys = null,
      mercStartKey = null,
      gemlingStartKey = null,
      activeNodes = [],
      adj = {},
      activeStartKeys = [],
      nodeByKey = {},
      targetJewelsMap = null,
      getNodePowerForNode = null,
      activeAscNames = [],
      ascAliasToName = null
    } = opts;
    const tgtSet = targetSet ? toStringSet(targetSet) : null;
    if (!tgtSet || !tgtSet.size) return null;
    const curSet = curAlloc ? toStringSet(curAlloc) : new Set();
    const startKeys = toStringSet(allStartKeys);
    if (mercStartKey) startKeys.add(String(mercStartKey));
    if (gemlingStartKey) startKeys.add(String(gemlingStartKey));

    const isAsc = forMode === "asc";
    const validKeySet = new Set();
    const mandatoryFreeAscKeys = new Set();
    const freeOrChoiceAscKeys = new Set();
    for (const n of activeNodes) {
      if (n && n.key != null && n.kind !== "classStart" && n.kind !== "ascStart") {
        const nk = String(n.key);
        validKeySet.add(nk);
        if (isAsc && n.isFreeAllocate && !n.isOnlyWeaponSet) {
          mandatoryFreeAscKeys.add(nk);
        }
        if (isAsc && (n.isFreeAllocate || n.isMultipleChoiceOption)) {
          freeOrChoiceAscKeys.add(nk);
        }
      }
    }

    const matched = [];
    const refunds = [];
    const remaining = [];
    let freeMatchedCount = 0;
    for (const nk of curSet) {
      if (startKeys.has(nk) || !validKeySet.has(nk)) continue;
      if (tgtSet.has(nk)) {
        if (freeOrChoiceAscKeys.has(nk)) freeMatchedCount++;
        else matched.push(nk);
      } else if (!mandatoryFreeAscKeys.has(nk)) {
        refunds.push(nk);
      }
    }
    const remainingSet = new Set();
    for (const nk of tgtSet) {
      if (startKeys.has(nk) || curSet.has(nk) || !validKeySet.has(nk)) continue;
      if (freeOrChoiceAscKeys.has(nk)) continue;
      remaining.push(nk);
      remainingSet.add(nk);
    }

    const guided = computeGuidedNextPath({
      mode: forMode,
      ownedSet: curSet,
      remainingSet,
      activeStartKeys,
      adj,
      orderedGuideNodes: null,
      nodeByKey,
      targetJewelsMap,
      getNodePowerForNode,
      activeAscNames,
      ascAliasToName,
      targetSet: tgtSet
    });
    const nextKeys = guided.guidedNextKey ? new Set([guided.guidedNextKey]) : new Set();
    return {
      matched,
      refunds,
      remaining,
      remainingSet,
      nextKeys,
      guided,
      freeMatchedCount,
      curAlloc: curSet,
      targetSet: tgtSet,
      startKeys,
      validKeySet
    };
  }

  function resolvePrimaryAttrForClass(baseClsOrCtx = "", ascClsArg = "") {
    let baseCls = baseClsOrCtx;
    let ascCls = ascClsArg;
    if (baseClsOrCtx && typeof baseClsOrCtx === "object") {
      baseCls = baseClsOrCtx.baseCls || "";
      ascCls = baseClsOrCtx.ascCls || "";
    }
    const clsLo = `${baseCls || ""} ${ascCls || ""}`.toLowerCase();
    if (/witch|sorceress|stormweaver|chronomancer|blood mage|infernalist|lich|varashta/.test(clsLo)) return "Intelligence";
    if (/ranger|huntress|deadeye|pathfinder|amazon|ritualist|monk|shadow|invoker|chayula|assassin|trickster|spirit walker|infiltrator|martial artist/.test(clsLo)) return "Dexterity";
    if (/warrior|titan|warbringer|kitava|druid|shaman|oracle|mercenary|gemling|witchhunter|tactician|duelist|knight|master at arms/.test(clsLo)) return "Strength";
    return "Strength";
  }

  function isAttrTravelNode(node) {
    if (!node) return false;
    if (node.isAttribute) return true;
    if (/^attribute$/i.test(String(node.name || "").trim())) return true;
    return Array.isArray(node.stats) && node.stats.some(s => /\+5 to any Attribute/i.test(String(s || "")));
  }

  function pickAttrOverrideForNode(nodeObj, targetIntel, primaryAttr = "Strength", normalizeAttrName = defaultNormalizeAttrOverrideName) {
    const pk = String((nodeObj && nodeObj.key) || "");
    const tgtMap = targetIntel && targetIntel.attributeOverrides;
    const normFn = typeof normalizeAttrName === "function" ? normalizeAttrName : defaultNormalizeAttrOverrideName;
    const inherited = (pk && tgtMap && tgtMap[pk]) ? normFn(tgtMap[pk]) : "";
    return inherited || primaryAttr || "Strength";
  }

  function hasWeaponSet3Passives(opts = {}) {
    const {
      pobWeaponSets = null,
      targetWeaponSets = null,
      hasActiveTreeGuide = false,
      mainNodes = null,
      ascNodes = null
    } = opts;
    const hasVal3 = (m) => Boolean(m && typeof m === "object" && Object.values(m).some(v => Number(v) === 3));
    if (hasVal3(pobWeaponSets)) return true;
    if (hasVal3(targetWeaponSets)) return true;
    if (hasActiveTreeGuide && Array.isArray(mainNodes) && mainNodes.some(n => n && n.build && n.build.weaponSet === 3)) return true;
    if (hasActiveTreeGuide && Array.isArray(ascNodes) && ascNodes.some(n => n && n.build && n.build.weaponSet === 3)) return true;
    return false;
  }

  function hasAnyWeaponSetPassives(opts = {}) {
    const {
      pobWeaponSets = null,
      targetWeaponSets = null,
      hasActiveTreeGuide = false,
      mainNodes = null,
      ascNodes = null
    } = opts;
    if (pobWeaponSets && typeof pobWeaponSets === "object" && Object.keys(pobWeaponSets).length > 0) return true;
    if (targetWeaponSets && typeof targetWeaponSets === "object" && Object.keys(targetWeaponSets).length > 0) return true;
    if (hasActiveTreeGuide && Array.isArray(mainNodes) && mainNodes.some(n => n && n.build && (n.build.weaponSet === 1 || n.build.weaponSet === 2 || n.build.weaponSet === 3))) return true;
    if (hasActiveTreeGuide && Array.isArray(ascNodes) && ascNodes.some(n => n && n.build && (n.build.weaponSet === 1 || n.build.weaponSet === 2 || n.build.weaponSet === 3))) return true;
    return false;
  }

  function countEffectiveMainPassives(nodeSet, wsMap = null, mainNodes = null, startKeys = null) {
    const allocSet = toStringSet(nodeSet);
    const startSet = toStringSet(startKeys);
    const ws = (wsMap && typeof wsMap === "object") ? wsMap : {};
    let mainCount = 0;
    let ws1 = 0;
    let ws2 = 0;
    let ws3 = 0;
    const seen = new Set();
    if (Array.isArray(mainNodes)) {
      for (const n of mainNodes) {
        if (!n || n.key == null) continue;
        if (n.kind === "classStart" || n.kind === "ascStart" || n.asc || n.isFreeAllocate) continue;
        const nk = String(n.key);
        if (seen.has(nk) || startSet.has(nk) || !allocSet.has(nk)) continue;
        seen.add(nk);
        const setId = Number(ws[nk] || 0);
        if (setId === 1) ws1++;
        else if (setId === 2) ws2++;
        else if (setId === 3) ws3++;
        else mainCount++;
      }
    } else {
      for (const nk of allocSet) {
        if (seen.has(nk) || startSet.has(nk)) continue;
        seen.add(nk);
        const setId = Number(ws[nk] || 0);
        if (setId === 1) ws1++;
        else if (setId === 2) ws2++;
        else if (setId === 3) ws3++;
        else mainCount++;
      }
    }
    return {
      effective: mainCount + Math.max(ws1, ws2, ws3),
      mainCount,
      ws1,
      ws2,
      ws3
    };
  }

  function tallyNodesStats(nodeList, getStatsFn = null) {
    const t = {
      attackSpeed: 0, castSpeed: 0, skillSpeed: 0, reloadSpeed: 0, crossbowDmg: 0,
      spellDmg: 0, genericDmg: 0, critChance: 0, critBonus: 0,
      elePen: 0, moveSpeed: 0, movePenaltyRed: 0, armourEva: 0, energyShield: 0,
      maxLifePct: 0, flatLife: 0, eleRes: 0, blockChance: 0,
      boltSpeed: 0, attrPoints: 0, instantReload: 0, freeAmmo: 0
    };
    if (!Array.isArray(nodeList)) return t;
    for (const n of nodeList) {
      if (!n) continue;
      const effStats = typeof getStatsFn === "function"
        ? (getStatsFn(n) || [])
        : (Array.isArray(n.stats) ? n.stats : []);
      for (const s of effStats) {
        if (typeof s !== "string") continue;
        let m;
        if ((m = s.match(/(\d+)%\s+increased Attack Speed/i))) t.attackSpeed += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased Cast Speed/i))) t.castSpeed += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased Skill Speed/i))) t.skillSpeed += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased Crossbow Reload speed/i))) t.reloadSpeed += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased (?:Damage with Crossbows|Projectile Damage|Elemental Damage with Attacks|Attack Damage|Physical Damage)/i))) t.crossbowDmg += Number(m[1]);
        else if ((m = s.match(/(\d+)%\s+increased (?:Spell|Elemental|Lightning|Cold|Fire|Chaos|Minion) Damage/i))) t.spellDmg += Number(m[1]);
        else if ((m = s.match(/(\d+)%\s+increased Damage\b/i))) t.genericDmg += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased (?:Critical Hit Chance|Spell Critical Hit Chance)/i))) t.critChance += Number(m[1]);
        if ((m = s.match(/\+?(\d+)%\s+to Critical Damage Bonus/i))) t.critBonus += Number(m[1]);
        if ((m = s.match(/Penetrates (\d+)%.*Resistance/i))) t.elePen += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased Movement Speed/i))) t.moveSpeed += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+reduced Movement Speed Penalty/i))) t.movePenaltyRed += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased (?:Armour and Evasion|Evasion Rating|Armour)/i))) t.armourEva += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased maximum Energy Shield/i))) t.energyShield += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased maximum Life/i))) t.maxLifePct += Number(m[1]);
        if ((m = s.match(/\+(\d+)\s+to maximum Life/i))) t.flatLife += Number(m[1]);
        if ((m = s.match(/\+(\d+)%\s+to (?:all Elemental|Fire|Cold|Lightning|Chaos) Resistances?/i))) t.eleRes += Number(m[1]);
        if ((m = s.match(/\+?(\d+)%\s+(?:increased )?Block chance/i))) t.blockChance += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased Bolt Speed/i))) t.boltSpeed += Number(m[1]);
        if ((m = s.match(/\+(\d+)\s+to (?:any Attribute|Strength|Dexterity|Intelligence)/i))) t.attrPoints += Number(m[1]);
        if (/immediate/i.test(s) && /Reload/i.test(s)) t.instantReload = 30;
        if (/not[\s\r\n]+expend Ammunition/i.test(s)) t.freeAmmo = 30;
      }
    }
    return t;
  }

  const api = {
    canonEdgeKey,
    treeClamp,
    treeSmoothstep,
    normalizeAscName,
    resolveAscBucketName,
    isNodeUnlockAllowed,
    resolveEffectiveSelectedAscName,
    detectAscendancyMismatch,
    buildTreeAtlasIndex,
    buildMainGraphAdjacency,
    computePathToAllocateNode,
    pruneDisconnectedAllocatedOrders,
    getNextUnallocatedOrders,
    getStepCompletion,
    getActiveModeStartKeys,
    computeUniversalShortestPath,
    pruneDisconnectedUniversal,
    computeGuidedNextPath,
    computeGuidePackDiff,
    computeTargetAttrMismatches,
    computeUniversalTargetDiff,
    resolvePrimaryAttrForClass,
    isAttrTravelNode,
    pickAttrOverrideForNode,
    hasWeaponSet3Passives,
    hasAnyWeaponSetPassives,
    countEffectiveMainPassives,
    tallyNodesStats
  };

  if (typeof window !== "undefined") {
    window.OmenModules = window.OmenModules || {};
    window.OmenModules.treeGraph = api;
  }
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
  }
})();
