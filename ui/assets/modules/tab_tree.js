/* ==========================================================================
   Omen — Passive Tree Canvas, Guided Pathfinding, Diff & Node Power Tab
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  window.OmenModules.createTreeTab = function createTreeTab(omen) {
    const tg = window.OmenModules.treeGraph;
    const atlasView = typeof window.OmenModules.createAtlasTreesView === "function"
      ? window.OmenModules.createAtlasTreesView(omen)
      : null;
    // =========================================================================
    // PRIVATE TREE TAB STATE & LAZY DOM REFERENCES
    // =========================================================================
    let latestPassiveHint = "";
    let latestStepPct = 0;
    let latestStepLabel = "";
    let lastEarnedRendered = null;
    let lastAllocRendered = null;
    let hoveredRoadmapStepIdx = null;
    let lastTreeDirectiveSig = "";
    let canvasDiffDismissed = false;
    let canvasDiffExpanded = false;
    let treeTopAnointCache = null; // { sig, advisor }
    let treeTopAnointLoadingSig = "";
    let treeTopAnointFailedSig = "";
    let attrSwapCycleIdx = 0;
    let pobNodePowerMap = new Map();
    let pobNodePowerNodes = [];
    let pobNodePowerRefunds = [];
    let pobNodePowerIsMinion = false;
    let pobNodePowerKey = "";
    let pobNodePowerLoadingKey = "";

    let canvas = null;
    let ctx = null;
    let treeWrap = null;
    let searchInput = null;
    let searchResultsEl = null;
    let searchClearBtn = null;
    let searchKbd = null;
    let eventsBound = false;

    function ensureDomRefs() {
      if (!canvas) {
        canvas = document.getElementById("treeCanvas");
        ctx = canvas ? canvas.getContext("2d") : null;
      }
      if (!treeWrap) treeWrap = document.getElementById("treeWrap");
      if (!searchInput) searchInput = document.getElementById("treeSearchInput");
      if (!searchResultsEl) searchResultsEl = document.getElementById("treeSearchResults");
      if (!searchClearBtn) searchClearBtn = document.getElementById("treeSearchClear");
      if (!searchKbd) searchKbd = document.getElementById("treeSearchKbd");
    }

    // =========================================================================
    // TREE ALLOCATION SYNC & GRAPH PATHFINDING
    // =========================================================================
    function hasCustomTreeAllocation() {
      const s = omen.getAllocatedOrderSet();
      for (let o = 1; o <= s.size; o++) {
        if (!s.has(o)) return true;
      }
      return false;
    }
    function persistTreeEdits(nodesArr = null, attrMap = null, extraOpts = null) {
      if (typeof omen.persistPobImportNodes === "function" && omen.isLocalBridge) {
        const p = nodesArr !== null
          ? omen.persistPobImportNodes(nodesArr, attrMap, extraOpts)
          : omen.persistPobImportNodes();
        Promise.resolve(p).finally(() => {
          omen.syncHud();
          omen.schedulePobResync(140);
        });
      } else {
        if (omen.pobImportState && omen.pobImportState.nodes) omen.pobImportDirty = true;
        omen.syncHud();
        omen.schedulePobResync(220);
      }
    }

    function syncTreeToLevel(btnEl = null) {
      if (omen.pobImportState && omen.pobImportState.nodes && omen.pobImportState.nodes.size > 0) {
        omen.showToast("Clear your imported PoB2 tree first to sync the step guide.");
        return;
      }
      const doSync = () => {
        const target = Math.min(omen.getMainTargetCount(), omen.getTotalEarnedPoints().total);
        const s = omen.getAllocatedOrderSet();
        if (target > s.size) {
          for (const o of getNextUnallocatedOrders(target - s.size)) s.add(o);
        } else if (target < s.size) {
          const arr = [...s].sort((a, b) => a - b);
          while (arr.length > target) s.delete(arr.pop());
        }
        omen.setAllocatedOrderSet(s);
        omen.saveState();
        updateTreeDirective(true);
        drawTree();
        omen.renderOverview();
        omen.renderGear();
        persistTreeEdits();
        omen.showToast(`Synced Passive Tree to Lv ${omen.state.level} (${s.size} pts)!`);
      };
      if (hasCustomTreeAllocation() && btnEl) {
        omen.confirmTwice(btnEl, `Sync to Lv ${omen.state.level}`, doSync);
      } else {
        doSync();
      }
    }

    function buildMainGraphAdjacency() {
      if (!omen.liveTreeData || !omen.liveTreeData.edges) return {};
      return tg.buildMainGraphAdjacency(
        omen.liveTreeData.edges,
        treeState.mainNodes,
        treeState.nodeByKey,
        omen.getActiveGuideStartKey("main")
      );
    }

    function computePathToAllocateNode(targetNode) {
      return tg.computePathToAllocateNode(targetNode, {
        edges: (omen.liveTreeData && omen.liveTreeData.edges) || [],
        mainNodes: treeState.mainNodes,
        nodeByKey: treeState.nodeByKey,
        startKey: omen.getActiveGuideStartKey("main"),
        allocSet: omen.getAllocatedOrderSet()
      });
    }

    function pruneDisconnectedAllocatedOrders(orderSet) {
      return tg.pruneDisconnectedAllocatedOrders(orderSet, {
        edges: (omen.liveTreeData && omen.liveTreeData.edges) || [],
        mainNodes: treeState.mainNodes,
        nodeByKey: treeState.nodeByKey,
        startKey: omen.getActiveGuideStartKey("main")
      });
    }

    function getNextUnallocatedOrders(count) {
      return tg.getNextUnallocatedOrders(count, omen.getAllocatedOrderSet(), omen.getMainTargetCount());
    }
    function getStepCompletion(step, forMode = treeState.mode) {
      const isPobMatch = Boolean(omen.isPobImportMatchingActiveGuide() && omen.liveTreeData);
      const ascBucket = resolveAscBucketName(omen.getActiveGuideAscName() || getEffectiveSelectedAscName());
      const crossClassAscPreview = forMode === "asc" && isCrossClassAscGuidePreview("asc");
      return tg.getStepCompletion(step, {
        forMode,
        isPobMatchingGuide: isPobMatch,
        pobNodes: isPobMatch ? omen.pobImportState.nodes : null,
        ascNodes: treeState.ascNodesByName[ascBucket] || treeState.ascNodes || [],
        mainNodes: treeState.mainNodes,
        ascAllocatedCount: crossClassAscPreview ? 0 : (omen.state.ascAllocatedCount || 0),
        allocOrderSet: omen.getAllocatedOrderSet()
      });
    }

    // =========================================================================
    // SKILL TREE CANVAS RENDERER, SPRING CAMERA, RIPPLES & LIVE NODE SEARCH
    // =========================================================================
    const treeState = {
      mode: "main",
      camX: 0, camY: 2200, zoom: 0.22,
      targetCamX: 0, targetCamY: 2200, targetZoom: 0.22,
      velX: 0, velY: 0, velZ: 0,
      lerping: false,
      showWeaponSets: false,
      showNodePower: false,
      focusedStepIdx: null,
      dragging: false, dragMoved: false,
      dragStartX: 0, dragStartY: 0, camStartX: 0, camStartY: 0,
      hoverNode: null,
      nodeByKey: {}, mainNodes: [], ascNodes: [],
      ascNodesByName: {}, ascAliasToName: {}, ascReplacesToBucket: {},
      ascList: [], selectedAscName: "",
      mainEdges: [], ascEdgesByName: {},
      mainGroups: [], ascGroupsByName: {},
      allStartKeys: new Set(),
      atlasReloadGen: -1,
      animTime: 0, lastFrameTs: 0,
      initializedCamera: false,
      ripples: [],
      searchHighlight: null,
      previewPathKeys: new Set()
    };

    function normalizeAscName(raw) {
      return tg.normalizeAscName(raw, treeState.ascAliasToName);
    }

    function resolveAscBucketName(displayName) {
      return tg.resolveAscBucketName(displayName, treeState.ascAliasToName, treeState.ascReplacesToBucket);
    }

    function getEffectiveSelectedAscName() {
      const hasChar = omen.hasLoadedCharacter();
      const hasPobImport = Boolean(omen.pobImportState && omen.pobImportState.nodes && omen.pobImportState.nodes.size > 0);
      const hasActiveGuide = hasPobImport
        ? omen.isPobImportMatchingActiveGuide()
        : omen.hasActiveTreeGuide();
      const charAsc = (hasChar && omen.pobSheet && omen.pobSheet.ascendancyName)
        || (omen.pobImportState && omen.pobImportState.ascendClassName)
        || "";
      const charCls = (hasChar && omen.pobSheet && omen.pobSheet.className)
        || (omen.pobImportState && omen.pobImportState.className)
        || (omen.liveServerState && omen.liveServerState.character && omen.liveServerState.character.class)
        || "";
      const rawGuideAsc = (typeof omen.getActiveGuideAscName === "function" ? omen.getActiveGuideAscName() : "")
        || (omen.activeGuidePack && omen.activeGuidePack.class && omen.activeGuidePack.class.ascendancy)
        || "";
      const rawGuideCls = (omen.activeGuidePack && omen.activeGuidePack.class && omen.activeGuidePack.class.baseClass) || "";
      return tg.resolveEffectiveSelectedAscName({
        manualSelectedAscName: treeState.selectedAscName,
        hasLoadedCharacter: hasChar,
        charAscName: charAsc,
        charBaseClass: charCls,
        hasCustomTargetBuild: omen.hasCustomTargetBuild(),
        targetAscName: (omen.targetBuildState && omen.targetBuildState.ascendClassName) || "",
        targetBaseClass: (omen.targetBuildState && omen.targetBuildState.className) || "",
        hasActiveGuide,
        guideAscName: hasActiveGuide ? rawGuideAsc : "",
        guideBaseClass: hasActiveGuide ? rawGuideCls : "",
        onboardingClass: (omen.state && omen.state.onboardingClass) || "",
        isArcMercBuild: omen.isArcMercBuild(),
        ascNodesByName: treeState.ascNodesByName,
        ascAliasToName: treeState.ascAliasToName,
        ascReplacesToBucket: treeState.ascReplacesToBucket,
        ascList: treeState.ascList
      });
    }

    function syncTreeAscSelectUi() {
      const sel = document.getElementById("treeAscSelect");
      if (!sel) return;
      const isAsc = treeState.mode === "asc";
      const hasMulti = treeState.ascList.length > 1;
      sel.style.display = (isAsc && hasMulti) ? "inline-block" : "none";
      if (!hasMulti) return;
      const active = getEffectiveSelectedAscName();
      if (sel.value !== active) sel.value = active;
    }

    function syncAtlasModeUi() {
      ensureDomRefs();
      const isAtlas = treeState.mode === "atlas";
      const vmBtn = document.getElementById("viewMainBtn");
      const vaBtn = document.getElementById("viewAscBtn");
      const vatBtn = document.getElementById("viewAtlasBtn");
      if (vmBtn) vmBtn.classList.toggle("active", treeState.mode === "main");
      if (vaBtn) vaBtn.classList.toggle("active", treeState.mode === "asc");
      if (vatBtn) vatBtn.classList.toggle("active", isAtlas);

      if (canvas) canvas.style.display = isAtlas ? "none" : "";
      const mainLeg = document.getElementById("treeLegendMain");
      if (mainLeg) mainLeg.style.display = isAtlas ? "none" : "";
      const diffPill = document.getElementById("canvasPobDiffPill");
      if (diffPill && isAtlas) diffPill.style.display = "none";

      // Toggle main-tree-only top-right buttons cleanly
      for (const bid of ["toggleWsBtn", "treeExportPobBtn", "toggleNodePowerBtn"]) {
        const b = document.getElementById(bid);
        if (b) {
          if (isAtlas) b.dataset.prevDisplay = b.style.display || "";
          b.style.display = isAtlas ? "none" : (b.dataset.prevDisplay || "");
        }
      }

      // Toggle right-rail main inspector vs Atlas inspector cleanly
      const rail = document.querySelector("#tab-tree .tree-inspector");
      if (rail) rail.classList.toggle("is-atlas-mode", isAtlas);
      const wrap = document.getElementById("treeWrap");
      if (wrap) wrap.classList.toggle("is-atlas-mode", isAtlas);

      if (searchInput) {
        searchInput.placeholder = isAtlas
          ? "Search Atlas trees, choices, masters…"
          : "Search passives, notables, anoints…";
      }

      syncTreeAscSelectUi();
      if (atlasView) atlasView.setActive(isAtlas);
      if (!isAtlas) {
        syncWeaponSetsUi(false);
        renderPobDiff();
      }
    }

    function applyTreeAtlasData(treeRes) {
      if (!treeRes || !treeRes.ok || !Array.isArray(treeRes.nodes)) return;
      omen.liveTreeData = treeRes;
      const idx = tg.buildTreeAtlasIndex(treeRes);
      treeState.nodeByKey = idx.nodeByKey;
      treeState.mainNodes = idx.mainNodes;
      treeState.ascNodes = idx.ascNodes;
      treeState.ascNodesByName = idx.ascNodesByName;
      treeState.ascAliasToName = idx.ascAliasToName;
      treeState.ascReplacesToBucket = idx.ascReplacesToBucket;
      treeState.ascList = idx.ascList;
      treeState.allStartKeys = idx.allStartKeys;
      treeState.mainEdges = idx.mainEdges;
      treeState.ascEdgesByName = idx.ascEdgesByName;
      treeState.mainAdj = idx.mainAdj;
      treeState.ascAdjByName = idx.ascAdjByName;
      treeState.mainGroups = idx.mainGroups;
      treeState.ascGroupsByName = idx.ascGroupsByName;
      treeState.hasUnlockAscNodes = idx.mainNodes.some(n => Boolean(n && n.unlockAsc));
      treeState.unlockFilterCacheKey = "";
      treeState.filteredMainNodes = null;
      treeState.filteredMainEdges = null;

      // Populate #treeAscSelect dropdown grouped by class
      const sel = document.getElementById("treeAscSelect");
      if (sel && treeState.ascList.length > 0) {
        const byClass = new Map();
        for (const item of treeState.ascList) {
          const bucket = resolveAscBucketName(item.name);
          if (!treeState.ascNodesByName[bucket] || !treeState.ascNodesByName[bucket].length) continue;
          const c = item.className || "Ascendancies";
          if (!byClass.has(c)) byClass.set(c, []);
          byClass.get(c).push(item);
        }
        let optsHtml = "";
        for (const [clsName, list] of byClass.entries()) {
          optsHtml += `<optgroup label="${omen.escHtml(clsName)}">`;
          for (const a of list) {
            optsHtml += `<option value="${omen.escHtml(a.name)}">${omen.escHtml(a.name)}</option>`;
          }
          optsHtml += `</optgroup>`;
        }
        sel.innerHTML = optsHtml;
        sel.value = getEffectiveSelectedAscName();
      }
      syncTreeAscSelectUi();
    }

    let treeAtlasRefreshing = false;
    async function refreshTreeAtlas(preserveCamera = true) {
      if (!omen.isLocalBridge || treeAtlasRefreshing) return;
      treeAtlasRefreshing = true;
      try {
        const wasFullAtlas = Boolean(omen.liveTreeData && omen.liveTreeData.fullAtlas);
        const treeRes = await (await omen.apiFetch("/api/tree", { cache: "no-store" })).json();
        if (treeRes && treeRes.ok && Array.isArray(treeRes.nodes)) {
          const hadCam = treeState.initializedCamera;
          applyTreeAtlasData(treeRes);
          syncWeaponSetsUi(true);
          treeState.atlasReloadGen = Number(omen.pobEngineStatus.reloadGen || 0);
          if (!wasFullAtlas && treeRes.fullAtlas) {
            fitBuildNodes(false);
          } else if (!preserveCamera || !hadCam) {
            focusNextPassiveNode(false);
          }
          updateTreeDirective(true);
          drawTree();
          ensureAnimLoop();
          omen.renderPobUpdaterCard();
        }
      } catch (_) {
      } finally {
        treeAtlasRefreshing = false;
      }
    }

    function resizeTreeCanvas() {
      ensureDomRefs();
      if (treeState.mode === "atlas" && atlasView) {
        atlasView.resize();
        return;
      }
      if (!canvas || !ctx || !treeWrap) return;
      const r = treeWrap.getBoundingClientRect();
      if (r.width <= 0 || r.height <= 0) return;
      const dpr = window.devicePixelRatio || 1;
      canvas.width = Math.round(r.width * dpr);
      canvas.height = Math.round(r.height * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    }

    function worldToScreen(wx, wy) {
      ensureDomRefs();
      if (!treeWrap) return { x: 0, y: 0 };
      const r = treeWrap.getBoundingClientRect();
      return {
        x: (wx - treeState.camX) * treeState.zoom + r.width / 2,
        y: (wy - treeState.camY) * treeState.zoom + r.height / 2
      };
    }
    function screenToWorld(sx, sy) {
      ensureDomRefs();
      if (!treeWrap) return { x: 0, y: 0 };
      const r = treeWrap.getBoundingClientRect();
      return {
        x: (sx - r.width / 2) / treeState.zoom + treeState.camX,
        y: (sy - r.height / 2) / treeState.zoom + treeState.camY
      };
    }
    function getActiveUnlockCtx() {
      const hasChar = omen.hasLoadedCharacter();
      const activeAscNames = [];
      const pushAsc = (v) => {
        if (v && typeof v === "string" && v.trim()) activeAscNames.push(v.trim());
      };
      if (omen.pobImportState && omen.pobImportState.ascendClassName) pushAsc(omen.pobImportState.ascendClassName);
      if (hasChar && omen.pobSheet && omen.pobSheet.ascendancyName) pushAsc(omen.pobSheet.ascendancyName);
      if (omen.hasCustomTargetBuild() && omen.targetBuildState && omen.targetBuildState.ascendClassName) pushAsc(omen.targetBuildState.ascendClassName);
      if ((omen.hasActiveTreeGuide() || omen.isPobImportMatchingActiveGuide()) && typeof omen.getActiveGuideAscName === "function") {
        pushAsc(omen.getActiveGuideAscName());
      }
      if (treeState.selectedAscName) pushAsc(treeState.selectedAscName);
      const allocatedSet = getCurrentAllocatedKeySet();
      const targetSet = omen.hasCustomTargetBuild()
        ? omen.targetBuildState.nodes
        : getGuideSpecOverrideSet();
      return {
        activeAscNames,
        ascAliasToName: treeState.ascAliasToName,
        allocatedSet,
        targetSet
      };
    }

    function ensureFilteredMainAtlas() {
      if (!treeState.hasUnlockAscNodes) {
        return { nodes: treeState.mainNodes, edges: treeState.mainEdges };
      }
      const uCtx = getActiveUnlockCtx();
      // Fast cache key based on active ascendancies + whether any unlockNode is allocated
      const allocHasOracleNode = Boolean(
        (uCtx.allocatedSet && uCtx.allocatedSet.has("5571")) ||
        (uCtx.targetSet && uCtx.targetSet.has("5571"))
      );
      const cacheKey = `${uCtx.activeAscNames.map(a => normalizeAscName(a).toLowerCase()).sort().join(",")}|${allocHasOracleNode ? 1 : 0}|${uCtx.allocatedSet ? uCtx.allocatedSet.size : 0}|${uCtx.targetSet ? uCtx.targetSet.size : 0}`;
      if (treeState.unlockFilterCacheKey === cacheKey && treeState.filteredMainNodes && treeState.filteredMainEdges) {
        return { nodes: treeState.filteredMainNodes, edges: treeState.filteredMainEdges };
      }
      const allowedKeys = new Set();
      const fNodes = [];
      for (let i = 0; i < treeState.mainNodes.length; i++) {
        const n = treeState.mainNodes[i];
        if (!n) continue;
        if (n.unlockAsc && !tg.isNodeUnlockAllowed(n, uCtx)) continue;
        fNodes.push(n);
        allowedKeys.add(String(n.key));
      }
      const fEdges = [];
      for (let i = 0; i < treeState.mainEdges.length; i++) {
        const it = treeState.mainEdges[i];
        if (allowedKeys.has(String(it.na.key)) && allowedKeys.has(String(it.nb.key))) {
          fEdges.push(it);
        }
      }
      treeState.unlockFilterCacheKey = cacheKey;
      treeState.filteredMainNodes = fNodes;
      treeState.filteredMainEdges = fEdges;
      return { nodes: fNodes, edges: fEdges };
    }

    function getActiveTreeNodes() {
      if (!omen.liveTreeData) return [];
      if (treeState.mode === "asc") {
        const bucket = resolveAscBucketName(getEffectiveSelectedAscName());
        return treeState.ascNodesByName[bucket] || treeState.ascNodes || [];
      }
      return ensureFilteredMainAtlas().nodes;
    }
    function getActiveTreeEdges() {
      if (!omen.liveTreeData) return [];
      if (treeState.mode === "asc") {
        const bucket = resolveAscBucketName(getEffectiveSelectedAscName());
        return treeState.ascEdgesByName[bucket] || [];
      }
      return ensureFilteredMainAtlas().edges;
    }
    function getActiveTreeGroups() {
      if (!omen.liveTreeData) return [];
      if (treeState.mode === "asc") {
        const bucket = resolveAscBucketName(getEffectiveSelectedAscName());
        return treeState.ascGroupsByName[bucket] || [];
      }
      return treeState.mainGroups;
    }
    function getOrderedSteps() { return treeState.mode === "asc" ? omen.ASC_TREE_STEPS : omen.MAIN_TREE_STEPS; }
    function getCurrentActiveStep(forMode = treeState.mode) {
      const steps = forMode === "asc" ? omen.ASC_TREE_STEPS : omen.MAIN_TREE_STEPS;
      return steps.find(s => !getStepCompletion(s, forMode).complete) || steps[steps.length - 1];
    }
    function getGuideBundleActiveSpecNodes() {
      const gb = omen.activeGuideTargetBundle;
      if (!gb || !Array.isArray(gb.specs) || !gb.specs.length) return null;
      const effIdx = omen.guideSelectedSpecIndex !== null ? omen.guideSelectedSpecIndex : gb.activeSpecIndex;
      const sp = omen.findSpecByIndex(gb.specs, effIdx) || gb.specs[0];
      if (!sp || !Array.isArray(sp.nodes) || !sp.nodes.length) return null;
      return new Set(sp.nodes.map(String));
    }

    function isViewingGemlingAscGuide() {
      if (!omen.hasActiveTreeGuide() && !omen.isPobImportMatchingActiveGuide()) return false;
      const guideAsc = omen.getActiveGuideAscName();
      if (!guideAsc) return false;
      const curBucket = resolveAscBucketName(getEffectiveSelectedAscName());
      const guideBucket = resolveAscBucketName(guideAsc);
      if (!curBucket || !guideBucket || curBucket !== guideBucket) return false;
      // Ensure this ascendancy actually has guide overlay nodes, guide spec nodes, or ascSteps
      const ascNodesNow = treeState.ascNodesByName[curBucket] || treeState.ascNodes || [];
      const hasAscBuildNodes = ascNodesNow.some(n => n.build && n.build.isAsc);
      const specOv = getGuideSpecOverrideSet();
      const hasSpecAscNodes = Boolean(specOv && ascNodesNow.some(n => n.kind !== "ascStart" && specOv.has(String(n.key))));
      const bundleNodes = getGuideBundleActiveSpecNodes();
      const hasBundleAscNodes = Boolean(bundleNodes && ascNodesNow.some(n => n.kind !== "ascStart" && bundleNodes.has(String(n.key))));
      return hasAscBuildNodes || hasSpecAscNodes || hasBundleAscNodes || (omen.isArcMercBuild() && curBucket === "Gemling Legionnaire");
    }
    function isCrossClassAscGuidePreview(forMode = treeState.mode) {
      const hasPob = Boolean(omen.pobImportState && omen.pobImportState.nodes);
      return Boolean(
        forMode === "asc" &&
        !omen.hasCustomTargetBuild() &&
        hasPob &&
        !omen.isPobImportMatchingActiveGuide() &&
        omen.hasActiveTreeGuide() &&
        isViewingGemlingAscGuide()
      );
    }
    function getStepNodes(step) {
      if (!omen.liveTreeData || !step) return [];
      if (treeState.mode === "asc" && !isViewingGemlingAscGuide()) {
        return getActiveTreeNodes();
      }
      const src = treeState.mode === "asc" ? getActiveTreeNodes() : treeState.mainNodes;
      const list = src.filter(n => n.build && (treeState.mode === "asc" ? n.build.isAsc : (!n.build.isAsc && n.build.weaponSet === 0)) && n.build.order >= step.start && n.build.order <= step.end)
        .sort((a, b) => a.build.order - b.build.order);
      if (step.idx === 1 && treeState.mode === "main") {
        const sk = omen.getActiveGuideStartKey("main");
        if (sk && treeState.nodeByKey[sk]) return [treeState.nodeByKey[sk], ...list];
      }
      if (step.idx === 1 && treeState.mode === "asc") {
        const ask = omen.getActiveGuideStartKey("asc");
        if (ask && treeState.nodeByKey[ask]) return [treeState.nodeByKey[ask], ...list];
      }
      return list;
    }

    function spawnRipple(node, color = "#34d399") {
      if (!node) return;
      treeState.ripples.push({ x: node.x, y: node.y, startTime: performance.now(), color });
      if (treeState.ripples.length > 10) treeState.ripples.shift();
      ensureAnimLoop();
    }

    function setCameraTarget(nextCamX, nextCamY, nextZoom, smooth = true) {
      if (smooth) {
        treeState.targetCamX = nextCamX;
        treeState.targetCamY = nextCamY;
        treeState.targetZoom = nextZoom;
        treeState.lerping = true;
        ensureAnimLoop();
      } else {
        treeState.camX = treeState.targetCamX = nextCamX;
        treeState.camY = treeState.targetCamY = nextCamY;
        treeState.zoom = treeState.targetZoom = nextZoom;
        treeState.velX = treeState.velY = treeState.velZ = 0;
        treeState.lerping = false;
      }
    }

    function fitNodesInView(nodes, pad = 95, smooth = true) {
      ensureDomRefs();
      if (!nodes || !nodes.length || !treeWrap) return;
      const r = treeWrap.getBoundingClientRect();
      if (r.width <= 10 || r.height <= 10) return;
      let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
      for (const n of nodes) {
        if (n.x < minX) minX = n.x; if (n.x > maxX) maxX = n.x;
        if (n.y < minY) minY = n.y; if (n.y > maxY) maxY = n.y;
      }
      const spanX = Math.max(520, maxX - minX);
      const spanY = Math.max(520, maxY - minY);
      const availW = Math.max(220, r.width - pad * 2);
      const availH = Math.max(220, r.height - pad * 2);
      const nextZoom = Math.max(0.055, Math.min(0.46, Math.min(availW / spanX, availH / spanY)));
      setCameraTarget((minX + maxX) / 2, (minY + maxY) / 2, nextZoom, smooth);
      treeState.initializedCamera = true;
    }

    function focusStep(step, smooth = true) {
      if (!omen.liveTreeData || !step) return;
      treeState.focusedStepIdx = step.idx;
      const sNodes = getStepNodes(step);
      if (sNodes.length) fitNodesInView(sNodes, 108, smooth);
      else fitNodesInView(getActiveTreeNodes(), 90, smooth);
      updateTreeDirective();
      drawTree();
    }

    let lastGuidedNextKey = null;

    function canonEdgeKey(a, b) { return tg.canonEdgeKey(a, b); }
    function treeClamp(v, lo, hi) { return tg.treeClamp(v, lo, hi); }
    function treeSmoothstep(e0, e1, x) { return tg.treeSmoothstep(e0, e1, x); }

    function flyToGuidedNext(node = null, smooth = true) {
      const fctx = !node ? buildNodeStateFrameCtx() : null;
      const nd = node || (fctx && fctx.guidedNextKey && treeState.nodeByKey[fctx.guidedNextKey]) ||
        (lastGuidedNextKey && treeState.nodeByKey[lastGuidedNextKey]) || null;
      if (!nd) return false;
      flyToNode(nd, "#52c480", smooth);
      return true;
    }

    function focusNextPassiveNode(smooth = true) {
      if (!omen.liveTreeData) return;
      const fctx = buildNodeStateFrameCtx();
      if (fctx && fctx.guidedNextKey && treeState.nodeByKey[fctx.guidedNextKey]) {
        flyToGuidedNext(treeState.nodeByKey[fctx.guidedNextKey], smooth);
        return;
      }
      if (treeState.mode === "asc") {
        treeState.focusedStepIdx = null;
        fitNodesInView(getActiveTreeNodes(), 100, smooth);
        return;
      }
      const hasPob = !!(omen.pobImportState && omen.pobImportState.nodes && omen.pobImportState.nodes.size > 0);
      // When imported character matches active guide, fit BOTH character + guide path cleanly;
      // non-matching imports & freeform builds fit their own nodes!
      if ((hasPob && !omen.isPobImportMatchingActiveGuide()) || (!hasPob && !omen.hasActiveTreeGuide())) {
        fitBuildNodes(smooth);
        return;
      }
      if (hasPob && omen.isPobImportMatchingActiveGuide()) {
        fitBuildNodes(smooth);
        return;
      }
      const cur = getCurrentActiveStep("main");
      if (cur) focusStep(cur, smooth);
      else fitNodesInView(omen.liveTreeData.nodes.filter(n => !n.asc && n.build), 80, smooth);
    }

    // v7.0.6 + v8.0: Strict active-class start key resolver (NEVER seeds all 6 class starts when class or tree is known!)
    function getActiveModeStartKeys(forMode = treeState.mode) {
      if (!omen.liveTreeData) return [];
      const hasChar = omen.hasLoadedCharacter();
      const rawClass = String(
        (omen.pobImportState && omen.pobImportState.className) ||
        (hasChar && omen.pobSheet && omen.pobSheet.className) ||
        (omen.hasCustomTargetBuild() && omen.targetBuildState && omen.targetBuildState.className) ||
        (omen.activeGuidePack && omen.activeGuidePack.class && omen.activeGuidePack.class.baseClass) ||
        (omen.liveServerState && omen.liveServerState.character && omen.liveServerState.character.class) ||
        (omen.state && omen.state.onboardingClass) || ""
      ).trim();
      const probeSet = (omen.pobImportState && omen.pobImportState.nodes && omen.pobImportState.nodes.size > 0)
        ? omen.pobImportState.nodes
        : (omen.hasCustomTargetBuild()
          ? omen.targetBuildState.nodes
          : (!omen.hasActiveTreeGuide() ? omen.getFreeformNodeSet() : null));
      return tg.getActiveModeStartKeys({
        forMode,
        activeNodes: forMode === "asc" ? getActiveTreeNodes() : treeState.mainNodes,
        mainNodes: treeState.mainNodes,
        mainAdj: treeState.mainAdj,
        ascList: treeState.ascList,
        rawClass,
        probeSet
      });
    }

    function computeUniversalShortestPath(targetNode, allocatedSet) {
      if (!targetNode || !omen.liveTreeData) return [];
      const isAsc = Boolean(targetNode.asc);
      const adj = isAsc
        ? (treeState.ascAdjByName[resolveAscBucketName(targetNode.asc || getEffectiveSelectedAscName())] || {})
        : (treeState.mainAdj || {});
      const uCtx = getActiveUnlockCtx();
      return tg.computeUniversalShortestPath(targetNode, allocatedSet, {
        adj,
        nodeByKey: treeState.nodeByKey,
        startKeys: getActiveModeStartKeys(isAsc ? "asc" : "main"),
        preferSet: omen.hasCustomTargetBuild() ? omen.targetBuildState.nodes : null,
        activeAscNames: uCtx.activeAscNames,
        ascAliasToName: treeState.ascAliasToName,
        targetSet: uCtx.targetSet
      });
    }

    function pruneDisconnectedUniversal(allocatedSet, forMode = treeState.mode) {
      if (!allocatedSet || !allocatedSet.size || !omen.liveTreeData) return 0;
      const isAsc = forMode === "asc";
      const adj = isAsc
        ? (treeState.ascAdjByName[resolveAscBucketName(getEffectiveSelectedAscName())] || {})
        : (treeState.mainAdj || {});
      return tg.pruneDisconnectedUniversal(allocatedSet, {
        forMode,
        adj,
        activeNodes: isAsc ? getActiveTreeNodes() : treeState.mainNodes,
        startKeys: getActiveModeStartKeys(forMode)
      });
    }

    function fitBuildNodes(smooth = true) {
      if (!omen.liveTreeData) return;
      treeState.focusedStepIdx = null;
      let ns;
      if (treeState.mode === "asc") {
        ns = getActiveTreeNodes();
      } else if (omen.targetBuildState && omen.targetBuildState.nodes && omen.targetBuildState.nodes.size > 0) {
        const curSet = getCurrentAllocatedKeySet();
        ns = treeState.mainNodes.filter(n => omen.targetBuildState.nodes.has(n.key) || curSet.has(n.key));
        if (!ns.length) ns = getActiveTreeNodes();
      } else if (omen.pobImportState && omen.pobImportState.nodes && omen.pobImportState.nodes.size > 0) {
        const matchGuide = omen.isPobImportMatchingActiveGuide();
        ns = treeState.mainNodes.filter(n =>
          omen.pobImportState.nodes.has(n.key) ||
          (matchGuide && n.build && !n.build.isAsc && (treeState.showWeaponSets || n.build.weaponSet === 0))
        );
        if (!ns.length) ns = getActiveTreeNodes();
      } else if (!omen.hasActiveTreeGuide()) {
        const fSet = omen.getFreeformNodeSet();
        ns = fSet.size
          ? treeState.mainNodes.filter(n => fSet.has(String(n.key)))
          : treeState.mainNodes.filter(n => n.kind === "classStart");
        if (!ns.length) ns = getActiveTreeNodes();
      } else {
        ns = treeState.mainNodes.filter(n => n.build && !n.build.isAsc && (treeState.showWeaponSets || n.build.weaponSet === 0));
      }
      fitNodesInView(ns.length ? ns : getActiveTreeNodes(), 72, smooth);
      updateTreeDirective();
      drawTree();
    }

    function flyToNode(node, rippleColor = "#38bdf8", smooth = true) {
      if (!node || !omen.liveTreeData) return;
      const isAscNode = Boolean(node.asc);
      if (isAscNode) {
        const normAsc = normalizeAscName(node.asc);
        if (normAsc) treeState.selectedAscName = normAsc;
        if (treeState.mode !== "asc") {
          treeState.mode = "asc";
          syncAtlasModeUi();
        }
        syncTreeAscSelectUi();
        updateTreeDirective();
      } else if (treeState.mode !== "main") {
        treeState.mode = "main";
        syncAtlasModeUi();
        updateTreeDirective();
      }
      if (node.build && (node.build.weaponSet === 1 || node.build.weaponSet === 2 || node.build.weaponSet === 3) && !treeState.showWeaponSets) {
        treeState.showWeaponSets = true;
        syncWeaponSetsUi(false);
      }
      treeState.searchHighlight = { key: node.key, until: performance.now() + 6500 };
      spawnRipple(node, rippleColor || "#38bdf8");
      setCameraTarget(node.x, node.y, isAscNode ? 0.28 : 0.34, smooth !== false);
      drawTree();
    }

    function getCurrentAllocatedKeySet() {
      if (omen.pobImportState && omen.pobImportState.nodes) {
        return omen.pobImportState.nodes;
      }
      if (!omen.hasActiveTreeGuide()) {
        return omen.getFreeformNodeSet();
      }
      const out = new Set();
      if (!omen.liveTreeData) return out;
      const allocOrders = omen.getAllocatedOrderSet();
      const ascDone = omen.state.ascAllocatedCount || 0;
      for (const n of omen.liveTreeData.nodes) {
        if (!n.build) continue;
        if (n.build.isAsc) {
          if (n.build.order <= ascDone) out.add(String(n.key));
        } else if (n.build.weaponSet === 0 && allocOrders.has(n.build.order)) {
          out.add(String(n.key));
        }
      }
      return out;
    }

    // v7.0.4 + v7.3.0: Universal Guide Pack Diff (works for ANY class guide pack + multi-stage spec switcher!)
    function getGuideSpecOverrideSet() {
      if (omen.hasCustomTargetBuild() || omen.guideSelectedSpecIndex === null || !omen.activeGuideTargetBundle) return null;
      const sp = omen.findSpecByIndex(omen.activeGuideTargetBundle.specs, omen.guideSelectedSpecIndex);
      if (!sp || !Array.isArray(sp.nodes) || !sp.nodes.length) return null;
      return new Set(sp.nodes.map(String));
    }

    // v8.0 Single Guided Next-Node Algorithm (Eliminates competing green frontier paths!)
    function computeGuidedNextPath({ mode = treeState.mode, ownedSet = null, remainingSet = null, activeStartKeys = null, adj = null, orderedGuideNodes = null } = {}) {
      if (!omen.liveTreeData || !remainingSet || remainingSet.size === 0) {
        return tg.computeGuidedNextPath({ remainingSet: null });
      }
      const isAsc = mode === "asc";
      const graphAdj = adj || (isAsc
        ? (treeState.ascAdjByName[resolveAscBucketName(getEffectiveSelectedAscName())] || {})
        : (treeState.mainAdj || {}));
      const startKeysList = Array.isArray(activeStartKeys) && activeStartKeys.length
        ? activeStartKeys.map(String)
        : getActiveModeStartKeys(mode);
      const activeIntel = omen.getActiveTargetIntel();
      const uCtx = getActiveUnlockCtx();
      return tg.computeGuidedNextPath({
        mode,
        ownedSet,
        remainingSet,
        activeStartKeys: startKeysList,
        adj: graphAdj,
        orderedGuideNodes,
        nodeByKey: treeState.nodeByKey,
        targetJewelsMap: (activeIntel && activeIntel.targetJewels) ? activeIntel.targetJewels : {},
        getNodePowerForNode,
        activeAscNames: uCtx.activeAscNames,
        ascAliasToName: treeState.ascAliasToName,
        targetSet: uCtx.targetSet
      });
    }

    function computeGuidePackDiff(forMode = treeState.mode) {
      if (!omen.isPobImportMatchingActiveGuide() || !omen.liveTreeData) return null;
      const isAsc = forMode === "asc";
      // BUG-3: Never diff a different Ascendancy bucket than getActiveTreeNodes() when browsing non-guide Ascendancy!
      if (isAsc && !isViewingGemlingAscGuide()) return null;
      const curAscBucket = resolveAscBucketName(getEffectiveSelectedAscName());
      const guideAscBucket = resolveAscBucketName(omen.getActiveGuideAscName() || getEffectiveSelectedAscName());
      const activeNodes = isAsc
        ? (treeState.ascNodesByName[curAscBucket] || getActiveTreeNodes())
        : ensureFilteredMainAtlas().nodes;
      const otherNodes = isAsc
        ? ensureFilteredMainAtlas().nodes
        : (treeState.ascNodesByName[guideAscBucket] || []);
      const adj = isAsc ? (treeState.ascAdjByName[curAscBucket] || {}) : (treeState.mainAdj || {});
      const activeIntel = omen.getActiveTargetIntel();
      const uCtx = getActiveUnlockCtx();
      return tg.computeGuidePackDiff({
        forMode,
        activeNodes,
        otherNodes,
        allStartKeys: treeState.allStartKeys,
        specOverrideSet: getGuideSpecOverrideSet(),
        bundleSpecNodes: getGuideBundleActiveSpecNodes(),
        targetWs: activeIntel.passiveWeaponSets || {},
        pobNodes: omen.pobImportState.nodes,
        adj,
        activeStartKeys: getActiveModeStartKeys(forMode),
        nodeByKey: treeState.nodeByKey,
        targetJewelsMap: (activeIntel && activeIntel.targetJewels) ? activeIntel.targetJewels : {},
        getNodePowerForNode,
        activeAscNames: uCtx.activeAscNames,
        ascAliasToName: treeState.ascAliasToName
      });
    }

    function computeTargetAttrMismatches(forMode = "main") {
      if (forMode === "asc") return [];
      if (!omen.pobImportState || !omen.pobImportState.nodes || !omen.pobImportState.nodes.size) return [];
      const myMap = omen.pobImportState.attributeOverrides;
      if (!myMap || typeof myMap !== "object") return [];
      const intel = omen.getActiveTargetIntel();
      const tgtMap = intel.attributeOverrides;
      if (!tgtMap || typeof tgtMap !== "object") return [];

      let targetNodeSet = null;
      if (omen.hasCustomTargetBuild()) {
        targetNodeSet = omen.targetBuildState.nodes;
      } else if (omen.isPobImportMatchingActiveGuide()) {
        const specOv = getGuideSpecOverrideSet();
        if (specOv) {
          targetNodeSet = specOv;
        } else if (intel.activeSpec && Array.isArray(intel.activeSpec.nodes) && intel.activeSpec.nodes.length) {
          targetNodeSet = new Set(intel.activeSpec.nodes.map(String));
        } else if (treeState.mainNodes && treeState.mainNodes.length) {
          targetNodeSet = new Set(treeState.mainNodes.filter(n => n && n.build && !n.build.isAsc).map(n => n.key));
        }
      }
      return tg.computeTargetAttrMismatches({
        forMode,
        pobNodes: omen.pobImportState.nodes,
        myAttrMap: myMap,
        targetAttrMap: tgtMap,
        targetNodeSet,
        nodeByKey: treeState.nodeByKey,
        normalizeAttrName: omen.normalizeAttrOverrideName
      });
    }

    function jumpToNextAttrSwap(mismatches = null) {
      const list = Array.isArray(mismatches) ? mismatches : computeTargetAttrMismatches("main");
      if (!list.length) return;
      const item = list[attrSwapCycleIdx % list.length];
      const pos = (attrSwapCycleIdx % list.length) + 1;
      attrSwapCycleIdx = (attrSwapCycleIdx + 1) % list.length;
      const nd = item.node || treeState.nodeByKey[item.key];
      if (nd) {
        flyToNode(nd);
        omen.showToast(`Attr Swap ${pos}/${list.length}: ${item.myAttr} → ${item.targetAttr}${list.length > 1 ? " (click again for next)" : ""}`);
      } else {
        if (treeState.mode !== "main") {
          treeState.mode = "main";
          syncAtlasModeUi();
          updateTreeDirective();
        }
        omen.showToast(`Attr Swap ${pos}/${list.length}: Node #${item.key} (${item.myAttr} → ${item.targetAttr})`);
      }
    }

    function computeUniversalTargetDiff(forMode = treeState.mode) {
      if (!omen.hasCustomTargetBuild()) return null;
      const useAsc = forMode === "asc";
      const ascBucket = useAsc ? resolveAscBucketName(getEffectiveSelectedAscName()) : "";
      const activeNodes = !omen.liveTreeData
        ? []
        : (useAsc ? (treeState.ascNodesByName[ascBucket] || treeState.ascNodes || []) : ensureFilteredMainAtlas().nodes);
      const adj = !omen.liveTreeData
        ? {}
        : (useAsc ? (treeState.ascAdjByName[ascBucket] || {}) : (treeState.mainAdj || {}));
      const activeIntel = omen.getActiveTargetIntel();
      const uCtx = getActiveUnlockCtx();
      return tg.computeUniversalTargetDiff({
        forMode,
        curAlloc: getCurrentAllocatedKeySet(),
        targetSet: omen.targetBuildState.nodes,
        allStartKeys: treeState.allStartKeys,
        mercStartKey: omen.liveTreeData && omen.liveTreeData.mercStartKey,
        gemlingStartKey: omen.liveTreeData && omen.liveTreeData.gemlingStartKey,
        activeNodes,
        adj,
        activeStartKeys: getActiveModeStartKeys(forMode),
        nodeByKey: treeState.nodeByKey,
        targetJewelsMap: (activeIntel && activeIntel.targetJewels) ? activeIntel.targetJewels : {},
        getNodePowerForNode,
        activeAscNames: uCtx.activeAscNames,
        ascAliasToName: treeState.ascAliasToName
      });
    }

    function getActiveTreeClassContext() {
      const hasChar = omen.hasLoadedCharacter();
      const baseCls = String(
        (omen.pobImportState && omen.pobImportState.className) ||
        (hasChar && omen.pobSheet && omen.pobSheet.className) ||
        (omen.activeGuidePack && omen.activeGuidePack.class && omen.activeGuidePack.class.baseClass) ||
        (omen.targetBuildState && omen.targetBuildState.className) ||
        (omen.state && omen.state.onboardingClass) || ""
      ).trim();
      const selectedAscNow = treeState.mode === "asc" ? getEffectiveSelectedAscName() : "";
      const ascCls = String(
        selectedAscNow ||
        (omen.pobImportState && omen.pobImportState.ascendClassName) ||
        (hasChar && omen.pobSheet && omen.pobSheet.ascendancyName) ||
        (omen.activeGuidePack && omen.activeGuidePack.class && omen.activeGuidePack.class.ascendancy) ||
        (omen.targetBuildState && omen.targetBuildState.ascendClassName) ||
        (omen.liveServerState && omen.liveServerState.character && omen.liveServerState.character.class) || ""
      ).trim();
      return { baseCls, ascCls };
    }

    function findVariantOption(node, effectId) {
      if (!node || !node.variantOptions || !effectId) return null;
      const eidStr = String(effectId);
      const eidNum = Number(effectId);
      if (Array.isArray(node.variantOptions)) {
        return node.variantOptions.find(opt => opt && (String(opt.effectId) === eidStr || Number(opt.effectId) === eidNum)) || null;
      }
      if (typeof node.variantOptions === "object") {
        return node.variantOptions[eidStr]
          || Object.values(node.variantOptions).find(opt => opt && (String(opt.effectId) === eidStr || Number(opt.effectId) === eidNum))
          || null;
      }
      return null;
    }

    function computeVariantMismatches(forMode = treeState.mode) {
      if (!omen.pobImportState || !omen.pobImportState.nodes || !omen.pobImportState.nodes.size) return [];
      const myVarMap = omen.pobImportState.variantOverrides;
      if (!myVarMap || typeof myVarMap !== "object") return [];
      const intel = omen.getActiveTargetIntel();
      const tgtVarMap = intel && intel.variantOverrides;
      if (!tgtVarMap || typeof tgtVarMap !== "object") return [];
      const hasCustomTgt = omen.hasCustomTargetBuild();
      const hasMatchingGuide = !hasCustomTgt && omen.isPobImportMatchingActiveGuide() && (forMode !== "asc" || isViewingGemlingAscGuide());
      if (!hasCustomTgt && !hasMatchingGuide) return [];

      const activeSet = new Set(
        (forMode === "asc" ? getActiveTreeNodes() : ensureFilteredMainAtlas().nodes).map(n => String(n.key))
      );
      const out = [];
      for (const nk of omen.pobImportState.nodes) {
        const kStr = String(nk);
        if (!activeSet.has(kStr)) continue;
        const myId = Number(myVarMap[kStr] || 0);
        const tgtId = Number(tgtVarMap[kStr] || 0);
        if (myId > 0 && tgtId > 0 && myId !== tgtId) {
          const nd = treeState.nodeByKey[kStr] || null;
          if (!nd || !nd.isMultipleChoiceVariant) continue;
          const myOpt = findVariantOption(nd, myId);
          const tgtOpt = findVariantOption(nd, tgtId);
          out.push({
            key: kStr,
            node: nd,
            baseName: nd.name || `Node #${kStr}`,
            myId,
            targetId: tgtId,
            myName: (myOpt && myOpt.name) ? myOpt.name : `Choice #${myId}`,
            targetName: (tgtOpt && tgtOpt.name) ? tgtOpt.name : `Choice #${tgtId}`
          });
        }
      }
      return out;
    }

    // v7.0.7 + v8.7.0: Resolve class/ascendancy switchable passive node variants (Witch vs Sorceress,
    // Duelist vs Mercenary, Huntress vs Ranger, Warrior vs Marauder, Shadow vs Monk, Druid vs Templar,
    // Abyssal Lich vs Lich), Ascendancy <VariantOverride> choice nodes, AND imported Attribute (+5 Str/Dex/Int) overrides!
    function getEffectiveNodeMeta(node) {
      if (!node) return { name: "", stats: [], glyph: "" };
      let name = node.name || "";
      let stats = Array.isArray(node.stats) ? node.stats : [];
      let glyph = node.glyph || "";
      if (node.switchOptions && typeof node.switchOptions === "object") {
        const { baseCls, ascCls } = getActiveTreeClassContext();
        const sw = (ascCls && node.switchOptions[ascCls]) ||
          (baseCls && node.switchOptions[baseCls]) ||
          (ascCls && node.switchOptions[normalizeAscName(ascCls)]) || null;
        if (sw) {
          if (sw.name) name = sw.name;
          if (Array.isArray(sw.stats) && sw.stats.length) stats = sw.stats;
          if (sw.glyph) glyph = sw.glyph;
        }
      }
      const nk = String(node.key || "");
      const activeIntel = omen.getActiveTargetIntel();
      if (node.isMultipleChoiceVariant && node.variantOptions) {
        const myVarId = Number((omen.pobImportState && omen.pobImportState.variantOverrides && omen.pobImportState.variantOverrides[nk]) || 0);
        const tgtVarId = Number((activeIntel && activeIntel.variantOverrides && activeIntel.variantOverrides[nk]) || 0);
        const chosenId = myVarId || tgtVarId || 0;
        const vOpt = findVariantOption(node, chosenId);
        if (vOpt) {
          if (vOpt.name) name = name && vOpt.name !== name ? `${name}: ${vOpt.name}` : vOpt.name;
          if (Array.isArray(vOpt.stats) && vOpt.stats.length) stats = vOpt.stats;
          if (vOpt.glyph) glyph = vOpt.glyph;
        }
      }
      const tgtIntelAttr = activeIntel.attributeOverrides;
      const freeformAttr = omen.state && omen.state.freeformAttrOverrides;
      const attrChoice = omen.normalizeAttrOverrideName(
        (omen.pobImportState && omen.pobImportState.attributeOverrides && omen.pobImportState.attributeOverrides[nk]) ||
        (!omen.pobImportState && freeformAttr && freeformAttr[nk]) ||
        (tgtIntelAttr && tgtIntelAttr[nk]) || ""
      );
      const PATHFINDER_TRAVEL_STATS = {
        damage: "5% increased Damage",
        defences: "5% increased Armour, Evasion and Energy Shield",
        defenses: "5% increased Armour, Evasion and Energy Shield",
        "cost efficiency": "5% increased Cost Efficiency"
      };
      const pfStat = attrChoice ? (PATHFINDER_TRAVEL_STATS[attrChoice.toLowerCase()] || "") : "";
      if (attrChoice && (node.isAttribute || /^attribute$/i.test(name) || stats.some(s => /\+5 to any Attribute/i.test(s)))) {
        name = attrChoice;
        if (pfStat) {
          stats = [pfStat];
        } else {
          stats = stats.length
            ? stats.map(s => s.replace(/(\+\d+\s+to\s+)any Attribute/i, `$1${attrChoice}`))
            : [`+5 to ${attrChoice}`];
        }
      }
      return { name, stats, glyph };
    }

    function resolvePrimaryAttrForClass() {
      return tg.resolvePrimaryAttrForClass(getActiveTreeClassContext());
    }

    function isAttrTravelNode(node) {
      return tg.isAttrTravelNode(node);
    }

    function pickAttrOverrideForNode(nodeObj, targetIntel) {
      return tg.pickAttrOverrideForNode(
        nodeObj,
        targetIntel,
        resolvePrimaryAttrForClass(),
        omen.normalizeAttrOverrideName
      );
    }

    function getAllAscNodesFlat() {
      const vals = Object.values(treeState.ascNodesByName || {});
      if (!vals.length) return treeState.ascNodes || [];
      const out = [];
      for (let i = 0; i < vals.length; i++) {
        if (Array.isArray(vals[i])) {
          for (let j = 0; j < vals[i].length; j++) out.push(vals[i][j]);
        }
      }
      return out;
    }

    function hasWeaponSet3Passives() {
      return tg.hasWeaponSet3Passives({
        pobWeaponSets: omen.pobImportState && omen.pobImportState.passiveWeaponSets,
        targetWeaponSets: omen.getActiveTargetIntel().passiveWeaponSets,
        hasActiveTreeGuide: omen.hasActiveTreeGuide(),
        mainNodes: treeState.mainNodes,
        ascNodes: getAllAscNodesFlat()
      });
    }

    function hasAnyWeaponSetPassives() {
      return tg.hasAnyWeaponSetPassives({
        pobWeaponSets: omen.pobImportState && omen.pobImportState.passiveWeaponSets,
        targetWeaponSets: omen.getActiveTargetIntel().passiveWeaponSets,
        hasActiveTreeGuide: omen.hasActiveTreeGuide(),
        mainNodes: treeState.mainNodes,
        ascNodes: getAllAscNodesFlat()
      });
    }

    function syncWeaponSetsUi(autoEnableIfPresent = false) {
      const hasWs = hasAnyWeaponSetPassives();
      const hasWs3 = hasWeaponSet3Passives();
      if (autoEnableIfPresent) {
        treeState.showWeaponSets = hasWs;
      }
      const wsBtn = document.getElementById("toggleWsBtn");
      if (wsBtn) {
        wsBtn.classList.toggle("btn-blue", treeState.showWeaponSets);
        wsBtn.classList.toggle("btn-ghost", !treeState.showWeaponSets);
      }
      const wsLeg = document.getElementById("wsLegendSpan");
      if (wsLeg) {
        wsLeg.style.display = (treeState.showWeaponSets && hasWs) ? "inline" : "none";
        let ws3El = document.getElementById("ws3LegendItem");
        if (hasWs3) {
          if (!ws3El) {
            ws3El = document.createElement("span");
            ws3El.id = "ws3LegendItem";
            ws3El.innerHTML = ` &nbsp;<span class="legend-dot" style="background:#3fb8a8;box-shadow:0 0 0 1px rgba(209,245,239,0.45);"></span>Set III`;
            wsLeg.appendChild(ws3El);
          }
          ws3El.style.display = "inline";
        } else if (ws3El) {
          ws3El.style.display = "none";
        }
      }
    }

    // Gate #4 CRITICAL-2 + v8.0 Guided Next-Node Single-Path Context (built ONCE per frame)
    function buildNodeStateFrameCtx() {
      const attrMismatches = computeTargetAttrMismatches(treeState.mode);
      const attrMismatchMap = new Map();
      for (const am of attrMismatches) attrMismatchMap.set(am.key, am);
      const variantMismatches = computeVariantMismatches(treeState.mode);
      const variantMismatchMap = new Map();
      for (const vm of variantMismatches) variantMismatchMap.set(vm.key, vm);
      const activeStartKeys = getActiveModeStartKeys(treeState.mode);
      const activeStartKeySet = new Set(activeStartKeys);
      const hasTarget = omen.hasCustomTargetBuild();
      if (hasTarget) {
        const td = computeUniversalTargetDiff();
        const guided = (td && td.guided) ? td.guided : {
          guidedNextKey: null, guidedParentKey: null, guidedGoalKey: null,
          guidedTrailKeys: [], guidedNextEdgeKey: null, guidedTrailEdgeSet: new Set(),
          guidedStepNumByKey: new Map(), guidedHops: 0
        };
        lastGuidedNextKey = guided.guidedNextKey || null;
        return {
          hasTarget: true,
          targetDiff: td,
          hasPob: !!(omen.pobImportState && omen.pobImportState.nodes),
          pobNodes: (omen.pobImportState && omen.pobImportState.nodes) ? omen.pobImportState.nodes : null,
          pobWs: (omen.pobImportState && omen.pobImportState.passiveWeaponSets) ? omen.pobImportState.passiveWeaponSets : null,
          targetWs: omen.getActiveTargetIntel().passiveWeaponSets || null,
          pobMatchesGuide: false,
          guideDiff: null,
          guideSpecNodeSet: null,
          guideBundleNodeSet: null,
          showGuide: false,
          showAscGuidePreview: false,
          freeformSet: null,
          allocOrderSet: null,
          nextMainOrder: null,
          ascDone: omen.state.ascAllocatedCount || 0,
          showWs: !!treeState.showWeaponSets,
          attrMismatchMap,
          variantMismatchMap,
          activeStartKeySet,
          guided,
          guidedNextKey: guided.guidedNextKey,
          guidedParentKey: guided.guidedParentKey,
          guidedGoalKey: guided.guidedGoalKey,
          guidedTrailKeys: guided.guidedTrailKeys,
          guidedNextEdgeKey: guided.guidedNextEdgeKey,
          guidedTrailEdgeSet: guided.guidedTrailEdgeSet,
          guidedStepNumByKey: guided.guidedStepNumByKey
        };
      }
      const hasPob = !!(omen.pobImportState && omen.pobImportState.nodes);
      // BUG-3: Gate guide matching on Ascendancy mode so non-guide ascendancies render neutrally (never red!)
      const viewingAscGuide = (treeState.mode === "asc") ? isViewingGemlingAscGuide() : true;
      const pobMatchesGuide = hasPob && omen.isPobImportMatchingActiveGuide() && viewingAscGuide;
      // v8.8.1: When a different class is imported but the user views the active Guide Pack's own Ascendancy
      // (e.g. Duelist imported while browsing Lee's Lich guide), still highlight the guide's Ascendancy path + Next node!
      const showAscGuidePreview = isCrossClassAscGuidePreview(treeState.mode);
      const showGuide = (!hasPob || showAscGuidePreview) && omen.hasActiveTreeGuide() && viewingAscGuide;
      const guideDiff = pobMatchesGuide ? computeGuidePackDiff(treeState.mode) : null;
      const guideSpecNodeSet = getGuideSpecOverrideSet();
      const guideBundleNodeSet = getGuideBundleActiveSpecNodes();
      const allocOrderSet = (showGuide && !showAscGuidePreview) ? omen.getAllocatedOrderSet() : null;
      let nextMainOrder = null;
      if (showGuide && allocOrderSet) {
        const cap = omen.getMainTargetCount();
        for (let o = 1; o <= cap; o++) {
          if (!allocOrderSet.has(o)) { nextMainOrder = o; break; }
        }
      }

      let guided = (guideDiff && guideDiff.guided) ? guideDiff.guided : null;
      if (!guided && showGuide && omen.liveTreeData) {
        const isAsc = treeState.mode === "asc";
        const ascBucket = isAsc ? resolveAscBucketName(getEffectiveSelectedAscName()) : "";
        const activeNodes = isAsc
          ? (treeState.ascNodesByName[ascBucket] || getActiveTreeNodes())
          : ensureFilteredMainAtlas().nodes;
        const owned = new Set();
        const remSet = new Set();
        const remNodes = [];
        const ascDone = showAscGuidePreview ? 0 : (omen.state.ascAllocatedCount || 0);
        for (const n of activeNodes) {
          if (!n || !n.key || n.kind === "classStart" || n.kind === "ascStart") continue;
          if (guideSpecNodeSet) {
            const isAlloc = Boolean(
              !showAscGuidePreview && n.build && (isAsc
                ? (n.build.isAsc && n.build.order <= ascDone)
                : (!n.build.isAsc && n.build.weaponSet === 0 && allocOrderSet && allocOrderSet.has(n.build.order)))
            );
            if (isAlloc) {
              owned.add(n.key);
            } else if (guideSpecNodeSet.has(n.key)) {
              remSet.add(n.key);
              remNodes.push(n);
            }
          } else if (n.build && (isAsc ? n.build.isAsc : (!n.build.isAsc && n.build.weaponSet === 0))) {
            const isAlloc = showAscGuidePreview ? false : (isAsc ? (n.build.order <= ascDone) : Boolean(allocOrderSet && allocOrderSet.has(n.build.order)));
            if (isAlloc) owned.add(n.key);
            else { remSet.add(n.key); remNodes.push(n); }
          }
        }
        const adj = isAsc ? (treeState.ascAdjByName[ascBucket] || {}) : (treeState.mainAdj || {});
        guided = computeGuidedNextPath({
          mode: treeState.mode,
          ownedSet: owned,
          remainingSet: remSet,
          activeStartKeys,
          adj,
          orderedGuideNodes: guideSpecNodeSet ? null : remNodes
        });
      }
      if (!guided) {
        guided = {
          guidedNextKey: null, guidedParentKey: null, guidedGoalKey: null,
          guidedTrailKeys: [], guidedNextEdgeKey: null, guidedTrailEdgeSet: new Set(),
          guidedStepNumByKey: new Map(), guidedHops: 0
        };
      }
      lastGuidedNextKey = guided.guidedNextKey || null;

      return {
        hasTarget: false,
        targetDiff: null,
        hasPob,
        pobNodes: hasPob ? omen.pobImportState.nodes : null,
        pobWs: (hasPob && omen.pobImportState.passiveWeaponSets) ? omen.pobImportState.passiveWeaponSets : null,
        targetWs: omen.getActiveTargetIntel().passiveWeaponSets || null,
        pobMatchesGuide,
        guideDiff,
        guideSpecNodeSet,
        guideBundleNodeSet,
        showGuide,
        showAscGuidePreview,
        freeformSet: (!hasPob && !showGuide) ? omen.getFreeformNodeSet() : null,
        allocOrderSet,
        nextMainOrder,
        ascDone: showAscGuidePreview ? 0 : (omen.state.ascAllocatedCount || 0),
        showWs: !!treeState.showWeaponSets,
        attrMismatchMap,
        variantMismatchMap,
        activeStartKeySet,
        guided,
        guidedNextKey: guided.guidedNextKey,
        guidedParentKey: guided.guidedParentKey,
        guidedGoalKey: guided.guidedGoalKey,
        guidedTrailKeys: guided.guidedTrailKeys,
        guidedNextEdgeKey: guided.guidedNextEdgeKey,
        guidedTrailEdgeSet: guided.guidedTrailEdgeSet,
        guidedStepNumByKey: guided.guidedStepNumByKey
      };
    }

    function getNodeState(node, fctx = null) {
      // BUG-6: Only active class start (and ascStart) returns "start"; inactive class hubs return "start_inactive"
      if (node.kind === "ascStart") return "start";
      const ctxObj = fctx || buildNodeStateFrameCtx();
      if (node.kind === "classStart") {
        return (ctxObj.activeStartKeySet && ctxObj.activeStartKeySet.has(String(node.key))) ? "start" : "start_inactive";
      }
      const isSingleGuidedNext = Boolean(ctxObj.guidedNextKey && node.key === ctxObj.guidedNextKey);
      // BUG-4: Mandatory free asc nodes (Sanguimancy, Smith's Masterwork, Sacred Unity) and guide-bundle free/choice/WS asc nodes
      const isMandatoryFreeAsc = Boolean(node.asc && node.isFreeAllocate && !node.isOnlyWeaponSet);
      const isGuideBundleFreeAsc = Boolean(
        node.asc &&
        (node.isFreeAllocate || node.isOnlyWeaponSet || node.isMultipleChoiceOption) &&
        ctxObj.guideBundleNodeSet &&
        ctxObj.guideBundleNodeSet.has(String(node.key))
      );
      const wsAllocState = (ws) => (ctxObj.showWs && ws >= 1 && ws <= 3) ? `ws${ws}` : "allocated";
      const wsPlanState = (ws) => (ctxObj.showWs && ws >= 1 && ws <= 3) ? `ws${ws}_planned` : "planned";

      if (ctxObj.hasTarget && ctxObj.targetDiff) {
        const td = ctxObj.targetDiff;
        const inCur = td.curAlloc.has(node.key);
        const inTgt = td.targetSet.has(node.key);
        const curWs = ctxObj.pobWs ? Number(ctxObj.pobWs[node.key] || 0) : 0;
        const tgtWs = ctxObj.targetWs ? Number(ctxObj.targetWs[node.key] || 0) : 0;
        if (inCur && inTgt) {
          return wsAllocState(curWs || tgtWs);
        }
        if (inCur && !inTgt) {
          if (isMandatoryFreeAsc) return wsAllocState(curWs);
          return "refund";
        }
        if (isSingleGuidedNext) return "next";
        if (inTgt) {
          return wsPlanState(tgtWs);
        }
        return "bg";
      }
      if (ctxObj.hasPob) {
        const hasInPob = ctxObj.pobNodes.has(node.key);
        const impWs = ctxObj.pobWs ? Number(ctxObj.pobWs[node.key] || 0) : 0;
        const tgtWs = ctxObj.targetWs ? Number(ctxObj.targetWs[node.key] || 0) : 0;
        // Imported builds without a matching guide pack render allocated nodes in Gold (or Set I/II/III colors),
        // while previewing the active Guide Pack's own Ascendancy still highlights its planned Trial path + Next node!
        if (!ctxObj.pobMatchesGuide) {
          if (hasInPob) return wsAllocState(impWs);
          if (ctxObj.showAscGuidePreview) {
            if (isSingleGuidedNext) return "next";
            if (ctxObj.guideSpecNodeSet) {
              return ctxObj.guideSpecNodeSet.has(node.key) ? wsPlanState(tgtWs) : "bg";
            }
            if (node.build && node.build.isAsc) {
              const effWs = Number(node.build.weaponSet || 0) || tgtWs;
              return wsPlanState(effWs);
            }
            if (isGuideBundleFreeAsc) return wsPlanState(tgtWs);
          }
          return "bg";
        }
        if (ctxObj.guideSpecNodeSet) {
          const inSpec = ctxObj.guideSpecNodeSet.has(node.key);
          if (hasInPob && (inSpec || isMandatoryFreeAsc || isGuideBundleFreeAsc)) {
            return wsAllocState(impWs || tgtWs);
          }
          if (hasInPob && !inSpec) return "refund";
          if (isSingleGuidedNext) return "next";
          if (inSpec) {
            return wsPlanState(tgtWs);
          }
          return "bg";
        }
        if (!node.build) {
          if (hasInPob) {
            if (isMandatoryFreeAsc || isGuideBundleFreeAsc) return wsAllocState(impWs || tgtWs);
            return "refund";
          }
          if (isSingleGuidedNext) return "next";
          if (isGuideBundleFreeAsc) return wsPlanState(tgtWs);
          return "bg";
        }
        if (node.build.isAsc) {
          const effWs = impWs || Number(node.build.weaponSet || 0) || tgtWs;
          if (hasInPob) return wsAllocState(effWs);
          if (isSingleGuidedNext) return "next";
          return wsPlanState(effWs);
        }
        if (hasInPob) {
          const effWs = impWs || Number(node.build.weaponSet || 0) || tgtWs;
          return wsAllocState(effWs);
        }
        if (isSingleGuidedNext) return "next";
        const buildWs = Number(node.build.weaponSet || 0) || tgtWs;
        if (buildWs >= 1 && buildWs <= 3) return wsPlanState(buildWs);
        return "planned";
      }
      if (!ctxObj.showGuide) {
        return (ctxObj.freeformSet && ctxObj.freeformSet.has(String(node.key))) ? "allocated" : "bg";
      }
      const tgtWs = ctxObj.targetWs ? Number(ctxObj.targetWs[node.key] || 0) : 0;
      if (ctxObj.guideSpecNodeSet) {
        const isAscNode = Boolean(node.build && node.build.isAsc);
        const isAlloc = Boolean(
          node.build && (isAscNode
            ? (node.build.order <= ctxObj.ascDone)
            : (node.build.weaponSet === 0 && ctxObj.allocOrderSet && ctxObj.allocOrderSet.has(node.build.order)))
        );
        const inSpec = ctxObj.guideSpecNodeSet.has(node.key);
        if (isAlloc) {
          if (!inSpec && !isMandatoryFreeAsc && !isGuideBundleFreeAsc) return "refund";
          return wsAllocState(tgtWs);
        }
        if (isSingleGuidedNext) return "next";
        if (!inSpec) return "bg";
        return wsPlanState(tgtWs);
      }
      if (isSingleGuidedNext) return "next";
      if (!node.build) {
        if (isGuideBundleFreeAsc) return wsPlanState(tgtWs);
        return "bg";
      }
      if (node.build.isAsc) {
        const effWs = Number(node.build.weaponSet || 0) || tgtWs;
        if (node.build.order <= ctxObj.ascDone) return wsAllocState(effWs);
        return wsPlanState(effWs);
      }
      const buildWs = Number(node.build.weaponSet || 0) || tgtWs;
      if (buildWs >= 1 && buildWs <= 3) return wsPlanState(buildWs);
      if (ctxObj.allocOrderSet && ctxObj.allocOrderSet.has(node.build.order)) return "allocated";
      return "planned";
    }

    function isNodeInStep(node, step) {
      if (!step || !node || !node.build) return false;
      if (treeState.mode === "asc" && !node.build.isAsc) return false;
      if (treeState.mode === "main" && (node.build.isAsc || node.build.weaponSet !== 0)) return false;
      return node.build.order >= step.start && node.build.order <= step.end;
    }

    function isNodeInFocusedStep(node) {
      if (!treeState.focusedStepIdx || !node || !node.build) return false;
      if (!omen.isPobImportMatchingActiveGuide() && !omen.hasActiveTreeGuide()) return false;
      const step = getOrderedSteps().find(s => s.idx === treeState.focusedStepIdx);
      return isNodeInStep(node, step);
    }

    function traceEdgePath(ctxObj, p1, p2, e) {
      ctxObj.moveTo(p1.x, p1.y);
      if (typeof e.cx === "number" && typeof e.cy === "number") {
        const pc = worldToScreen(e.cx, e.cy);
        const mx = (p1.x + p2.x) / 2, my = (p1.y + p2.y) / 2;
        const dx = mx - pc.x, dy = my - pc.y;
        const dLen = Math.hypot(dx, dy);
        const r1 = Math.hypot(p1.x - pc.x, p1.y - pc.y);
        if (dLen > 1 && r1 > 2 && r1 < 1200) {
          ctxObj.quadraticCurveTo(pc.x + (dx / dLen) * r1 * 1.04, pc.y + (dy / dLen) * r1 * 1.04, p2.x, p2.y);
          return;
        }
      }
      ctxObj.lineTo(p2.x, p2.y);
    }

    function drawNodeGlyph(ctxObj, x, y, r, glyph, color) {
      if (r < 5.5) return;
      ctxObj.save();
      ctxObj.strokeStyle = color;
      ctxObj.fillStyle = color;
      ctxObj.lineWidth = Math.max(1.1, r * 0.13);
      ctxObj.lineCap = "round";
      ctxObj.lineJoin = "round";
      const s = r * 0.56;
      ctxObj.beginPath();
      if (glyph === "crest") {
        ctxObj.moveTo(x - s * 0.85, y - s * 0.65); ctxObj.lineTo(x + s * 0.85, y + s * 0.65);
        ctxObj.moveTo(x + s * 0.85, y - s * 0.65); ctxObj.lineTo(x - s * 0.85, y + s * 0.65);
        ctxObj.moveTo(x, y - s * 0.9); ctxObj.lineTo(x, y + s * 0.9);
        ctxObj.stroke();
      } else if (glyph === "crossbow") {
        ctxObj.moveTo(x, y - s); ctxObj.lineTo(x, y + s);
        ctxObj.moveTo(x - s * 0.9, y - s * 0.25);
        ctxObj.quadraticCurveTo(x, y - s * 0.95, x + s * 0.9, y - s * 0.25);
        ctxObj.moveTo(x - s * 0.85, y - s * 0.25); ctxObj.lineTo(x, y + s * 0.35); ctxObj.lineTo(x + s * 0.85, y - s * 0.25);
        ctxObj.stroke();
      } else if (glyph === "leech") {
        // Crisp crimson/gold blood droplet
        ctxObj.moveTo(x, y - s * 0.92);
        ctxObj.bezierCurveTo(x + s * 0.68, y - s * 0.1, x + s * 0.68, y + s * 0.85, x, y + s * 0.85);
        ctxObj.bezierCurveTo(x - s * 0.68, y + s * 0.85, x - s * 0.68, y - s * 0.1, x, y - s * 0.92);
        ctxObj.closePath();
        ctxObj.stroke();
      } else if (glyph === "speed") {
        ctxObj.moveTo(x - s * 0.75, y - s * 0.5); ctxObj.lineTo(x - s * 0.1, y); ctxObj.lineTo(x - s * 0.75, y + s * 0.5);
        ctxObj.moveTo(x + s * 0.05, y - s * 0.5); ctxObj.lineTo(x + s * 0.75, y); ctxObj.lineTo(x + s * 0.05, y + s * 0.5);
        ctxObj.stroke();
      } else if (glyph === "boot") {
        ctxObj.moveTo(x - s * 0.45, y - s * 0.75); ctxObj.lineTo(x - s * 0.45, y + s * 0.65); ctxObj.lineTo(x + s * 0.85, y + s * 0.65);
        ctxObj.lineTo(x + s * 0.65, y + s * 0.15); ctxObj.lineTo(x + s * 0.05, y + s * 0.05); ctxObj.lineTo(x + s * 0.05, y - s * 0.75);
        ctxObj.stroke();
      } else if (glyph === "lightning") {
        ctxObj.moveTo(x + s * 0.2, y - s * 0.9); ctxObj.lineTo(x - s * 0.45, y + s * 0.05); ctxObj.lineTo(x + s * 0.08, y + s * 0.05);
        ctxObj.lineTo(x - s * 0.2, y + s * 0.9); ctxObj.lineTo(x + s * 0.48, y - s * 0.08); ctxObj.lineTo(x - s * 0.06, y - s * 0.08);
        ctxObj.stroke();
      } else if (glyph === "shield") {
        ctxObj.moveTo(x, y - s * 0.85); ctxObj.lineTo(x + s * 0.72, y - s * 0.45); ctxObj.lineTo(x + s * 0.6, y + s * 0.35);
        ctxObj.lineTo(x, y + s * 0.9); ctxObj.lineTo(x - s * 0.6, y + s * 0.35); ctxObj.lineTo(x - s * 0.72, y - s * 0.45);
        ctxObj.closePath(); ctxObj.stroke();
      } else if (glyph === "projectile") {
        ctxObj.moveTo(x - s * 0.75, y + s * 0.75); ctxObj.lineTo(x + s * 0.75, y - s * 0.75);
        ctxObj.moveTo(x + s * 0.15, y - s * 0.75); ctxObj.lineTo(x + s * 0.75, y - s * 0.75); ctxObj.lineTo(x + s * 0.75, y - s * 0.15);
        ctxObj.stroke();
      } else if (glyph === "crit" || glyph === "elemental") {
        ctxObj.moveTo(x, y - s * 0.9); ctxObj.lineTo(x + s * 0.28, y - s * 0.28); ctxObj.lineTo(x + s * 0.9, y);
        ctxObj.lineTo(x + s * 0.28, y + s * 0.28); ctxObj.lineTo(x, y + s * 0.9); ctxObj.lineTo(x - s * 0.28, y + s * 0.28);
        ctxObj.lineTo(x - s * 0.9, y); ctxObj.lineTo(x - s * 0.28, y - s * 0.28); ctxObj.closePath(); ctxObj.stroke();
      } else if (glyph === "jewel") {
        ctxObj.moveTo(x, y - s * 0.7); ctxObj.lineTo(x + s * 0.7, y); ctxObj.lineTo(x, y + s * 0.7); ctxObj.lineTo(x - s * 0.7, y);
        ctxObj.closePath(); ctxObj.stroke();
      } else {
        // Crossed blades / default notable mark
        ctxObj.moveTo(x - s * 0.65, y + s * 0.65); ctxObj.lineTo(x + s * 0.65, y - s * 0.65);
        ctxObj.moveTo(x + s * 0.65, y + s * 0.65); ctxObj.lineTo(x - s * 0.65, y - s * 0.65);
        ctxObj.stroke();
      }
      ctxObj.restore();
    }

    function computeEdgeCtrlPt(p1, p2, e) {
      if (!e || typeof e.cx !== "number" || typeof e.cy !== "number") return null;
      const pc = worldToScreen(e.cx, e.cy);
      const mx = (p1.x + p2.x) * 0.5, my = (p1.y + p2.y) * 0.5;
      const dx = mx - pc.x, dy = my - pc.y;
      const dLen = Math.hypot(dx, dy);
      const r1 = Math.hypot(p1.x - pc.x, p1.y - pc.y);
      if (dLen > 1 && r1 > 2 && r1 < 1200) {
        return { cpX: pc.x + (dx / dLen) * r1 * 1.04, cpY: pc.y + (dy / dLen) * r1 * 1.04 };
      }
      return null;
    }

    function mapTreeGlyphToAstrolabe(glyph) {
      const g = String(glyph || "").toLowerCase();
      if (g === "crossbow" || g === "projectile") return "bolt";
      if (g === "lightning") return "lightning";
      if (g === "shield") return "shield";
      if (g === "jewel") return "jewel";
      if (g === "leech") return "spirit";
      if (g === "speed" || g === "boot") return "wind";
      if (g === "crit" || g === "elemental") return "burst";
      return "star";
    }

    function drawTree() {
      ensureDomRefs();
      if (treeState.mode === "atlas" && atlasView) {
        atlasView.draw();
        return;
      }
      if (!canvas || !ctx || !treeWrap) return;
      const r = treeWrap.getBoundingClientRect();
      if (r.width <= 0 || r.height <= 0) return;
      ctx.clearRect(0, 0, r.width, r.height);
      const ast = window.OMEN_ASTROLABE;
      if (ast && typeof ast.drawAstrolabeBackdrop === "function") {
        ast.drawAstrolabeBackdrop(ctx, r.width, r.height, treeState.camX, treeState.camY, treeState.zoom, {
          pobPowerOn: !!treeState.showNodePower,
          showMandala: treeState.mode === "main",
          mandalaAlpha: 0.42
        });
      }
      if (!omen.liveTreeData) {
        ctx.fillStyle = "#64748b";
        ctx.font = '500 13px "Inter", "Segoe UI", sans-serif';
        ctx.textAlign = "center";
        ctx.fillText("Loading PoE 2 Skill Tree…", r.width / 2, r.height / 2);
        return;
      }

      const nodes = getActiveTreeNodes();
      const activeEdges = getActiveTreeEdges();
      const activeGroups = getActiveTreeGroups();
      const frameCtx = buildNodeStateFrameCtx();
      const z = treeState.zoom;
      const pulse = 0.5 + 0.5 * Math.sin(treeState.animTime * 3.2);
      const prefersReducedMotion = typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      const sonarT = prefersReducedMotion ? 0.32 : ((treeState.animTime * 0.65) % 1);

      // 3-Tier Zoom-Adaptive LOD Curves (eliminates macro zoom-out congestion!)
      const bgScale = treeClamp(z * 4.2, 0.16, 1.45);
      const activeScale = treeClamp(z * 4.6, 0.28, 1.60);
      const beaconScale = treeClamp(z * 5.0, 0.36, 1.60);
      const tier0Macro = z < 0.095;
      const detailFade = treeSmoothstep(0.095, 0.16, z);
      const auraFade = treeSmoothstep(0.08, 0.16, z);

      // 60 FPS viewport bounding box in world coordinates (with generous margin for curved orbital arcs!)
      const padWorld = 320 / Math.max(0.04, z);
      const halfW = (r.width * 0.5) / z + padWorld;
      const halfH = (r.height * 0.5) / z + padWorld;
      const viewMinX = treeState.camX - halfW;
      const viewMaxX = treeState.camX + halfW;
      const viewMinY = treeState.camY - halfH;
      const viewMaxY = treeState.camY + halfH;

      // Universal shortest-path hover preview when hovering ANY unallocated passive node (Imported, Freeform, Target & Guide!)
      const hoverPathKeys = new Set();
      if (treeState.hoverNode && treeState.hoverNode.kind !== "classStart" && treeState.hoverNode.kind !== "ascStart") {
        const hnState = getNodeState(treeState.hoverNode, frameCtx);
        if (hnState !== "allocated" && hnState !== "refund" && hnState !== "start" && hnState !== "start_inactive" &&
            hnState !== "ws1" && hnState !== "ws2" && hnState !== "ws3") {
          if (!omen.pobImportState && omen.hasActiveTreeGuide() && treeState.mode === "main" && treeState.hoverNode.build &&
              !treeState.hoverNode.build.isAsc && treeState.hoverNode.build.weaponSet === 0) {
            for (const pn of computePathToAllocateNode(treeState.hoverNode)) hoverPathKeys.add(pn.key);
          } else {
            // BUG-7: Works for Imported, Freeform, Target, AND Guide-only Ascendancy hover previews!
            const curAllocSet = getCurrentAllocatedKeySet();
            for (const pn of computeUniversalShortestPath(treeState.hoverNode, curAllocSet)) hoverPathKeys.add(pn.key);
          }
        }
      }

      // 0. Subtle PoE 2 Constellation Cluster Orbit Hairlines (hidden at z < 0.11!)
      if (activeGroups.length && z >= 0.11) {
        const orbitFade = treeSmoothstep(0.11, 0.17, z);
        ctx.save();
        for (const g of activeGroups) {
          const gc = worldToScreen(g.x, g.y);
          const maxRad = (g.radii && g.radii.length) ? Math.max(...g.radii) * z : 0;
          if (gc.x + maxRad < -80 || gc.x - maxRad > r.width + 80 || gc.y + maxRad < -80 || gc.y - maxRad > r.height + 80) continue;

          if (maxRad >= 18 && orbitFade > 0.15) {
            const coreR = Math.min(maxRad * 0.48, 36 * Math.max(0.5, z * 4.0));
            const cGrad = ctx.createRadialGradient(gc.x, gc.y, coreR * 0.1, gc.x, gc.y, coreR);
            cGrad.addColorStop(0, `rgba(22, 27, 42, ${(0.22 * orbitFade).toFixed(3)})`);
            cGrad.addColorStop(1, "rgba(8, 9, 13, 0)");
            ctx.fillStyle = cGrad;
            ctx.beginPath();
            ctx.arc(gc.x, gc.y, coreR, 0, Math.PI * 2);
            ctx.fill();
          }

          for (const radW of (g.radii || [])) {
            const radS = radW * z;
            if (radS < 14 || radS > 650) continue;
            ctx.beginPath();
            ctx.arc(gc.x, gc.y, radS, 0, Math.PI * 2);
            ctx.strokeStyle = `rgba(148, 163, 184, ${(0.05 * orbitFade).toFixed(3)})`;
            ctx.lineWidth = 0.85;
            ctx.stroke();
          }
        }
        ctx.restore();
      }

      // 1. Classify Viewport-Culled Edges (Strictly 1 emerald "next" edge + rose-brass dashed trail; ZERO duplicate flowEdges!)
      const edgeLayers = {
        bg: [], planned: [], guidedTrail: [],
        ws1_planned: [], ws2_planned: [], ws3_planned: [],
        ws1: [], ws2: [], ws3: [],
        power: [], refund: [], next: [], allocated: []
      };
      const powerOn = !!treeState.showNodePower;
      const guidedNextEdgeKey = frameCtx.guidedNextEdgeKey || null;
      const guidedTrailEdgeSet = frameCtx.guidedTrailEdgeSet || null;
      const isBgLike = (s) => (s === "bg" || s === "start_inactive");
      const isAllocBase = (s) => (s === "allocated" || s === "start");
      const isAllocAny = (s) => (s === "allocated" || s === "start" || s === "ws1" || s === "ws2" || s === "ws3");

      for (const item of activeEdges) {
        const { na, nb } = item;
        if ((na.x < viewMinX && nb.x < viewMinX) || (na.x > viewMaxX && nb.x > viewMaxX) ||
            (na.y < viewMinY && nb.y < viewMinY) || (na.y > viewMaxY && nb.y > viewMaxY)) {
          continue;
        }
        const sa = getNodeState(na, frameCtx), sb = getNodeState(nb, frameCtx);
        const ek = canonEdgeKey(na.key, nb.key);
        let layer = "bg";
        if ((sa === "refund" && (sb === "refund" || isAllocAny(sb))) ||
            (sb === "refund" && (sa === "refund" || isAllocAny(sa)))) {
          layer = "refund";
        } else if (isAllocBase(sa) && isAllocBase(sb)) {
          layer = "allocated";
        } else if (guidedNextEdgeKey && ek === guidedNextEdgeKey) {
          layer = "next";
        } else if (guidedTrailEdgeSet && guidedTrailEdgeSet.has(ek)) {
          layer = "guidedTrail";
        } else if ((sa === "ws1" && (sb === "ws1" || isAllocBase(sb))) || (sb === "ws1" && (sa === "ws1" || isAllocBase(sa)))) {
          layer = "ws1";
        } else if ((sa === "ws2" && (sb === "ws2" || isAllocBase(sb))) || (sb === "ws2" && (sa === "ws2" || isAllocBase(sa)))) {
          layer = "ws2";
        } else if ((sa === "ws3" && (sb === "ws3" || isAllocBase(sb))) || (sb === "ws3" && (sa === "ws3" || isAllocBase(sa)))) {
          layer = "ws3";
        } else if ((sa === "ws1_planned" || sb === "ws1_planned") && !isBgLike(sa) && !isBgLike(sb) && sa !== "refund" && sb !== "refund" &&
            sa !== "ws2" && sb !== "ws2" && sa !== "ws2_planned" && sb !== "ws2_planned" && sa !== "ws3" && sb !== "ws3" && sa !== "ws3_planned" && sb !== "ws3_planned") {
          layer = "ws1_planned";
        } else if ((sa === "ws2_planned" || sb === "ws2_planned") && !isBgLike(sa) && !isBgLike(sb) && sa !== "refund" && sb !== "refund" &&
            sa !== "ws1" && sb !== "ws1" && sa !== "ws1_planned" && sb !== "ws1_planned" && sa !== "ws3" && sb !== "ws3" && sa !== "ws3_planned" && sb !== "ws3_planned") {
          layer = "ws2_planned";
        } else if ((sa === "ws3_planned" || sb === "ws3_planned") && !isBgLike(sa) && !isBgLike(sb) && sa !== "refund" && sb !== "refund" &&
            sa !== "ws1" && sb !== "ws1" && sa !== "ws1_planned" && sb !== "ws1_planned" && sa !== "ws2" && sb !== "ws2" && sa !== "ws2_planned" && sb !== "ws2_planned") {
          layer = "ws3_planned";
        } else if (!isBgLike(sa) && !isBgLike(sb) && sa !== "refund" && sb !== "refund") {
          // BUG-2: Classify Rose Target/Guide planned paths BEFORE heatmap power edges!
          layer = "planned";
        } else if (powerOn && (sa === "bg" || sb === "bg")) {
          const npA = (sa === "bg") ? getNodePowerForNode(na) : null;
          const npB = (sb === "bg") ? getNodePowerForNode(nb) : null;
          const pwA = npA ? Number(npA.normalizedPower || 0) : 0;
          const pwB = npB ? Number(npB.normalizedPower || 0) : 0;
          if (pwA >= 0.25 || pwB >= 0.25) {
            layer = "power";
          }
        }
        edgeLayers[layer].push(item);
      }

      // 1a. ALWAYS single-path batch ALL visible inactive `bg` edges (razor-sharp hairline web!)
      if (edgeLayers.bg.length) {
        const bgAlpha = 0.06 + 0.08 * treeSmoothstep(0.055, 0.18, z);
        const bgLineW = treeClamp(z * 7.5, 0.40, 0.72);
        ctx.save();
        ctx.strokeStyle = `rgba(125, 140, 168, ${bgAlpha.toFixed(3)})`;
        ctx.lineWidth = bgLineW;
        ctx.lineCap = "round";
        ctx.beginPath();
        for (let i = 0; i < edgeLayers.bg.length; i++) {
          const { na, nb, e } = edgeLayers.bg[i];
          traceEdgePath(ctx, worldToScreen(na.x, na.y), worldToScreen(nb.x, nb.y), e);
        }
        ctx.stroke();
        ctx.restore();
      }

      const useAstEdge = Boolean(ast && typeof ast.drawConstellationEdge === "function");
      const zoomLineMul = treeClamp(z * 4.8, 0.25, 1.42);

      // 1b. Active Edges: Tier 0 Macro uses 1 crisp batched pass (zero halo fog); Tier 1/2 fade halos in smoothly!
      if (tier0Macro || !useAstEdge) {
        const coreW = treeClamp(z * 18, 1.0, 2.2);
        const macroSpecs = [
          { key: "power",       color: "rgba(143, 168, 255, 0.82)", w: coreW * 1.04, dash: null },
          { key: "planned",     color: "rgba(212, 106, 156, 0.70)", w: coreW * 0.92, dash: [4, 3.5] },
          { key: "ws1_planned", color: "rgba(91, 158, 230, 0.68)",  w: coreW * 0.90, dash: [4, 3.5] },
          { key: "ws2_planned", color: "rgba(157, 124, 224, 0.68)", w: coreW * 0.90, dash: [4, 3.5] },
          { key: "ws3_planned", color: "rgba(63, 184, 168, 0.68)",  w: coreW * 0.90, dash: [4, 3.5] },
          { key: "guidedTrail", color: "rgba(201, 149, 130, 0.82)", w: coreW * 1.02, dash: [4, 3] },
          { key: "ws1",         color: "rgba(91, 158, 230, 0.88)",  w: coreW * 1.00, dash: null },
          { key: "ws2",         color: "rgba(157, 124, 224, 0.88)", w: coreW * 1.00, dash: null },
          { key: "ws3",         color: "rgba(63, 184, 168, 0.88)",  w: coreW * 1.00, dash: null },
          { key: "refund",      color: `rgba(239, 68, 68, ${(0.78 + pulse * 0.20).toFixed(2)})`, w: coreW * 1.15, dash: null },
          { key: "allocated",   color: "#e8c57b",                   w: coreW * 1.08, dash: null },
          { key: "next",        color: "#52c480",                   w: coreW * 1.24, dash: null }
        ];
        for (let s = 0; s < macroSpecs.length; s++) {
          const sp = macroSpecs[s];
          const list = edgeLayers[sp.key];
          if (!list.length) continue;
          ctx.save();
          ctx.strokeStyle = sp.color;
          ctx.lineWidth = sp.w;
          ctx.lineCap = "round";
          ctx.lineJoin = "round";
          if (sp.dash) ctx.setLineDash(sp.dash);
          ctx.beginPath();
          for (let i = 0; i < list.length; i++) {
            const { na, nb, e } = list[i];
            traceEdgePath(ctx, worldToScreen(na.x, na.y), worldToScreen(nb.x, nb.y), e);
          }
          ctx.stroke();
          ctx.restore();
        }
      } else {
        const layerMap = [
          { key: "power",       kind: "power",     widthScale: zoomLineMul * 1.04, dashed: false,    alpha: 0.92, haloScale: detailFade },
          { key: "planned",     kind: "guide",     widthScale: zoomLineMul * 0.90, dashed: [6, 5],   alpha: 0.82, haloScale: detailFade * 0.72 },
          { key: "ws1_planned", kind: "weapon1",   widthScale: zoomLineMul * 0.92, dashed: [6, 5],   alpha: 0.78, haloScale: detailFade * 0.65 },
          { key: "ws2_planned", kind: "weapon2",   widthScale: zoomLineMul * 0.92, dashed: [6, 5],   alpha: 0.78, haloScale: detailFade * 0.65 },
          { key: "ws3_planned", kind: "weapon3",   widthScale: zoomLineMul * 0.92, dashed: [6, 5],   alpha: 0.78, haloScale: detailFade * 0.65 },
          { key: "guidedTrail", kind: "trail",     widthScale: zoomLineMul * 0.98, dashed: [5, 4],   alpha: 0.90, haloScale: detailFade * 0.65 },
          { key: "ws1",         kind: "weapon1",   widthScale: zoomLineMul * 1.04, dashed: false,    alpha: 0.95, haloScale: detailFade },
          { key: "ws2",         kind: "weapon2",   widthScale: zoomLineMul * 1.04, dashed: false,    alpha: 0.95, haloScale: detailFade },
          { key: "ws3",         kind: "weapon3",   widthScale: zoomLineMul * 1.04, dashed: false,    alpha: 0.95, haloScale: detailFade },
          { key: "refund",      kind: "refund",    widthScale: zoomLineMul * 1.15, dashed: false,    alpha: 0.76 + pulse * 0.22, haloScale: detailFade },
          { key: "allocated",   kind: "allocated", widthScale: zoomLineMul * 1.10, dashed: false,    alpha: 1.00, haloScale: detailFade },
          { key: "next",        kind: "next",      widthScale: zoomLineMul * 1.22, dashed: false,    alpha: 1.00, haloScale: Math.max(0.35, detailFade) }
        ];
        for (let s = 0; s < layerMap.length; s++) {
          const spec = layerMap[s];
          const list = edgeLayers[spec.key];
          if (!list.length) continue;
          for (let i = 0; i < list.length; i++) {
            const { na, nb, e } = list[i];
            const p1 = worldToScreen(na.x, na.y);
            const p2 = worldToScreen(nb.x, nb.y);
            const ctrl = computeEdgeCtrlPt(p1, p2, e);
            const edgeStyle = ctrl
              ? { kind: spec.kind, widthScale: spec.widthScale, dashed: spec.dashed, alpha: spec.alpha, haloScale: spec.haloScale, cpX: ctrl.cpX, cpY: ctrl.cpY }
              : { kind: spec.kind, widthScale: spec.widthScale, dashed: spec.dashed, alpha: spec.alpha, haloScale: spec.haloScale };
            ast.drawConstellationEdge(ctx, p1.x, p1.y, p2.x, p2.y, edgeStyle);
          }
        }
      }

      // 1c. Hover auto-path preview & Optimize shortest-path preview conduits
      const previewCombined = new Set(hoverPathKeys);
      if (treeState.previewPathKeys && treeState.previewPathKeys.size) {
        for (const k of treeState.previewPathKeys) previewCombined.add(k);
      }
      if (previewCombined.size) {
        for (let i = 0; i < activeEdges.length; i++) {
          const { na, nb, e } = activeEdges[i];
          const aIn = previewCombined.has(e.a);
          const bIn = previewCombined.has(e.b);
          if ((aIn && bIn) ||
              (aIn && isAllocAny(getNodeState(nb, frameCtx))) ||
              (bIn && isAllocAny(getNodeState(na, frameCtx)))) {
            const p1 = worldToScreen(na.x, na.y);
            const p2 = worldToScreen(nb.x, nb.y);
            if (useAstEdge && !tier0Macro) {
              const ctrl = computeEdgeCtrlPt(p1, p2, e);
              const edgeStyle = ctrl
                ? { kind: "next", widthScale: zoomLineMul * 1.18, alpha: 0.94, haloScale: detailFade, cpX: ctrl.cpX, cpY: ctrl.cpY }
                : { kind: "next", widthScale: zoomLineMul * 1.18, alpha: 0.94, haloScale: detailFade };
              ast.drawConstellationEdge(ctx, p1.x, p1.y, p2.x, p2.y, edgeStyle);
            } else {
              ctx.save();
              ctx.strokeStyle = "#52c480";
              ctx.lineWidth = treeClamp(z * 20, 1.3, 2.6);
              ctx.beginPath();
              traceEdgePath(ctx, p1, p2, e);
              ctx.stroke();
              ctx.restore();
            }
          }
        }
      }

      // 2. 3-Tier Zoom-Adaptive LOD Passive Nodes + Batched Inactive Layer + Single Sonar Beacon
      const nowPerf = performance.now();
      const activeSearchKey = (treeState.searchHighlight && nowPerf < treeState.searchHighlight.until)
        ? treeState.searchHighlight.key : null;
      const useAstNode = Boolean(ast && typeof ast.drawConstellationNode === "function");
      const guidedNextKey = frameCtx.guidedNextKey || null;
      const guidedGoalKey = frameCtx.guidedGoalKey || null;
      const guidedStepNumByKey = frameCtx.guidedStepNumByKey || null;
      const activeStartKeySet = frameCtx.activeStartKeySet || new Set();

      const bgSmallPts = [];
      const bgMajorPts = [];
      const fgNodes = [];
      const labelCandidates = [];
      let calloutTargetNode = null;

      for (let i = 0; i < nodes.length; i++) {
        const n = nodes[i];
        const p = worldToScreen(n.x, n.y);
        if (p.x < -70 || p.x > r.width + 70 || p.y < -70 || p.y > r.height + 70) continue;
        const st = getNodeState(n, frameCtx);
        const isHover = Boolean(treeState.hoverNode && treeState.hoverNode.key === n.key);
        const isSearchTarget = Boolean(activeSearchKey && activeSearchKey === n.key);
        const isGuidedNext = Boolean(guidedNextKey && n.key === guidedNextKey);
        // BUG-2: Only apply heatmap glow to unallocated background ("bg") nodes; never overwrite next/planned/refund/allocated/WS!
        const np = (powerOn && st === "bg") ? getNodePowerForNode(n) : null;
        const npNorm = np ? Number(np.normalizedPower || 0) : 0;
        const hasPower = Boolean(st === "bg" && np && npNorm > 0.05);
        // BUG-7: Keep hover-path, preview-path, and guided-trail step-pip nodes in fgNodes so their rings & pips render!
        const isPathHighlighted = hoverPathKeys.has(n.key) ||
          Boolean(treeState.previewPathKeys && treeState.previewPathKeys.has(n.key)) ||
          Boolean(guidedStepNumByKey && guidedStepNumByKey.has(n.key));

        if (isGuidedNext) calloutTargetNode = n;

        // Inactive small nodes: ALWAYS single-path batch (1 beginPath + fill!)
        if (st === "bg" && n.kind === "small" && !hasPower && !isHover && !isSearchTarget && !isPathHighlighted) {
          bgSmallPts.push(p);
          continue;
        }
        // Inactive notables/jewels/keystones at Tier 0 Macro: crisp 1-fill + 0.75px hairline ONLY!
        if (tier0Macro && st === "bg" && !hasPower && !isHover && !isSearchTarget && !isPathHighlighted) {
          bgMajorPts.push({ n, p });
          continue;
        }
        fgNodes.push({ n, p, st, isHover, isSearchTarget, isGuidedNext, npNorm, hasPower });
      }

      // 2a. Single-Path Batch ALL Visible Inactive Small Nodes
      if (bgSmallPts.length) {
        const bgSmallR = Math.max(1.15, 7.6 * bgScale);
        ctx.save();
        ctx.beginPath();
        for (let i = 0; i < bgSmallPts.length; i++) {
          const pt = bgSmallPts[i];
          ctx.moveTo(pt.x + bgSmallR, pt.y);
          ctx.arc(pt.x, pt.y, bgSmallR, 0, Math.PI * 2);
        }
        ctx.fillStyle = tier0Macro ? "#1a202e" : "#121620";
        ctx.fill();
        if (!tier0Macro) {
          ctx.strokeStyle = `rgba(125, 140, 168, ${(0.20 + 0.10 * detailFade).toFixed(3)})`;
          ctx.lineWidth = Math.max(0.75, bgSmallR * 0.16);
          ctx.stroke();
          if (bgSmallR >= 4.4) {
            const pipR = Math.max(1.1, bgSmallR * 0.22);
            ctx.beginPath();
            for (let i = 0; i < bgSmallPts.length; i++) {
              const pt = bgSmallPts[i];
              ctx.moveTo(pt.x + pipR, pt.y);
              ctx.arc(pt.x, pt.y, pipR, 0, Math.PI * 2);
            }
            ctx.fillStyle = "rgba(125, 140, 168, 0.24)";
            ctx.fill();
          }
        }
        ctx.restore();
      }

      // 2b. Tier 0 Macro Inactive Notables / Jewels / Keystones (1 fill + 0.75px hairline ONLY!)
      if (bgMajorPts.length) {
        ctx.save();
        ctx.fillStyle = "#171c29";
        ctx.strokeStyle = "rgba(125, 140, 168, 0.30)";
        ctx.lineWidth = 0.75;
        ctx.beginPath();
        for (let i = 0; i < bgMajorPts.length; i++) {
          const { n, p } = bgMajorPts[i];
          const baseRad = n.kind === "keystone" ? 18 : (n.kind === "notable" ? 14 : 13);
          const rad = Math.max(2.2, baseRad * bgScale);
          if (n.kind === "jewel") {
            const kr = rad * 1.08;
            ctx.moveTo(p.x, p.y - kr);
            ctx.lineTo(p.x + kr, p.y);
            ctx.lineTo(p.x, p.y + kr);
            ctx.lineTo(p.x - kr, p.y);
            ctx.closePath();
          } else {
            ctx.moveTo(p.x + rad, p.y);
            ctx.arc(p.x, p.y, rad, 0, Math.PI * 2);
          }
        }
        ctx.fill();
        ctx.stroke();
        ctx.restore();
      }

      // 2c. Foreground / Active / Beacon Nodes
      for (let i = 0; i < fgNodes.length; i++) {
        const { n, p, st, isHover, isSearchTarget, isGuidedNext, npNorm, hasPower } = fgNodes[i];
        const isFocused = isNodeInFocusedStep(n);
        const isBeacon = isGuidedNext || isSearchTarget;
        const isQuietBg = (st === "bg" && !hasPower) || st === "start_inactive";
        const nodeScale = isBeacon ? beaconScale : (isQuietBg ? bgScale : activeScale);

        let baseRad = 7.6;
        if (n.kind === "classStart" || n.kind === "ascStart") baseRad = 21;
        else if (n.kind === "keystone") baseRad = 18;
        else if (n.kind === "notable") baseRad = 14;
        else if (n.kind === "jewel") baseRad = 13;
        const rad = Math.max(1.8, baseRad * nodeScale);

        const effMeta = getEffectiveNodeMeta(n);
        const isStart = n.kind === "classStart" || n.kind === "ascStart";
        const isActiveClassStart = isStart && activeStartKeySet.has(n.key);
        const isGuidedGoal = Boolean(guidedGoalKey && n.key === guidedGoalKey && !isGuidedNext);

        // Collect canvas text label candidates for priority-sorted AABB collision rejection!
        let labelPrio = 0;
        if (isSearchTarget) labelPrio = 600;
        else if (isGuidedNext && z >= 0.08) labelPrio = 500;
        else if (isGuidedGoal && z >= 0.10) labelPrio = 420;
        else if (n.kind === "keystone" && (st !== "bg" || hasPower) && z >= 0.11) labelPrio = 400;
        else if (st === "refund" && (n.kind === "notable" || n.kind === "keystone") && z >= 0.13) labelPrio = 350;
        else if (hasPower && npNorm >= 0.55 && (n.kind === "notable" || n.kind === "keystone") && z >= 0.12) labelPrio = 290;
        else if ((st === "allocated" || st === "ws1" || st === "ws2" || st === "ws3" || st === "ws1_planned" || st === "ws2_planned" || st === "ws3_planned" || st === "planned") && (n.kind === "notable" || n.kind === "jewel") && z >= 0.13) labelPrio = 240;
        else if (isActiveClassStart && z >= 0.11) labelPrio = 180;
        else if (isStart && z >= 0.15) labelPrio = 140;

        if (labelPrio > 0) {
          const lblText = n.kind === "classStart"
            ? ((Array.isArray(n.classesStart) && n.classesStart.length) ? `${n.classesStart.join(" / ")} Start` : (effMeta.name || "Class Start"))
            : (n.kind === "ascStart" ? (n.asc ? `${normalizeAscName(n.asc)} Start` : (effMeta.name || "Ascendancy Start")) : effMeta.name);
          if (lblText) {
            const lblColor = isGuidedNext ? "#b7eed0"
              : (st === "refund" ? "#fecaca"
              : (st === "planned" || isGuidedGoal ? "#ecc4d7"
              : (st === "ws1" || st === "ws1_planned" ? "#a5f3fc"
              : (st === "ws2" || st === "ws2_planned" ? "#ddd6fe"
              : (st === "ws3" || st === "ws3_planned" ? "#a8ede4"
              : (hasPower && st === "bg" ? "#d8e2ff"
              : (st === "bg" || st === "start_inactive" ? "#8d99ae" : "#f0dbb0")))))));
            labelCandidates.push({ text: lblText, x: p.x, y: p.y + rad + 6, color: lblColor, prio: labelPrio });
          }
        }

        if (useAstNode) {
          const astKind = isStart
            ? "start"
            : (n.kind === "keystone" || n.kind === "notable" || n.kind === "jewel" ? n.kind : "small");
          const baseAstState = (st === "allocated" || st === "start") ? "allocated"
            : (st === "start_inactive" ? "inactive"
            : (st === "next" ? "next"
            : (st === "refund" ? "refund"
            : (st === "ws1" ? "weapon1"
            : (st === "ws2" ? "weapon2"
            : (st === "ws3" ? "weapon3"
            : (st === "ws1_planned" ? "weapon1_planned"
            : (st === "ws2_planned" ? "weapon2_planned"
            : (st === "ws3_planned" ? "weapon3_planned"
            : (st === "planned" ? "guide"
            : (hasPower ? "power" : "inactive")))))))))));
          const astState = isHover ? "hovered" : baseAstState;
          const isWsAllocNode = st === "ws1" || st === "ws2" || st === "ws3";
          const isWsPlanNode = st === "ws1_planned" || st === "ws2_planned" || st === "ws3_planned";

          // Crisp search pulse / hover auto-path preview rings underneath node
          if (isSearchTarget) {
            ctx.save();
            ctx.beginPath();
            ctx.arc(p.x, p.y, rad + (6 + pulse * 7) * beaconScale, 0, Math.PI * 2);
            ctx.strokeStyle = `rgba(242, 207, 141, ${(0.55 + pulse * 0.42).toFixed(2)})`;
            ctx.lineWidth = 2.2;
            ctx.stroke();
            ctx.restore();
          } else if (hoverPathKeys.has(n.key) || (treeState.previewPathKeys && treeState.previewPathKeys.has(n.key))) {
            ctx.save();
            ctx.beginPath();
            ctx.arc(p.x, p.y, rad + 4.5 * activeScale, 0, Math.PI * 2);
            ctx.strokeStyle = (treeState.previewPathKeys && treeState.previewPathKeys.has(n.key)) ? "rgba(82, 196, 128, 0.90)" : "rgba(232, 197, 123, 0.88)";
            ctx.lineWidth = 1.9;
            ctx.stroke();
            ctx.restore();
          } else if (isFocused && st === "planned" && detailFade > 0.1) {
            ctx.save();
            ctx.beginPath();
            ctx.arc(p.x, p.y, rad + 4.0 * activeScale, 0, Math.PI * 2);
            ctx.strokeStyle = `rgba(212, 106, 156, ${(0.58 * detailFade).toFixed(2)})`;
            ctx.lineWidth = 1.4;
            ctx.stroke();
            ctx.restore();
          }

          // Pulsing Emerald Sonar Beacon STRICTLY on the 1 Guided Next Node!
          if (isGuidedNext) {
            ctx.save();
            // Steady tight emerald ring
            ctx.beginPath();
            ctx.arc(p.x, p.y, rad + 3.0, 0, Math.PI * 2);
            ctx.strokeStyle = "rgba(82, 196, 128, 0.85)";
            ctx.lineWidth = 1.65;
            ctx.stroke();
            // Expanding fade sonar ring
            const sonarR = rad + 3.5 + sonarT * 14;
            const sonarAlpha = (1 - sonarT) * 0.72;
            ctx.beginPath();
            ctx.arc(p.x, p.y, sonarR, 0, Math.PI * 2);
            ctx.strokeStyle = `rgba(82, 196, 128, ${sonarAlpha.toFixed(3)})`;
            ctx.lineWidth = Math.max(0.95, 2.0 - sonarT * 0.95);
            ctx.stroke();
            ctx.restore();
          }

          ast.drawConstellationNode(ctx, p.x, p.y, rad, {
            state: astState,
            baseState: baseAstState === "inactive" ? "gold" : baseAstState,
            kind: astKind,
            powerPct: (st === "bg" && hasPower) ? Math.max(0.22, npNorm) : 0,
            wsAllocated: isWsAllocNode,
            wsPlanned: isWsPlanNode,
            glyph: mapTreeGlyphToAstrolabe(effMeta.glyph || n.glyph),
            pulse,
            selected: isSearchTarget,
            auraScale: isBeacon ? 1 : (isQuietBg ? 0 : auraFade),
            bezelScale: isBeacon ? Math.max(0.45, detailFade) : detailFade,
            suppressNextRing: isGuidedNext,
            label: null
          });

          // Subtle step pip badges (2, 3..6) along guided trail at zoom >= 0.14
          const trailStepNum = guidedStepNumByKey ? guidedStepNumByKey.get(n.key) : 0;
          if (trailStepNum >= 2 && trailStepNum <= 6 && z >= 0.14) {
            ctx.save();
            const pipX = p.x + rad * 0.72 + 4;
            const pipY = p.y - rad * 0.72 - 3;
            ctx.beginPath();
            ctx.arc(pipX, pipY, 6.2, 0, Math.PI * 2);
            ctx.fillStyle = "rgba(10, 12, 18, 0.92)";
            ctx.fill();
            ctx.strokeStyle = isGuidedGoal ? "rgba(212, 106, 156, 0.75)" : "rgba(201, 149, 130, 0.72)";
            ctx.lineWidth = 1.0;
            ctx.stroke();
            ctx.fillStyle = isGuidedGoal ? "#ecc4d7" : "#f0dccf";
            ctx.font = '700 8.5px "JetBrains Mono", Consolas, monospace';
            ctx.textAlign = "center";
            ctx.textBaseline = "middle";
            ctx.fillText(String(trailStepNum), pipX, pipY + 0.5);
            ctx.restore();
          }
        } else {
          ctx.save();
          ctx.beginPath();
          ctx.arc(p.x, p.y, rad, 0, Math.PI * 2);
          ctx.fillStyle = st === "allocated" || st === "start" ? "#273552" : "#0b1220";
          ctx.strokeStyle = st === "allocated" || st === "start" ? "#e8c57b" : (st === "next" ? "#52c480" : (hasPower ? "#8fa8ff" : "#334155"));
          ctx.lineWidth = 1.6;
          ctx.fill();
          ctx.stroke();
          ctx.restore();
        }

        // Attribute Travel Node Mismatch Halo Ring (Warm Amber-Brass)
        const attrSwap = frameCtx.attrMismatchMap && frameCtx.attrMismatchMap.get(n.key);
        if (attrSwap) {
          ctx.save();
          const haloR = rad + (4.5 + pulse * 1.8) * activeScale;
          ctx.beginPath();
          ctx.arc(p.x, p.y, haloR, 0, Math.PI * 2);
          ctx.strokeStyle = `rgba(217, 155, 66, ${(0.76 + pulse * 0.22).toFixed(2)})`;
          ctx.lineWidth = Math.max(1.6, 2.2 * activeScale);
          ctx.stroke();

          if (z >= 0.14) {
            const swapTag = `${omen.shortAttrCode(attrSwap.myAttr)[0]}→${omen.shortAttrCode(attrSwap.targetAttr)[0]}`;
            ctx.font = `700 ${Math.max(8.5, Math.round(9.5 * activeScale))}px "JetBrains Mono", Consolas, monospace`;
            const tw = ctx.measureText(swapTag).width;
            const bx = p.x - tw / 2 - 4, by = p.y + haloR + 3, bw = tw + 8, bh = Math.max(12, Math.round(13 * activeScale));
            ctx.fillStyle = "rgba(10, 12, 18, 0.92)";
            ctx.strokeStyle = "rgba(217, 155, 66, 0.70)";
            ctx.lineWidth = 1;
            ctx.beginPath();
            if (ctx.roundRect) ctx.roundRect(bx, by, bw, bh, 4);
            else ctx.rect(bx, by, bw, bh);
            ctx.fill();
            ctx.stroke();
            ctx.fillStyle = "#f2d5a0";
            ctx.textAlign = "center";
            ctx.textBaseline = "middle";
            ctx.fillText(swapTag, p.x, by + bh / 2);
          }
          ctx.restore();
        }

        // BUG-9: Ascendancy <VariantOverride> Choice Mismatch Halo Ring (Warm Amber-Brass)
        const varSwap = frameCtx.variantMismatchMap && frameCtx.variantMismatchMap.get(n.key);
        if (varSwap) {
          ctx.save();
          const haloR = rad + (5.2 + pulse * 2.0) * activeScale;
          ctx.beginPath();
          ctx.arc(p.x, p.y, haloR, 0, Math.PI * 2);
          ctx.strokeStyle = `rgba(217, 155, 66, ${(0.80 + pulse * 0.18).toFixed(2)})`;
          ctx.lineWidth = Math.max(1.8, 2.4 * activeScale);
          ctx.stroke();
          ctx.restore();
        }
      }

      // 2d. Priority-Sorted Screen-Space AABB Collision-Rejected Canvas Text Labels (4px pad)
      if (labelCandidates.length) {
        labelCandidates.sort((a, b) => b.prio - a.prio);
        const placedRects = [];
        const pad = 4;
        const lblH = 13;
        ctx.save();
        ctx.font = '600 11px "Inter", "Segoe UI", system-ui, sans-serif';
        ctx.textAlign = "center";
        ctx.textBaseline = "top";
        for (let i = 0; i < labelCandidates.length; i++) {
          const c = labelCandidates[i];
          const tw = ctx.measureText(c.text).width;
          const x1 = c.x - tw * 0.5 - pad;
          const y1 = c.y - pad;
          const x2 = c.x + tw * 0.5 + pad;
          const y2 = c.y + lblH + pad;
          let collides = false;
          for (let j = 0; j < placedRects.length; j++) {
            const pr = placedRects[j];
            if (x1 < pr[2] && x2 > pr[0] && y1 < pr[3] && y2 > pr[1]) {
              collides = true;
              break;
            }
          }
          if (collides) continue;
          placedRects.push([x1, y1, x2, y2]);
          ctx.fillStyle = "rgba(6, 7, 11, 0.92)";
          ctx.fillText(c.text, c.x + 1, c.y + 1);
          ctx.fillStyle = c.color;
          ctx.fillText(c.text, c.x, c.y);
        }
        ctx.restore();
      }

      // 2b. Floating Frosted-Glass Callout (Hovered Notable OR #1 PoB2 Power Notable OR Guided Next Node)
      const useAstCallout = Boolean(ast && typeof ast.drawFloatingCallout === "function");
      if (useAstCallout) {
        let calloutDrawn = false;

        // Priority 1: Hovered notable / keystone (or hovered Heatmap node)
        if (treeState.hoverNode) {
          const hn = treeState.hoverNode;
          const hState = getNodeState(hn, frameCtx);
          const hNp = (powerOn && hState !== "allocated" && hState !== "start" && hState !== "start_inactive" && hState !== "ws1" && hState !== "ws2" && hState !== "ws3") ? getNodePowerForNode(hn) : null;
          if (hNp && (Math.abs(Number(hNp.clearDpsPct || 0)) >= 0.05 || Math.abs(Number(hNp.ehpPct || 0)) >= 0.05)) {
            const hp = worldToScreen(hn.x, hn.y);
            const dDps = Number(hNp.clearDpsPct || 0);
            const dEhp = Number(hNp.ehpPct || 0);
            const hops = Math.max(1, Number(hNp.hops || 1));
            const dpsLbl = pobNodePowerIsMinion ? "Minion DPS" : "DPS";
            const leadStr = Math.abs(dDps) >= Math.abs(dEhp) ? `${omen.fmtPobPct(dDps)} ${dpsLbl}` : `${omen.fmtPobPct(dEhp)} eHP`;
            const subParts = [];
            subParts.push(`${hops} pt${hops > 1 ? "s" : ""}${hops > 1 && Math.abs(dDps) >= 0.05 ? ` (${omen.fmtPobPct(hNp.dpsPerPoint || (dDps / hops))}/pt)` : ""}`);
            const hnEff = getEffectiveNodeMeta(hn);
            if (Math.abs(dEhp) >= 0.05 && Math.abs(dDps) >= 0.05) subParts.push(`${omen.fmtPobPct(dEhp)} eHP`);
            else if (hnEff.stats && hnEff.stats[0]) subParts.push(hnEff.stats[0].slice(0, 44));
            ast.drawFloatingCallout(ctx, hp.x, hp.y, `${leadStr} · ${hnEff.name || hn.name}`, subParts.slice(0, 2).join("\n"), "#8fa8ff", r.width, r.height);
            calloutDrawn = true;
          }
        }

        // Priority 2: When Tree Heatmap is explicitly toggled ON, pin callout beside #1 visible notable
        if (!calloutDrawn && powerOn && Array.isArray(pobNodePowerNodes) && pobNodePowerNodes.length) {
          let bestTop = null;
          let bestNodeObj = null;
          for (const cand of pobNodePowerNodes.slice(0, 24)) {
            const hasNumId = cand.nodeId != null && /^\d+$/.test(String(cand.nodeId).trim());
            const nObj = treeState.nodeByKey[String(cand.nodeId)] ||
              (cand.stringId ? treeState.nodeByKey[String(cand.stringId)] : null) ||
              (!hasNumId ? nodes.find(x => (x.name || "").toLowerCase() === (cand.name || "").toLowerCase()) : null);
            if (!nObj) continue;
            if (Boolean(nObj.asc) !== (treeState.mode === "asc")) continue;
            const cp = worldToScreen(nObj.x, nObj.y);
            if (cp.x < 36 || cp.x > r.width - 36 || cp.y < 36 || cp.y > r.height - 36) continue;
            bestTop = cand;
            bestNodeObj = nObj;
            if (nObj.kind === "notable" || nObj.kind === "keystone") break;
          }
          if (bestTop && bestNodeObj) {
            const cp = worldToScreen(bestNodeObj.x, bestNodeObj.y);
            const bestEff = getEffectiveNodeMeta(bestNodeObj);
            const dDps = Number(bestTop.clearDpsPct || 0);
            const dEhp = Number(bestTop.ehpPct || 0);
            const hops = Math.max(1, Number(bestTop.hops || 1));
            const dpsLbl = pobNodePowerIsMinion ? "Minion DPS" : "DPS";
            const leadStr = Math.abs(dDps) >= Math.abs(dEhp) && Math.abs(dDps) >= 0.05
              ? `${omen.fmtPobPct(dDps)} ${dpsLbl}`
              : `${omen.fmtPobPct(dEhp)} eHP`;
            const subLine = `${hops} pt${hops > 1 ? "s" : ""}${hops > 1 && Math.abs(dDps) >= 0.05 ? ` · ${omen.fmtPobPct(bestTop.dpsPerPoint || (dDps / hops))}/pt` : ""}`;
            ast.drawFloatingCallout(ctx, cp.x, cp.y, `${leadStr} · ${bestEff.name || bestNodeObj.name || bestTop.name}`, subLine, "#8fa8ff", r.width, r.height);
            calloutDrawn = true;
          }
        }

        // Priority 3: Guided Next-Node Callout when zoomed in enough
        if (!calloutDrawn && calloutTargetNode && z >= 0.14) {
          const cp = worldToScreen(calloutTargetNode.x, calloutTargetNode.y);
          if (cp.x > 40 && cp.x < r.width - 80 && cp.y > 40 && cp.y < r.height - 40) {
            const cEff = getEffectiveNodeMeta(calloutTargetNode);
            const goalNode = (guidedGoalKey && guidedGoalKey !== calloutTargetNode.key) ? treeState.nodeByKey[guidedGoalKey] : null;
            const goalMeta = goalNode ? getEffectiveNodeMeta(goalNode) : null;
            const subLine = goalMeta && frameCtx.guided && frameCtx.guided.guidedHops > 1
              ? `Step 1/${frameCtx.guided.guidedHops} → ${goalMeta.name}`
              : ((cEff.stats && cEff.stats[0]) ? cEff.stats[0].slice(0, 44) : "Guided next passive point");
            ast.drawFloatingCallout(ctx, cp.x, cp.y, `NEXT: ${cEff.name || calloutTargetNode.name}`, subLine, "#52c480", r.width, r.height);
          }
        }
      }

      // 3. Expanding Click Sync Ripples
      if (treeState.ripples.length) {
        const alive = [];
        for (const rp of treeState.ripples) {
          const t = (nowPerf - rp.startTime) / 560;
          if (t >= 1) continue;
          alive.push(rp);
          const ease = 1 - Math.pow(1 - t, 3);
          const p = worldToScreen(rp.x, rp.y);
          const rad = (12 + ease * 34) * activeScale;
          ctx.save();
          ctx.beginPath();
          ctx.arc(p.x, p.y, rad, 0, Math.PI * 2);
          ctx.strokeStyle = rp.color;
          ctx.globalAlpha = (1 - t) * 0.85;
          ctx.lineWidth = Math.max(1.2, (2.6 - t * 1.4));
          ctx.stroke();
          ctx.restore();
        }
        treeState.ripples = alive;
      }

      // 4. Subtle "→ Go right (Proj Wing!)" Directional Cue near Mercenary Start (ARC Overdrive v2.0!)
      if (treeState.mode === "main" && omen.isArcMercBuild() && omen.liveTreeData.mercStartKey && treeState.nodeByKey[omen.liveTreeData.mercStartKey] && z >= 0.14) {
        const ms = treeState.nodeByKey[omen.liveTreeData.mercStartKey];
        const mp = worldToScreen(ms.x + 360, ms.y + 150);
        if (mp.x > 0 && mp.x < r.width && mp.y > 0 && mp.y < r.height) {
          ctx.save();
          const cueText = "→ Go right (Proj Wing!)";
          ctx.font = '600 11.5px "Inter", "Segoe UI", system-ui, sans-serif';
          const tw = ctx.measureText(cueText).width;
          const bx = mp.x, by = mp.y - 12, bw = tw + 16, bh = 24;
          ctx.fillStyle = "rgba(11, 13, 19, 0.88)";
          ctx.strokeStyle = "rgba(200, 168, 107, 0.42)";
          ctx.lineWidth = 1;
          ctx.beginPath();
          if (ctx.roundRect) ctx.roundRect(bx, by, bw, bh, 6);
          else ctx.rect(bx, by, bw, bh);
          ctx.fill();
          ctx.stroke();
          ctx.textAlign = "left";
          ctx.textBaseline = "middle";
          ctx.fillStyle = "#e8c98a";
          ctx.fillText(cueText, mp.x + 8, mp.y);
          ctx.restore();
        }
      }
    }

    // =========================================================================
    // SKILL TREE DIRECTIVE, PROGRESS BAR & STEP ROADMAP
    // =========================================================================
    function getGuidedNextSummary(guided) {
      if (!guided || !guided.guidedNextKey || !omen.liveTreeData) return null;
      const nextNode = treeState.nodeByKey[guided.guidedNextKey];
      if (!nextNode) return null;
      const nextMeta = getEffectiveNodeMeta(nextNode);
      const nextName = String(nextMeta.name || nextNode.name || `Node #${nextNode.key}`);
      const goalKey = guided.guidedGoalKey || null;
      const goalNode = (goalKey && goalKey !== nextNode.key) ? treeState.nodeByKey[goalKey] : null;
      const goalMeta = goalNode ? getEffectiveNodeMeta(goalNode) : null;
      const goalName = goalMeta ? String(goalMeta.name || goalNode.name || "") : "";
      const hops = Number(guided.guidedHops || (Array.isArray(guided.guidedTrailKeys) ? guided.guidedTrailKeys.length : 1)) || 1;
      const titleText = goalName ? `Next Point: ${nextName} → ${goalName}` : `Next Point: ${nextName}`;
      const statPreview = (nextMeta.stats && nextMeta.stats[0]) ? String(nextMeta.stats[0]).replace(/\n/g, " ") : "";
      const subText = goalName && hops > 1
        ? `Step 1 of ${hops} toward ${goalName}${statPreview ? ` · ${statPreview}` : ""}`
        : (statPreview || "Click to fly straight to this passive node");
      return { nextNode, nextName, goalNode, goalName, hops, titleText, subText };
    }

    function renderGuidedNextHeroBtnHtml(guided) {
      const gSum = getGuidedNextSummary(guided);
      if (!gSum) return "";
      return `<button type="button" class="guided-next-hero-btn" data-fly-guided-next="${omen.escHtml(gSum.nextNode.key)}" title="${omen.escHtml(gSum.titleText)} — Click to fly here (C)">
        <span class="guided-next-sonar-dot" aria-hidden="true"></span>
        <span class="guided-next-hero-text">
          <span class="guided-next-hero-title">${omen.escHtml(gSum.titleText)}</span>
          <span class="guided-next-hero-sub">${omen.escHtml(gSum.subText)}</span>
        </span>
        <span class="guided-next-hero-fly">Fly (C)</span>
      </button>`;
    }

    function wireGuidedNextButtons(rootEl) {
      if (!rootEl) return;
      rootEl.querySelectorAll("[data-fly-guided-next]").forEach(btn => {
        btn.onclick = () => {
          const key = btn.dataset.flyGuidedNext || "";
          const nd = (key && treeState.nodeByKey[key]) || null;
          flyToGuidedNext(nd, true);
        };
      });
    }

    function updateTreeDirective(force = false) {
      const earnedEl = document.getElementById("earnedSummary");
      const budgetEl = document.getElementById("ptBudgetLine");
      const pillEl = document.getElementById("unspentPill");
      const badgeEl = document.getElementById("allocCountBadge");
      const dirEl = document.getElementById("treeNextDirective");
      const listEl = document.getElementById("roadmapList");
      const progLbl = document.getElementById("stepProgressLabel");
      const progPct = document.getElementById("stepProgressPct");
      const progFill = document.getElementById("stepProgressFill");
      const allocBarEl = document.getElementById("allocBarWrap");
      const routeHintEl = document.getElementById("routeListHint");
      if (!dirEl) return;

      const { lvlPts, qPts, total, wsPts } = omen.getTotalEarnedPoints();
      const isAsc = treeState.mode === "asc";
      const alloc = isAsc ? (omen.state.ascAllocatedCount || 0) : omen.getAllocatedCount();
      const maxPts = isAsc ? 8 : total;
      const unspent = Math.max(0, maxPts - alloc);
      const activeAscName = getEffectiveSelectedAscName();
      const viewingAscGuide = isViewingGemlingAscGuide();
      const hasPobImport = Boolean(omen.pobImportState && omen.pobImportState.nodes);
      const pobMatchesGuide = hasPobImport && omen.isPobImportMatchingActiveGuide();
      const hasGuideTree = omen.hasActiveTreeGuide();
      const isArcMerc = omen.isArcMercBuild();
      const hasChar = omen.hasLoadedCharacter();
      const detectedCls = String(
        (omen.pobImportState && (omen.pobImportState.ascendClassName || omen.pobImportState.className)) ||
        (hasChar && omen.pobSheet && (omen.pobSheet.ascendancyName || omen.pobSheet.className)) ||
        (omen.liveServerState && omen.liveServerState.character && omen.liveServerState.character.class) ||
        (omen.state && omen.state.onboardingClass) || ""
      ).trim();
      const targetIntel = omen.getActiveTargetIntel();
      const attrMismatches = computeTargetAttrMismatches(treeState.mode);
      const variantMismatches = computeVariantMismatches(treeState.mode);
      const frameCtxForDir = omen.liveTreeData ? buildNodeStateFrameCtx() : null;

      const dirSig = JSON.stringify([
        treeState.mode, activeAscName, viewingAscGuide, omen.state.level || 1,
        total, qPts, wsPts, omen.state.ascAllocatedCount || 0,
        Array.isArray(omen.state.allocatedOrders) ? omen.state.allocatedOrders.join(",") : String(omen.state.allocatedCount || 0),
        Array.isArray(omen.state.freeformNodeIds) ? omen.state.freeformNodeIds.length : 0,
        treeState.focusedStepIdx || 0,
        hasPobImport ? omen.pobImportState.nodes.size : 0, pobMatchesGuide, hasGuideTree, detectedCls,
        hasPobImport && Array.isArray(omen.pobImportState.specs) ? omen.pobImportState.specs.length : 0,
        hasPobImport ? (omen.pobImportState.activeSpecIndex ?? "") : "",
        hasPobImport ? (omen.pobImportState.activeSkillSetId || "") : "",
        hasPobImport ? (omen.pobImportState.activeItemSetId || "") : "",
        hasPobImport && Array.isArray(omen.pobImportState.skillSets) ? omen.pobImportState.skillSets.length : 0,
        hasPobImport && Array.isArray(omen.pobImportState.itemSets) ? omen.pobImportState.itemSets.length : 0,
        hasPobImport ? (omen.pobImportState.specTitle || "") : "",
        omen.hasCustomTargetBuild() ? omen.targetBuildState.nodes.size : 0,
        omen.hasCustomTargetBuild() ? (omen.targetBuildState.specTitle || omen.targetBuildState.ascendClassName || omen.targetBuildState.className || "") : "",
        targetIntel.specs.length, targetIntel.activeSpecIndex,
        targetIntel.activeSkillSetId || "", targetIntel.activeItemSetId || "",
        Array.isArray(targetIntel.skillSets) ? targetIntel.skillSets.length : 0,
        Array.isArray(targetIntel.itemSets) ? targetIntel.itemSets.length : 0,
        (targetIntel.activeSpec && targetIntel.activeSpec.title) || "",
        attrMismatches.length,
        variantMismatches.map(v => `${v.key}:${v.myId}:${v.targetId}`).join(","),
        targetIntel.targetAnoint || "", (targetIntel.notes || "").length,
        omen.targetBuildInputOpen, omen.targetBuildBusy, omen.targetBuildError,
        omen.liveTreeData ? (omen.liveTreeData.nodes ? omen.liveTreeData.nodes.length : 0) : 0,
        omen.activeGuidePack ? omen.activeGuidePack.id : "",
        omen.pobAnointAdvisor && omen.pobAnointAdvisor.recommendations && omen.pobAnointAdvisor.recommendations[0] ? omen.pobAnointAdvisor.recommendations[0].name : "",
        frameCtxForDir ? (frameCtxForDir.guidedNextKey || "") : "",
        frameCtxForDir ? (frameCtxForDir.guidedGoalKey || "") : ""
      ]);
      if (!force && dirSig === lastTreeDirectiveSig) return;
      lastTreeDirectiveSig = dirSig;

      // Top of #routeListDrawer: My Character Multi-Stage Switcher (zero clutter when single-stage)
      const charStageSlot = document.getElementById("treeCharStageSlot");
      if (charStageSlot) {
        const charStageHtml = omen.stageSwitcherMod
          ? omen.stageSwitcherMod.renderCharacterHtml(omen, { kind: "spec", fallbackAny: true, label: "My Stage", compact: true })
          : "";
        if (charStageHtml) {
          charStageSlot.style.display = "flex";
          charStageSlot.innerHTML = charStageHtml;
          omen.stageSwitcherMod.wire(charStageSlot, omen);
        } else {
          charStageSlot.style.display = "none";
          charStageSlot.innerHTML = "";
        }
      }

      const renderTreeStageRowHtml = () => {
        const stageCtrlHtml = omen.stageSwitcherMod
          ? omen.stageSwitcherMod.renderTargetHtml(omen, { kind: "spec", fallbackAny: true, label: "Stage", compact: true })
          : "";
        const hasNotes = Boolean(targetIntel.notes && targetIntel.notes.trim().length > 0);
        if (!stageCtrlHtml && !hasNotes) return "";
        const notesBtnHtml = hasNotes
          ? `<button type="button" class="btn btn-sm btn-ghost open-build-notes-btn" title="Read target build notes &amp; progression tips">Build Notes</button>`
          : "";
        return `<div class="target-stage-row">${stageCtrlHtml}${notesBtnHtml}</div>`;
      };

      const computeAscMismatchInfo = (desiredAscName, desiredBaseClass = "") => {
        if (!isAsc || !hasPobImport) return null;
        const importedAsc = (omen.pobImportState && omen.pobImportState.ascendClassName)
          || (hasChar && omen.pobSheet && omen.pobSheet.ascendancyName)
          || "";
        const importedBase = (omen.pobImportState && omen.pobImportState.className)
          || (hasChar && omen.pobSheet && omen.pobSheet.className)
          || "";
        const mm = tg.detectAscendancyMismatch({
          charAscName: importedAsc,
          desiredAscName,
          charBaseClass: importedBase,
          desiredBaseClass,
          ascAliasToName: treeState.ascAliasToName,
          ascReplacesToBucket: treeState.ascReplacesToBucket,
          ascList: treeState.ascList,
          pobNodes: omen.pobImportState && omen.pobImportState.nodes,
          ascNodesByName: treeState.ascNodesByName,
          allStartKeys: treeState.allStartKeys
        });
        return mm.mismatched ? mm : null;
      };

      const renderAscMismatchNoticeHtml = (sourceLabel, desiredAscName, desiredBaseClass = "") => {
        const mm = computeAscMismatchInfo(desiredAscName, desiredBaseClass);
        if (!mm) return "";
        let detail = "";
        if (!mm.sameBaseClass && mm.charBaseClass && mm.targetBaseClass) {
          detail = `${omen.escHtml(sourceLabel)} uses <b>${omen.escHtml(mm.targetAsc)}</b> (${omen.escHtml(mm.targetBaseClass)}), while your imported character is <b>${omen.escHtml(mm.charAsc)}</b> (${omen.escHtml(mm.charBaseClass)}) — Ascendancy respec is only possible within the same base class.`;
        } else if (mm.oldAscAllocCount > 0) {
          detail = `${omen.escHtml(sourceLabel)} uses <b>${omen.escHtml(mm.targetAsc)}</b> (your imported character is currently <b>${omen.escHtml(mm.charAsc)}</b> with <b>${mm.oldAscAllocCount}</b> Ascendancy passive${mm.oldAscAllocCount === 1 ? "" : "s"} allocated — refund them at The Hooded One first, then respec Ascendancy at the Trial altar).`;
        } else {
          detail = `${omen.escHtml(sourceLabel)} uses <b>${omen.escHtml(mm.targetAsc)}</b> (your imported character is currently <b>${omen.escHtml(mm.charAsc)}</b> — respec Ascendancy at the Trial altar).`;
        }
        return `<div class="pob-caution-box" style="margin:6px 0 4px;">${omen.ico("warn")} <span>${detail}</span></div>`;
      };

      const renderAttrSwapBlockHtml = () => {
        if (!attrMismatches.length) return "";
        return `<div style="margin-top:6px;font-size:11px;color:#fde0a8;"><b>Attribute Travel Swaps (${attrMismatches.length}):</b></div>
          <div class="refund-list" style="margin-top:4px;">${attrMismatches.slice(0, 18).map(am =>
            `<button type="button" class="attr-swap-chip" data-attr-swap-key="${omen.escHtml(am.key)}" title="Click to fly to travel node #${omen.escHtml(am.key)}: swap ${omen.escHtml(am.myAttr)} to ${omen.escHtml(am.targetAttr)}">${omen.escHtml(omen.shortAttrCode(am.myAttr))} → ${omen.escHtml(omen.shortAttrCode(am.targetAttr))}</button>`
          ).join("")}${attrMismatches.length > 18 ? `<span class="dim" style="font-size:10px;">+${attrMismatches.length - 18} more</span>` : ""}</div>`;
      };

      const renderVariantMismatchBlockHtml = () => {
        if (!variantMismatches.length) return "";
        return `<div style="margin-top:6px;font-size:11px;color:#fde0a8;"><b>Choice Mismatches (${variantMismatches.length}):</b></div>
          <div class="refund-list" style="margin-top:4px;">${variantMismatches.map(vm =>
            `<button type="button" class="attr-swap-chip" data-var-mismatch-key="${omen.escHtml(vm.key)}" title="Click to fly to ${omen.escHtml(vm.baseName)}: change ${omen.escHtml(vm.myName)} to ${omen.escHtml(vm.targetName)}">${omen.escHtml(vm.baseName)}: ${omen.escHtml(vm.myName)} → ${omen.escHtml(vm.targetName)}</button>`
          ).join("")}</div>`;
      };

      const wireTreeTargetIntelControls = (rootEl) => {
        if (!rootEl) return;
        if (omen.stageSwitcherMod) omen.stageSwitcherMod.wire(rootEl, omen);
        rootEl.querySelectorAll(".open-build-notes-btn").forEach(btn => {
          btn.onclick = () => omen.openBuildNotesModal();
        });
        rootEl.querySelectorAll(".attr-swap-cycle-btn").forEach(btn => {
          btn.onclick = () => jumpToNextAttrSwap(attrMismatches);
        });
        rootEl.querySelectorAll("[data-attr-swap-key]").forEach(btn => {
          btn.onclick = () => {
            const nd = treeState.nodeByKey[btn.dataset.attrSwapKey];
            if (nd) flyToNode(nd);
            else omen.showToast(`Attribute travel node #${btn.dataset.attrSwapKey}`);
          };
        });
        rootEl.querySelectorAll("[data-var-mismatch-key]").forEach(btn => {
          btn.onclick = () => {
            const nd = treeState.nodeByKey[btn.dataset.varMismatchKey];
            if (nd) flyToNode(nd);
            else omen.showToast(`Choice node #${btn.dataset.varMismatchKey}`);
          };
        });
      };

      // Populate Omen Astrolabe 132px Hero Ring Gauge (matching Image #3 right rail! Single Sync CTA sits directly below!)
      const ringSlot = document.getElementById("treeRingGaugeSlot");
      if (ringSlot) {
        const startKeysRing = new Set(treeState.allStartKeys);
        let ringAlloc = alloc;
        let ringMax = Math.max(1, maxPts);
        let ascFreeCnt = 0;
        if (hasPobImport) {
          if (isAsc) {
            // BUG-4: Exclude free/choice Ascendancy nodes (isFreeAllocate || isMultipleChoiceOption) from spent X / 8 pts gauge!
            let cnt = 0;
            for (const n of getActiveTreeNodes()) {
              if (!n || n.kind === "ascStart" || startKeysRing.has(n.key)) continue;
              if (!omen.pobImportState.nodes.has(n.key)) continue;
              if (n.isFreeAllocate || n.isMultipleChoiceOption) ascFreeCnt++;
              else cnt++;
            }
            ringAlloc = cnt;
            ringMax = 8;
          } else {
            const effMainRing = tg.countEffectiveMainPassives(
              omen.pobImportState.nodes,
              omen.pobImportState.passiveWeaponSets,
              treeState.mainNodes,
              startKeysRing
            );
            ringAlloc = effMainRing.effective;
            ringMax = Math.max(ringAlloc, total, 1);
          }
        } else if (!isAsc && !hasGuideTree) {
          ringAlloc = (omen.state.freeformNodeIds || []).length;
          ringMax = Math.max(ringAlloc, total, 1);
        }
        const ringPct = ringMax > 0 ? Math.min(100, Math.round((ringAlloc / ringMax) * 100)) : 0;
        const showFreeformClear = !isAsc && !hasPobImport && !hasGuideTree && ringAlloc > 0;
        ringSlot.innerHTML = `
          ${omen.renderRingGaugeHtml({
            pct: ringPct,
            valueText: `${ringAlloc} / ${ringMax} pts`,
            subText: isAsc ? "Ascendancy Pts" : "Allocated Passives",
            size: 132,
            large: true,
            idSuffix: "treePts"
          })}
          ${isAsc && ascFreeCnt > 0 ? `<div style="margin-top:4px;"><span class="pill pill-blue pill-xs num" title="Free granted Ascendancy nodes do not count against your 8-point cap">+${ascFreeCnt} free granted</span></div>` : ""}
          ${showFreeformClear ? `<button id="ringClearFreeformBtn" class="btn btn-sm btn-ghost" type="button" style="margin-top:6px;">Reset Freeform (${ringAlloc})</button>` : ""}
        `;
        const rcb = document.getElementById("ringClearFreeformBtn");
        if (rcb) rcb.onclick = (ev) => omen.confirmTwice(ev.currentTarget, "Reset Freeform", () => {
          omen.state.freeformNodeIds = [];
          omen.state.freeformAttrOverrides = {};
          lastTreeDirectiveSig = "";
          omen.saveState(); updateTreeDirective(true); drawTree(); omen.renderOverview();
          persistTreeEdits([], {});
          omen.showToast("Cleared freeform passive nodes");
        });
      }

      const routeTabBtnEl = document.getElementById("toggleRouteTabBtn");
      const syncToLvlBtn = document.getElementById("syncTreeToLvlBtn");
      if (syncToLvlBtn) {
        const showSyncLvl = !isAsc && !hasPobImport && hasGuideTree && total > alloc;
        syncToLvlBtn.style.display = showSyncLvl ? "inline-flex" : "none";
        if (showSyncLvl && syncToLvlBtn.dataset.confirming !== "1") {
          syncToLvlBtn.textContent = `Sync to Lv ${omen.state.level}`;
        }
      }

      const showAllocBar = !omen.hasCustomTargetBuild() && (isAsc ? (viewingAscGuide && !hasPobImport) : (!hasPobImport && hasGuideTree));
      if (allocBarEl) allocBarEl.style.display = showAllocBar ? "flex" : "none";

      // v7.4.0 Universal Target Build Diff (works for ANY class AND both Passive Tree & Ascendancy!)
      if (omen.hasCustomTargetBuild()) {
        if (!omen.liveTreeData || !getActiveTreeNodes().length) {
          dirEl.innerHTML = `<div class="muted">Loading PoE 2 tree...</div>`;
          return;
        }
        const td = computeUniversalTargetDiff();
        const tTitle = omen.targetBuildState.specTitle || omen.targetBuildState.ascendClassName || omen.targetBuildState.className || "Target Build";
        const tLvl = omen.targetBuildState.level || 0;
        const totTarget = td.matched.length + td.remaining.length;
        const pctDone = totTarget > 0 ? Math.min(100, Math.round((td.matched.length / totTarget) * 100)) : 0;

        earnedEl.textContent = isAsc ? `${activeAscName} · ${td.matched.length}/${totTarget}` : `${td.matched.length} / ${totTarget} Matched`;
        budgetEl.textContent = `Target: ${tTitle}${tLvl ? ` (Lv ${tLvl})` : ""}${isAsc ? " · Ascendancy" : ""}`;
        pillEl.className = td.refunds.length ? "pill pill-red num" : "pill pill-pink num";
        pillEl.textContent = td.refunds.length ? `${td.refunds.length} to refund` : `${td.remaining.length} left`;
        if (routeTabBtnEl) routeTabBtnEl.textContent = td.refunds.length ? `Target (${td.refunds.length} ref)` : `Target (${pctDone}%)`;
        if (progLbl) progLbl.textContent = `${td.matched.length} / ${totTarget} ${isAsc ? "ascendancy" : "target"} nodes`;
        if (progPct) progPct.textContent = `${pctDone}%`;
        if (progFill) progFill.style.transform = `scaleX(${(pctDone / 100).toFixed(4)})`;
        if (routeHintEl) routeHintEl.innerHTML = `<b>Gold</b> = Matched · <b style="color:#f87171;">Red</b> = Refund · <b style="color:#52c480;">Green</b> = Next · <b style="color:#ecc4d7;">Rose</b> = Target Path.`;
        latestStepPct = pctDone;
        latestStepLabel = `${td.matched.length}/${totTarget} target`;
        latestPassiveHint = td.refunds.length
          ? `${td.refunds.length} off-target node${td.refunds.length > 1 ? "s" : ""} to refund · ${td.remaining.length} target left`
          : `${td.remaining.length} target passives remaining (${pctDone}%)`;

        const targetAscMm = computeAscMismatchInfo(
          omen.targetBuildState && omen.targetBuildState.ascendClassName,
          omen.targetBuildState && omen.targetBuildState.className
        );
        const refundChipsHtml = td.refunds.length
          ? `<div style="margin-top:7px;font-size:11px;color:#fecaca;"><b>Refund at The Hooded One (${td.refunds.length}):</b></div>
             <div class="refund-list" style="margin-top:4px;">${td.refunds.slice(0, 24).map(nk => {
               const nObj = treeState.nodeByKey[nk];
               const nEff = nObj ? getEffectiveNodeMeta(nObj) : null;
               const nm = (nEff && nEff.name) || (nObj && nObj.name) || (omen.pobImportState && omen.pobImportState.nodeNames && omen.pobImportState.nodeNames[nk]) || `Node #${nk}`;
               return `<button type="button" class="refund-chip" data-td-key="${omen.escHtml(nk)}" title="Click to locate on tree">${omen.escHtml(nm)}</button>`;
             }).join("")}${td.refunds.length > 24 ? `<span class="dim" style="font-size:10px;">+${td.refunds.length - 24} more</span>` : ""}</div>`
          : (targetAscMm && targetAscMm.oldAscAllocCount > 0 && targetAscMm.sameBaseClass
            ? `<div style="margin-top:6px;font-size:11px;color:#fde0a8;">${omen.ico("warn")} Refund <b>${targetAscMm.oldAscAllocCount}</b> ${omen.escHtml(targetAscMm.charAsc)} node${targetAscMm.oldAscAllocCount === 1 ? "" : "s"} at The Hooded One before switching Ascendancy.</div>`
            : `<div style="margin-top:6px;font-size:11px;color:var(--sage-bright);">${omen.ico("check")} Zero off-target ${isAsc ? "ascendancy " : ""}nodes to refund!</div>`);

        dirEl.innerHTML = `
          <div class="step-meta-row">
            <span class="step-kicker">${isAsc ? "Ascendancy Target Diff" : "Target Build Diff"}</span>
            <span class="pill pill-pink num">${pctDone}% Match</span>
          </div>
          <div class="step-title">${omen.escHtml(tTitle)}</div>
          ${renderTreeStageRowHtml()}
          ${renderAscMismatchNoticeHtml("Target", omen.targetBuildState && omen.targetBuildState.ascendClassName, omen.targetBuildState && omen.targetBuildState.className)}
          <div style="display:flex;gap:5px;flex-wrap:wrap;margin:5px 0 2px;">
            <span class="pill pill-amber pill-xs num">${td.matched.length} Matched</span>
            <span class="pill ${td.refunds.length ? "pill-red" : "pill-green"} pill-xs num">${td.refunds.length} Refund</span>
            <span class="pill pill-pink pill-xs num">${td.remaining.length} Remaining</span>
            ${attrMismatches.length ? `<button type="button" class="pill pill-attr-swap pill-xs num attr-swap-cycle-btn" title="Click to fly to each mismatched Attribute travel node">${attrMismatches.length} Attr Swap${attrMismatches.length === 1 ? "" : "s"}</button>` : ""}
          </div>
          ${renderGuidedNextHeroBtnHtml(td.guided)}
          ${refundChipsHtml}
          ${renderAttrSwapBlockHtml()}
          ${renderVariantMismatchBlockHtml()}
          <div class="step-actions" style="margin-top:8px;">
            <button id="heroFitTargetBtn" class="btn btn-primary" style="flex:1;" type="button">Fit Tree</button>
            <button id="heroToggleTargetBoxBtn" class="btn" type="button">${omen.targetBuildInputOpen ? "Cancel" : "Change"}</button>
            <button id="heroClearTargetBtn" class="btn btn-ghost" type="button" title="Clear target build comparison">Clear</button>
          </div>
          ${renderInlineTargetBuildHtml()}
        `;
        const fitT = document.getElementById("heroFitTargetBtn");
        if (fitT) fitT.onclick = () => fitBuildNodes(true);
        const clrT = document.getElementById("heroClearTargetBtn");
        if (clrT) clrT.onclick = () => omen.clearTargetBuild();
        dirEl.querySelectorAll("[data-td-key]").forEach(btn => {
          btn.onclick = () => {
            const nd = treeState.nodeByKey[btn.dataset.tdKey];
            if (nd) flyToNode(nd);
            else omen.showToast(`"${btn.textContent}" — search in PoE 2's passive tree.`);
          };
        });
        wireGuidedNextButtons(dirEl);
        wireTreeTargetIntelControls(dirEl);
        wireInlineTargetBuildUi(dirEl);

        // Build actionable sidebar list: Ordered Guided Next Path (1..K) -> Remaining Target Keystones & Notables
        const guidedTrailKeys = (td.guided && Array.isArray(td.guided.guidedTrailKeys)) ? td.guided.guidedTrailKeys : [...td.nextKeys];
        const guidedGoalKey = (td.guided && td.guided.guidedGoalKey) || null;
        const guidedTrailSet = new Set(guidedTrailKeys.slice(0, 6));
        const trailList = guidedTrailKeys.slice(0, 6).map(k => treeState.nodeByKey[k]).filter(Boolean);
        const remMajors = td.remaining
          .map(k => treeState.nodeByKey[k])
          .filter(n => n && (n.kind === "keystone" || n.kind === "notable") && !guidedTrailSet.has(n.key))
          .sort((a, b) => (a.kind === "keystone" ? -1 : 0) - (b.kind === "keystone" ? -1 : 0) || (a.name || "").localeCompare(b.name || ""));
        const rows = [];
        if (trailList.length) {
          const goalNd = guidedGoalKey ? treeState.nodeByKey[guidedGoalKey] : null;
          const goalTag = goalNd ? `→ ${getEffectiveNodeMeta(goalNd).name || goalNd.name}` : "Guided";
          rows.push(`<div class="opt-section-hdr"><span>Guided Next Path (${trailList.length})</span><span style="color:var(--sage-bright);">${omen.escHtml(goalTag)}</span></div>`);
          rows.push(...trailList.map((n, idx) => {
            const effN = getEffectiveNodeMeta(n);
            const preview = (effN.stats && effN.stats[0]) ? effN.stats[0].replace(/\n/g, " ") : (n.kind === "keystone" ? "Keystone" : (n.kind === "notable" ? "Notable" : "Passive"));
            const isFirst = idx === 0;
            const isGoal = Boolean(guidedGoalKey && n.key === guidedGoalKey && !isFirst);
            const rowCls = isFirst ? "active" : (isGoal ? "guided-goal-step" : "guided-trail-step");
            const badgeStyle = isFirst ? `style="background:rgba(82,196,128,0.22);border-color:rgba(82,196,128,0.6);color:#b7eed0;"` : "";
            return `<div class="road-row ${rowCls}" tabindex="0" role="button" data-pob-node-key="${omen.escHtml(n.key)}">
              <span class="road-badge num" ${badgeStyle}>${idx + 1}</span>
              <div class="road-info">
                <div class="road-name">${omen.escHtml(effN.name || n.name)}</div>
                <div class="road-dir" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${omen.escHtml(preview)}</div>
              </div>
            </div>`;
          }));
        }
        if (remMajors.length) {
          rows.push(`<div class="opt-section-hdr"><span>Remaining Target Notables (${remMajors.length})</span><span style="color:#ecc4d7;">Target</span></div>`);
          rows.push(...remMajors.slice(0, 24).map(n => {
            const effN = getEffectiveNodeMeta(n);
            const preview = (effN.stats && effN.stats[0]) ? effN.stats[0].replace(/\n/g, " ") : (n.kind === "keystone" ? "Keystone" : "Notable");
            return `<div class="road-row" tabindex="0" role="button" data-pob-node-key="${omen.escHtml(n.key)}">
              <span class="road-badge num" style="background:rgba(212,106,156,0.16);border-color:rgba(212,106,156,0.46);color:#ecc4d7;">${omen.ico("star")}</span>
              <div class="road-info">
                <div class="road-name">${omen.escHtml(effN.name || n.name)}</div>
                <div class="road-dir" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${omen.escHtml(preview)}</div>
              </div>
            </div>`;
          }));
        } else if (!trailList.length && td.remaining.length) {
          const remSmalls = td.remaining.map(k => treeState.nodeByKey[k]).filter(Boolean);
          rows.push(`<div class="opt-section-hdr"><span>Remaining Target Nodes (${remSmalls.length})</span><span style="color:#ecc4d7;">Target</span></div>`);
          rows.push(...remSmalls.slice(0, 20).map((n, idx) => {
            const effN = getEffectiveNodeMeta(n);
            const preview = (effN.stats && effN.stats[0]) ? effN.stats[0].replace(/\n/g, " ") : "Passive";
            return `<div class="road-row" tabindex="0" role="button" data-pob-node-key="${omen.escHtml(n.key)}">
              <span class="road-badge num" style="background:rgba(212,106,156,0.16);border-color:rgba(212,106,156,0.46);color:#ecc4d7;">${idx + 1}</span>
              <div class="road-info">
                <div class="road-name">${omen.escHtml(effN.name || n.name || `Node #${n.key}`)}</div>
                <div class="road-dir" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${omen.escHtml(preview)}</div>
              </div>
            </div>`;
          }));
        }
        listEl.innerHTML = rows.length
          ? rows.join("")
          : (totTarget === 0
            ? `<div class="muted" style="font-size:11.5px;padding:6px 2px;">${isAsc ? "Target build has no allocated nodes in this Ascendancy." : "Target build has no allocated nodes on this tree."}</div>`
            : (td.remaining.length === 0
              ? `<div class="muted" style="font-size:11.5px;padding:6px 2px;">${omen.ico("check")} All target nodes on this tree are matched!</div>`
              : `<div class="muted" style="font-size:11.5px;padding:6px 2px;">${td.remaining.length} target node${td.remaining.length > 1 ? "s" : ""} remaining on the pink path.</div>`));
        listEl.querySelectorAll("[data-pob-node-key]").forEach(row => {
          const go = () => {
            const nd = treeState.nodeByKey[row.dataset.pobNodeKey];
            if (nd) flyToNode(nd);
          };
          row.onclick = go;
          row.onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); go(); } };
        });
        renderTreeStats();
        renderPobDiff();
        return;
      }

      // Gate #5 C1: Multi-class & imported PoB2 main-tree inspector (never show a mismatched guide for another class!)
      if (!isAsc && ((hasPobImport && !pobMatchesGuide) || (!hasPobImport && !hasGuideTree))) {
        if (!omen.liveTreeData || !treeState.mainNodes.length) {
          dirEl.innerHTML = `<div class="muted">Loading PoE 2 tree...</div>`;
          return;
        }
        if (hasPobImport && !pobMatchesGuide) {
          const startKeys = new Set(treeState.allStartKeys);
          const effMain = tg.countEffectiveMainPassives(
            omen.pobImportState.nodes,
            omen.pobImportState.passiveWeaponSets,
            treeState.mainNodes,
            startKeys
          );
          const effCount = effMain.effective;
          const allocNodes = treeState.mainNodes.filter(n => omen.pobImportState.nodes.has(n.key) && n.kind !== "classStart" && !startKeys.has(n.key));
          const majors = allocNodes
            .filter(n => n.kind === "keystone" || n.kind === "notable")
            .sort((a, b) => (a.kind === "keystone" ? -1 : 0) - (b.kind === "keystone" ? -1 : 0) || (a.name || "").localeCompare(b.name || ""));
          const clsTitle = omen.pobImportState.ascendClassName || omen.pobImportState.className || "Imported PoB2 Build";
          const impLvl = omen.pobImportState.level || omen.state.level || 1;
          earnedEl.textContent = `${effCount} Allocated`;
          budgetEl.textContent = `${clsTitle} · Lvl ${impLvl} · Full PoE 2 Atlas`;
          pillEl.className = "pill pill-amber num";
          pillEl.textContent = `PoB2 Active`;
          if (routeTabBtnEl) routeTabBtnEl.textContent = `Notables (${majors.length})`;
          if (progLbl) progLbl.textContent = `${clsTitle} · ${effCount} passives`;
          if (progPct) progPct.textContent = "PoB2";
          if (progFill) progFill.style.transform = "scaleX(1)";
          if (routeHintEl) routeHintEl.textContent = `Your allocated ${clsTitle} Keystones & Notables — set a Target Build above to see Red refunds & Pink next path, or check Optimize.`;
          latestStepPct = 100;
          latestStepLabel = `${clsTitle} · ${effCount} pts`;
          latestPassiveHint = `${clsTitle} · ${effCount} passives (PoB2)`;

          dirEl.innerHTML = `
            <div class="step-meta-row">
              <span class="step-kicker">Your Current Tree</span>
              <span class="pill pill-amber">Lvl ${impLvl}</span>
            </div>
            <div class="step-title">${omen.escHtml(clsTitle)}</div>
            <div class="step-benefit"><b>${effCount}</b> allocated nodes in Gold. Paste any guide/build below as a <b>Target Build</b> to highlight <b style="color:#f87171;">Red refunds</b> &amp; <b style="color:#ecc4d7;">Rose target path</b>.</div>
            <div class="step-actions">
              <button id="heroToggleTargetBoxBtn" class="btn btn-gold-cta" style="flex:1;justify-content:center;" type="button">${omen.targetBuildInputOpen ? "Cancel" : "Set Target Build"}</button>
              <button id="heroFitPobBtn" class="btn" type="button">Fit</button>
            </div>
            <div style="margin-top:6px;">
              <button id="heroBrowseStartersBtn" class="btn btn-sm btn-ghost" style="width:100%;justify-content:center;" type="button" title="Browse curated PoE 2 1.0 starter builds across all 10 classes">Browse 10-Class Starters</button>
            </div>
            ${renderInlineTargetBuildHtml()}
          `;
          const fitB = document.getElementById("heroFitPobBtn");
          if (fitB) fitB.onclick = () => fitBuildNodes(true);
          const brwB = document.getElementById("heroBrowseStartersBtn");
          if (brwB) brwB.onclick = () => omen.openStarterBrowser({ className: clsTitle });
          wireInlineTargetBuildUi(dirEl);

          listEl.innerHTML = majors.length ? majors.map((n, idx) => {
            const effN = getEffectiveNodeMeta(n);
            const preview = (effN.stats && effN.stats[0]) ? effN.stats[0].replace(/\n/g, " ") : (n.kind === "keystone" ? "Keystone" : "Notable");
            return `<div class="road-row done" tabindex="0" role="button" data-pob-node-key="${omen.escHtml(n.key)}">
              <span class="road-badge num">${n.kind === "keystone" ? omen.ico("star") : idx + 1}</span>
              <div class="road-info">
                <div class="road-name">${omen.escHtml(effN.name || n.name)}</div>
                <div class="road-dir" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${omen.escHtml(preview)}</div>
              </div>
            </div>`;
          }).join("") : `<div class="muted" style="font-size:11.5px;padding:6px 2px;">No Keystones or Notables allocated yet in this PoB2 tree.</div>`;
          listEl.querySelectorAll("[data-pob-node-key]").forEach(row => {
            const go = () => {
              const nd = treeState.nodeByKey[row.dataset.pobNodeKey];
              if (nd) flyToNode(nd);
            };
            row.onclick = go;
            row.onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); go(); } };
          });
          renderTreeStats();
          renderPobDiff();
          return;
        }

        // Live non-Mercenary / Freeform character without a PoB2 import yet (interactive 5,009-node clicking!)
        const clsLbl = detectedCls || "All Classes";
        const ffSet = omen.getFreeformNodeSet();
        const ffNodes = omen.liveTreeData.nodes.filter(n => ffSet.has(String(n.key)));
        const ffMajors = ffNodes
          .filter(n => n.kind === "keystone" || n.kind === "notable")
          .sort((a, b) => (a.kind === "keystone" ? -1 : 0) - (b.kind === "keystone" ? -1 : 0) || (a.name || "").localeCompare(b.name || ""));
        earnedEl.textContent = `${ffNodes.length} / ${total} pts`;
        budgetEl.textContent = `${lvlPts} lvl + ${qPts} quest${wsPts ? ` · ${wsPts} wep set` : ""}`;
        pillEl.className = ffNodes.length > 0 ? "pill pill-green num" : "pill pill-blue num";
        pillEl.textContent = ffNodes.length > 0 ? `${ffNodes.length} allocated` : (detectedCls || "Freeform");
        if (routeTabBtnEl) routeTabBtnEl.textContent = ffMajors.length ? `Notables (${ffMajors.length})` : "Atlas";
        if (progLbl) progLbl.textContent = `${detectedCls || "Passive Tree"} · ${ffNodes.length} / ${total} passives`;
        if (progPct) progPct.textContent = total > 0 ? `${Math.min(100, Math.round((ffNodes.length / total) * 100))}%` : "Atlas";
        if (progFill) progFill.style.transform = `scaleX(${total > 0 ? Math.min(1, ffNodes.length / total).toFixed(4) : 0})`;
        if (routeHintEl) routeHintEl.textContent = "Click ANY node on the 5,009-node atlas to allocate/unallocate — syncs live to PoB2!";
        latestStepPct = total > 0 ? Math.min(100, Math.round((ffNodes.length / total) * 100)) : 0;
        latestStepLabel = `${detectedCls || "Freeform"} · ${ffNodes.length}/${total} pts`;
        latestPassiveHint = ffNodes.length > 0 ? `${detectedCls || "Freeform"} · ${ffNodes.length} freeform passives active` : `${detectedCls || "Passive Tree"} — click any passive node or import PoB2`;

        dirEl.innerHTML = `
          <div class="step-meta-row">
            <span class="step-kicker">Interactive Multi-Class Atlas</span>
            <span class="pill pill-blue">${omen.escHtml(clsLbl)}</span>
          </div>
          <div class="step-title">${omen.escHtml(detectedCls ? `${detectedCls} · ${ffNodes.length} Allocated` : `Passive Tree · ${ffNodes.length} Allocated`)}</div>
          <div class="step-benefit">Click <b>any passive node</b> to toggle allocation, import your current build, or paste a <b>Target Build</b> link for Red refunds &amp; Pink target path.</div>
          <div class="step-actions">
            <button id="heroToggleTargetBoxBtn" class="btn btn-gold-cta" style="flex:1;justify-content:center;" type="button">${omen.targetBuildInputOpen ? "Cancel" : "Set Target Build"}</button>
            <button id="heroOpenPobImportBtn" class="btn" type="button">Import Mine</button>
          </div>
          <div style="margin-top:6px;">
            <button id="heroBrowseStartersBtn" class="btn btn-sm btn-ghost" style="width:100%;justify-content:center;" type="button" title="Browse curated PoE 2 1.0 starter builds across all 10 classes">Browse 10-Class Starters</button>
          </div>
          ${renderInlineTargetBuildHtml()}
        `;
        const impB = document.getElementById("heroOpenPobImportBtn");
        if (impB) impB.onclick = () => omen.openSyncCenter(true, true);
        const brwFf = document.getElementById("heroBrowseStartersBtn");
        if (brwFf) brwFf.onclick = () => omen.openStarterBrowser({ className: detectedCls || "All" });
        wireInlineTargetBuildUi(dirEl);
        listEl.innerHTML = ffMajors.length ? ffMajors.map((n, idx) => {
          const effN = getEffectiveNodeMeta(n);
          const preview = (effN.stats && effN.stats[0]) ? effN.stats[0].replace(/\n/g, " ") : (n.kind === "keystone" ? "Keystone" : "Notable");
          return `<div class="road-row done" tabindex="0" role="button" data-ff-node-key="${omen.escHtml(n.key)}">
            <span class="road-badge num">${n.kind === "keystone" ? omen.ico("star") : idx + 1}</span>
            <div class="road-info">
              <div class="road-name">${omen.escHtml(effN.name || n.name)}</div>
              <div class="road-dir" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${omen.escHtml(preview)}</div>
            </div>
          </div>`;
        }).join("") : `<div class="muted" style="font-size:11.5px;padding:6px 2px;">Use search (<code>/</code>) or click any of the ${omen.liveTreeData.nodes.length.toLocaleString()} PoE 2 passives to allocate them live in PoB2.</div>`;
        listEl.querySelectorAll("[data-ff-node-key]").forEach(row => {
          const go = () => {
            const nd = treeState.nodeByKey[row.dataset.ffNodeKey];
            if (nd) flyToNode(nd);
          };
          row.onclick = go;
          row.onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); go(); } };
        });
        renderTreeStats();
        renderPobDiff();
        return;
      }

      // BUG-3: Never compute guide diff for a non-guide Ascendancy bucket!
      const guideDiffNow = (pobMatchesGuide && (!isAsc || viewingAscGuide)) ? computeGuidePackDiff(treeState.mode) : null;
      const guideNameShort = (omen.activeGuidePack && omen.activeGuidePack.name) ? omen.activeGuidePack.name : (omen.liveTreeData && omen.liveTreeData.buildName) || "Build Guide";

      const crossClassAscPreview = isAsc && isCrossClassAscGuidePreview("asc");
      if (isAsc) {
        const ascNodesForBadge = getActiveTreeNodes();
        const pobSetBadge = (hasPobImport && omen.pobImportState && omen.pobImportState.nodes) ? omen.pobImportState.nodes : null;
        const startKeysBadge = new Set(treeState.allStartKeys);
        let ascSpentBadge = alloc;
        if (pobSetBadge) {
          ascSpentBadge = ascNodesForBadge.filter(
            n => n && n.kind !== "ascStart" && !startKeysBadge.has(n.key) && pobSetBadge.has(n.key) && !n.isFreeAllocate && !n.isMultipleChoiceOption
          ).length;
        }
        earnedEl.textContent = `${activeAscName} Ascendancy`;
        budgetEl.textContent = viewingAscGuide ? `${omen.ASC_TREE_STEPS.length} Trials · 8 Ascendancy Points` : "Full PoE 2 Atlas · 27 Ascendancies";
        badgeEl.textContent = `${ascSpentBadge} / 8`;
        pillEl.className = (guideDiffNow && guideDiffNow.refunds.length) ? "pill pill-red num" : "pill pill-blue num";
        pillEl.textContent = (guideDiffNow && viewingAscGuide)
          ? (guideDiffNow.refunds.length ? `${guideDiffNow.refunds.length} to refund` : `${guideDiffNow.remaining.length} left`)
          : (viewingAscGuide ? `${Math.max(0, 8 - ascSpentBadge)} left` : `${ascNodesForBadge.length} nodes`);
        if (routeTabBtnEl) routeTabBtnEl.textContent = viewingAscGuide ? `Trials (${omen.ASC_TREE_STEPS.length})` : "Notables";
        if (routeHintEl) {
          routeHintEl.innerHTML = viewingAscGuide
            ? (pobMatchesGuide
              ? `<b>Gold</b> = Matched · <b style="color:#f87171;">Red</b> = Refund · <b style="color:#52c480;">Green</b> = Next · <b style="color:#ecc4d7;">Rose</b> = Guide Trial.`
              : (crossClassAscPreview
                ? `<b style="color:#52c480;">Green</b> = First Trial · <b style="color:#ecc4d7;">Rose</b> = Guide Trial path (previewing ${omen.escHtml(activeAscName)} guide).`
                : `Click a trial badge (<b>1–${omen.ASC_TREE_STEPS.length}</b>) to check/uncheck it, or click any ${omen.escHtml(activeAscName)} node on the tree.`))
            : `Browse all <b>${omen.escHtml(activeAscName)}</b> notables — click any row to jump to it on the tree.`;
        }
      } else if (guideDiffNow) {
        const gTot = Math.max(1, guideDiffNow.totalTarget || (guideDiffNow.matched.length + guideDiffNow.remaining.length));
        const gPct = Math.min(100, Math.round((guideDiffNow.matched.length / gTot) * 100));
        earnedEl.textContent = `${guideDiffNow.matched.length} / ${gTot} Matched`;
        budgetEl.textContent = `${guideNameShort} · ${gPct}% Match`;
        badgeEl.textContent = `${guideDiffNow.matched.length} / ${gTot}`;
        pillEl.className = guideDiffNow.refunds.length ? "pill pill-red num" : "pill pill-pink num";
        pillEl.textContent = guideDiffNow.refunds.length ? `${guideDiffNow.refunds.length} to refund` : `${guideDiffNow.remaining.length} left`;
        if (routeTabBtnEl) routeTabBtnEl.textContent = guideDiffNow.refunds.length ? `Guide (${guideDiffNow.refunds.length} ref)` : (omen.MAIN_TREE_STEPS.length ? `Route (${omen.MAIN_TREE_STEPS.length})` : "Guide");
        if (routeHintEl) {
          routeHintEl.innerHTML = `<b>Gold</b> = Matched · <b style="color:#f87171;">Red</b> = Refund · <b style="color:#52c480;">Green</b> = Next · <b style="color:#ecc4d7;">Rose</b> = Guide Path.`;
        }
      } else {
        earnedEl.textContent = `${total} Earned`;
        budgetEl.textContent = `${lvlPts} lvl + ${qPts} quest${wsPts ? ` · ${wsPts} wep set` : ""}`;
        badgeEl.textContent = `${alloc} / ${total}`;
        pillEl.className = unspent > 0 ? "pill pill-green num" : "pill num";
        pillEl.textContent = unspent > 0 ? `${unspent} ready` : "All spent";
        if (routeTabBtnEl) routeTabBtnEl.textContent = omen.MAIN_TREE_STEPS.length ? `Route (${omen.MAIN_TREE_STEPS.length})` : "Route";
        if (routeHintEl) {
          routeHintEl.innerHTML = omen.MAIN_TREE_STEPS.length
            ? `Click a step badge (<b>1–${omen.MAIN_TREE_STEPS.length}</b>) to check/uncheck it, or click any node on the tree.`
            : `Click any highlighted node on the tree to track allocation.`;
        }
        if (lastEarnedRendered !== null && lastEarnedRendered !== total) omen.pulseElement(earnedEl);
        if (lastAllocRendered !== null && lastAllocRendered !== alloc) omen.pulseElement(badgeEl);
        lastEarnedRendered = total;
        lastAllocRendered = alloc;
      }

      // Compute Main Tree step progress for HUD overlay even while browsing Ascendancy (any active guide!)
      const useGuideSteps = (!hasPobImport && hasGuideTree) || pobMatchesGuide;
      const mainGuideDiff = pobMatchesGuide ? computeGuidePackDiff("main") : null;
      const mainTargetCnt = omen.getMainTargetCount();
      const mainAlloc = mainGuideDiff ? mainGuideDiff.matched.length : omen.getAllocatedCount();
      const mainCurStep = getCurrentActiveStep("main");
      const mainAllDone = mainGuideDiff ? (mainGuideDiff.remaining.length === 0 && mainGuideDiff.totalTarget > 0) : (mainAlloc >= mainTargetCnt && mainTargetCnt > 0);
      const mainComp = getStepCompletion(mainCurStep, "main");
      if (useGuideSteps) {
        latestStepPct = mainAllDone ? 100 : (mainGuideDiff
          ? Math.min(100, Math.round((mainGuideDiff.matched.length / Math.max(1, mainGuideDiff.totalTarget)) * 100))
          : (mainCurStep ? Math.round((mainComp.done / mainComp.total) * 100) : Math.min(100, Math.round((mainAlloc / Math.max(1, mainTargetCnt)) * 100))));
        latestStepLabel = mainAllDone
          ? `Build Complete (${mainTargetCnt}/${mainTargetCnt})`
          : (mainCurStep
            ? (mainGuideDiff && mainGuideDiff.refunds.length
              ? `${mainGuideDiff.refunds.length} refund · Step ${mainCurStep.idx}/${omen.MAIN_TREE_STEPS.length}`
              : `Step ${mainCurStep.idx}/${omen.MAIN_TREE_STEPS.length} · ${mainComp.done}/${mainComp.total}`)
            : (mainGuideDiff && mainGuideDiff.refunds.length
              ? `${mainGuideDiff.refunds.length} refund · ${mainAlloc}/${mainTargetCnt} pts`
              : `${mainAlloc}/${mainTargetCnt} guide pts`));
      } else if (hasPobImport) {
        const clsLbl = detectedCls || activeAscName || "PoB2 Build";
        const startKeys = new Set(treeState.allStartKeys);
        let allocCnt = 0;
        if (treeState.mainNodes && treeState.mainNodes.length) {
          allocCnt = tg.countEffectiveMainPassives(
            omen.pobImportState.nodes,
            omen.pobImportState.passiveWeaponSets,
            treeState.mainNodes,
            startKeys
          ).effective;
        } else {
          for (const nk of omen.pobImportState.nodes) { if (!startKeys.has(nk)) allocCnt++; }
        }
        latestStepPct = 100;
        latestStepLabel = `${clsLbl} · ${allocCnt} pts`;
        latestPassiveHint = `${clsLbl} · ${allocCnt} passives (PoB2)`;
      } else {
        const clsLbl = detectedCls || activeAscName || "PoE 2 Character";
        latestStepPct = 0;
        latestStepLabel = `${clsLbl} · Lvl ${omen.state.level || 1}`;
        latestPassiveHint = `${clsLbl} — import a PoB2 code to track passives`;
      }

      const steps = getOrderedSteps();
      const curStep = getCurrentActiveStep();
      const effAllocForComplete = crossClassAscPreview ? 0 : alloc;
      const allComplete = guideDiffNow
        ? (guideDiffNow.remaining.length === 0 && guideDiffNow.totalTarget > 0)
        : (isAsc ? effAllocForComplete >= 8 : (alloc >= mainTargetCnt && mainTargetCnt > 0));
      const curComp = getStepCompletion(curStep, treeState.mode);
      const curPct = guideDiffNow
        ? Math.min(100, Math.round((guideDiffNow.matched.length / Math.max(1, guideDiffNow.totalTarget)) * 100))
        : (allComplete ? 100 : (curStep ? Math.round((curComp.done / curComp.total) * 100) : Math.min(100, Math.round((effAllocForComplete / Math.max(1, isAsc ? 8 : mainTargetCnt)) * 100))));

      if (progLbl) {
        progLbl.textContent = (isAsc && !viewingAscGuide)
          ? `${activeAscName} · Full PoE 2 Atlas`
          : (guideDiffNow
            ? `${guideDiffNow.matched.length} / ${guideDiffNow.totalTarget} guide nodes${curStep ? ` · Step ${curStep.idx}/${steps.length}` : ""}`
            : (allComplete
              ? (isAsc ? `All ${omen.ASC_TREE_STEPS.length || 4} Trials Complete (8/8)` : `Build Route Complete (${mainTargetCnt}/${mainTargetCnt})`)
              : (curStep
                ? `Step ${curStep.idx} of ${steps.length} · ${curComp.done}/${curComp.total} pts`
                : `${alloc} / ${isAsc ? 8 : mainTargetCnt} guide pts`)));
      }
      if (progPct) progPct.textContent = (isAsc && !viewingAscGuide) ? "Atlas" : `${curPct}%`;
      if (progFill) progFill.style.transform = `scaleX(${((isAsc && !viewingAscGuide) ? 1 : (curPct / 100)).toFixed(4)})`;

      if (useGuideSteps) {
        const mainUnspent = Math.max(0, total - mainAlloc);
        if (mainGuideDiff && mainGuideDiff.refunds.length) {
          latestPassiveHint = mainCurStep
            ? `Refund ${mainGuideDiff.refunds.length} off-guide node${mainGuideDiff.refunds.length > 1 ? "s" : ""} → Step ${mainCurStep.idx}: ${mainCurStep.title}`
            : `Refund ${mainGuideDiff.refunds.length} off-guide node${mainGuideDiff.refunds.length > 1 ? "s" : ""} at The Hooded One`;
        } else if (mainAllDone) {
          latestPassiveHint = `All ${mainTargetCnt} core build passives allocated!`;
        } else if (mainCurStep) {
          latestPassiveHint = mainUnspent > 0
            ? `Step ${mainCurStep.idx} (${mainUnspent} pt${mainUnspent > 1 ? "s" : ""}): ${mainCurStep.dir} → ${mainCurStep.title}`
            : `Next (Step ${mainCurStep.idx}): ${mainCurStep.dir} → ${mainCurStep.title}`;
        } else {
          latestPassiveHint = `${guideNameShort} · ${mainAlloc}/${mainTargetCnt} passives`;
        }
      }

      if (!omen.liveTreeData || !treeState.mainNodes.length) {
        dirEl.innerHTML = `<div class="muted">Loading PoE 2 tree...</div>`;
        return;
      }

      // Gate #4 CRITICAL-1 + BUG-3 + BUG-4 + BUG-16: Non-guide ascendancies display their own real notables, fit button & Set Target Build CTA
      if (isAsc && !viewingAscGuide) {
        const ascNodesNow = getActiveTreeNodes();
        const majors = ascNodesNow
          .filter(n => n.kind === "notable" || n.kind === "keystone")
          .sort((a, b) => (a.name || "").localeCompare(b.name || ""));
        const pobSet = (omen.pobImportState && omen.pobImportState.nodes) ? omen.pobImportState.nodes : null;
        let pobAllocAscSpent = 0;
        let pobAllocAscFree = 0;
        if (pobSet) {
          for (const n of ascNodesNow) {
            if (!n || n.kind === "ascStart" || !pobSet.has(n.key)) continue;
            if (n.isFreeAllocate || n.isMultipleChoiceOption) pobAllocAscFree++;
            else pobAllocAscSpent++;
          }
        }
        const guideBaseClsAsc = (omen.activeGuidePack && omen.activeGuidePack.class && omen.activeGuidePack.class.baseClass) || "";
        const ascMismatchHtml = pobMatchesGuide ? renderAscMismatchNoticeHtml("Guide", omen.getActiveGuideAscName(), guideBaseClsAsc) : "";
        dirEl.innerHTML = `
          <div class="step-meta-row">
            <span class="step-kicker">PoE 2 Ascendancy Atlas</span>
            <span class="pill pill-blue">${majors.length} Major Nodes</span>
          </div>
          <div class="step-title">${omen.escHtml(activeAscName)}</div>
          ${ascMismatchHtml}
          <div class="step-benefit">${(pobAllocAscSpent || pobAllocAscFree) ? `<b>${pobAllocAscSpent}</b> spent${pobAllocAscFree ? ` (+${pobAllocAscFree} free)` : ""} Ascendancy node${(pobAllocAscSpent + pobAllocAscFree) === 1 ? "" : "s"} imported from your PoB2 build.` : `Browse all ${ascNodesNow.length} ${omen.escHtml(activeAscName)} passives. Hover any node for exact PoE 2 stats, or click a notable below to jump to it.`}</div>
          <div class="step-actions">
            <button id="heroToggleTargetBoxBtn" class="btn btn-gold-cta" style="flex:1;justify-content:center;" type="button">${omen.targetBuildInputOpen ? "Cancel" : "Set Target Build"}</button>
            <button id="heroShowStepBtn" class="btn" type="button">Fit</button>
          </div>
          ${renderInlineTargetBuildHtml()}
        `;
        const hs = document.getElementById("heroShowStepBtn");
        if (hs) hs.onclick = () => fitNodesInView(getActiveTreeNodes(), 100, true);
        wireInlineTargetBuildUi(dirEl);

        listEl.innerHTML = majors.map((n, idx) => {
          const isAlloc = !!(pobSet && pobSet.has(n.key));
          const effN = getEffectiveNodeMeta(n);
          const preview = (effN.stats && effN.stats[0]) ? effN.stats[0].replace(/\n/g, " ") : "Ascendancy Notable";
          return `<div class="road-row ${isAlloc ? "done" : ""}" tabindex="0" role="button" data-asc-node-key="${omen.escHtml(n.key)}">
            <span class="road-badge num">${isAlloc ? omen.ico("check") : idx + 1}</span>
            <div class="road-info">
              <div class="road-name">${omen.escHtml(effN.name || n.name)}</div>
              <div class="road-dir" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${omen.escHtml(preview)}</div>
            </div>
          </div>`;
        }).join("");
        listEl.querySelectorAll("[data-asc-node-key]").forEach(row => {
          const go = () => {
            const nd = treeState.nodeByKey[row.dataset.ascNodeKey];
            if (nd) flyToNode(nd);
          };
          row.onclick = go;
          row.onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); go(); } };
        });
        renderTreeStats();
        renderPobDiff();
        return;
      }

      const ptsLeftInStep = curStep ? Math.max(0, curComp.total - curComp.done) : 0;
      const attrHintText = (isArcMerc && curStep)
        ? ((curStep.idx === 2 || curStep.idx === 3)
          ? "Attribute travel nodes: pick 7× +5 Strength first → 51 Str, then +5 Dexterity."
          : "Attribute travel nodes: pick +5 Dexterity (or +5 Strength if needed for gear).")
        : "";

      if (guideDiffNow) {
        const gTot = Math.max(1, guideDiffNow.totalTarget || (guideDiffNow.matched.length + guideDiffNow.remaining.length));
        const gPct = Math.min(100, Math.round((guideDiffNow.matched.length / gTot) * 100));
        const guideBaseCls = (omen.activeGuidePack && omen.activeGuidePack.class && omen.activeGuidePack.class.baseClass) || "";
        const guideAscMm = computeAscMismatchInfo(omen.getActiveGuideAscName(), guideBaseCls);
        const refundChipsHtml = guideDiffNow.refunds.length
          ? `<div style="margin-top:6px;font-size:11px;color:#fecaca;"><b>Refund at The Hooded One (${guideDiffNow.refunds.length}):</b></div>
             <div class="refund-list" style="margin-top:4px;">${guideDiffNow.refunds.slice(0, 24).map(nk => {
               const nObj = treeState.nodeByKey[nk];
               const nEff = nObj ? getEffectiveNodeMeta(nObj) : null;
               const nm = (nEff && nEff.name) || (nObj && nObj.name) || (omen.pobImportState && omen.pobImportState.nodeNames && omen.pobImportState.nodeNames[nk]) || `Node #${nk}`;
               return `<button type="button" class="refund-chip" data-gd-key="${omen.escHtml(nk)}" title="Click to locate off-guide node on tree">${omen.escHtml(nm)}</button>`;
             }).join("")}${guideDiffNow.refunds.length > 24 ? `<span class="dim" style="font-size:10px;">+${guideDiffNow.refunds.length - 24} more</span>` : ""}</div>`
          : (guideAscMm && guideAscMm.oldAscAllocCount > 0 && guideAscMm.sameBaseClass
            ? `<div style="margin-top:5px;font-size:11px;color:#fde0a8;">${omen.ico("warn")} Refund <b>${guideAscMm.oldAscAllocCount}</b> ${omen.escHtml(guideAscMm.charAsc)} node${guideAscMm.oldAscAllocCount === 1 ? "" : "s"} at The Hooded One before switching Ascendancy.</div>`
            : `<div style="margin-top:5px;font-size:11px;color:var(--sage-bright);">${omen.ico("check")} Zero off-guide nodes to refund on this tree!</div>`);
        const otherModeHint = guideDiffNow.otherRefundCount > 0
          ? `<div style="margin-top:4px;font-size:10.5px;color:#fca5a5;">Also ${guideDiffNow.otherRefundCount} off-guide node${guideDiffNow.otherRefundCount > 1 ? "s" : ""} on <b>${isAsc ? "Passive Tree" : "Ascendancy"}</b> tab.</div>`
          : "";

        dirEl.innerHTML = `
          <div class="step-meta-row">
            <span class="step-kicker">Guide Diff · ${isAsc ? "Ascendancy" : (curStep ? `Step ${curStep.idx}/${steps.length}` : "Passives")}</span>
            <span class="pill pill-pink num">${gPct}% Match</span>
          </div>
          <div class="step-title">${curStep && curStep.dir ? `<span class="dir-tag">${omen.escHtml(curStep.dir)}</span>` : ""}${omen.escHtml(allComplete ? `${guideNameShort} Complete` : (curStep ? curStep.title : guideNameShort))}</div>
          ${renderTreeStageRowHtml()}
          ${renderAscMismatchNoticeHtml("Guide", omen.getActiveGuideAscName(), guideBaseCls)}
          <div style="display:flex;gap:5px;flex-wrap:wrap;margin:5px 0 3px;">
            <span class="pill pill-amber pill-xs num">${guideDiffNow.matched.length} Matched</span>
            <span class="pill ${guideDiffNow.refunds.length ? "pill-red" : "pill-green"} pill-xs num">${guideDiffNow.refunds.length} Refund</span>
            <span class="pill pill-pink pill-xs num">${guideDiffNow.remaining.length} Remaining</span>
            ${attrMismatches.length ? `<button type="button" class="pill pill-attr-swap pill-xs num attr-swap-cycle-btn" title="Click to fly to each mismatched Attribute travel node">${attrMismatches.length} Attr Swap${attrMismatches.length === 1 ? "" : "s"}</button>` : ""}
          </div>
          ${renderGuidedNextHeroBtnHtml(guideDiffNow.guided)}
          ${!allComplete && curStep && curStep.benefit ? `<div class="step-benefit">${omen.escHtml(curStep.benefit)}</div>` : ""}
          ${!allComplete && curStep && curStep.hint ? `<div class="step-hint">${omen.escHtml(curStep.hint)}</div>` : ""}
          ${refundChipsHtml}
          ${renderAttrSwapBlockHtml()}
          ${renderVariantMismatchBlockHtml()}
          ${otherModeHint}
          <div class="step-actions" style="margin-top:8px;">
            <button id="heroShowStepBtn" class="btn btn-primary" style="flex:1;" type="button">${(allComplete || !curStep) ? "Fit Tree" : `Focus Step ${curStep.idx}`}</button>
            <button id="heroFitGuideBtn" class="btn" type="button">Fit All</button>
            <button id="heroToggleTargetBoxBtn" class="btn btn-ghost" type="button" title="Compare against a different PoB2 URL or import another .guide.json">${omen.targetBuildInputOpen ? "Cancel" : "Compare"}</button>
          </div>
          ${renderInlineTargetBuildHtml()}
        `;
        const hs = document.getElementById("heroShowStepBtn");
        if (hs) hs.onclick = () => ((allComplete || !curStep) ? fitBuildNodes(true) : focusStep(curStep, true));
        const hf = document.getElementById("heroFitGuideBtn");
        if (hf) hf.onclick = () => fitBuildNodes(true);
        dirEl.querySelectorAll("[data-gd-key]").forEach(btn => {
          btn.onclick = () => {
            const nd = treeState.nodeByKey[btn.dataset.gdKey];
            if (nd) flyToNode(nd);
            else omen.showToast(`"${btn.textContent}" — search in PoE 2's passive tree.`);
          };
        });
        wireGuidedNextButtons(dirEl);
        wireTreeTargetIntelControls(dirEl);
        wireInlineTargetBuildUi(dirEl);
      } else if (curStep) {
        dirEl.innerHTML = `
          <div class="step-meta-row">
            <span class="step-kicker">${crossClassAscPreview ? "Guide Overlay · " : ""}Step ${curStep.idx} of ${steps.length} · Points ${curStep.start}–${curStep.end}</span>
            <span class="pill ${allComplete ? "pill-green" : "pill-blue"}">${allComplete ? "Complete" : omen.escHtml(curStep.lvl)}</span>
          </div>
          <div class="step-title"><span class="dir-tag">${omen.escHtml(curStep.dir)}</span>${omen.escHtml(curStep.title)}</div>
          ${renderTreeStageRowHtml()}
          ${renderAscMismatchNoticeHtml("Guide", omen.getActiveGuideAscName(), (omen.activeGuidePack && omen.activeGuidePack.class && omen.activeGuidePack.class.baseClass) || "")}
          ${renderGuidedNextHeroBtnHtml(frameCtxForDir && frameCtxForDir.guided)}
          <div class="step-benefit">${omen.escHtml(curStep.benefit)}</div>
          <div class="step-hint">${omen.escHtml(curStep.hint)}</div>
          ${(curStep.hasAttr && attrHintText) ? `<div class="step-attr">${omen.escHtml(attrHintText)}</div>` : ""}
          <div class="step-actions">
            ${crossClassAscPreview
              ? `<button id="heroShowStepBtn" class="btn btn-primary" style="flex:1;" type="button">Focus Trial ${curStep.idx}</button><button id="heroFitGuideBtn" class="btn" type="button">Fit All</button>`
              : `<button id="heroMarkStepBtn" class="btn btn-primary" style="flex:1;" type="button" ${allComplete ? "disabled" : ""}>${allComplete ? "All Steps Complete" : `Mark Step ${curStep.idx} Done (${ptsLeftInStep} pt${ptsLeftInStep === 1 ? "" : "s"})`}</button><button id="heroShowStepBtn" class="btn" type="button">Focus</button>`}
          </div>
        `;

        const hs = document.getElementById("heroShowStepBtn");
        if (hs) hs.onclick = () => focusStep(curStep, true);
        const hf = document.getElementById("heroFitGuideBtn");
        if (hf) hf.onclick = () => fitBuildNodes(true);
        const hm = document.getElementById("heroMarkStepBtn");
        if (hm && !allComplete) hm.onclick = () => markStepDone(curStep);
        wireGuidedNextButtons(dirEl);
        wireTreeTargetIntelControls(dirEl);
      } else {
        dirEl.innerHTML = `
          <div class="step-meta-row">
            <span class="step-kicker">${omen.escHtml(guideNameShort)}</span>
            <span class="pill pill-blue num">${alloc} / ${isAsc ? 8 : mainTargetCnt} pts</span>
          </div>
          <div class="step-title">${omen.escHtml(allComplete ? "Guide Tree Complete" : "Guide Passive Overlay")}</div>
          ${renderTreeStageRowHtml()}
          ${renderAscMismatchNoticeHtml("Guide", omen.getActiveGuideAscName(), (omen.activeGuidePack && omen.activeGuidePack.class && omen.activeGuidePack.class.baseClass) || "")}
          ${renderGuidedNextHeroBtnHtml(frameCtxForDir && frameCtxForDir.guided)}
          <div class="step-benefit">Follow the highlighted guide nodes directly on the tree, or import your live PoB2 build to diff matched &amp; remaining nodes.</div>
          <div class="step-actions">
            <button id="heroShowStepBtn" class="btn btn-primary" style="flex:1;" type="button">Fit Guide Tree</button>
          </div>
        `;
        const hs = document.getElementById("heroShowStepBtn");
        if (hs) hs.onclick = () => fitBuildNodes(true);
        wireGuidedNextButtons(dirEl);
        wireTreeTargetIntelControls(dirEl);
      }

      if (steps.length) {
        listEl.innerHTML = steps.map(s => {
          const comp = getStepCompletion(s, treeState.mode);
          const done = comp.complete;
          const partial = !done && comp.done > 0;
          const isCur = !allComplete && curStep && s.idx === curStep.idx;
          const isFoc = treeState.focusedStepIdx === s.idx;
          const badgeTitle = guideDiffNow
            ? `Click to focus Step ${s.idx} (${comp.done}/${comp.total} matched on your imported tree)`
            : `Click to toggle Step ${s.idx} done/undone independently`;
          return `<div class="road-row ${done ? "done" : ""} ${isCur ? "current" : ""} ${isFoc ? "focused" : ""}" data-step-idx="${s.idx}">
            <button class="road-badge road-toggle num" type="button" data-toggle-step="${s.idx}" title="${omen.escHtml(badgeTitle)}">${done ? omen.ico("check") : s.idx}</button>
            <div class="road-info">
              <div class="road-name">${omen.escHtml(s.title)}</div>
              <div class="road-dir">${omen.escHtml(s.dir)} · ${omen.escHtml(s.lvl)}${partial ? ` · ${comp.done}/${comp.total}` : ""}</div>
            </div>
            <div class="road-pts">${s.start}–${s.end}</div>
          </div>`;
        }).join("");
      } else {
        const guideMajors = getActiveTreeNodes()
          .filter(n => n.build && (isAsc ? n.build.isAsc : !n.build.isAsc) && (n.kind === "notable" || n.kind === "keystone"))
          .sort((a, b) => (a.build.order || 999) - (b.build.order || 999));
        const pobSet = (omen.pobImportState && omen.pobImportState.nodes) ? omen.pobImportState.nodes : null;
        listEl.innerHTML = guideMajors.length ? guideMajors.map((n, idx) => {
          const isDone = pobSet ? pobSet.has(n.key) : omen.getAllocatedOrderSet().has(n.build.order);
          const effN = getEffectiveNodeMeta(n);
          const preview = (effN.stats && effN.stats[0]) ? effN.stats[0].replace(/\n/g, " ") : (n.kind === "keystone" ? "Keystone" : "Notable");
          return `<div class="road-row ${isDone ? "done" : ""}" tabindex="0" role="button" data-guide-node-key="${omen.escHtml(n.key)}">
            <span class="road-badge num">${isDone ? omen.ico("check") : idx + 1}</span>
            <div class="road-info">
              <div class="road-name">${omen.escHtml(effN.name || n.name)}</div>
              <div class="road-dir" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${omen.escHtml(preview)}</div>
            </div>
          </div>`;
        }).join("") : `<div class="muted" style="font-size:11.5px;padding:6px 2px;">No step groups defined in this guide pack — click any highlighted node on the tree to inspect or allocate.</div>`;
        listEl.querySelectorAll("[data-guide-node-key]").forEach(row => {
          const go = () => {
            const nd = treeState.nodeByKey[row.dataset.guideNodeKey];
            if (nd) flyToNode(nd);
          };
          row.onclick = go;
          row.onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); go(); } };
        });
      }

      listEl.querySelectorAll(".road-toggle").forEach(btn => {
        btn.onclick = (ev) => {
          ev.stopPropagation();
          const st = steps.find(s => s.idx === Number(btn.dataset.toggleStep));
          if (!st) return;
          if (guideDiffNow || crossClassAscPreview) focusStep(st, true);
          else toggleStepAllocated(st);
        };
      });

      listEl.querySelectorAll(".road-row[data-step-idx]").forEach(row => {
        row.onclick = () => {
          const st = steps.find(s => s.idx === Number(row.dataset.stepIdx));
          if (st) focusStep(st, true);
        };
        row.onmouseenter = () => {
          hoveredRoadmapStepIdx = Number(row.dataset.stepIdx);
          renderTreeStats();
        };
        row.onmouseleave = () => {
          hoveredRoadmapStepIdx = null;
          renderTreeStats();
        };
      });

      renderTreeStats();
      renderPobDiff();
    }

    // =========================================================================
    // LIVE PASSIVE TREE STAT TOTALS + HOVER DELTAS + POB2 TREE DIFF
    // =========================================================================
    function tallyNodesStats(nodeList) {
      return tg.tallyNodesStats(nodeList, (n) => getEffectiveNodeMeta(n).stats);
    }

    function getAllocatedNodeList() {
      if (!omen.liveTreeData) return [];
      if (omen.pobImportState && omen.pobImportState.nodes && omen.pobImportState.nodes.size > 0) {
        return omen.liveTreeData.nodes.filter(n => omen.pobImportState.nodes.has(n.key));
      }
      if (!omen.hasActiveTreeGuide()) {
        const fSet = omen.getFreeformNodeSet();
        return fSet.size ? omen.liveTreeData.nodes.filter(n => fSet.has(String(n.key))) : [];
      }
      const allocSet = omen.getAllocatedOrderSet();
      const ascAlloc = omen.state.ascAllocatedCount || 0;
      return omen.liveTreeData.nodes.filter(n =>
        n.build && (
          (n.build.isAsc && n.build.order <= ascAlloc) ||
          (!n.build.isAsc && n.build.weaponSet === 0 && allocSet.has(n.build.order))
        )
      );
    }

    function computeCurrentTreeStats() {
      return tallyNodesStats(getAllocatedNodeList());
    }

    function renderTreeStats() {
      const grid = document.getElementById("treeStatsGrid");
      const bisEl = document.getElementById("bisAnointStrip");
      if (!grid || !omen.liveTreeData) return;

      const base = computeCurrentTreeStats();
      let delta = null;
      if (hoveredRoadmapStepIdx && treeState.mode === "main") {
        const step = omen.MAIN_TREE_STEPS.find(s => s.idx === hoveredRoadmapStepIdx);
        const allocSet = omen.getAllocatedOrderSet();
        if (step && !getStepCompletion(step, "main").complete) {
          const futureNodes = treeState.mainNodes.filter(n =>
            n.build && !n.build.isAsc && n.build.weaponSet === 0 &&
            !allocSet.has(n.build.order) && n.build.order >= step.start && n.build.order <= step.end
          );
          delta = tallyNodesStats(futureNodes);
        }
      }
      const dTag = (v, suf = "%") => (delta && v > 0) ? `<span class="tstat-delta">+${v}${suf}</span>` : "";
      const speedTot = base.attackSpeed + base.skillSpeed;
      const speedDelta = delta ? (delta.attackSpeed + delta.skillSpeed) : 0;

      if (!omen.isArcMercBuild()) {
        const dmgTot = base.spellDmg + base.crossbowDmg + base.genericDmg;
        const dmgDelta = delta ? (delta.spellDmg + delta.crossbowDmg + delta.genericDmg) : 0;
        const spdAll = base.attackSpeed + base.castSpeed + base.skillSpeed;
        const spdAllDelta = delta ? (delta.attackSpeed + delta.castSpeed + delta.skillSpeed) : 0;
        const defStr = [
          base.energyShield ? `+${base.energyShield}% ES` : "",
          base.armourEva ? `+${base.armourEva}% AR/EV` : "",
          base.blockChance ? `+${base.blockChance}% Block` : ""
        ].filter(Boolean).join(" · ") || "—";
        const defDeltaHtml = delta ? [
          dTag(delta.energyShield, "% ES"),
          dTag(delta.armourEva, "% AR/EV"),
          dTag(delta.blockChance, "% Blk")
        ].filter(Boolean).join("") : "";
        const lifeStr = [
          base.maxLifePct ? `+${base.maxLifePct}%` : "",
          base.flatLife ? `+${base.flatLife}` : ""
        ].filter(Boolean).join(" ") || "0";
        grid.innerHTML = `
          <div class="tstat-row"><span class="tstat-lbl">Offense / Spell &amp; Attack Dmg</span><span class="tstat-val">+${dmgTot}%${dTag(dmgDelta)}</span></div>
          <div class="tstat-row"><span class="tstat-lbl">Attack / Cast / Skill Speed</span><span class="tstat-val">+${spdAll}%${dTag(spdAllDelta)}</span></div>
          <div class="tstat-row"><span class="tstat-lbl">Crit Chance · Crit Bonus</span><span class="tstat-val">+${base.critChance}%${dTag(delta ? delta.critChance : 0)} · +${base.critBonus}%${dTag(delta ? delta.critBonus : 0)}</span></div>
          <div class="tstat-row"><span class="tstat-lbl">Defenses (ES / AR / EV / Block)</span><span class="tstat-val">${defStr}${defDeltaHtml}</span></div>
          <div class="tstat-row"><span class="tstat-lbl">Life · Move Speed</span><span class="tstat-val">${lifeStr}${dTag(delta ? delta.maxLifePct : 0)} · +${base.moveSpeed}% MS${dTag(delta ? delta.moveSpeed : 0)}</span></div>
          <div class="tstat-row"><span class="tstat-lbl">Res · Pen · Attributes</span><span class="tstat-val">+${base.eleRes}%${dTag(delta ? delta.eleRes : 0)} · ${base.elePen}%${dTag(delta ? delta.elePen : 0)} · +${base.attrPoints}${dTag(delta ? delta.attrPoints : 0, "")}</span></div>
        `;
      } else {
        grid.innerHTML = `
          <div class="tstat-row"><span class="tstat-lbl">Attack / Skill Speed</span><span class="tstat-val">+${speedTot}%${dTag(speedDelta)}</span></div>
          <div class="tstat-row"><span class="tstat-lbl">Crossbow Reload</span><span class="tstat-val">+${base.reloadSpeed}%${dTag(delta ? delta.reloadSpeed : 0)}</span></div>
          <div class="tstat-row"><span class="tstat-lbl">Crossbow / Ele Dmg</span><span class="tstat-val">+${base.crossbowDmg}%${dTag(delta ? delta.crossbowDmg : 0)}</span></div>
          <div class="tstat-row"><span class="tstat-lbl">Move / Strafe Speed</span><span class="tstat-val">+${base.moveSpeed}%${base.movePenaltyRed ? ` · -${base.movePenaltyRed}%` : ""}${dTag(delta ? delta.moveSpeed : 0)}</span></div>
          <div class="tstat-row"><span class="tstat-lbl">Armour &amp; Evasion</span><span class="tstat-val">+${base.armourEva}%${dTag(delta ? delta.armourEva : 0)}</span></div>
          <div class="tstat-row"><span class="tstat-lbl">Ele Pen · Attributes</span><span class="tstat-val">${base.elePen}% · +${base.attrPoints}${dTag(delta ? delta.attrPoints : 0, "")}</span></div>
        `;
      }

      if (bisEl) {
        const effLvl = Number((omen.pobSheet && omen.pobSheet.level) || omen.state.level || 1);
        const tIntel = omen.getActiveTargetIntel();
        const tgtAnointName = tIntel.targetAnoint || "";
        if (effLvl < 40 && !tgtAnointName) {
          bisEl.style.display = "none";
        } else {
          bisEl.style.display = "block";
          const icons = window.ICONS || window.ARC_ICONS || {};
          const amuletIco = icons.amulet || "";
          const mode = omen.state.advisorMode || "balanced";
          const sig = `${omen.getPobSyncSig()}|${mode}`;
          if (omen.state.activeTab === "tree" && omen.isLocalBridge && omen.pobEngineStatus && omen.pobEngineStatus.ready) {
            ensureTreeTopAnoint(false);
          }

          const cachedTreeAdv = (treeTopAnointCache && treeTopAnointCache.sig === sig && treeTopAnointCache.advisor)
            ? treeTopAnointCache.advisor : null;
          const cachedTreeRecs = (cachedTreeAdv && Array.isArray(cachedTreeAdv.recommendations) && cachedTreeAdv.recommendations.length)
            ? cachedTreeAdv.recommendations : null;
          const sharedAnointAdv = (omen.pobAnointAdvisor && omen.pobAnointAdvisorKey.startsWith(`${(omen.pobEngineStatus && omen.pobEngineStatus.stateHash) || "init"}|`))
            ? omen.pobAnointAdvisor : null;
          const advRecs = (!cachedTreeRecs && sharedAnointAdv && Array.isArray(sharedAnointAdv.recommendations) && sharedAnointAdv.recommendations.length)
            ? sharedAnointAdv.recommendations : null;
          const anointAdvObj = cachedTreeAdv || sharedAnointAdv || null;
          const liveRecs = cachedTreeRecs || advRecs;
          const liveTop = liveRecs && liveRecs[0] && liveRecs[0].name ? liveRecs[0] : null;
          const amuletLockReasonTxt = (anointAdvObj && anointAdvObj.amuletLocked)
            ? String(anointAdvObj.amuletLockReason || "Amulet Locked").trim()
            : "";
          const amuletLockedHtml = amuletLockReasonTxt
            ? `<div class="omen-anoint-lock-warn" title="${omen.escHtml(amuletLockReasonTxt)}"><span class="pill pill-red pill-xs">${omen.ico("warn")} ${omen.escHtml(amuletLockReasonTxt)}</span></div>`
            : "";

          let targetAnointBlockHtml = "";
          const tgtAnointInfo = tgtAnointName ? omen.lookupAnointNodeByName(tgtAnointName) : null;
          if (tgtAnointName) {
            const packFallbackOils = (omen.activeGuidePack && omen.activeGuidePack.tree && omen.activeGuidePack.tree.bisAnoint && omen.activeGuidePack.tree.bisAnoint.name && omen.activeGuidePack.tree.bisAnoint.name.toLowerCase() === tgtAnointName.toLowerCase() && Array.isArray(omen.activeGuidePack.tree.bisAnoint.oils))
              ? omen.activeGuidePack.tree.bisAnoint.oils : [];
            const tgtOils = (tgtAnointInfo && tgtAnointInfo.recipe.length) ? tgtAnointInfo.recipe : packFallbackOils;
            const eqAnoint = omen.getEquippedAmuletAnoint();
            const isMatchedAnoint = Boolean(eqAnoint && eqAnoint.toLowerCase() === tgtAnointName.toLowerCase());
            const tgtChips = tgtOils.slice(0, 3).map(omen.renderEmotionChipHtml).join("");
            const tgtStatLine = (tgtAnointInfo && tgtAnointInfo.stats.length) ? tgtAnointInfo.stats.slice(0, 2).join(" · ") : "";
            targetAnointBlockHtml = `
              <div class="target-anoint-mini">
                <div class="omen-anoint-hdr" style="align-items:flex-start;">
                  <div style="min-width:0;flex:1;">
                    <div class="target-anoint-eyebrow">Target Anoint</div>
                    <span class="omen-anoint-title-row" style="min-width:0;">${amuletIco}<span class="anoint-name" title="${omen.escHtml(tgtAnointName)}">${omen.escHtml(tgtAnointName)}</span></span>
                  </div>
                  <span class="pill ${isMatchedAnoint ? "pill-green" : "pill-pink"} pill-xs" style="flex-shrink:0;margin-top:2px;">${isMatchedAnoint ? `${omen.ico("check")} Matched` : "Target"}</span>
                </div>
                ${tgtStatLine ? `<div class="omen-anoint-stats" title="${omen.escHtml(tgtStatLine)}">${omen.escHtml(tgtStatLine)}</div>` : ""}
                ${tgtChips ? `<div class="omen-emotion-chips">${tgtChips}</div>` : ""}
                ${tgtAnointInfo && tgtAnointInfo.node ? `<div style="display:flex;justify-content:flex-end;"><button type="button" class="btn btn-sm btn-ghost locate-target-anoint-btn" data-anoint-key="${omen.escHtml(tgtAnointInfo.key)}" style="font-size:10px;padding:1px 6px;">Locate on Tree ↗</button></div>` : ""}
              </div>
            `;
          }

          if (liveTop) {
            const dpsPct = Number(liveTop.clearDpsPct || 0);
            const ehpPct = Number(liveTop.ehpPct || 0);
            const gainParts = [];
            if (Math.abs(dpsPct) >= 0.05) gainParts.push(`${omen.fmtPobPct(dpsPct)} DPS`);
            if (Math.abs(ehpPct) >= 0.1) gainParts.push(`${omen.fmtPobPct(ehpPct)} eHP`);
            const gainBadge = gainParts.length ? gainParts.join(" · ") : "PoB2 #1";
            const statLine = Array.isArray(liveTop.stats) ? liveTop.stats.filter(Boolean).join(" · ") : "";
            const warnTxt = omen.isAnointManaWarning(liveTop);
            const chipsHtml = (liveTop.recipe || []).slice(0, 3).map(omen.renderEmotionChipHtml).join("");
            bisEl.innerHTML = `
              <div class="omen-anoint-inner" title="${omen.escHtml((statLine || liveTop.name) + (amuletLockReasonTxt ? " · " + amuletLockReasonTxt : "") + (warnTxt ? " · " + warnTxt : "") + " — Click to compare all PoB2 Amulet Anoints")}">
                ${targetAnointBlockHtml}
                ${amuletLockedHtml}
                <div class="omen-anoint-hdr">
                  <span class="omen-anoint-title-row" style="min-width:0;">${amuletIco}<span class="anoint-name" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${omen.escHtml(liveTop.name)}</span></span>
                  <span class="omen-anoint-gain num">${omen.escHtml(gainBadge)}</span>
                </div>
                ${statLine ? `<div class="omen-anoint-stats" title="${omen.escHtml(statLine)}">${omen.escHtml(statLine)}</div>` : ""}
                ${chipsHtml ? `<div class="omen-emotion-chips">${chipsHtml}</div>` : ""}
                <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;margin-top:2px;font-size:10px;">
                  <span class="dim" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${warnTxt ? `<span style="color:#dfa04b;">${omen.ico("warn")} Mana note</span>` : "Live PoB2 #1 Anoint"}</span>
                  <span class="omen-anoint-compare">Compare All ↗</span>
                </div>
              </div>
            `;
          } else if (amuletLockedHtml) {
            bisEl.innerHTML = `
              <div class="omen-anoint-inner" title="${omen.escHtml(amuletLockReasonTxt)} — Click to open Runes &amp; Anoints Advisor">
                ${targetAnointBlockHtml}
                <div class="omen-anoint-hdr">
                  <span class="omen-anoint-title-row">${amuletIco}<span class="anoint-name">Amulet Anoint</span></span>
                  <span class="omen-anoint-compare">Compare All ↗</span>
                </div>
                ${amuletLockedHtml}
              </div>
            `;
          } else if (treeTopAnointLoadingSig === sig) {
            bisEl.innerHTML = `
              <div class="omen-anoint-inner" aria-busy="true">
                ${targetAnointBlockHtml}
                <div class="omen-anoint-hdr">
                  <span class="omen-anoint-title-row">${amuletIco}<span class="anoint-name">Ranking Amulet Anoints…</span></span>
                  <span class="omen-anoint-kicker">PoB2</span>
                </div>
                <div class="omen-skeleton" style="height:12px;width:88%;border-radius:4px;"></div>
                <div style="display:flex;gap:5px;">
                  <div class="omen-skeleton" style="height:22px;flex:1;border-radius:6px;"></div>
                  <div class="omen-skeleton" style="height:22px;flex:1;border-radius:6px;"></div>
                  <div class="omen-skeleton" style="height:22px;flex:1;border-radius:6px;"></div>
                </div>
                <div style="display:flex;align-items:center;justify-content:space-between;font-size:10px;">
                  <span class="dim">Simulating live DPS gain</span>
                  <span class="omen-anoint-compare">Compare All ↗</span>
                </div>
              </div>
            `;
          } else if (targetAnointBlockHtml) {
            bisEl.innerHTML = `
              <div class="omen-anoint-inner">
                ${targetAnointBlockHtml}
                <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;font-size:10px;">
                  <span class="dim">From ${omen.escHtml(tIntel.sourceLabel || "Target Amulet")}</span>
                  <span class="omen-anoint-compare">Compare All ↗</span>
                </div>
              </div>
            `;
          } else {
            const packAnoint = omen.activeGuidePack && omen.activeGuidePack.tree && omen.activeGuidePack.tree.bisAnoint && omen.activeGuidePack.tree.bisAnoint.name
              ? omen.activeGuidePack.tree.bisAnoint : null;
            if (packAnoint || omen.isArcMercBuild()) {
              const bis = packAnoint
                ? { name: packAnoint.name, recipe: packAnoint.oils || [], stats: packAnoint.stats || (packAnoint.note ? [packAnoint.note] : []) }
                : ((omen.liveTreeData && omen.liveTreeData.bisAnoint && omen.liveTreeData.bisAnoint.name)
                  ? omen.liveTreeData.bisAnoint
                  : { name: "Grace of the Ancestors", recipe: ["Melancholy", "Envy", "Fear"], stats: ["10% increased Attack Speed", "Every Rage also grants 1% increased Evasion Rating"] });
              const statLine = Array.isArray(bis.stats) ? bis.stats.filter(Boolean).join(" · ") : "";
              const chipsHtml = (bis.recipe || []).slice(0, 3).map(omen.renderEmotionChipHtml).join("");
              bisEl.innerHTML = `
                <div class="omen-anoint-inner" title="${omen.escHtml((statLine || bis.name) + " — Click to rank live PoB2 Amulet Anoints")}">
                  <div class="omen-anoint-hdr">
                    <span class="omen-anoint-title-row" style="min-width:0;">${amuletIco}<span class="anoint-name" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${omen.escHtml(bis.name)}</span></span>
                    <span class="omen-anoint-kicker" style="padding:2px 7px;border-radius:99px;border:1px solid rgba(200,158,79,0.34);background:rgba(200,158,79,0.12);white-space:nowrap;flex-shrink:0;">Guide Anoint</span>
                  </div>
                  ${statLine ? `<div class="omen-anoint-stats" title="${omen.escHtml(statLine)}">${omen.escHtml(statLine)}</div>` : ""}
                  ${chipsHtml ? `<div class="omen-emotion-chips">${chipsHtml}</div>` : ""}
                  <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;margin-top:2px;font-size:10px;">
                    <span class="dim">Guide fallback (PoB2 offline)</span>
                    <span class="omen-anoint-compare">Compare All ↗</span>
                  </div>
                </div>
              `;
            } else {
              bisEl.innerHTML = `
                <div class="omen-anoint-inner">
                  <div class="omen-anoint-hdr">
                    <span class="omen-anoint-title-row">${amuletIco}<span class="anoint-name">Amulet Anoint</span></span>
                    <span class="omen-anoint-compare">Compare All ↗</span>
                  </div>
                  <div class="dim" style="font-size:10.5px;">Open Runes &amp; Anoints Advisor to rank Distilled Emotion notables in PoB2.</div>
                </div>
              `;
            }
          }

          const locBtn = bisEl.querySelector(".locate-target-anoint-btn");
          if (locBtn) {
            locBtn.onclick = (ev) => {
              ev.stopPropagation();
              const nd = treeState.nodeByKey[locBtn.dataset.anointKey];
              if (nd) flyToNode(nd);
            };
          }
        }
      }
    }

    // =========================================================================
    // INLINE TARGET BUILD UI & POB2 DIFF OVERLAY
    // =========================================================================
    function renderInlineTargetBuildHtml() {
      if (!omen.targetBuildInputOpen) return "";
      return `
        <div class="target-build-box">
          <div style="font-size:11px;color:#ecc4d7;font-weight:600;">Compare your tree against a Guide Pack or Target Build</div>
          <input id="inlineTargetBuildInput" class="target-build-input" type="text" placeholder="Paste pobb.in, poe.ninja, maxroll.gg, PoB2 code, or .guide.json…" autocomplete="off" spellcheck="false" ${omen.targetBuildBusy ? "disabled" : ""} />
          ${omen.targetBuildError ? `<div style="font-size:10.5px;color:#fca5a5;">${omen.escHtml(omen.targetBuildError)}</div>` : ""}
          <div style="display:flex;gap:6px;flex-wrap:wrap;">
            <button id="inlineTargetApplyBtn" class="btn btn-sm btn-brass" style="flex:1;justify-content:center;" type="button" ${omen.targetBuildBusy ? "disabled" : ""}>${omen.targetBuildBusy ? "Loading…" : "Apply Target"}</button>
            <button id="inlineTargetBrowseStartersBtn" class="btn btn-sm" type="button" title="Browse curated PoE 2 1.0 starter builds across all 10 classes" ${omen.targetBuildBusy ? "disabled" : ""}>Starters</button>
            <button id="inlineTargetImportGuideBtn" class="btn btn-sm" type="button" title="Load a *.guide.json build guide pack" ${omen.targetBuildBusy ? "disabled" : ""}>.guide.json</button>
            <button id="inlineTargetCancelBtn" class="btn btn-sm btn-ghost" type="button" ${omen.targetBuildBusy ? "disabled" : ""}>Close</button>
          </div>
        </div>
      `;
    }

    function wireInlineTargetBuildUi(rootEl) {
      if (!rootEl) return;
      const tog = rootEl.querySelector("#heroToggleTargetBoxBtn");
      if (tog) {
        tog.onclick = () => {
          omen.targetBuildInputOpen = !omen.targetBuildInputOpen;
          omen.targetBuildError = "";
          lastTreeDirectiveSig = "";
          updateTreeDirective(true);
          if (omen.targetBuildInputOpen) {
            setTimeout(() => {
              const inp = document.getElementById("inlineTargetBuildInput");
              if (inp) inp.focus();
            }, 20);
          }
        };
      }
      const cancelBtn = rootEl.querySelector("#inlineTargetCancelBtn");
      if (cancelBtn) {
        cancelBtn.onclick = () => {
          omen.targetBuildInputOpen = false;
          omen.targetBuildError = "";
          lastTreeDirectiveSig = "";
          updateTreeDirective(true);
        };
      }
      const impGuideInline = rootEl.querySelector("#inlineTargetImportGuideBtn");
      if (impGuideInline) {
        impGuideInline.onclick = () => {
          const gpFile = document.getElementById("guidePackFileInput");
          if (gpFile) {
            omen.targetBuildInputOpen = false;
            gpFile.value = "";
            gpFile.click();
          }
        };
      }
      const brwStInline = rootEl.querySelector("#inlineTargetBrowseStartersBtn");
      if (brwStInline) {
        brwStInline.onclick = () => {
          omen.targetBuildInputOpen = false;
          omen.openStarterBrowser({
            className: omen.hasLoadedCharacter()
              ? omen.getActiveClassLabel()
              : ((omen.state && omen.state.onboardingClass) || "All")
          });
        };
      }
      const inp = rootEl.querySelector("#inlineTargetBuildInput");
      const applyBtn = rootEl.querySelector("#inlineTargetApplyBtn");
      const runApply = () => {
        const val = inp ? inp.value.trim() : "";
        if (!val) {
          omen.targetBuildError = "Paste a PoB2 code, build URL, or .guide.json first.";
          lastTreeDirectiveSig = "";
          updateTreeDirective(true);
          return;
        }
        omen.submitTargetBuild(val);
      };
      if (applyBtn) applyBtn.onclick = runApply;
      if (inp) {
        inp.onkeydown = (ev) => {
          if (ev.key === "Enter") { ev.preventDefault(); runApply(); }
          else if (ev.key === "Escape") {
            omen.targetBuildInputOpen = false;
            omen.targetBuildError = "";
            lastTreeDirectiveSig = "";
            updateTreeDirective(true);
          }
        };
      }
    }

    function renderPobDiff() {
      const sumEl = document.getElementById("pobDiffSummary");
      const clrBtn = document.getElementById("clearPobDiffBtn");
      const refLeg = document.getElementById("refundLegendSpan");
      const attrLeg = document.getElementById("attrSwapLegendSpan");
      const canvasPill = document.getElementById("canvasPobDiffPill");
      const attrMismatches = computeTargetAttrMismatches(treeState.mode);
      if (attrLeg) attrLeg.style.display = attrMismatches.length ? "inline" : "none";

      const wireRefundChips = (container) => {
        if (!container) return;
        container.querySelectorAll(".refund-chip").forEach(ch => {
          ch.onclick = () => {
            const target = treeState.nodeByKey[ch.dataset.refundKey];
            if (target) flyToNode(target);
            else omen.showToast(`${ch.textContent} is outside the visible sector — search it in PoE 2's passive search bar.`);
          };
        });
        container.querySelectorAll(".attr-swap-chip").forEach(ch => {
          ch.onclick = () => {
            const target = treeState.nodeByKey[ch.dataset.attrSwapKey];
            if (target) flyToNode(target);
            else omen.showToast(`Attribute travel node #${ch.dataset.attrSwapKey}`);
          };
        });
      };
      const attrSwapChipsHtml = attrMismatches.map(am =>
        `<button type="button" class="attr-swap-chip" data-attr-swap-key="${omen.escHtml(am.key)}" title="Swap ${omen.escHtml(am.myAttr)} to ${omen.escHtml(am.targetAttr)}">${omen.escHtml(omen.shortAttrCode(am.myAttr))} → ${omen.escHtml(omen.shortAttrCode(am.targetAttr))}</button>`
      ).join("");

      // v7.0.2 Universal Target Build Diff pill & legend (works for EVERY class!)
      if (omen.hasCustomTargetBuild()) {
        const td = computeUniversalTargetDiff();
        if (refLeg) refLeg.style.display = td.refunds.length ? "inline" : "none";
        const refundChips = td.refunds.map(nk => {
          const nObj = treeState.nodeByKey[nk];
          const nm = (nObj && getEffectiveNodeMeta(nObj).name) || (omen.pobImportState && omen.pobImportState.nodeNames && omen.pobImportState.nodeNames[nk]) || `Node #${nk}`;
          return `<button type="button" class="refund-chip" data-refund-key="${omen.escHtml(nk)}" title="${nObj ? "Click to locate on tree" : "Off-sector node"}">${omen.escHtml(nm)}</button>`;
        }).join("");
        const tdGuidedSum = getGuidedNextSummary(td.guided);
        const jumpTargetKey = td.refunds[0] || (tdGuidedSum ? tdGuidedSum.nextNode.key : "") || td.remaining[0] || "";
        if (canvasPill) {
          if (canvasDiffDismissed) {
            canvasPill.style.display = "none";
          } else {
            canvasPill.style.display = "block";
            canvasPill.innerHTML = `
              <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
                <span class="pill pill-pink pill-xs">Target Diff</span>
                <span class="num" style="color:var(--gold-bright);">${td.matched.length} matched</span>
                <span class="pill ${td.refunds.length ? "pill-red" : "pill-green"} pill-xs num">${td.refunds.length} refund</span>
                ${attrMismatches.length ? `<button type="button" id="canvasDiffAttrSwapBtn" class="pill pill-attr-swap pill-xs num" title="Click to fly to each mismatched Attribute travel node">${attrMismatches.length} Attr Swap${attrMismatches.length === 1 ? "" : "s"}</button>` : ""}
                <span class="num" style="color:#ecc4d7;">${td.remaining.length} left</span>
                ${td.refunds.length ? `<button type="button" id="canvasDiffJumpBtn" class="btn btn-sm btn-ghost" style="padding:1px 6px;font-size:10px;" title="Jump to next Refund node">Refund</button>` : (!tdGuidedSum && jumpTargetKey ? `<button type="button" id="canvasDiffJumpBtn" class="btn btn-sm btn-ghost" style="padding:1px 6px;font-size:10px;" title="Jump to next Target node">Jump</button>` : "")}
                <button type="button" id="canvasDiffDismissBtn" class="btn btn-icon btn-ghost" style="width:20px;height:20px;font-size:12px;flex-shrink:0;margin-left:auto;" title="Hide compact counter">×</button>
              </div>
              ${tdGuidedSum ? `<div style="margin-top:5px;"><button type="button" id="canvasDiffNextFlyBtn" class="canvas-next-fly-btn" title="${omen.escHtml(tdGuidedSum.titleText)} — Click to fly straight here (C)"><span class="guided-next-sonar-dot" style="width:7px;height:7px;border-width:1.5px;flex-shrink:0;" aria-hidden="true"></span><span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${omen.escHtml(tdGuidedSum.titleText)}</span></button></div>` : ""}
            `;
            const ab = document.getElementById("canvasDiffAttrSwapBtn");
            if (ab) ab.onclick = () => jumpToNextAttrSwap(attrMismatches);
            const nfb = document.getElementById("canvasDiffNextFlyBtn");
            if (nfb && tdGuidedSum) nfb.onclick = () => flyToGuidedNext(tdGuidedSum.nextNode, true);
            const jb = document.getElementById("canvasDiffJumpBtn");
            if (jb) jb.onclick = () => {
              const nd = treeState.nodeByKey[jumpTargetKey];
              if (nd) flyToNode(nd);
            };
            const db = document.getElementById("canvasDiffDismissBtn");
            if (db) db.onclick = () => { canvasDiffDismissed = true; canvasPill.style.display = "none"; };
          }
        }
        if (sumEl) {
          sumEl.innerHTML = `
            <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;">
              <span class="pill pill-amber pill-xs num">${td.matched.length} Matched</span>
              <span class="pill ${td.refunds.length ? "pill-red" : "pill-green"} pill-xs num">${td.refunds.length} To Refund</span>
              ${attrMismatches.length ? `<span class="pill pill-attr-swap pill-xs num">${attrMismatches.length} Attr Swap${attrMismatches.length === 1 ? "" : "s"}</span>` : ""}
              <span class="pill pill-pink pill-xs num">${td.remaining.length} Target Left</span>
            </div>
            ${td.refunds.length ? `<div style="margin-top:6px;font-size:11px;color:#fecaca;"><b>Refund at The Hooded One:</b></div><div class="refund-list">${refundChips}</div>` : `<div style="margin-top:5px;font-size:11px;color:var(--green);">Zero off-target nodes to refund!</div>`}
            ${attrMismatches.length ? `<div style="margin-top:6px;font-size:11px;color:#fde0a8;"><b>Attribute Travel Swaps:</b></div><div class="refund-list">${attrSwapChipsHtml}</div>` : ""}
          `;
          wireRefundChips(sumEl);
        }
        if (clrBtn) clrBtn.style.display = (omen.pobImportState && omen.pobImportState.nodes && omen.pobImportState.nodes.size > 0) ? "inline-flex" : "none";
        return;
      }

      if (!omen.pobImportState || !omen.pobImportState.nodes || omen.pobImportState.nodes.size === 0) {
        if (clrBtn) clrBtn.style.display = "none";
        if (refLeg) refLeg.style.display = "none";
        if (sumEl) sumEl.innerHTML = "";
        const guideOnlyCtx = (omen.hasActiveTreeGuide() && omen.liveTreeData) ? buildNodeStateFrameCtx() : null;
        const guideOnlySum = guideOnlyCtx ? getGuidedNextSummary(guideOnlyCtx.guided) : null;
        if (canvasPill) {
          if (guideOnlySum && !canvasDiffDismissed) {
            canvasPill.style.display = "block";
            canvasPill.innerHTML = `
              <div style="display:flex;align-items:center;gap:6px;flex-wrap:nowrap;white-space:nowrap;">
                <button type="button" id="canvasDiffNextFlyBtn" class="canvas-next-fly-btn" title="${omen.escHtml(guideOnlySum.titleText)} — Click to fly straight here (C)">
                  <span class="guided-next-sonar-dot" style="width:7px;height:7px;border-width:1.5px;" aria-hidden="true"></span>
                  <span style="overflow:hidden;text-overflow:ellipsis;">${omen.escHtml(guideOnlySum.titleText)}</span>
                </button>
                <button type="button" id="canvasDiffDismissBtn" class="btn btn-icon btn-ghost" style="width:20px;height:20px;font-size:12px;flex-shrink:0;" title="Hide banner">×</button>
              </div>
            `;
            const nfb = document.getElementById("canvasDiffNextFlyBtn");
            if (nfb) nfb.onclick = () => flyToGuidedNext(guideOnlySum.nextNode, true);
            const db = document.getElementById("canvasDiffDismissBtn");
            if (db) db.onclick = () => { canvasDiffDismissed = true; canvasPill.style.display = "none"; };
          } else {
            canvasPill.style.display = "none";
            canvasPill.innerHTML = "";
            if (!guideOnlySum) canvasDiffDismissed = false;
          }
        }
        return;
      }

      if (clrBtn) clrBtn.style.display = "inline-flex";
      const startKeys = new Set(treeState.allStartKeys);
      if (omen.liveTreeData && omen.liveTreeData.mercStartKey) startKeys.add(omen.liveTreeData.mercStartKey);
      if (omen.liveTreeData && omen.liveTreeData.gemlingStartKey) startKeys.add(omen.liveTreeData.gemlingStartKey);

      const liveLvlNow = Number((omen.liveServerState && omen.liveServerState.character && omen.liveServerState.character.level) || omen.state.level || 0);
      const impLvlNow = Number(omen.pobImportState.level || 0);
      const staleLvlsBehind = (impLvlNow > 0 && liveLvlNow > impLvlNow) ? (liveLvlNow - impLvlNow) : 0;
      const staleSnapPill = staleLvlsBehind > 0
        ? `<span class="pill pill-amber pill-xs" title="The imported PoB2/JSON snapshot is Level ${impLvlNow}, while your live PoE 2 character is Level ${liveLvlNow}. Re-export fresh character JSON or PoB2 code to sync recent respecs &amp; level-ups.">Snapshot Lv ${impLvlNow} (Live Lv ${liveLvlNow})</span>`
        : "";
      const staleSnapNote = staleLvlsBehind > 0
        ? `<div class="pob-warn-box" style="margin-top:6px;padding:5px 8px;font-size:11px;">${omen.ico("warn")} Imported snapshot is <b>Lv ${impLvlNow}</b> (${staleLvlsBehind} lvl${staleLvlsBehind === 1 ? "" : "s"} behind your live <b>Lv ${liveLvlNow}</b> character) — re-import fresh GGG Character JSON or PoB2 export to sync recent respecs!</div>`
        : "";

      // BUG-3: Non-matching imported builds (or browsing a non-guide Ascendancy) show their active Gold build summary cleanly,
      // while cross-class previewing the active Guide Pack's own Ascendancy shows its Guide Overlay pill + Next Point button!
      if (!omen.isPobImportMatchingActiveGuide() || (treeState.mode === "asc" && !isViewingGemlingAscGuide())) {
        const previewAscGuide = treeState.mode === "asc" && isCrossClassAscGuidePreview("asc");
        const activeList = getActiveTreeNodes();
        let allocatedCnt = 0;
        let freeCnt = 0;
        if (treeState.mode === "asc") {
          for (const n of activeList) {
            if (!n || n.kind === "classStart" || n.kind === "ascStart" || startKeys.has(n.key)) continue;
            if (!omen.pobImportState.nodes.has(n.key)) continue;
            if (n.isFreeAllocate || n.isMultipleChoiceOption) freeCnt++;
            else allocatedCnt++;
          }
        } else {
          allocatedCnt = tg.countEffectiveMainPassives(
            omen.pobImportState.nodes,
            omen.pobImportState.passiveWeaponSets,
            activeList,
            startKeys
          ).effective;
          for (const n of activeList) {
            if (!n || n.kind === "classStart" || n.kind === "ascStart" || n.asc || startKeys.has(n.key)) continue;
            if (omen.pobImportState.nodes.has(n.key) && n.isFreeAllocate) freeCnt++;
          }
        }
        if (refLeg) refLeg.style.display = "none";
        const clsTxt = treeState.mode === "asc"
          ? getEffectiveSelectedAscName()
          : (omen.pobImportState.ascendClassName || omen.pobImportState.className || "PoB2 Build");
        const ptsTxt = freeCnt > 0 ? `${allocatedCnt} (+${freeCnt} free) pts` : `${allocatedCnt} pts`;
        const previewGuideCnt = previewAscGuide
          ? activeList.filter(n => n && n.kind !== "ascStart" && n.build && n.build.isAsc).length
          : 0;
        const previewFrameCtx = previewAscGuide ? buildNodeStateFrameCtx() : null;
        const previewNextSum = previewFrameCtx ? getGuidedNextSummary(previewFrameCtx.guided) : null;
        if (sumEl) {
          sumEl.innerHTML = previewAscGuide ? `
            <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;">
              <span class="pill pill-pink pill-xs num">${previewGuideCnt} Guide Pts</span>
              <span class="dim" style="font-size:11px;">${omen.escHtml(clsTxt)} Overlay</span>
            </div>
            <div style="margin-top:5px;font-size:11px;color:#ecc4d7;">Previewing <b>${omen.escHtml(clsTxt)}</b> guide path in Rose (your imported character is another class).</div>
          ` : `
            <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;">
              <span class="pill pill-amber pill-xs num">${allocatedCnt} Allocated${freeCnt > 0 ? ` (+${freeCnt} free)` : ""}</span>
              ${omen.pobImportState.level ? `<span class="dim" style="font-size:11px;">Lvl ${omen.pobImportState.level} ${omen.escHtml(clsTxt)}</span>` : ""}
              ${staleSnapPill}
            </div>
            ${staleSnapNote}
            <div style="margin-top:5px;font-size:11px;color:var(--gold-bright);">Full PoE 2 atlas active — your ${omen.escHtml(clsTxt)} tree is highlighted in Gold.</div>
          `;
        }
        if (canvasPill) {
          if (canvasDiffDismissed) {
            canvasPill.style.display = "none";
          } else {
            canvasPill.style.display = "block";
            canvasPill.innerHTML = previewAscGuide ? `
              <div style="display:flex;align-items:center;gap:6px;flex-wrap:nowrap;white-space:nowrap;">
                <span class="pill pill-pink pill-xs">Guide Overlay</span>
                <span style="color:var(--text);font-weight:600;">${omen.escHtml(clsTxt)} · ${previewGuideCnt} pts</span>
                <button type="button" id="canvasDiffDismissBtn" class="btn btn-icon btn-ghost" style="width:20px;height:20px;font-size:12px;flex-shrink:0;" title="Dismiss pill">×</button>
              </div>
              ${previewNextSum ? `<div style="margin-top:4px;"><button type="button" class="guided-next-pill-btn" data-fly-guided-next="${omen.escHtml(previewNextSum.nextNode.key)}" title="${omen.escHtml(previewNextSum.titleText)} — Click to fly here (C)"><span class="guided-next-sonar-dot" aria-hidden="true"></span><span>${omen.escHtml(previewNextSum.titleText)}</span></button></div>` : ""}
            ` : `
              <div style="display:flex;align-items:center;gap:6px;flex-wrap:nowrap;white-space:nowrap;">
                <span class="pill pill-amber pill-xs">PoB2 Import</span>
                <span style="color:var(--text);font-weight:600;">${omen.escHtml(clsTxt)} · ${ptsTxt}</span>
                ${staleSnapPill}
                <button type="button" id="canvasDiffDismissBtn" class="btn btn-icon btn-ghost" style="width:20px;height:20px;font-size:12px;flex-shrink:0;" title="Dismiss pill">×</button>
              </div>
            `;
            const db = document.getElementById("canvasDiffDismissBtn");
            if (db) db.onclick = () => { canvasDiffDismissed = true; canvasPill.style.display = "none"; };
            if (previewAscGuide) wireGuidedNextButtons(canvasPill);
          }
        }
        return;
      }

      const gd = computeGuidePackDiff(treeState.mode);
      const matched = gd ? gd.matched : [];
      const refunds = gd ? gd.refunds : [];
      const remaining = gd ? gd.remaining : [];

      if (refLeg) refLeg.style.display = refunds.length ? "inline" : "none";

      const refundChips = refunds.map(nk => {
        const nObj = treeState.nodeByKey[nk];
        const nm = (nObj && getEffectiveNodeMeta(nObj).name) || omen.pobImportState.nodeNames[nk] || `Node #${nk}`;
        return `<button type="button" class="refund-chip" data-refund-key="${omen.escHtml(nk)}" title="${nObj ? "Click to locate on tree" : "Off-sector node"}">${omen.escHtml(nm)}</button>`;
      }).join("");

      if (sumEl) {
        sumEl.innerHTML = `
          <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;">
            <span class="pill pill-amber pill-xs num">${matched.length} Matched</span>
            <span class="pill ${refunds.length ? "pill-red" : "pill-green"} pill-xs num">${refunds.length} To Refund</span>
            <span class="pill pill-pink pill-xs num">${remaining.length} Left</span>
            ${omen.pobImportState.level ? `<span class="dim" style="font-size:11px;">Lvl ${omen.pobImportState.level} ${omen.escHtml(omen.pobImportState.ascendClassName || omen.pobImportState.className)}</span>` : ""}
            ${staleSnapPill}
          </div>
          ${staleSnapNote}
          ${refunds.length ? `<div style="margin-top:6px;font-size:11px;color:#fecaca;"><b>Refund at The Hooded One:</b></div><div class="refund-list">${refundChips}</div>` : `<div style="margin-top:5px;font-size:11px;color:var(--green);">100% on-path! Zero off-build nodes to refund.</div>`}
        `;
        wireRefundChips(sumEl);
      }

      if (canvasPill) {
        if (canvasDiffDismissed) {
          canvasPill.style.display = "none";
        } else {
          const hasExpGuide = refunds.length > 0 || attrMismatches.length > 0;
          const gdGuidedSum = gd ? getGuidedNextSummary(gd.guided) : null;
          canvasPill.style.display = "block";
          canvasPill.innerHTML = `
            <div class="canvas-diff-row">
              <span class="pill pill-pink pill-xs">Guide Diff</span>
              <span class="num" style="color:var(--gold-bright);">${matched.length} matched</span>
              <span class="pill ${refunds.length ? "pill-red" : "pill-green"} pill-xs num">${refunds.length} refund</span>
              ${attrMismatches.length ? `<button type="button" id="canvasDiffAttrSwapBtn" class="pill pill-attr-swap pill-xs num" title="Click to fly to each mismatched Attribute travel node">${attrMismatches.length} Attr Swap${attrMismatches.length === 1 ? "" : "s"}</button>` : ""}
              <span class="num" style="color:#ecc4d7;">${remaining.length} left</span>
              ${staleSnapPill}
              <span class="canvas-diff-actions">
                ${hasExpGuide ? `<button type="button" id="canvasDiffToggleBtn" class="btn btn-sm btn-ghost" style="padding:1px 5px;font-size:10px;">${canvasDiffExpanded ? "Hide" : "List"}</button>` : ""}
                <button type="button" id="canvasDiffClearBtn" class="btn btn-sm btn-ghost" style="padding:1px 5px;font-size:10px;">Clear</button>
                <button type="button" id="canvasDiffDismissBtn" class="btn btn-icon btn-ghost" style="width:20px;height:20px;font-size:12px;flex-shrink:0;" title="Hide banner">×</button>
              </span>
            </div>
            ${gdGuidedSum ? `<div style="margin-top:5px;"><button type="button" id="canvasDiffNextFlyBtn" class="canvas-next-fly-btn" title="${omen.escHtml(gdGuidedSum.titleText)} — Click to fly straight here (C)"><span class="guided-next-sonar-dot" style="width:7px;height:7px;border-width:1.5px;flex-shrink:0;" aria-hidden="true"></span><span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${omen.escHtml(gdGuidedSum.titleText)}</span></button></div>` : ""}
            ${hasExpGuide && canvasDiffExpanded ? `<div class="refund-list" style="margin-top:6px;">${refundChips}${attrSwapChipsHtml}</div>` : ""}
          `;
          wireRefundChips(canvasPill);
          const ab = document.getElementById("canvasDiffAttrSwapBtn");
          if (ab) ab.onclick = () => jumpToNextAttrSwap(attrMismatches);
          const nfb = document.getElementById("canvasDiffNextFlyBtn");
          if (nfb && gdGuidedSum) nfb.onclick = () => flyToGuidedNext(gdGuidedSum.nextNode, true);
          const tb = document.getElementById("canvasDiffToggleBtn");
          if (tb) tb.onclick = () => { canvasDiffExpanded = !canvasDiffExpanded; renderPobDiff(); };
          const cb = document.getElementById("canvasDiffClearBtn");
          if (cb) cb.onclick = (ev) => omen.confirmTwice(ev.currentTarget, "Clear", () => omen.clearMyPobImport());
          const db = document.getElementById("canvasDiffDismissBtn");
          if (db) db.onclick = () => { canvasDiffDismissed = true; canvasPill.style.display = "none"; };
        }
      }
    }

    function toggleStepAllocated(step) {
      if (treeState.mode === "asc") {
        const comp = getStepCompletion(step, "asc");
        omen.state.ascAllocatedCount = comp.complete ? Math.max(0, step.start - 1) : Math.min(8, step.end);
        omen.saveState(); updateTreeDirective(); drawTree(); omen.renderGear();
        persistTreeEdits();
        omen.showToast(`Ascendancy synced to ${omen.state.ascAllocatedCount}/8`);
        return;
      }
      const s = omen.getAllocatedOrderSet();
      const comp = getStepCompletion(step, "main");
      for (let o = step.start; o <= step.end; o++) {
        if (comp.complete) s.delete(o);
        else s.add(o);
      }
      omen.setAllocatedOrderSet(s);
      const stepNodes = getStepNodes(step);
      const lastNode = stepNodes.length ? stepNodes[stepNodes.length - 1] : null;
      if (lastNode) spawnRipple(lastNode, comp.complete ? "#38bdf8" : "#f5b942");
      omen.saveState(); updateTreeDirective(); drawTree(); omen.renderGear();
      persistTreeEdits();
      omen.showToast(comp.complete
        ? `Unchecked Step ${step.idx} (${step.title}) · ${omen.state.allocatedCount} spent`
        : `Marked Step ${step.idx} (${step.title}) done · ${omen.state.allocatedCount} spent`);
    }

    function markStepDone(step) {
      const endOrder = step.end;
      const stepNodes = getStepNodes(step);
      const lastNode = stepNodes.length ? stepNodes[stepNodes.length - 1] : null;
      if (lastNode) spawnRipple(lastNode, "#f5b942");

      if (treeState.mode === "asc") {
        omen.state.ascAllocatedCount = Math.max(0, Math.min(8, endOrder));
        omen.saveState(); updateTreeDirective(); drawTree(); omen.renderGear();
        persistTreeEdits();
        omen.showToast(`Ascendancy synced to ${omen.state.ascAllocatedCount}/8`);
      } else {
        const s = omen.getAllocatedOrderSet();
        for (let o = step.start; o <= step.end; o++) s.add(o);
        omen.setAllocatedOrderSet(s);
        omen.saveState();
        const nextSt = getCurrentActiveStep("main");
        if (nextSt) focusStep(nextSt, true);
        else { updateTreeDirective(); drawTree(); }
        omen.renderGear();
        persistTreeEdits();
        omen.showToast(`Marked Step ${step.idx} (${step.title}) done · ${omen.state.allocatedCount} spent`);
      }
    }

    // =========================================================================
    // LIVE TREE NODE SEARCH
    // =========================================================================
    let searchMatches = [];
    let searchSelIdx = -1;

    function searchTreeNodes(query) {
      if (!omen.liveTreeData || !omen.liveTreeData.nodes) return [];
      const q = query.trim().toLowerCase();
      if (!q) return [];
      const tokens = q.split(/\s+/).filter(Boolean);
      const uCtx = getActiveUnlockCtx();
      const scored = [];
      for (const n of omen.liveTreeData.nodes) {
        if (n.unlockAsc && !tg.isNodeUnlockAllowed(n, uCtx)) continue;
        const eff = getEffectiveNodeMeta(n);
        if (!eff.name) continue;
        const nameLow = eff.name.toLowerCase();
        const baseNameLow = (n.name || "").toLowerCase();
        const statsStr = (eff.stats || []).join(" ").toLowerCase();
        const noteLow = (n.build && n.build.note) ? n.build.note.toLowerCase() : "";
        const ascLow = n.asc ? normalizeAscName(n.asc).toLowerCase() : "";
        const hay = `${nameLow} ${baseNameLow} ${ascLow} ${statsStr} ${noteLow}`;
        if (!tokens.every(t => hay.includes(t))) continue;

        let score = 0;
        if (nameLow === q) score += 200;
        else if (nameLow.startsWith(q)) score += 120;
        else if (nameLow.includes(q)) score += 75;
        if (n.build) score += 60;
        if (n.kind === "keystone") score += 45;
        else if (n.kind === "notable") score += 35;
        else if (n.kind === "jewel") score += 20;
        if (statsStr.includes(q)) score += 25;
        scored.push({ node: n, score });
      }
      scored.sort((a, b) => b.score - a.score || (getEffectiveNodeMeta(a.node).name || "").localeCompare(getEffectiveNodeMeta(b.node).name || ""));
      return scored.slice(0, 10).map(s => s.node);
    }

    function renderSearchDropdown() {
      ensureDomRefs();
      if (!searchInput || !searchResultsEl) return;
      const q = searchInput.value.trim();
      if (searchClearBtn) searchClearBtn.style.display = q ? "inline-block" : "none";
      if (searchKbd) searchKbd.style.display = q ? "none" : "inline-block";
      if (!q) {
        searchResultsEl.style.display = "none";
        searchMatches = [];
        searchSelIdx = -1;
        return;
      }
      if (treeState.mode === "atlas" && atlasView) {
        searchMatches = atlasView.search(q);
        if (!searchMatches.length) {
          searchResultsEl.innerHTML = `<div class="search-empty">No matching Atlas nodes or Masters found</div>`;
          searchResultsEl.style.display = "block";
          searchSelIdx = -1;
          return;
        }
        if (searchSelIdx < 0 || searchSelIdx >= searchMatches.length) searchSelIdx = 0;
        searchResultsEl.innerHTML = searchMatches.map((hit, i) => `
          <div class="search-item ${i === searchSelIdx ? "selected" : ""}" data-sidx="${i}" role="option">
            <div class="search-item-top">
              <span class="search-item-name">${omen.escHtml(hit.name)}</span>
              <span class="pill pill-amber pill-xs">${omen.escHtml(hit.badge)}</span>
            </div>
            <div class="search-item-stat">${omen.escHtml(hit.stat)}</div>
          </div>
        `).join("");
        searchResultsEl.style.display = "block";
        searchResultsEl.querySelectorAll(".search-item").forEach(el => {
          el.onmousedown = (e) => {
            e.preventDefault();
            const hit = searchMatches[Number(el.dataset.sidx)];
            if (hit) {
              atlasView.flyToSearchHit(hit);
              searchResultsEl.style.display = "none";
              searchInput.blur();
            }
          };
        });
        return;
      }
      searchMatches = searchTreeNodes(q);
      if (!searchMatches.length) {
        searchResultsEl.innerHTML = `<div class="search-empty">No matching passive nodes found</div>`;
        searchResultsEl.style.display = "block";
        searchSelIdx = -1;
        return;
      }
      if (searchSelIdx < 0 || searchSelIdx >= searchMatches.length) searchSelIdx = 0;
      searchResultsEl.innerHTML = searchMatches.map((n, i) => {
        const eff = getEffectiveNodeMeta(n);
        let badge = "";
        if (n.build) {
          if (n.build.isAsc) badge = `<span class="pill pill-green pill-xs">Asc #${n.build.order}</span>`;
          else if (n.build.weaponSet === 1) badge = `<span class="pill pill-ws1 pill-xs">Set I #${n.build.order}</span>`;
          else if (n.build.weaponSet === 2) badge = `<span class="pill pill-ws2 pill-xs">Set II #${n.build.order}</span>`;
          else if (n.build.weaponSet === 3) badge = `<span class="pill pill-ws3 pill-xs" style="border-color:rgba(63,184,168,0.55);color:#a8ede4;">Set III #${n.build.order}</span>`;
          else badge = `<span class="pill pill-blue pill-xs">Build #${n.build.order}</span>`;
        } else if (n.asc) badge = `<span class="pill pill-blue pill-xs">${omen.escHtml(normalizeAscName(n.asc))}</span>`;
        else if (n.kind === "keystone") badge = `<span class="pill pill-amber pill-xs">Keystone</span>`;
        else if (n.kind === "notable") badge = `<span class="pill pill-xs">Notable</span>`;
        else if (n.kind === "jewel") badge = `<span class="pill pill-xs">Jewel</span>`;
        const statPreview = (eff.stats && eff.stats.length) ? eff.stats[0].replace(/\n/g, " ") : (n.build && n.build.note ? n.build.note : "Passive Node");
        return `<div class="search-item ${i === searchSelIdx ? "selected" : ""}" data-sidx="${i}" role="option">
          <div class="search-item-top">
            <span class="search-item-name">${omen.escHtml(eff.name)}</span>
            ${badge}
          </div>
          <div class="search-item-stat">${omen.escHtml(statPreview)}</div>
        </div>`;
      }).join("");
      searchResultsEl.style.display = "block";

      searchResultsEl.querySelectorAll(".search-item").forEach(el => {
        el.onmousedown = (e) => {
          e.preventDefault();
          const node = searchMatches[Number(el.dataset.sidx)];
          if (node) {
            flyToNode(node);
            searchResultsEl.style.display = "none";
            searchInput.blur();
          }
        };
      });
    }

    function clearTreeSearch() {
      ensureDomRefs();
      if (searchInput) searchInput.value = "";
      if (searchResultsEl) searchResultsEl.style.display = "none";
      if (searchClearBtn) searchClearBtn.style.display = "none";
      if (searchKbd) searchKbd.style.display = "inline-block";
      searchMatches = [];
      searchSelIdx = -1;
      treeState.searchHighlight = null;
      drawTree();
    }

    // =========================================================================
    // CANVAS POINTER HIT-TESTING, TOOLTIP & SPRING ANIMATION LOOP
    // =========================================================================
    function findNodeAtScreen(sx, sy) {
      const nodes = getActiveTreeNodes();
      const z = treeState.zoom;
      const bgScale = treeClamp(z * 4.2, 0.16, 1.45);
      const activeScale = treeClamp(z * 4.6, 0.28, 1.60);
      const beaconScale = treeClamp(z * 5.0, 0.36, 1.60);
      const frameCtx = buildNodeStateFrameCtx();
      const activeSearchKey = (treeState.searchHighlight && performance.now() < treeState.searchHighlight.until)
        ? treeState.searchHighlight.key : null;
      const wPos = screenToWorld(sx, sy);
      const maxHitWorld = (22 * beaconScale + 8) / Math.max(0.04, z);
      let best = null, bestPrio = -1, bestDist = Infinity;
      for (let i = 0; i < nodes.length; i++) {
        const n = nodes[i];
        if (Math.abs(n.x - wPos.x) > maxHitWorld || Math.abs(n.y - wPos.y) > maxHitWorld) continue;
        const p = worldToScreen(n.x, n.y);
        const st = getNodeState(n, frameCtx);
        const isBeacon = Boolean((frameCtx.guidedNextKey && n.key === frameCtx.guidedNextKey) || (activeSearchKey && activeSearchKey === n.key));
        const isActive = st !== "bg" && st !== "start_inactive";
        const nodeScale = isBeacon ? beaconScale : (isActive ? activeScale : bgScale);
        const baseRad = (n.kind === "classStart" || n.kind === "ascStart") ? 21
          : (n.kind === "keystone" ? 18 : (n.kind === "notable" ? 14 : (n.kind === "jewel" ? 13 : 7.6)));
        const rHit = Math.max(5.5, baseRad * nodeScale + 3.5);
        const d = Math.hypot(sx - p.x, sy - p.y);
        if (d <= rHit) {
          const prio = isBeacon ? 2 : (isActive ? 1 : 0);
          if (prio > bestPrio || (prio === bestPrio && d < bestDist)) {
            best = n;
            bestPrio = prio;
            bestDist = d;
          }
        }
      }
      return best;
    }

    function showNodeTooltip(node, clientX, clientY) {
      const tt = document.getElementById("nodeTooltip");
      if (!tt) return;
      if (!node) { tt.style.display = "none"; return; }
      const eff = getEffectiveNodeMeta(node);
      const hdrTitle = node.kind === "classStart"
        ? ((Array.isArray(node.classesStart) && node.classesStart.length) ? `${node.classesStart.join(" / ")} Start` : (eff.name || "Class Start"))
        : (node.kind === "ascStart" ? (node.asc ? `${normalizeAscName(node.asc)} Start` : (eff.name || "Ascendancy Start")) : eff.name);
      const ttHdr = document.getElementById("ttHdr");
      if (ttHdr) ttHdr.textContent = hdrTitle;
      const statsHtml = (eff.stats || []).map(s => `<div class="tt-stat">${omen.escHtml(s)}</div>`).join("");
      let meta = "";
      const nState = getNodeState(node);
      const impWs = (omen.pobImportState && omen.pobImportState.passiveWeaponSets && omen.pobImportState.passiveWeaponSets[node.key]) || 0;
      const activeIntel = omen.getActiveTargetIntel();
      const tgtWs = (activeIntel.passiveWeaponSets && activeIntel.passiveWeaponSets[node.key]) || 0;
      if (impWs === 1 || (!impWs && tgtWs === 1)) {
        meta += `<div class="tt-note" style="border-color:rgba(34,211,238,0.45);color:#a5f3fc;"><b>Weapon Set I</b>${impWs === 1 ? " (Allocated on Set I)" : " (Target Set I)"}</div>`;
      } else if (impWs === 2 || (!impWs && tgtWs === 2)) {
        meta += `<div class="tt-note" style="border-color:rgba(167,139,250,0.45);color:#ddd6fe;"><b>Weapon Set II</b>${impWs === 2 ? " (Allocated on Set II)" : " (Target Set II)"}</div>`;
      } else if (impWs === 3 || (!impWs && tgtWs === 3)) {
        meta += `<div class="tt-note" style="border-color:rgba(63,184,168,0.52);color:#a8ede4;"><b>Weapon Set III</b>${impWs === 3 ? " (Allocated on Set III)" : " (Target Set III)"}</div>`;
      }
      const attrSwapHit = computeTargetAttrMismatches(treeState.mode).find(a => a.key === String(node.key));
      if (attrSwapHit) {
        meta += `<div class="tt-attr-swap"><b>Attribute Swap:</b> ${omen.escHtml(attrSwapHit.myAttr)} → ${omen.escHtml(attrSwapHit.targetAttr)}</div>`;
      }
      const varSwapHit = computeVariantMismatches(treeState.mode).find(v => v.key === String(node.key));
      if (varSwapHit) {
        meta += `<div class="tt-attr-swap"><b>Choice Mismatch:</b> ${omen.escHtml(varSwapHit.myName)} → ${omen.escHtml(varSwapHit.targetName)}</div>`;
      }
      if ((node.kind === "jewel" || node.containJewelSocket) && activeIntel.targetJewels && activeIntel.targetJewels[String(node.key)]) {
        const tj = activeIntel.targetJewels[String(node.key)];
        meta += `<div class="tt-target-jewel"><b>Target Jewel:</b> ${omen.escHtml(tj.title)}${tj.keyMods && tj.keyMods.length ? `<div style="margin-top:2px;color:#b7cef0;">${tj.keyMods.slice(0, 2).map(m => omen.escHtml(m)).join("<br>")}</div>` : ""}</div>`;
      }
      if (nState === "refund") {
        meta += `<div class="tt-refund">OFF-TARGET — Refund at The Hooded One</div>`;
      }
      const npEntry = (nState !== "allocated" && nState !== "start" && nState !== "start_inactive" && nState !== "ws1" && nState !== "ws2" && nState !== "ws3")
        ? getNodePowerForNode(node) : null;
      if (npEntry && (treeState.showNodePower || (treeState.previewPathKeys && treeState.previewPathKeys.has(node.key)))) {
        const pBits = [];
        const dpsLbl = pobNodePowerIsMinion ? "Minion DPS" : "DPS";
        const hops = Math.max(1, Number(npEntry.hops || 1));
        if (Math.abs(npEntry.clearDpsPct || 0) >= 0.05) pBits.push(`${omen.fmtPobPct(npEntry.clearDpsPct)} ${dpsLbl}`);
        if (Math.abs(npEntry.ehpPct || 0) >= 0.05) pBits.push(`${omen.fmtPobPct(npEntry.ehpPct)} eHP`);
        if (Math.abs(npEntry.worstMaxHitDelta || 0) >= 1) pBits.push(`${omen.fmtPobInt(npEntry.worstMaxHitDelta)} Max Hit`);
        const perPtStr = hops > 1 && Math.abs(npEntry.dpsPerPoint || 0) >= 0.05 ? ` · ${omen.fmtPobPct(npEntry.dpsPerPoint)}/pt` : "";
        meta += `<div class="tt-power"><b>Next Passive (${hops} pt${hops > 1 ? "s" : ""}${perPtStr}):</b> ${omen.escHtml(pBits.length ? pBits.join(" · ") : "Utility")}</div>`;
      }
      if (treeState.showNodePower && nState === "allocated" && Array.isArray(pobNodePowerRefunds) && pobNodePowerRefunds.length) {
        const refHit = pobNodePowerRefunds.find(rc => String(rc.nodeId) === String(node.key));
        if (refHit) {
          const dpsLbl = pobNodePowerIsMinion ? "Minion DPS" : "DPS";
          meta += `<div class="tt-refund">Low-Impact Node: refunding frees ${refHit.pointsFreed || 1} pt${(refHit.pointsFreed || 1) > 1 ? "s" : ""} (${omen.fmtPobPct(refHit.clearDpsPct || 0)} ${dpsLbl})</div>`;
        }
      }
      if (node.recipe && node.recipe.length) {
        meta += `<div class="tt-anoint"><b>Amulet Anoint:</b> ${omen.escHtml(node.recipe.join(" + "))}</div>`;
      }
      const showGuideBuildMeta = omen.pobImportState
        ? (omen.isPobImportMatchingActiveGuide() || (treeState.mode === "asc" && isCrossClassAscGuidePreview("asc")))
        : omen.hasActiveTreeGuide();
      if (node.build && showGuideBuildMeta) {
        const ascLbl = omen.getActiveGuideAscName() || "Ascendancy";
        const isArcTree = omen.isArcMercBuild() || (!omen.isCustomGuidePackActive() && omen.isPobImportMatchingActiveGuide());
        const tag = node.build.isAsc ? `${ascLbl} Ascendancy #${node.build.order}`
          : (node.build.weaponSet === 1 ? (isArcTree ? `Weapon Set I (Galvanic Clear) #${node.build.order}` : `Weapon Set I #${node.build.order}`)
          : (node.build.weaponSet === 2 ? (isArcTree ? `Weapon Set II (Shockburst) #${node.build.order}` : `Weapon Set II #${node.build.order}`)
          : (node.build.weaponSet === 3 ? `Weapon Set III #${node.build.order}`
          : `Point #${node.build.order} · Level ${node.build.minLevel}+`)));
        meta += `<div class="tt-note"><b>${omen.escHtml(tag)}</b>${node.build.note ? `<div style="color:var(--text-2);margin-top:2px;">${omen.escHtml(node.build.note)}</div>` : ""}</div>`;
        if (!omen.pobImportState && omen.hasActiveTreeGuide()) {
          if (!node.build.isAsc && node.build.weaponSet === 0) {
            const isAlloc = omen.getAllocatedOrderSet().has(node.build.order);
            if (isAlloc) {
              meta += `<div class="tt-hint">Click to unallocate (auto-prunes disconnected branch)</div>`;
            } else {
              const path = computePathToAllocateNode(node);
              const extra = Math.max(0, path.length - 1);
              meta += `<div class="tt-hint">Click to allocate${extra > 0 ? ` (+${extra} path node${extra > 1 ? "s" : ""} automatically)` : ` (#${node.build.order})`}</div>`;
            }
          } else if (node.build.isAsc) {
            meta += `<div class="tt-hint">Click to mark Ascendancy spent up to #${node.build.order}</div>`;
          }
        } else if (omen.pobImportState) {
          const isAllocPob = omen.pobImportState.nodes.has(node.key);
          if (isAllocPob) {
            meta += `<div class="tt-hint">Click to unallocate (auto-prunes disconnected branch · syncs to PoB2)</div>`;
          } else {
            const uPath = computeUniversalShortestPath(node, omen.pobImportState.nodes);
            const extra = Math.max(0, uPath.length - 1);
            meta += `<div class="tt-hint">Click to allocate${extra > 0 ? ` (+${extra} path node${extra > 1 ? "s" : ""} automatically)` : ""} · syncs to PoB2</div>`;
          }
        }
      } else if (node.kind !== "classStart" && node.kind !== "ascStart") {
        const curSet = (omen.pobImportState && omen.pobImportState.nodes && omen.pobImportState.nodes.size > 0)
          ? omen.pobImportState.nodes
          : (!omen.hasActiveTreeGuide() ? omen.getFreeformNodeSet() : null);
        if (curSet) {
          const isAllocFree = curSet.has(String(node.key));
          if (isAllocFree) {
            meta += `<div class="tt-hint">Click to unallocate (auto-prunes disconnected branch · syncs to PoB2)</div>`;
          } else {
            const uPath = computeUniversalShortestPath(node, curSet);
            const extra = Math.max(0, uPath.length - 1);
            meta += `<div class="tt-hint">Click to allocate${extra > 0 ? ` (+${extra} path node${extra > 1 ? "s" : ""} automatically)` : ""} · syncs to PoB2</div>`;
          }
        }
      }
      const ttBody = document.getElementById("ttBody");
      if (ttBody) ttBody.innerHTML = (statsHtml || `<div class="dim">Passive Node</div>`) + meta;
      tt.style.display = "block";
      const pad = 16;
      let left = clientX + pad, top = clientY + pad;
      if (left + tt.offsetWidth > window.innerWidth - 10) left = clientX - tt.offsetWidth - pad;
      if (top + tt.offsetHeight > window.innerHeight - 10) top = clientY - tt.offsetHeight - pad;
      tt.style.left = Math.max(8, left) + "px";
      tt.style.top = Math.max(8, top) + "px";
    }

    let animRafId = 0;
    let inAnimLoop = false;
    let lastBeaconDrawTs = 0;
    function prefersReducedMotionNow() {
      return typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    }
    function needsActiveAnimation() {
      if (document.hidden || omen.state.activeTab !== "tree" || !omen.liveTreeData) return false;
      const nowPerf = performance.now();
      const hasSearch = !!(treeState.searchHighlight && nowPerf < treeState.searchHighlight.until);
      if (treeState.lerping || treeState.ripples.length > 0 || hasSearch) return true;
      const hasFocus = typeof document.hasFocus !== "function" || document.hasFocus();
      return Boolean(hasFocus && !!lastGuidedNextKey && !prefersReducedMotionNow());
    }
    function ensureAnimLoop() {
      if (inAnimLoop || animRafId || !needsActiveAnimation()) return;
      treeState.lastFrameTs = 0;
      animRafId = requestAnimationFrame(animLoop);
    }
    function animLoop(ts) {
      animRafId = 0;
      try {
        inAnimLoop = true;
        const nowPerf = performance.now();
        const hasSearch = !!(treeState.searchHighlight && nowPerf < treeState.searchHighlight.until);
        const isFastMotion = Boolean(treeState.lerping || treeState.ripples.length > 0 || hasSearch);

        // 24fps (42ms) throttle for idle Guided-Next sonar beacon pulse (0% game FPS cost!)
        if (!isFastMotion && lastBeaconDrawTs && (ts - lastBeaconDrawTs) < 42) {
          if (!animRafId && needsActiveAnimation()) animRafId = requestAnimationFrame(animLoop);
          return;
        }

        const dt = treeState.lastFrameTs ? Math.min(0.05, (ts - treeState.lastFrameTs) / 1000) : 0.016;
        treeState.lastFrameTs = ts;
        treeState.animTime = ts / 1000;
        lastBeaconDrawTs = ts;

        if (treeState.lerping) {
          // Critically-damped spring interpolation (frame-rate independent)
          const omega = 10.5;
          const damp = Math.exp(-omega * dt);
          const stepSpring = (cur, target, vel) => {
            const diff = cur - target;
            const nextVel = (vel - omega * omega * diff * dt) * damp;
            const nextCur = target + (diff + nextVel * dt) * damp;
            return [nextCur, nextVel];
          };
          [treeState.camX, treeState.velX] = stepSpring(treeState.camX, treeState.targetCamX, treeState.velX);
          [treeState.camY, treeState.velY] = stepSpring(treeState.camY, treeState.targetCamY, treeState.velY);
          [treeState.zoom, treeState.velZ] = stepSpring(treeState.zoom, treeState.targetZoom, treeState.velZ);

          if (Math.abs(treeState.targetCamX - treeState.camX) < 0.8 &&
              Math.abs(treeState.targetCamY - treeState.camY) < 0.8 &&
              Math.abs(treeState.targetZoom - treeState.zoom) < 0.0006 &&
              Math.abs(treeState.velX) < 5 && Math.abs(treeState.velY) < 5) {
            treeState.camX = treeState.targetCamX;
            treeState.camY = treeState.targetCamY;
            treeState.zoom = treeState.targetZoom;
            treeState.velX = treeState.velY = treeState.velZ = 0;
            treeState.lerping = false;
          }
        }

        if (omen.state.activeTab === "tree" && omen.liveTreeData) drawTree();
        if (!animRafId && needsActiveAnimation()) {
          animRafId = requestAnimationFrame(animLoop);
        }
      } finally {
        inAnimLoop = false;
      }
    }

    // =========================================================================
    // POB2 NODE POWER HEATMAP, OPTIMIZER LIST & TOP AMULET ANOINT
    // =========================================================================
    function getNodePowerForNode(node) {
      if (!node || !pobNodePowerMap.size) return null;
      return pobNodePowerMap.get(String(node.key)) || (node.id ? pobNodePowerMap.get(String(node.id)) : null) || null;
    }

    function renderNodePowerList() {
      const el = document.getElementById("nodePowerListDrawer");
      if (!el) return;
      const mode = omen.state.advisorMode || "balanced";
      const loading = !!pobNodePowerLoadingKey;
      const dpsLbl = pobNodePowerIsMinion ? "Minion DPS" : "DPS";
      const hdr = `
        <div class="pob-drawer-hdr" style="margin-bottom:6px;">
          <div style="display:flex;align-items:center;gap:6px;">
            <b>Tree Optimizer</b>
            ${pobNodePowerIsMinion ? `<span class="pill pill-green pill-xs">Minion DPS</span>` : ""}
          </div>
          <div style="display:flex;gap:4px;align-items:center;">
            <select id="npModeSel" class="pob-cfg-select" aria-label="Optimizer priority">
              <option value="balanced" ${mode === "balanced" ? "selected" : ""}>Balanced</option>
              <option value="dps" ${mode === "dps" ? "selected" : ""}>Max DPS</option>
              <option value="survival" ${mode === "survival" ? "selected" : ""}>Survival</option>
            </select>
            <button id="npRefreshBtn" class="btn btn-sm btn-ghost" type="button" ${loading ? "disabled" : ""} aria-label="Refresh Tree Optimizer">${loading ? "…" : omen.ico("refresh")}</button>
          </div>
        </div>
      `;
      let body = "";
      if (!omen.pobEngineStatus.ready) {
        body = `<div class="dim" style="font-size:11px;">Waiting for embedded PoB2 engine to boot…</div>`;
      } else if (loading && !pobNodePowerNodes.length) {
        body = omen.renderSkeletonRows(4, "omen-skeleton-row");
      } else if (!pobNodePowerNodes.length) {
        body = `<div class="dim" style="font-size:11px;">Click <b>Refresh</b> to calculate your highest-value next passives (DPS per point) and lowest-impact nodes to refund.</div>`;
      } else {
        const icons = window.ICONS || window.ARC_ICONS || {};
        const tipHtml = (!omen.hasCustomTargetBuild() && !omen.hasActiveTreeGuide())
          ? `<div class="subbox" style="margin-bottom:8px;font-size:11px;border-color:rgba(212,106,156,0.30);">Following a guide? Switch to the left tab and click <b style="color:#ecc4d7;">Set Target Build</b> (or load a <code>.guide.json</code>) for Red/Rose guide diffs.</div>`
          : "";

        // Prioritize Notables & Keystones (up to 5 hops) + top 1-hop value nodes
        const majorsFirst = pobNodePowerNodes.filter(nd => nd.nodeType === "Notable" || nd.nodeType === "Keystone");
        const pickList = (majorsFirst.length >= 6 ? majorsFirst : pobNodePowerNodes).slice(0, 10);

        const nextCardsHtml = pickList.map((nd, i) => {
          const dDps = Number(nd.clearDpsPct || 0);
          const dEhp = Number(nd.ehpPct || 0);
          const hops = Math.max(1, Number(nd.hops || 1));
          const perPtDps = Number(nd.dpsPerPoint != null ? nd.dpsPerPoint : (dDps / hops));
          const perPtEhp = Number(nd.ehpPerPoint != null ? nd.ehpPerPoint : (dEhp / hops));
          const isDpsLead = Math.abs(dDps) >= Math.abs(dEhp);
          const badgeTxt = isDpsLead && Math.abs(dDps) >= 0.05
            ? `${omen.fmtPobPct(dDps)} ${pobNodePowerIsMinion ? "Minion" : "DPS"}`
            : (Math.abs(dEhp) >= 0.05 ? `${omen.fmtPobPct(dEhp)} eHP` : "Utility");
          const badgeCls = isDpsLead && dDps > 0 ? "is-pink" : (dEhp > 0 ? "is-cyan" : "is-gold");
          const subParts = [`${hops} pt${hops > 1 ? "s" : ""}`];
          if (nd.isAsc) subParts.push("Ascendancy");
          if (isDpsLead && Math.abs(perPtDps) >= 0.05) subParts.push(`${omen.fmtPobPct(perPtDps)}/pt`);
          else if (!isDpsLead && Math.abs(perPtEhp) >= 0.05) subParts.push(`${omen.fmtPobPct(perPtEhp)}/pt`);
          if (Math.abs(dDps) >= 0.05 && Math.abs(dEhp) >= 0.05) subParts.push(isDpsLead ? `${omen.fmtPobPct(dEhp)} eHP` : `${omen.fmtPobPct(dDps)} ${dpsLbl}`);
          const emblemSvg = typeof icons.skillEmblem === "function"
            ? icons.skillEmblem(nd.name || nd.nodeType || "default")
            : `<span class="np-rank num">#${i + 1}</span>`;
          const pathAttr = Array.isArray(nd.pathNodeIds) ? nd.pathNodeIds.join(",") : "";
          const ascBadgeHtml = nd.isAsc ? ` <span class="pill pill-amber pill-xs">Asc</span>` : "";
          return `<div class="np-list-item omen-notable-card" tabindex="0" role="button" data-np-id="${omen.escHtml(String(nd.nodeId || ""))}" data-np-name="${omen.escHtml(nd.name || "")}" data-np-path="${omen.escHtml(pathAttr)}" title="Hover to preview shortest path · Click to fly to node">
            <span class="omen-notable-icon ${badgeCls === "is-pink" ? "is-violet" : badgeCls}">${emblemSvg}</span>
            <div class="omen-notable-info">
              <div class="omen-notable-name np-name">${omen.escHtml(nd.name || `Node ${nd.nodeId}`)}${ascBadgeHtml}</div>
              <div class="omen-notable-sub">${omen.escHtml(subParts.join(" · "))}</div>
            </div>
            <span class="omen-dps-badge ${badgeCls} num">${omen.escHtml(badgeTxt)}</span>
          </div>`;
        }).join("");

        let refundHtml = "";
        if (Array.isArray(pobNodePowerRefunds) && pobNodePowerRefunds.length) {
          const refCards = pobNodePowerRefunds.slice(0, 6).map(rc => {
            const pts = Math.max(1, Number(rc.pointsFreed || 1));
            const dDps = Number(rc.clearDpsPct || 0);
            const dEhp = Number(rc.ehpPct || 0);
            const impactTxt = Math.abs(dDps) >= Math.abs(dEhp)
              ? `${omen.fmtPobPct(dDps)} ${pobNodePowerIsMinion ? "Minion" : "DPS"}`
              : `${omen.fmtPobPct(dEhp)} eHP`;
            const isLowImpact = Number(rc.lossPerPoint || 0) <= 0.75;
            return `<div class="np-list-item omen-notable-card" tabindex="0" role="button" data-np-id="${omen.escHtml(String(rc.nodeId || ""))}" data-np-name="${omen.escHtml(rc.name || "")}" title="Click to locate allocated node on tree">
              <span class="omen-notable-icon ${isLowImpact ? "is-red" : "is-gold"}">${omen.ico("warn")}</span>
              <div class="omen-notable-info">
                <div class="omen-notable-name np-name">${omen.escHtml(rc.name || `Node ${rc.nodeId}`)}</div>
                <div class="omen-notable-sub">Frees ${pts} pt${pts > 1 ? "s" : ""} · ${omen.escHtml(rc.nodeType || "Passive")}</div>
              </div>
              <span class="omen-dps-badge ${isLowImpact ? "is-red" : "is-gold"} num">${omen.escHtml(impactTxt)}</span>
            </div>`;
          }).join("");
          refundHtml = `
            <div class="opt-section-hdr"><span>Consider Refunding (Lowest Impact)</span><span class="dim">${pobNodePowerRefunds.length}</span></div>
            <div style="display:flex;flex-direction:column;gap:7px;">${refCards}</div>
          `;
        }

        body = `
          ${tipHtml}
          <div class="opt-section-hdr"><span>Best Next Passives (Up to 5 Hops)</span><span class="dim">Value / pt</span></div>
          <div style="display:flex;flex-direction:column;gap:7px;">${nextCardsHtml}</div>
          ${refundHtml}
        `;
      }
      el.innerHTML = hdr + body;
      const ms = document.getElementById("npModeSel");
      if (ms) {
        ms.onchange = () => {
          omen.state.advisorMode = ms.value;
          omen.saveState();
          ensurePobNodePower(true);
        };
      }
      const rb = document.getElementById("npRefreshBtn");
      if (rb) rb.onclick = () => ensurePobNodePower(true);
      el.querySelectorAll(".np-list-item").forEach(row => {
        const setPreview = (on) => {
          if (!treeState.previewPathKeys) treeState.previewPathKeys = new Set();
          treeState.previewPathKeys.clear();
          if (on && row.dataset.npPath) {
            for (const k of row.dataset.npPath.split(",")) {
              if (k) treeState.previewPathKeys.add(k);
            }
          }
          drawTree();
        };
        const go = () => {
          const nid = row.dataset.npId;
          const nm = row.dataset.npName || "";
          const hasNumId = nid != null && /^\d+$/.test(String(nid).trim());
          const found = (omen.liveTreeData && omen.liveTreeData.nodes)
            ? (treeState.nodeByKey[nid] || (!hasNumId ? omen.liveTreeData.nodes.find(n => (n.name || "").toLowerCase() === nm.toLowerCase()) : null))
            : null;
          setPreview(true);
          if (found) {
            flyToNode(found);
            omen.showToast(`Located ${getEffectiveNodeMeta(found).name || found.name}`);
          } else if (nm) {
            omen.copyText(nm, `Copied "${nm}" — Ctrl+F in PoE 2's passive tree!`);
          }
        };
        row.onmouseenter = () => setPreview(true);
        row.onmouseleave = () => setPreview(false);
        row.onclick = go;
        row.onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); go(); } };
      });
    }

    async function ensurePobNodePower(force = false) {
      if (!omen.isLocalBridge || !omen.pobEngineStatus.ready) return;
      const mode = omen.state.advisorMode || "balanced";
      const reqKey = `${omen.pobEngineStatus.stateHash || "init"}|${mode}`;
      if (!force && (pobNodePowerKey === reqKey || pobNodePowerLoadingKey === reqKey)) return;
      pobNodePowerLoadingKey = reqKey;
      const npBtn = document.getElementById("toggleNodePowerBtn");
      if (npBtn) npBtn.disabled = true;
      renderNodePowerList();
      try {
        const res = await (await omen.apiFetch(`/api/calc/tree/node-power?mode=${encodeURIComponent(mode)}&limit=150`, { cache: "no-store" })).json();
        if (pobNodePowerLoadingKey !== reqKey) return;
        if (res && res.ok && res.power && Array.isArray(res.power.nodes)) {
          const nextMap = new Map();
          for (const nd of res.power.nodes) {
            if (nd.nodeId != null) nextMap.set(String(nd.nodeId), nd);
            if (nd.stringId) nextMap.set(String(nd.stringId), nd);
          }
          pobNodePowerMap = nextMap;
          pobNodePowerNodes = res.power.nodes;
          pobNodePowerRefunds = Array.isArray(res.power.refundCandidates) ? res.power.refundCandidates : [];
          pobNodePowerIsMinion = Boolean(res.power.isMinionDps);
          pobNodePowerKey = reqKey;
          drawTree();
          if (omen.state.activeTab === "overview") omen.renderOverview();
        }
      } catch (_) {
      } finally {
        if (pobNodePowerLoadingKey === reqKey) pobNodePowerLoadingKey = "";
        if (npBtn) npBtn.disabled = false;
        renderNodePowerList();
      }
    }

    async function ensureTreeTopAnoint(force = false) {
      if (!omen.isLocalBridge || !omen.pobEngineStatus || !omen.pobEngineStatus.ready) return;
      const effLvl = Number((omen.pobSheet && omen.pobSheet.level) || omen.state.level || 1);
      if (effLvl < 40) return;
      const mode = omen.state.advisorMode || "balanced";
      const sig = `${omen.getPobSyncSig()}|${mode}`;
      if (!force && (
        (treeTopAnointCache && treeTopAnointCache.sig === sig) ||
        treeTopAnointLoadingSig === sig ||
        treeTopAnointFailedSig === sig
      )) {
        return;
      }
      treeTopAnointLoadingSig = sig;
      renderTreeStats();
      try {
        const res = await (await omen.apiFetch(`/api/calc/advisor/anoints?mode=${encodeURIComponent(mode)}&limit=3`, { cache: "no-store" })).json();
        if (treeTopAnointLoadingSig !== sig) return;
        if (res && res.ok && res.advisor && Array.isArray(res.advisor.recommendations)) {
          treeTopAnointCache = { sig, advisor: res.advisor };
          treeTopAnointFailedSig = "";
        } else {
          treeTopAnointFailedSig = sig;
        }
      } catch (_) {
        if (treeTopAnointLoadingSig === sig) treeTopAnointFailedSig = sig;
      } finally {
        if (treeTopAnointLoadingSig === sig) treeTopAnointLoadingSig = "";
        renderTreeStats();
      }
    }

    // =========================================================================
    // SIDEBAR INSPECTOR TABS & HEATMAP TOGGLE
    // =========================================================================
    function setTreeHeatmapOn(on) {
      const toggleNpBtn = document.getElementById("toggleNodePowerBtn");
      treeState.showNodePower = !!on;
      if (toggleNpBtn) {
        toggleNpBtn.classList.toggle("btn-brass", treeState.showNodePower);
        toggleNpBtn.classList.toggle("btn-ghost", !treeState.showNodePower);
        toggleNpBtn.classList.toggle("is-on", treeState.showNodePower);
        const lblSpan = toggleNpBtn.querySelector("span:last-child");
        if (lblSpan) lblSpan.textContent = treeState.showNodePower ? "Heatmap ON" : "Tree Heatmap";
      }
      const pLeg = document.getElementById("powerLegendSpan");
      if (pLeg) pLeg.style.display = treeState.showNodePower ? "inline" : "none";
      if (treeState.showNodePower) {
        ensurePobNodePower(false);
      }
      drawTree();
    }
    function setInspectorTab(which) {
      const mode = which === "power" ? "power" : "route";
      const rD = document.getElementById("routeListDrawer");
      const nD = document.getElementById("nodePowerListDrawer");
      const rB = document.getElementById("toggleRouteTabBtn");
      const nB = document.getElementById("toggleNodePowerListBtn");
      if (rD) rD.style.display = mode === "route" ? "block" : "none";
      if (nD) nD.style.display = mode === "power" ? "block" : "none";
      if (rB) {
        rB.classList.toggle("active", mode === "route");
        rB.setAttribute("aria-selected", String(mode === "route"));
      }
      if (nB) {
        nB.classList.toggle("active", mode === "power");
        nB.setAttribute("aria-selected", String(mode === "power"));
      }
      if (mode === "power") {
        renderNodePowerList();
        ensurePobNodePower(false);
      } else if (treeState.previewPathKeys) {
        treeState.previewPathKeys.clear();
      }
      drawTree();
    }

    // =========================================================================
    // EVENT BINDING (DEFERRED UNTIL DOM IS READY)
    // =========================================================================
    function bindEvents() {
      if (eventsBound) return;
      eventsBound = true;
      ensureDomRefs();

      window.addEventListener("resize", () => { resizeTreeCanvas(); drawTree(); });

      if (searchInput) {
        searchInput.addEventListener("input", () => { searchSelIdx = 0; renderSearchDropdown(); });
        searchInput.addEventListener("focus", () => { if (searchInput.value.trim()) renderSearchDropdown(); });
        searchInput.addEventListener("blur", () => { setTimeout(() => { if (searchResultsEl) searchResultsEl.style.display = "none"; }, 120); });
        searchInput.addEventListener("keydown", (e) => {
          if (e.key === "ArrowDown") {
            if (!searchMatches.length) return;
            e.preventDefault();
            searchSelIdx = (searchSelIdx + 1) % searchMatches.length;
            renderSearchDropdown();
          } else if (e.key === "ArrowUp") {
            if (!searchMatches.length) return;
            e.preventDefault();
            searchSelIdx = (searchSelIdx - 1 + searchMatches.length) % searchMatches.length;
            renderSearchDropdown();
          } else if (e.key === "Enter") {
            if (searchMatches.length) {
              e.preventDefault();
              const target = searchMatches[Math.max(0, searchSelIdx)];
              if (target) {
                if (treeState.mode === "atlas" && atlasView) atlasView.flyToSearchHit(target);
                else flyToNode(target);
                if (searchResultsEl) searchResultsEl.style.display = "none";
                searchInput.blur();
              }
            }
          } else if (e.key === "Escape") {
            e.preventDefault();
            clearTreeSearch();
            searchInput.blur();
          }
        });
      }
      if (searchClearBtn) {
        searchClearBtn.onclick = () => { clearTreeSearch(); if (searchInput) searchInput.focus(); };
      }

      if (treeWrap) treeWrap.addEventListener("mousedown", (e) => {
        if (e.target !== canvas) return;
        treeState.lerping = false;
        treeState.velX = treeState.velY = treeState.velZ = 0;
        treeState.dragging = true;
        treeState.dragMoved = false;
        treeState.dragStartX = e.clientX;
        treeState.dragStartY = e.clientY;
        treeState.camStartX = treeState.camX;
        treeState.camStartY = treeState.camY;
        treeWrap.classList.add("dragging");
      });

      window.addEventListener("mousemove", (e) => {
        if (treeState.dragging) {
          const dx = e.clientX - treeState.dragStartX, dy = e.clientY - treeState.dragStartY;
          if (Math.hypot(dx, dy) > 4) treeState.dragMoved = true;
          treeState.camX = treeState.camStartX - dx / treeState.zoom;
          treeState.camY = treeState.camStartY - dy / treeState.zoom;
          showNodeTooltip(null);
          drawTree();
          return;
        }
        if (canvas && e.target === canvas) {
          const r = canvas.getBoundingClientRect();
          const hit = findNodeAtScreen(e.clientX - r.left, e.clientY - r.top);
          if (hit !== treeState.hoverNode) { treeState.hoverNode = hit; drawTree(); }
          showNodeTooltip(hit, e.clientX, e.clientY);
        } else {
          showNodeTooltip(null);
        }
      });

      window.addEventListener("mouseup", (e) => {
        if (!treeState.dragging) return;
        treeState.dragging = false;
        if (treeWrap) treeWrap.classList.remove("dragging");
        if (!treeState.dragMoved && canvas && e.target === canvas) {
          const r = canvas.getBoundingClientRect();
          const hit = findNodeAtScreen(e.clientX - r.left, e.clientY - r.top);
          if (hit && hit.kind !== "classStart" && hit.kind !== "ascStart") {
            if (omen.pobImportState && omen.pobImportState.nodes) {
              // v7.0.6 + v8.4.0: Full shortest-path auto-fill on allocate, attribute inheritance & direct /api/pob-import/nodes persistence!
              const keyStr = String(hit.key);
              const hitMode = hit.asc ? "asc" : "main";
              const removing = omen.pobImportState.nodes.has(keyStr);
              const persistImportedTree = () => {
                const nodesArr = [...omen.pobImportState.nodes];
                const attrMap = omen.pobImportState.attributeOverrides || {};
                const wsMap = omen.pobImportState.passiveWeaponSets || {};
                persistTreeEdits(nodesArr, attrMap, { passiveWeaponSets: wsMap });
              };
              if (removing) {
                omen.pobImportState.nodes.delete(keyStr);
                const pruned = pruneDisconnectedUniversal(omen.pobImportState.nodes, hitMode);
                if (omen.pobImportState.passiveWeaponSets) {
                  for (const k of Object.keys(omen.pobImportState.passiveWeaponSets)) {
                    if (!omen.pobImportState.nodes.has(k)) delete omen.pobImportState.passiveWeaponSets[k];
                  }
                }
                if (omen.pobImportState.attributeOverrides) {
                  for (const k of Object.keys(omen.pobImportState.attributeOverrides)) {
                    if (!omen.pobImportState.nodes.has(k)) delete omen.pobImportState.attributeOverrides[k];
                  }
                }
                lastTreeDirectiveSig = "";
                spawnRipple(hit, "#5b9ee6");
                syncWeaponSetsUi(false);
                omen.saveState(); updateTreeDirective(true); drawTree(); renderPobDiff(); omen.renderOverview();
                persistImportedTree();
                const effNm = getEffectiveNodeMeta(hit).name || `Node #${keyStr}`;
                omen.showToast(`Removed ${effNm}${pruned > 0 ? ` (+${pruned} disconnected)` : ""} · ${omen.pobImportState.nodes.size} pts`);
              } else {
                const targetIntel = omen.getActiveTargetIntel();
                if (!omen.pobImportState.attributeOverrides || typeof omen.pobImportState.attributeOverrides !== "object") {
                  omen.pobImportState.attributeOverrides = {};
                }
                const path = computeUniversalShortestPath(hit, omen.pobImportState.nodes);
                let added = 0;
                for (const pn of path) {
                  const pk = String(pn.key);
                  if (!omen.pobImportState.nodes.has(pk)) {
                    omen.pobImportState.nodes.add(pk);
                    added++;
                    if (isAttrTravelNode(pn) && !omen.pobImportState.attributeOverrides[pk]) {
                      omen.pobImportState.attributeOverrides[pk] = pickAttrOverrideForNode(pn, targetIntel);
                    }
                  }
                }
                if (!added) {
                  omen.pobImportState.nodes.add(keyStr);
                  added = 1;
                  if (isAttrTravelNode(hit) && !omen.pobImportState.attributeOverrides[keyStr]) {
                    omen.pobImportState.attributeOverrides[keyStr] = pickAttrOverrideForNode(hit, targetIntel);
                  }
                }
                lastTreeDirectiveSig = "";
                spawnRipple(hit, "#e8c57b");
                omen.saveState(); updateTreeDirective(true); drawTree(); renderPobDiff(); omen.renderOverview();
                persistImportedTree();
                const effNm = getEffectiveNodeMeta(hit).name || `Node #${keyStr}`;
                omen.showToast(`Allocated ${effNm}${added > 1 ? ` (+${added - 1} path node${added - 1 > 1 ? "s" : ""})` : ""} · ${omen.pobImportState.nodes.size} pts`);
              }
            } else if (!omen.hasActiveTreeGuide()) {
              // v7.0.6: Universal Freeform shortest-path auto-fill & disconnect auto-prune on all 5,009 PoE 2 passives!
              const keyStr = String(hit.key);
              const hitMode = hit.asc ? "asc" : "main";
              const fSet = omen.getFreeformNodeSet();
              const removing = fSet.has(keyStr);
              if (!omen.state.freeformAttrOverrides || typeof omen.state.freeformAttrOverrides !== "object") {
                omen.state.freeformAttrOverrides = {};
              }
              if (removing) {
                fSet.delete(keyStr);
                const pruned = pruneDisconnectedUniversal(fSet, hitMode);
                omen.state.freeformNodeIds = [...fSet];
                for (const k of Object.keys(omen.state.freeformAttrOverrides)) {
                  if (!fSet.has(k)) delete omen.state.freeformAttrOverrides[k];
                }
                lastTreeDirectiveSig = "";
                spawnRipple(hit, "#5b9ee6");
                omen.saveState(); updateTreeDirective(true); drawTree(); omen.renderOverview();
                persistTreeEdits(omen.state.freeformNodeIds, omen.state.freeformAttrOverrides);
                const effNm = getEffectiveNodeMeta(hit).name || hit.name || `Node #${keyStr}`;
                omen.showToast(`Removed ${effNm}${pruned > 0 ? ` (+${pruned} disconnected)` : ""} · ${omen.state.freeformNodeIds.length} pts`);
              } else {
                const targetIntel = omen.getActiveTargetIntel();
                const path = computeUniversalShortestPath(hit, fSet);
                let added = 0;
                for (const pn of path) {
                  const pk = String(pn.key);
                  if (!fSet.has(pk)) {
                    fSet.add(pk);
                    added++;
                    if (isAttrTravelNode(pn) && !omen.state.freeformAttrOverrides[pk]) {
                      omen.state.freeformAttrOverrides[pk] = pickAttrOverrideForNode(pn, targetIntel);
                    }
                  }
                }
                if (!added) {
                  fSet.add(keyStr);
                  added = 1;
                  if (isAttrTravelNode(hit) && !omen.state.freeformAttrOverrides[keyStr]) {
                    omen.state.freeformAttrOverrides[keyStr] = pickAttrOverrideForNode(hit, targetIntel);
                  }
                }
                omen.state.freeformNodeIds = [...fSet];
                lastTreeDirectiveSig = "";
                spawnRipple(hit, "#e8c57b");
                omen.saveState(); updateTreeDirective(true); drawTree(); omen.renderOverview();
                persistTreeEdits(omen.state.freeformNodeIds, omen.state.freeformAttrOverrides);
                const effNm = getEffectiveNodeMeta(hit).name || hit.name || `Node #${keyStr}`;
                omen.showToast(`Allocated ${effNm}${added > 1 ? ` (+${added - 1} path node${added - 1 > 1 ? "s" : ""})` : ""} · ${omen.state.freeformNodeIds.length} pts`);
              }
            } else if (hit.build) {
              if (hit.build.isAsc) {
                const togglingOff = omen.state.ascAllocatedCount === hit.build.order;
                omen.state.ascAllocatedCount = togglingOff ? Math.max(0, hit.build.order - 1) : hit.build.order;
                spawnRipple(hit, togglingOff ? "#38bdf8" : "#f5b942");
                omen.saveState(); updateTreeDirective(true); drawTree(); omen.renderGear();
                persistTreeEdits();
                omen.showToast(`Ascendancy synced to ${omen.state.ascAllocatedCount}/8`);
              } else if (hit.build.weaponSet === 0) {
                const s = omen.getAllocatedOrderSet();
                const togglingOff = s.has(hit.build.order);
                const effNm = getEffectiveNodeMeta(hit).name || hit.name || `Node #${hit.key}`;
                if (togglingOff) {
                  const beforeCount = s.size;
                  s.delete(hit.build.order);
                  const pruned = pruneDisconnectedAllocatedOrders(s);
                  const removedCount = beforeCount - pruned.size;
                  omen.setAllocatedOrderSet(pruned);
                  spawnRipple(hit, "#38bdf8");
                  omen.saveState(); updateTreeDirective(true); drawTree(); omen.renderGear();
                  persistTreeEdits();
                  omen.showToast(`Removed ${effNm}${removedCount > 1 ? ` (+${removedCount - 1} disconnected)` : ""} · ${omen.state.allocatedCount} spent`);
                } else {
                  const path = computePathToAllocateNode(hit);
                  for (const pn of path) {
                    if (pn.build) s.add(pn.build.order);
                  }
                  omen.setAllocatedOrderSet(s);
                  spawnRipple(hit, "#f5b942");
                  omen.saveState(); updateTreeDirective(true); drawTree(); omen.renderGear();
                  persistTreeEdits();
                  omen.showToast(`Allocated ${effNm}${path.length > 1 ? ` (+${path.length - 1} path nodes)` : ""} · ${omen.state.allocatedCount} spent`);
                }
              }
            }
          }
        }
      });

      if (treeWrap) treeWrap.addEventListener("wheel", (e) => {
        if (treeState.mode === "atlas") return;
        e.preventDefault();
        if (!canvas) return;
        treeState.lerping = false;
        treeState.velX = treeState.velY = treeState.velZ = 0;
        const r = canvas.getBoundingClientRect();
        const before = screenToWorld(e.clientX - r.left, e.clientY - r.top);
        const factor = e.deltaY < 0 ? 1.15 : 0.87;
        treeState.zoom = Math.max(0.05, Math.min(0.85, treeState.zoom * factor));
        const after = screenToWorld(e.clientX - r.left, e.clientY - r.top);
        treeState.camX += (before.x - after.x);
        treeState.camY += (before.y - after.y);
        drawTree();
      }, { passive: false });

      document.addEventListener("visibilitychange", () => {
        if (!document.hidden && omen.state.activeTab === "tree" && omen.liveTreeData) {
          drawTree();
          ensureAnimLoop();
        }
      });
      window.addEventListener("focus", () => {
        if (!document.hidden && omen.state.activeTab === "tree" && omen.liveTreeData) {
          drawTree();
          ensureAnimLoop();
        }
      });
      window.addEventListener("blur", () => {
        if (animRafId && !treeState.lerping && treeState.ripples.length === 0) {
          cancelAnimationFrame(animRafId);
          animRafId = 0;
        }
      });

      const allocMinusBtn = document.getElementById("allocMinusBtn");
      if (allocMinusBtn) {
        allocMinusBtn.onclick = () => {
          if (treeState.mode === "asc") {
            omen.state.ascAllocatedCount = Math.max(0, (omen.state.ascAllocatedCount || 0) - 1);
          } else {
            const s = omen.getAllocatedOrderSet();
            if (s.size > 0) {
              const arr = [...s].sort((a, b) => a - b);
              s.delete(arr[arr.length - 1]);
              omen.setAllocatedOrderSet(s);
            }
          }
          omen.saveState(); updateTreeDirective(); drawTree(); omen.renderOverview(); omen.renderGear();
          persistTreeEdits();
        };
      }
      const allocPlusBtn = document.getElementById("allocPlusBtn");
      if (allocPlusBtn) {
        allocPlusBtn.onclick = () => {
          if (treeState.mode === "asc") {
            omen.state.ascAllocatedCount = Math.min(8, (omen.state.ascAllocatedCount || 0) + 1);
          } else {
            const nxt = getNextUnallocatedOrders(1);
            if (nxt.length) {
              const s = omen.getAllocatedOrderSet();
              s.add(nxt[0]);
              omen.setAllocatedOrderSet(s);
            }
          }
          omen.saveState(); updateTreeDirective(); drawTree(); omen.renderOverview(); omen.renderGear();
          persistTreeEdits();
        };
      }
      const allocResetBtn = document.getElementById("allocResetBtn");
      if (allocResetBtn) {
        allocResetBtn.onclick = (e) => {
          omen.confirmTwice(e.currentTarget, "Reset", () => {
            if (treeState.mode === "asc") omen.state.ascAllocatedCount = 0;
            else omen.setAllocatedOrderSet(new Set());
            omen.saveState(); focusNextPassiveNode(true); omen.renderOverview(); omen.renderGear();
            persistTreeEdits();
            omen.showToast(treeState.mode === "asc" ? "Ascendancy reset to 0" : "Spent points reset to 0");
          });
        };
      }
      const syncTreeBtn = document.getElementById("syncTreeToLvlBtn");
      if (syncTreeBtn) syncTreeBtn.onclick = (e) => syncTreeToLevel(e.currentTarget);

      const toggleNpBtn = document.getElementById("toggleNodePowerBtn");
      if (toggleNpBtn) {
        toggleNpBtn.onclick = () => {
          const next = !treeState.showNodePower;
          setTreeHeatmapOn(next);
          if (next) {
            omen.showToast("Tree Heatmap ON — highlights best next passives (DPS/pt) on the tree.");
          }
        };
      }
      const routeTabBtn = document.getElementById("toggleRouteTabBtn");
      if (routeTabBtn) routeTabBtn.onclick = () => setInspectorTab("route");
      const npTabBtn = document.getElementById("toggleNodePowerListBtn");
      if (npTabBtn) npTabBtn.onclick = () => setInspectorTab("power");
      const treeTotalsDetails = document.getElementById("treeTotalsDetails");
      if (treeTotalsDetails) {
        treeTotalsDetails.addEventListener("toggle", () => {
          if (treeTotalsDetails.open) renderTreeStats();
        });
      }

      const toggleWsBtn = document.getElementById("toggleWsBtn");
      if (toggleWsBtn) {
        toggleWsBtn.onclick = () => {
          treeState.showWeaponSets = !treeState.showWeaponSets;
          syncWeaponSetsUi(false);
          drawTree();
        };
      }

      const viewMainBtn = document.getElementById("viewMainBtn");
      const viewAscBtn = document.getElementById("viewAscBtn");
      const viewAtlasBtn = document.getElementById("viewAtlasBtn");
      if (viewMainBtn) {
        viewMainBtn.onclick = () => {
          treeState.mode = "main"; treeState.focusedStepIdx = null;
          syncAtlasModeUi();
          resizeTreeCanvas();
          focusNextPassiveNode(true); updateTreeDirective(); drawTree();
        };
      }
      if (viewAscBtn) {
        viewAscBtn.onclick = () => {
          treeState.mode = "asc"; treeState.focusedStepIdx = null;
          syncAtlasModeUi();
          resizeTreeCanvas();
          fitNodesInView(getActiveTreeNodes(), 100, true); updateTreeDirective(); drawTree();
        };
      }
      if (viewAtlasBtn) {
        viewAtlasBtn.onclick = () => {
          treeState.mode = "atlas"; treeState.focusedStepIdx = null;
          syncAtlasModeUi();
        };
      }
      const treeAscSel = document.getElementById("treeAscSelect");
      if (treeAscSel) {
        treeAscSel.onchange = () => {
          treeState.selectedAscName = treeAscSel.value;
          treeState.focusedStepIdx = null;
          fitNodesInView(getActiveTreeNodes(), 100, true);
          updateTreeDirective();
          drawTree();
        };
      }
      const focusNextBtn = document.getElementById("focusNextBtn");
      if (focusNextBtn) focusNextBtn.onclick = () => {
        if (treeState.mode === "atlas" && atlasView) { atlasView.focusNext(true); return; }
        focusNextPassiveNode(true); drawTree();
      };
      const fitBuildBtn = document.getElementById("fitBuildBtn");
      if (fitBuildBtn) fitBuildBtn.onclick = () => {
        if (treeState.mode === "atlas" && atlasView) { atlasView.fitView(true); return; }
        fitBuildNodes(true);
      };
      const zoomInBtn = document.getElementById("zoomInBtn");
      if (zoomInBtn) zoomInBtn.onclick = () => {
        if (treeState.mode === "atlas" && atlasView) { atlasView.zoomBy(1.28); return; }
        setCameraTarget(treeState.camX, treeState.camY, Math.min(0.85, treeState.zoom * 1.28), true);
      };
      const zoomOutBtn = document.getElementById("zoomOutBtn");
      if (zoomOutBtn) zoomOutBtn.onclick = () => {
        if (treeState.mode === "atlas" && atlasView) { atlasView.zoomBy(0.78); return; }
        setCameraTarget(treeState.camX, treeState.camY, Math.max(0.05, treeState.zoom * 0.78), true);
      };

      const bisStripEl = document.getElementById("bisAnointStrip");
      if (bisStripEl) {
        const openAnointRanker = () => {
          omen.state.advisorView = "augments";
          omen.saveState();
          omen.setTab("gear");
          const adv = document.getElementById("upgradeAdvisorCard");
          if (adv) adv.scrollIntoView({ behavior: "smooth", block: "start" });
        };
        bisStripEl.onclick = openAnointRanker;
        bisStripEl.onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); openAnointRanker(); } };
      }

      const treeExportPobBtn = document.getElementById("treeExportPobBtn");
      if (treeExportPobBtn) treeExportPobBtn.onclick = (e) => omen.exportCurrentBuildToPob(e.currentTarget);

      // Keep Passive Tree canvas sized & centered whenever window appears or resizes
      if (typeof ResizeObserver !== "undefined" && treeWrap) {
        new ResizeObserver(() => {
          const r = treeWrap.getBoundingClientRect();
          if (r.width > 40 && r.height > 40) {
            if (treeState.mode === "atlas" && atlasView) {
              atlasView.resize();
              atlasView.draw();
            } else {
              resizeTreeCanvas();
              if (omen.liveTreeData && !treeState.initializedCamera) {
                focusNextPassiveNode(false);
              } else {
                drawTree();
              }
            }
          }
        }).observe(treeWrap);
      }
    }

    return {
      bindEvents,
      treeState,
      getHudDirectiveSnapshot: () => ({ latestPassiveHint, latestStepPct, latestStepLabel }),
      getNodePowerState: () => ({ nodes: pobNodePowerNodes, isMinion: pobNodePowerIsMinion }),
      invalidateCaches: () => {
        pobNodePowerKey = "";
        pobNodePowerLoadingKey = "";
        pobNodePowerMap.clear();
        pobNodePowerNodes = [];
        pobNodePowerRefunds = [];
        pobNodePowerIsMinion = false;
        if (treeState.previewPathKeys) treeState.previewPathKeys.clear();
        treeTopAnointCache = null;
        treeTopAnointLoadingSig = "";
        treeTopAnointFailedSig = "";
        if (omen.state && omen.state.activeTab === "tree" && treeState.showNodePower) drawTree();
      },
      clearTopAnointCache: () => { treeTopAnointCache = null; },
      resetDirectiveSig: () => { lastTreeDirectiveSig = ""; },
      resetAttrSwapCycle: () => { attrSwapCycleIdx = 0; },
      setCanvasDiffDismissed: (v) => { canvasDiffDismissed = !!v; },
      hasCustomTreeAllocation,
      syncTreeToLevel,
      getNextUnallocatedOrders,
      getStepCompletion,
      applyTreeAtlasData,
      refreshTreeAtlas,
      resizeTreeCanvas,
      drawTree,
      ensureAnimLoop,
      updateTreeDirective,
      renderTreeStats,
      renderPobDiff,
      syncTreeAscSelectUi,
      syncWeaponSetsUi,
      normalizeAscName,
      resolveAscBucketName,
      getEffectiveSelectedAscName,
      isCrossClassAscGuidePreview,
      buildNodeStateFrameCtx,
      getNodeState,
      getActiveTreeNodes,
      getCurrentActiveStep,
      focusNextPassiveNode,
      fitBuildNodes,
      flyToNode,
      flyToGuidedNext,
      setInspectorTab,
      setTreeHeatmapOn,
      computeGuidePackDiff,
      computeTargetAttrMismatches,
      computeUniversalTargetDiff,
      ensurePobNodePower,
      ensureTreeTopAnoint,
      focusSearch: () => {
        ensureDomRefs();
        if (searchInput) { searchInput.focus(); searchInput.select(); }
      },
      handleEscapeSearch: () => {
        ensureDomRefs();
        if (
          (searchInput && (document.activeElement === searchInput || searchInput.value)) ||
          (searchResultsEl && (searchResultsEl.classList.contains("open") || searchResultsEl.style.display === "block")) ||
          treeState.searchHighlight
        ) {
          clearTreeSearch();
          if (searchInput) searchInput.blur();
          return true;
        }
        return false;
      },
    };
  };
})();
