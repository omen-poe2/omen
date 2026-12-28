/* ==========================================================================
   Omen v9.0 — Tab 5: Craft Studio (Merged PoE 2 1.0.1.1 Workbench)
   Full Base Scratchpad, 9 Method Categories, 27 Omens & Kalguuran Sagas,
   Interactive Desecration Unveil Picker, Deep Item Editor, Goal Calculator,
   Multi-Core Simulator, Recombinator Lab, Local Data Browser & Craft Stash.
   Classic deferred IIFE module (zero emojis, Obsidian & Burnished Gold UI).
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  const METHOD_CATEGORIES = [
    "Currencies", "Essences", "Desecrate", "Socketables",
    "Temple", "Fluxes", "Marking", "Generate", "Misc"
  ];
  const CATALYST_TYPES = [
    "attack", "caster", "defence", "elemental", "fire", "cold",
    "lightning", "chaos", "life", "mana", "physical", "speed", "attribute"
  ];

  window.OmenModules.createCraftStudio = function createCraftStudio(ctx) {
    const simMod = window.OmenModules.createCraftStudioSim
      ? window.OmenModules.createCraftStudioSim(ctx)
      : null;

    const st = {
      subView: "workbench", // workbench | simulator | recombinator | data | stash
      booted: false,
      loadingCatalog: false,
      loadingPool: false,
      busyAction: false,
      error: "",
      catalog: null,
      selectedGroup: "Two-Handed Weapon",
      activeBase: null,
      pool: null,
      item: null,
      rawText: "",
      rawTextAdvanced: "",
      localStats: null,
      liveEval: null,
      liveTradeUrl: "",
      // Controls
      activeCategory: "Currencies",
      armedAction: "transmute",
      selectedOmens: new Set(),
      selectedEssence: "",
      selectedAugment: "",
      selectedCatalyst: "attack",
      showAllOmens: false,
      holdAlt: false,
      bypassLimits: false,
      splitModpool: true,
      poolTab: "normal", // normal | desecrated | bloodmarked | corrupted
      modSearch: "",
      modSort: "impact", // impact | weight | odds | ilvl | name
      posTags: new Set(),
      negTags: new Set(),
      expandedGroups: new Set(),
      editingAffixIdx: -1,
      importModalOpen: false,
      // Telemetry right footer
      rightTab: "changes", // changes | spending | history
      lastDiff: [],
      lastSummary: "",
      spendMap: {},
      totalSpendEx: 0,
      history: [],
      undoStack: [],
      redoStack: [],
      snapshots: [],
      // Phase 2 Goal Calculator (merged directly into Workbench!)
      calcOpen: true,
      calcOp: "and",
      calcMinMatches: 1,
      calcConditions: [],
      calcResult: null,
      calcBusy: false,
      // Phase 4 Recombinator
      recombItemA: null,
      recombItemB: null,
      recombSelA: new Set(),
      recombSelB: new Set(),
      recombLucky: false,
      recombCostA: 20,
      recombCostB: 20,
      recombResult: null,
      // Phase 4 Data & Weights Browser
      dataSearch: "",
      dataGroupFilter: "All",
      // Stash
      stashItems: []
    };

    const studioHandle = {
      get catalog() { return st.catalog; },
      get activeBase() { return st.activeBase; },
      get pool() { return st.pool; },
      get item() { return st.item; },
      render,
      loadCraftItemObject(itemObj, toastMsg) {
        if (!itemObj) return;
        pushUndo();
        st.item = JSON.parse(JSON.stringify(itemObj));
        st.subView = "workbench";
        st.lastSummary = toastMsg || "Loaded item into Workbench";
        syncSmartArmedAction();
        render();
        refreshLiveEval();
        if (toastMsg) ctx.showToast(toastMsg);
      }
    };

    function getRoot() {
      return document.getElementById("craftStudioRoot");
    }

    function pushUndo() {
      if (!st.item) return;
      st.undoStack.push(JSON.parse(JSON.stringify(st.item)));
      if (st.undoStack.length > 60) st.undoStack.shift();
      st.redoStack = [];
    }

    function doUndo() {
      if (!st.undoStack.length) {
        ctx.showToast("Nothing to undo");
        return;
      }
      st.redoStack.push(JSON.parse(JSON.stringify(st.item)));
      st.item = st.undoStack.pop();
      st.lastSummary = "Undid last crafting step";
      syncSmartArmedAction();
      render();
      refreshLiveEval();
    }

    function doRedo() {
      if (!st.redoStack.length) {
        ctx.showToast("Nothing to redo");
        return;
      }
      st.undoStack.push(JSON.parse(JSON.stringify(st.item)));
      st.item = st.redoStack.pop();
      st.lastSummary = "Redid crafting step";
      syncSmartArmedAction();
      render();
      refreshLiveEval();
    }

    async function ensureBooted() {
      if (!ctx.isLocalBridge) {
        render();
        return;
      }
      if (st.catalog && st.pool && st.item) {
        render();
        return;
      }
      if (st.loadingCatalog) return;
      st.loadingCatalog = true;
      st.error = "";
      render();
      try {
        const [catRes, stashRes] = await Promise.all([
          ctx.apiFetch("/api/craft/catalog").then(r => r.json()).catch(() => null),
          ctx.apiFetch("/api/craft/stash").then(r => r.json()).catch(() => null)
        ]);
        if (stashRes && stashRes.ok && Array.isArray(stashRes.items)) {
          st.stashItems = stashRes.items;
        }
        if (!catRes || !catRes.ok) {
          st.error = (catRes && catRes.error) || "PoB2 engine is still booting — click Retry in a moment.";
          return;
        }
        st.catalog = catRes;
        st.booted = true;
        // Pick an intelligent default base (match equipped Weapon 1 or Desolate Crossbow)
        const effGear = ctx.getEffectiveGearMap ? ctx.getEffectiveGearMap() : {};
        const wepRaw = effGear.Weapon && effGear.Weapon.raw;
        if (wepRaw && !st.item) {
          await importFromRawText(wepRaw, false);
        }
        if (!st.item) {
          const defBase = catRes.bases.find(b => b.name === "Desolate Crossbow")
            || catRes.bases.find(b => b.name === "Alloy Crossbow")
            || catRes.bases[0];
          if (defBase) {
            st.selectedGroup = defBase.group;
            await selectBase(defBase.name, 82);
          }
        }
      } catch (err) {
        st.error = `Craft Studio init failed: ${err}`;
      } finally {
        st.loadingCatalog = false;
        render();
      }
    }

    async function selectBase(baseName, ilvl = 82) {
      if (!baseName) return;
      st.loadingPool = true;
      st.error = "";
      render();
      try {
        const res = await (await ctx.apiFetch("/api/craft/pool", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ baseName, itemLevel: Number(ilvl) || 82, includePobImpact: true })
        })).json();
        if (!res || !res.ok) {
          st.error = (res && res.error) || "Could not load mod pool for base.";
          return;
        }
        st.activeBase = res.base || { name: baseName, itemType: res.pool.itemType, group: st.selectedGroup };
        if (st.activeBase.group) st.selectedGroup = st.activeBase.group;
        st.pool = res.pool;
        st.item = res.freshItem;
        st.localStats = res.freshLocalStats;
        st.rawText = res.freshRawText || "";
        st.rawTextAdvanced = st.rawText;
        st.selectedEssence = (st.pool.essences && st.pool.essences[0] && st.pool.essences[0].essenceName) || "";
        st.selectedAugment = (st.pool.augments && st.pool.augments[0] && st.pool.augments[0].name) || "";
        st.lastDiff = [];
        st.lastSummary = `Loaded fresh ${baseName} (iLvl ${st.pool.itemLevel})`;
        st.undoStack = [];
        st.redoStack = [];
        st.calcResult = null;
        if (!st.recombItemA) st.recombItemA = JSON.parse(JSON.stringify(st.item));
        if (!st.recombItemB) st.recombItemB = JSON.parse(JSON.stringify(st.item));
        syncSmartArmedAction();
        refreshLiveEval();
      } catch (err) {
        st.error = `Pool error: ${err}`;
      } finally {
        st.loadingPool = false;
        render();
      }
    }

    async function importFromRawText(rawText, showFeedback = true) {
      if (!rawText || !rawText.trim()) return false;
      st.loadingPool = true;
      st.error = "";
      render();
      try {
        const res = await (await ctx.apiFetch("/api/craft/parse", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ rawText, includePobImpact: true })
        })).json();
        if (!res || !res.ok) {
          if (showFeedback) ctx.showToast((res && res.error) || "Could not parse PoE 2 item");
          return false;
        }
        if (st.item) pushUndo();
        st.activeBase = res.base || { name: res.item.baseName, itemType: res.item.itemType };
        if (st.activeBase.group) st.selectedGroup = st.activeBase.group;
        st.pool = res.pool;
        st.item = res.item;
        st.localStats = res.localStats;
        st.rawText = res.rawText || "";
        st.rawTextAdvanced = res.rawTextAdvanced || st.rawText;
        st.selectedEssence = (st.pool.essences && st.pool.essences[0] && st.pool.essences[0].essenceName) || "";
        st.selectedAugment = (st.pool.augments && st.pool.augments[0] && st.pool.augments[0].name) || "";
        st.lastDiff = [];
        st.lastSummary = `Imported ${st.item.name || st.item.baseName} (iLvl ${st.item.itemLevel})`;
        st.importModalOpen = false;
        syncSmartArmedAction();
        refreshLiveEval();
        if (showFeedback) ctx.showToast(`Loaded ${st.item.name || st.item.baseName} into Craft Studio`);
        return true;
      } catch (err) {
        if (showFeedback) ctx.showToast(`Import error: ${err}`);
        return false;
      } finally {
        st.loadingPool = false;
        render();
      }
    }

    async function openWithItem(rawText) {
      ctx.setTab("craft");
      st.subView = "workbench";
      if (!st.catalog) await ensureBooted();
      if (rawText && rawText.trim()) {
        await importFromRawText(rawText, true);
      } else {
        render();
      }
    }

    function getEffectiveAffixLimits(it) {
      if (!it) return { maxP: 0, maxS: 0 };
      const r = (it.rarity || "NORMAL").toUpperCase();
      const rareP = Math.max(0, Number(it.maxPrefixes) || 0);
      const rareS = Math.max(0, Number(it.maxSuffixes) || 0);
      if (r === "NORMAL") return { maxP: 0, maxS: 0 };
      if (r === "MAGIC") {
        const isJewel = String(it.itemType || "").toLowerCase() === "jewel";
        if (!isJewel && (rareP + rareS >= 4) && !(rareP === 2 && rareS === 2)) {
          return {
            maxP: Math.max(0, 1 + (rareP - 3)),
            maxS: Math.max(0, 1 + (rareS - 3))
          };
        }
        return { maxP: Math.min(1, rareP || 1), maxS: Math.min(1, rareS || 1) };
      }
      return { maxP: rareP, maxS: rareS };
    }

    function isMethodValidForCurrentItem(methodId) {
      if (!st.item) return false;
      if (st.bypassLimits) return true;
      const r = (st.item.rarity || "NORMAL").toUpperCase();
      const locked = st.item.corrupted || st.item.doubleCorrupted || st.item.sanctified || st.item.mirrored;
      if (["generate_normal", "generate_magic", "generate_rare"].includes(methodId)) return true;
      if (locked && !["vaal_cultivation", "orb_of_sacrifice", "socket_augment"].includes(methodId)) return false;
      const lim = getEffectiveAffixLimits(st.item);
      const openP = Math.max(0, lim.maxP - countKind("Prefix"));
      const openS = Math.max(0, lim.maxS - countKind("Suffix"));
      if (["transmute", "greater_transmute", "perfect_transmute", "alchemy"].includes(methodId)) return r === "NORMAL";
      if (["augment", "greater_augment", "perfect_augment"].includes(methodId)) return r === "MAGIC" && (openP + openS) > 0;
      if (["regal", "greater_regal", "perfect_regal"].includes(methodId)) return r === "MAGIC";
      if (["exalt", "greater_exalt", "perfect_exalt"].includes(methodId)) return r === "RARE" && (openP + openS) > 0;
      if (["chaos", "greater_chaos", "perfect_chaos"].includes(methodId)) return r === "RARE" && (st.item.affixes || []).length > 0;
      if (methodId === "annul") return (st.item.affixes || []).length > 0;
      if (methodId === "fracture") return r === "RARE" && (st.item.affixes || []).length >= 4 && !st.item.affixes.some(a => a.fractured);
      if (["gnawed_bone", "preserved_bone", "ancient_bone"].includes(methodId)) {
        if (r !== "RARE" || st.item.desecrated) return false;
        if (methodId === "gnawed_bone" && st.item.itemLevel > 64) return false;
        return true;
      }
      if (methodId.startsWith("bloodvial_")) return r === "RARE" && openS > 0 && !(st.item.affixes || []).some(a => a.bloodmarked);
      if (methodId === "catalyst") return ["Ring", "Amulet"].includes(st.item.itemType);
      return true;
    }

    function countKind(kind) {
      return (st.item && Array.isArray(st.item.affixes))
        ? st.item.affixes.filter(a => a.kind === kind).length
        : 0;
    }

    function syncSmartArmedAction() {
      if (!st.item) return;
      if (isMethodValidForCurrentItem(st.armedAction)) return;
      const r = (st.item.rarity || "NORMAL").toUpperCase();
      const lim = getEffectiveAffixLimits(st.item);
      if (r === "NORMAL") st.armedAction = "transmute";
      else if (r === "MAGIC") st.armedAction = (countKind("Prefix") < lim.maxP || countKind("Suffix") < lim.maxS) ? "augment" : "regal";
      else if (r === "RARE") st.armedAction = (countKind("Prefix") < lim.maxP || countKind("Suffix") < lim.maxS) ? "exalt" : "chaos";
    }

    async function applyArmedAction(overrideAction = null) {
      if (!st.item || st.busyAction) return;
      const act = overrideAction || st.armedAction;
      let param = undefined;
      if (act === "essence") param = st.selectedEssence;
      else if (act === "socket_augment") param = st.selectedAugment;
      else if (act === "catalyst") param = st.selectedCatalyst;

      st.busyAction = true;
      try {
        const res = await (await ctx.apiFetch("/api/craft/emulate", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            item: st.item,
            action: act,
            omens: Array.from(st.selectedOmens),
            param,
            bypassLimits: st.bypassLimits
          })
        })).json();
        if (!res || !res.ok) {
          ctx.showToast((res && res.error) || "Action not valid on current item");
          return;
        }
        pushUndo();
        st.item = res.item;
        st.rawText = res.rawText || "";
        st.rawTextAdvanced = res.rawTextAdvanced || st.rawText;
        st.localStats = res.localStats;
        st.lastDiff = Array.isArray(res.diff) ? res.diff : [];
        st.lastSummary = res.summary || act;
        // Record Spend & History
        for (const c of (res.consumed || [])) {
          st.spendMap[c] = (st.spendMap[c] || 0) + 1;
        }
        st.totalSpendEx = Math.round(((st.totalSpendEx || 0) + (Number(res.costEx) || 0)) * 100) / 100;
        st.history.unshift({
          ts: new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" }),
          action: act,
          summary: res.summary || act,
          costEx: Number(res.costEx) || 0,
          consumed: res.consumed || []
        });
        if (st.history.length > 80) st.history.pop();
        syncSmartArmedAction();
        render();
        refreshLiveEval();
      } catch (err) {
        ctx.showToast(`Craft error: ${err}`);
      } finally {
        st.busyAction = false;
      }
    }

    async function applyUnveil(choiceIndex, reroll = false) {
      if (!st.item || st.busyAction) return;
      st.busyAction = true;
      try {
        const res = await (await ctx.apiFetch("/api/craft/unveil", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ item: st.item, choiceIndex, reroll })
        })).json();
        if (!res || !res.ok) {
          ctx.showToast((res && res.error) || "Unveil failed");
          return;
        }
        pushUndo();
        st.item = res.item;
        st.rawText = res.rawText || "";
        st.rawTextAdvanced = res.rawTextAdvanced || st.rawText;
        st.localStats = res.localStats;
        st.lastDiff = res.diff || [];
        st.lastSummary = res.summary || "Unveiled";
        st.history.unshift({ ts: new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" }), action: "unveil", summary: st.lastSummary, costEx: 0, consumed: [] });
        render();
        refreshLiveEval();
      } finally {
        st.busyAction = false;
      }
    }

    async function applyEdit(editPayload) {
      if (!st.item || st.busyAction) return;
      st.busyAction = true;
      try {
        const res = await (await ctx.apiFetch("/api/craft/edit", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(Object.assign({ item: st.item, bypassLimits: st.bypassLimits }, editPayload))
        })).json();
        if (!res || !res.ok) {
          ctx.showToast((res && res.error) || "Edit failed");
          return;
        }
        pushUndo();
        st.item = res.item;
        st.rawText = res.rawText || "";
        st.rawTextAdvanced = res.rawTextAdvanced || st.rawText;
        st.localStats = res.localStats;
        st.lastDiff = res.diff || [];
        st.lastSummary = res.summary || "Edited item";
        st.editingAffixIdx = -1;
        // If iLvl changed, reload mod pool silently so available tiers update!
        if (editPayload.op === "set_meta" && editPayload.flag === "ilvl" && st.activeBase) {
          const pRes = await (await ctx.apiFetch("/api/craft/pool", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ baseName: st.activeBase.name, itemLevel: st.item.itemLevel, includePobImpact: true })
          })).json().catch(() => null);
          if (pRes && pRes.ok && pRes.pool) st.pool = pRes.pool;
        }
        syncSmartArmedAction();
        render();
        refreshLiveEval();
      } finally {
        st.busyAction = false;
      }
    }

    let evalSeq = 0;
    async function refreshLiveEval() {
      if (!st.item || !ctx.isLocalBridge || !(ctx.pobEngineStatus && ctx.pobEngineStatus.ready)) return;
      const seq = ++evalSeq;
      try {
        const res = await (await ctx.apiFetch("/api/craft/eval", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ item: st.item })
        })).json();
        if (seq !== evalSeq || !res || !res.ok) return;
        st.liveEval = res.compare || null;
        st.liveTradeUrl = res.tradeUrl || "";
        if (res.localStats) st.localStats = res.localStats;
        if (res.rawText) st.rawText = res.rawText;
        renderRightImpactOnly();
      } catch (_) {}
    }

    function renderRightImpactOnly() {
      const slot = document.getElementById("csLiveImpactSlot");
      if (slot) slot.innerHTML = buildLiveImpactHtml();
    }

    async function runGoalCalculator(emulateOutcome = false) {
      if (!st.item || st.calcBusy) return;
      if (!st.calcConditions.length) {
        ctx.showToast("Add at least one target modifier or click Auto-Target from My Build");
        return;
      }
      st.calcBusy = true;
      render();
      try {
        const goal = {
          groups: [{
            op: st.calcOp,
            minMatches: st.calcOp === "count" ? (Number(st.calcMinMatches) || 1) : undefined,
            conditions: st.calcConditions
          }]
        };
        const res = await (await ctx.apiFetch("/api/craft/calculate", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            item: st.item,
            goal,
            omens: Array.from(st.selectedOmens),
            emulateOutcome
          })
        })).json();
        if (res && res.ok) {
          st.calcResult = res;
          if (emulateOutcome && res.emulated && res.emulated.ok) {
            pushUndo();
            st.item = res.emulated.item;
            st.rawText = res.emulated.rawText || "";
            st.rawTextAdvanced = res.emulated.rawTextAdvanced || st.rawText;
            st.localStats = res.emulated.localStats;
            st.lastDiff = res.emulated.diff || [];
            st.lastSummary = res.emulated.summary;
            st.totalSpendEx = Math.round(((st.totalSpendEx || 0) + (Number(res.emulated.costEx) || 0)) * 100) / 100;
            st.history.unshift({
              ts: new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" }),
              action: "emulate_goal",
              summary: res.emulated.summary,
              costEx: res.emulated.costEx || 0,
              consumed: res.emulated.consumed || []
            });
            syncSmartArmedAction();
            refreshLiveEval();
            ctx.showToast(res.emulated.summary);
          }
        } else {
          ctx.showToast((res && res.error) || "Calculation failed");
        }
      } catch (err) {
        ctx.showToast(`Calculator error: ${err}`);
      } finally {
        st.calcBusy = false;
        render();
      }
    }

    async function autoTargetFromBuild() {
      if (!st.activeBase || st.calcBusy) return;
      st.calcBusy = true;
      render();
      try {
        const res = await (await ctx.apiFetch("/api/craft/auto-target", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            baseName: st.activeBase.name,
            itemLevel: st.item ? st.item.itemLevel : 82,
            topN: 3,
            maxTierRank: 3
          })
        })).json();
        if (res && res.ok && res.goal && res.goal.groups && res.goal.groups[0]) {
          const g = res.goal.groups[0];
          st.calcOp = g.op || "count";
          st.calcMinMatches = g.minMatches || 1;
          st.calcConditions = g.conditions || [];
          st.calcOpen = true;
          ctx.showToast(`Auto-targeted top ${st.calcConditions.length} PoB2 mods for your character`);
          st.calcBusy = false;
          await runGoalCalculator(false);
          return;
        }
        ctx.showToast((res && res.error) || "Load a character build first to auto-target PoB2 mods");
      } finally {
        st.calcBusy = false;
        render();
      }
    }

    async function saveCurrentToStash() {
      if (!st.item) return;
      const label = `${st.item.name || st.item.baseName} (iLvl ${st.item.itemLevel})`;
      const res = await (await ctx.apiFetch("/api/craft/stash", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ label, notes: st.lastSummary || "", item: st.item })
      })).json().catch(() => null);
      if (res && res.ok) {
        st.stashItems = res.items || [];
        ctx.showToast(`Saved "${label}" to Craft Stash`);
        render();
      } else {
        ctx.showToast((res && res.error) || "Could not save to Craft Stash");
      }
    }

    async function deleteStashEntry(id) {
      const res = await (await ctx.apiFetch(`/api/craft/stash/${encodeURIComponent(id)}`, { method: "DELETE" })).json().catch(() => null);
      if (res && res.ok) {
        st.stashItems = res.items || [];
        render();
      }
    }

    async function runRecombinator() {
      if (!st.recombItemA || !st.recombItemB) return;
      const res = await (await ctx.apiFetch("/api/craft/recombine", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          itemA: st.recombItemA,
          itemB: st.recombItemB,
          selectedModIdsA: Array.from(st.recombSelA),
          selectedModIdsB: Array.from(st.recombSelB),
          useLuckyOmen: st.recombLucky,
          baseACostEx: Number(st.recombCostA) || 0,
          baseBCostEx: Number(st.recombCostB) || 0
        })
      })).json().catch(() => null);
      if (res && res.ok) {
        st.recombResult = res;
      } else {
        ctx.showToast((res && res.error) || "Select at least 1 modifier to recombine");
      }
      render();
    }

    function openInCraftOfExile() {
      const txt = st.rawTextAdvanced || st.rawText;
      if (!txt) return;
      const url = `https://beta.craftofexile.com/?game=poe2&eimport=${encodeURIComponent(txt)}`;
      ctx.openExternalUrl(url);
    }

    function buildLiveImpactHtml() {
      const ls = st.localStats || {};
      const cmp = st.liveEval;
      const best = cmp && (cmp.bestDelta || (Array.isArray(cmp.slotDeltas) && cmp.slotDeltas[0]));
      const statsChips = [];
      if (ls.totalDps > 0) statsChips.push(`<span><b>${ls.totalDps}</b> DPS (${ls.pdps} pDPS)</span>`);
      if (ls.armour > 0) statsChips.push(`<span><b>${ls.armour}</b> AR</span>`);
      if (ls.evasion > 0) statsChips.push(`<span><b>${ls.evasion}</b> EV</span>`);
      if (ls.energyShield > 0) statsChips.push(`<span><b>${ls.energyShield}</b> ES</span>`);
      if (ls.totalLife > 0) statsChips.push(`<span><b>+${ls.totalLife}</b> Life</span>`);
      if (ls.totalEleRes > 0) statsChips.push(`<span><b>+${ls.totalEleRes}%</b> EleRes</span>`);
      if (ls.chaosRes > 0) statsChips.push(`<span><b>+${ls.chaosRes}%</b> Chaos</span>`);
      if (ls.moveSpeed > 0) statsChips.push(`<span><b>+${ls.moveSpeed}%</b> MS</span>`);
      if (ls.spirit > 0) statsChips.push(`<span><b>${ls.spirit}</b> Spirit</span>`);

      let pobRow = `<div class="dim" style="font-size:11px;">PoB2 Build Delta: sync a character to score live DPS / Boss / eHP</div>`;
      if (best) {
        const vCol = ctx.pobVerdictColor ? ctx.pobVerdictColor(best.verdict) : "var(--gold)";
        const bossTxt = best.bossDpsDeltaPct != null ? ` · Boss <b class="${best.bossDpsDeltaPct >= 0 ? "is-good" : "is-bad"}">${ctx.fmtPobPct(best.bossDpsDeltaPct)}</b>` : "";
        pobRow = `<div class="cs-pob-impact-row num">
          <span class="pill pill-xs" style="border-color:${vCol};color:${vCol};">${ctx.escHtml(best.verdict || "EVAL")}</span>
          <span>Clear <b class="${best.dpsDeltaPct >= 0 ? "is-good" : "is-bad"}">${ctx.fmtPobPct(best.dpsDeltaPct)}</b>${bossTxt}</span>
          <span>eHP <b class="${best.ehpDeltaPct >= 0 ? "is-good" : "is-bad"}">${ctx.fmtPobPct(best.ehpDeltaPct)}</b></span>
          <span class="dim">vs ${ctx.escHtml(best.slotName || "Equipped")}</span>
        </div>`;
      }
      return `<div class="cs-impact-box">
        ${pobRow}
        ${statsChips.length ? `<div class="cs-local-chips num">${statsChips.join("")}</div>` : ""}
      </div>`;
    }

    function renderItemCardDock() {
      if (!st.item) return "";
      const it = st.item;
      const r = (it.rarity || "NORMAL").toUpperCase();
      const rarityCls = r === "RARE" ? "is-rare" : (r === "MAGIC" ? "is-magic" : (r === "UNIQUE" ? "is-unique" : "is-normal"));
      const pCnt = countKind("Prefix");
      const sCnt = countKind("Suffix");
      const { maxP, maxS } = getEffectiveAffixLimits(it);

      // Pending Desecration Unveil Picker
      const pend = it.pendingUnveil;
      const unveilHtml = pend && Array.isArray(pend.options) && pend.options.length ? `<div class="cs-unveil-box">
        <div class="cs-unveil-hdr">
          <b>Desecration Unveil — Pick 1 of ${pend.options.length} (${ctx.escHtml(pend.kind)})</b>
          ${!pend.rerolled ? `<button type="button" class="btn btn-xs btn-amethyst" id="csUnveilRerollBtn">Reroll (Abyssal Echoes)</button>` : `<span class="dim" style="font-size:10px;">Reroll spent</span>`}
        </div>
        <div class="cs-unveil-opts">
          ${pend.options.map((o, idx) => `<button type="button" class="cs-unveil-opt" data-unveil-idx="${idx}">
            <div class="cs-unveil-opt-txt">${ctx.escHtml(o.text)}</div>
            <div class="cs-unveil-opt-meta num">
              <span>T${o.tierRank || "?"} · iLvl ${o.level}</span>
              ${o.deltaDpsPct ? `<span class="is-good">${ctx.fmtPobPct(o.deltaDpsPct)} DPS</span>` : ""}
              ${o.deltaEhpPct ? `<span style="color:#5b9ee6;">${ctx.fmtPobPct(o.deltaEhpPct)} eHP</span>` : ""}
            </div>
          </button>`).join("")}
        </div>
      </div>` : "";

      const affixesHtml = (it.affixes || []).length ? it.affixes.map((af, idx) => {
        const isEditing = st.editingAffixIdx === idx;
        const badgeTags = [];
        if (af.fractured) badgeTags.push(`<span class="cs-af-tag is-frac">F</span>`);
        if (af.desecrated) badgeTags.push(`<span class="cs-af-tag is-des">D</span>`);
        if (af.bloodmarked) badgeTags.push(`<span class="cs-af-tag is-bm">B</span>`);
        const lines = (af.templateLines && af.templateLines.length ? af.templateLines : [af.affix || af.modId]);
        let vCursor = 0;
        const rendered = lines.map(l => String(l).replace(/\((-?\d+(?:\.\d+)?)-(-?\d+(?:\.\d+)?)\)/g, (_, lo, hi) => {
          const v = af.values && af.values[vCursor] != null ? af.values[vCursor] : ((Number(lo) + Number(hi)) * 0.5);
          vCursor++;
          const scaled = (af.sanctifiedMult && Math.abs(af.sanctifiedMult - 1) > 0.001) ? Math.round(v * af.sanctifiedMult * 100) / 100 : v;
          return st.holdAlt ? `${scaled}(${lo}-${hi})` : String(scaled);
        })).join(" / ");
        return `<div class="cs-affix-line ${af.fractured ? "is-fractured" : ""} ${af.desecrated ? "is-desecrated" : ""}">
          <div class="cs-affix-main">
            <span class="cs-af-kind ${af.kind === "Prefix" ? "is-p" : "is-s"}">${af.kind === "Prefix" ? "P" : "S"}${af.tierRank ? af.tierRank : ""}</span>
            ${badgeTags.join("")}
            <span class="cs-af-txt">${ctx.escHtml(rendered)}${st.holdAlt ? ` <span class="dim num">[iLvl ${af.level || "?"} · ${ctx.escHtml(af.affix || af.group)}]</span>` : ""}</span>
          </div>
          <div class="cs-affix-tools">
            ${af.ranges && af.ranges.length ? `<button type="button" class="cs-mini-btn" data-af-edit="${idx}" title="Edit rolled numeric values">Roll</button>` : ""}
            <button type="button" class="cs-mini-btn ${af.fractured ? "is-on" : ""}" data-af-frac="${idx}" title="Toggle Fractured">F</button>
            <button type="button" class="cs-mini-btn is-rm" data-af-rm="${idx}" title="Remove modifier">×</button>
          </div>
          ${isEditing ? `<div class="cs-af-editor">
            ${(af.ranges || []).map((rg, ri) => `<label class="num"><span>${rg.lo}-${rg.hi}:</span><input type="number" step="any" min="${rg.lo}" max="${rg.hi}" class="cs-input cs-num-sm" data-af-val="${ri}" value="${af.values && af.values[ri] != null ? af.values[ri] : rg.lo}" /></label>`).join("")}
            <button type="button" class="btn btn-xs btn-brass" data-af-save="${idx}">Save</button>
          </div>` : ""}
        </div>`;
      }).join("") : `<div class="cs-affix-empty">No explicit modifiers — click an orb or left-click any mod in the pool to add.</div>`;

      const armedObj = st.catalog && st.catalog.methods && st.catalog.methods.find(m => m.id === st.armedAction);
      const armedValid = isMethodValidForCurrentItem(st.armedAction);
      const spendEntries = Object.entries(st.spendMap || {}).sort((a, b) => b[1] - a[1]);
      const divRate = (st.catalog && Number(st.catalog.divineEx) > 1) ? Number(st.catalog.divineEx) : 300;

      let rightFooterBody = "";
      if (st.rightTab === "changes") {
        rightFooterBody = st.lastDiff.length
          ? `<div class="cs-diff-list">${st.lastDiff.map(d => `<div class="cs-diff-row is-${ctx.escHtml(d.change)}"><span class="cs-diff-badge">${d.change === "added" ? "ADD" : (d.change === "removed" ? "REM" : (d.change === "changed" ? "MOD" : "META"))}</span><span>${ctx.escHtml(d.text)}</span></div>`).join("")}</div>`
          : `<div class="dim" style="font-size:11px;padding:6px 2px;">${ctx.escHtml(st.lastSummary || "Apply a currency or edit a modifier to see live changes.")}</div>`;
      } else if (st.rightTab === "spending") {
        rightFooterBody = `<div class="cs-spend-hdr num">
          <span>Total: <b style="color:var(--gold-bright);">${st.totalSpendEx} Ex</b> (${(st.totalSpendEx / divRate).toFixed(2)} Div)</span>
          <button type="button" class="btn btn-xs btn-ghost" id="csResetSpendBtn">Reset</button>
        </div>
        ${spendEntries.length ? `<div class="cs-spend-list num">${spendEntries.map(([k, v]) => `<div class="cs-spend-row"><span>${ctx.escHtml(k)}</span><b>×${v}</b></div>`).join("")}</div>` : `<div class="dim" style="font-size:11px;">No currency spent yet.</div>`}`;
      } else {
        rightFooterBody = `<div class="cs-hist-actions">
          <button type="button" class="btn btn-xs btn-ghost" id="csSaveSnapBtn">Save Imprint</button>
          <button type="button" class="btn btn-xs btn-ghost" id="csCopyHistRule10Btn">Copy Rule 10</button>
        </div>
        ${st.snapshots.length ? `<div class="cs-snap-strip">${st.snapshots.map((sn, si) => `<button type="button" class="btn btn-xs btn-ghost" data-restore-snap="${si}">Restore #${si + 1} (${ctx.escHtml(sn.label)})</button>`).join("")}</div>` : ""}
        <div class="cs-hist-list">${st.history.slice(0, 15).map(h => `<div class="cs-hist-row"><span class="dim num">${ctx.escHtml(h.ts)}</span><span>${ctx.escHtml(h.summary)}</span>${h.costEx > 0 ? `<span class="num" style="color:var(--gold);">${h.costEx}Ex</span>` : ""}</div>`).join("") || `<div class="dim" style="font-size:11px;">No actions yet.</div>`}</div>`;
      }

      return `<aside class="cs-right-dock">
        ${unveilHtml}
        <div class="cs-item-card ${rarityCls}">
          <div class="cs-item-card-hdr">
            <div class="cs-item-title">${ctx.escHtml(r === "RARE" || r === "UNIQUE" ? (it.name || "Omen Craft") : it.baseName)}</div>
            ${r === "RARE" || r === "UNIQUE" ? `<div class="cs-item-base">${ctx.escHtml(it.baseName)}</div>` : ""}
            <div class="cs-item-sub num">
              <span>iLvl ${it.itemLevel}</span>
              <span>·</span>
              <span>${pCnt}/${maxP}P · ${sCnt}/${maxS}S</span>
              ${it.quality > 0 ? `<span>· Q+${it.quality}%</span>` : ""}
              ${it.catalystType ? `<span>· ${ctx.escHtml(it.catalystType)} +${it.catalystQuality}%</span>` : ""}
              ${it.sockets > 0 ? `<span>· ${it.sockets}S</span>` : ""}
            </div>
          </div>
          <div class="cs-item-card-body">
            ${(it.enchants || []).map(e => `<div class="cs-imp-line is-enc">${ctx.escHtml(e)}</div>`).join("")}
            ${(it.implicits || []).map(im => `<div class="cs-imp-line">${ctx.escHtml(im)}</div>`).join("")}
            ${(it.socketedRunes || []).length ? `<div class="cs-rune-line">Socketed: ${ctx.escHtml(it.socketedRunes.join(", "))} <button type="button" class="cs-mini-btn is-rm" id="csClearRunesBtn" title="Clear runes">×</button></div>` : ""}
            <div class="cs-affix-wrap">${affixesHtml}</div>
            ${it.lockedPreview ? `<div class="cs-hinekora-banner">${ctx.escHtml(it.lockedPreview)}</div>` : ""}
            ${(it.corrupted || it.sanctified || it.mirrored) ? `<div class="cs-status-flags">
              ${it.doubleCorrupted ? `<span class="pill pill-red pill-xs">Twice Corrupted</span>` : (it.corrupted ? `<span class="pill pill-red pill-xs">Corrupted</span>` : "")}
              ${it.sanctified ? `<span class="pill pill-amber pill-xs">Sanctified</span>` : ""}
              ${it.mirrored ? `<span class="pill pill-blue pill-xs">Mirrored</span>` : ""}
            </div>` : ""}
          </div>
          <div class="cs-apply-bar">
            <button type="button" class="btn btn-brass cs-apply-btn" id="csApplyArmedBtn" ${(!armedValid || st.busyAction) ? "disabled" : ""}>
              Apply: ${ctx.escHtml(armedObj ? armedObj.name : st.armedAction)}${st.selectedOmens.size ? ` + ${st.selectedOmens.size} Omen${st.selectedOmens.size > 1 ? "s" : ""}` : ""}
            </button>
          </div>
          <div class="cs-meta-quickbar">
            <select id="csRarityQuickSel" class="cs-select cs-select-xs" title="Set Rarity">
              ${["NORMAL", "MAGIC", "RARE"].map(rv => `<option value="${rv}" ${r === rv ? "selected" : ""}>${rv}</option>`).join("")}
            </select>
            <button type="button" class="cs-mini-btn" id="csMetaQualBtn" title="Toggle 20% Quality">Q20</button>
            <button type="button" class="cs-mini-btn" id="csMetaSockBtn" title="Add +1 Socket">+Sock</button>
            <button type="button" class="cs-mini-btn ${it.corrupted ? "is-on" : ""}" id="csMetaCorrBtn" title="Toggle Corrupted">Corr</button>
            <button type="button" class="cs-mini-btn ${it.sanctified ? "is-on" : ""}" id="csMetaSancBtn" title="Toggle Sanctified">Sanc</button>
          </div>
          <div class="cs-card-footer-btns">
            <button type="button" class="btn btn-xs btn-ghost" id="csUndoBtn" ${!st.undoStack.length ? "disabled" : ""} title="Undo (Ctrl+Z)">Undo</button>
            <button type="button" class="btn btn-xs btn-ghost" id="csRedoBtn" ${!st.redoStack.length ? "disabled" : ""}>Redo</button>
            <button type="button" class="btn btn-xs btn-ghost" id="csCopyItemBtn" title="Copy PoE 2 item text to clipboard">Copy</button>
            <button type="button" class="btn btn-xs btn-ghost" id="csSaveStashBtn">Stash</button>
            <button type="button" class="btn btn-xs btn-ghost" id="csOpenTrade2Btn" ${!st.liveTradeUrl ? "disabled" : ""}>Trade 2 ↗</button>
          </div>
        </div>
        <div id="csLiveImpactSlot">${buildLiveImpactHtml()}</div>
        <div class="cs-card cs-telemetry-card">
          <div class="cs-mini-tabs">
            <button type="button" class="cs-mini-tab ${st.rightTab === "changes" ? "active" : ""}" data-cs-rtab="changes">Last Changes</button>
            <button type="button" class="cs-mini-tab ${st.rightTab === "spending" ? "active" : ""}" data-cs-rtab="spending">Spending</button>
            <button type="button" class="cs-mini-tab ${st.rightTab === "history" ? "active" : ""}" data-cs-rtab="history">History (${st.history.length})</button>
          </div>
          <div class="cs-telemetry-body">${rightFooterBody}</div>
        </div>
      </aside>`;
    }

    function renderCalculatorPanel() {
      const normGroups = (st.pool && Array.isArray(st.pool.groups))
        ? st.pool.groups.filter(g => g.pool === "normal")
        : [];
      const cr = st.calcResult;
      const condsHtml = st.calcConditions.length ? st.calcConditions.map((c, i) => {
        const lbl = c.condType === "pseudo"
          ? `${c.metric} >= ${c.minValue}`
          : (c.condType === "meta" ? `${c.metric}` : `${c.group}${c.maxTierRank ? ` (T1-T${c.maxTierRank})` : ""}`);
        return `<span class="cs-goal-pill">
          <span>${ctx.escHtml(lbl)}</span>
          ${c.condType === "mod_group" ? `<select class="cs-goal-tier-sel" data-calc-tier-idx="${i}">
            ${[1, 2, 3, 4, 5, 0].map(t => `<option value="${t}" ${(c.maxTierRank || 0) === t ? "selected" : ""}>${t === 0 ? "Any" : `T1-${t}`}</option>`).join("")}
          </select>` : ""}
          <button type="button" class="cs-goal-rm" data-calc-rm="${i}">×</button>
        </span>`;
      }).join("") : `<span class="dim" style="font-size:11px;">Click <b>+ Goal</b> on any mod below, add a Pseudo threshold, or click <b>Auto-Target from My Build</b>.</span>`;

      const tableHtml = cr && cr.ok ? (cr.methods && cr.methods.length ? `<div class="cs-calc-res-wrap">
        <table class="cs-tbl num">
          <thead>
            <tr><th>Method</th><th>Odds</th><th>1 in X</th><th>Avg Cost</th><th>50%</th><th>75%</th><th>90%</th><th></th></tr>
          </thead>
          <tbody>
            ${cr.methods.slice(0, 8).map((m, mi) => {
              const b50 = m.confidence.find(x => x.pct === 50);
              const b75 = m.confidence.find(x => x.pct === 75);
              const b90 = m.confidence.find(x => x.pct === 90);
              return `<tr class="${mi === 0 ? "is-best-row" : ""}">
                <td style="text-align:left;font-weight:${mi === 0 ? "700" : "500"};">${ctx.escHtml(m.name)} <span class="dim" style="font-size:9.5px;">(${m.solverMode === "exact_dp" ? "Exact" : "MC"})</span></td>
                <td style="color:#48a870;">${m.hitProbPct}%</td>
                <td>${m.oneInX}</td>
                <td style="color:var(--gold-bright);font-weight:600;">${m.avgCostEx} Ex</td>
                <td>${b50 ? `${b50.tries} (${b50.costEx}Ex)` : "—"}</td>
                <td>${b75 ? `${b75.tries} (${b75.costEx}Ex)` : "—"}</td>
                <td>${b90 ? `${b90.tries} (${b90.costEx}Ex)` : "—"}</td>
                <td><button type="button" class="btn btn-xs btn-ghost" data-calc-to-sim="${mi}" title="Create Simulator Flowchart from this method">Sim -></button></td>
              </tr>`;
            }).join("")}
          </tbody>
        </table>
      </div>` : `<div class="dim" style="font-size:11px;margin-top:6px;">No single-step method can satisfy all target constraints from this item state — click <b>Send to Simulator</b> for multi-step recipes!</div>`) : "";

      return `<div class="cs-card cs-calc-card">
        <div class="cs-card-hdr">
          <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;">
            <button type="button" class="cs-collapse-btn" id="csToggleCalcBtn">${st.calcOpen ? "▾" : "▸"} Goal Calculator &amp; Exact Odds</button>
            <span class="pill pill-xs num">${st.calcConditions.length} goal${st.calcConditions.length === 1 ? "" : "s"}</span>
            ${cr && cr.alreadySatisfied ? `<span class="pill pill-green pill-xs">Current Item Matches Goal</span>` : ""}
          </div>
          <div style="display:flex;gap:5px;flex-wrap:wrap;">
            <button type="button" class="btn btn-xs btn-amethyst" id="csAutoTargetBtn" ${st.calcBusy ? "disabled" : ""}>Auto-Target from My Build</button>
            <button type="button" class="btn btn-xs btn-brass" id="csRunCalcBtn" ${st.calcBusy ? "disabled" : ""}>${st.calcBusy ? "Computing..." : "Compute Odds"}</button>
            <button type="button" class="btn btn-xs btn-ghost" id="csEmulateOutcomeBtn" ${st.calcBusy || !st.calcConditions.length ? "disabled" : ""}>Emulate Outcome</button>
            <button type="button" class="btn btn-xs btn-ghost" id="csClearCalcBtn">Clear</button>
          </div>
        </div>
        ${st.calcOpen ? `<div class="cs-calc-body">
          <div class="cs-calc-controls">
            <select id="csCalcOpSel" class="cs-select cs-select-xs">
              <option value="and" ${st.calcOp === "and" ? "selected" : ""}>Match ALL (AND)</option>
              <option value="or" ${st.calcOp === "or" ? "selected" : ""}>Match ANY (OR)</option>
              <option value="count" ${st.calcOp === "count" ? "selected" : ""}>Match >= K (COUNT)</option>
              <option value="not" ${st.calcOp === "not" ? "selected" : ""}>Exclude (NOT)</option>
            </select>
            ${st.calcOp === "count" ? `<input id="csCalcMinInp" type="number" min="1" max="6" class="cs-input cs-num-sm" value="${st.calcMinMatches}" />` : ""}
            <select id="csCalcAddModSel" class="cs-select" style="max-width:250px;">
              <option value="">+ Add Target Modifier Group...</option>
              ${normGroups.map(g => `<option value="${ctx.escHtml(g.group)}">[${g.kind[0]}] ${ctx.escHtml(g.topText || g.group)}</option>`).join("")}
            </select>
            <select id="csCalcAddPseudoSel" class="cs-select" style="max-width:196px;">
              <option value="">+ Add Pseudo Threshold...</option>
              <option value="pdps:450">pDPS >= 450</option>
              <option value="total_dps:600">Total DPS >= 600</option>
              <option value="total_ele_res:80">Total Ele Res >= 80%</option>
              <option value="total_life:100">Total Life >= 100</option>
              <option value="move_speed:30">Move Speed >= 30%</option>
              <option value="energy_shield:350">Energy Shield >= 350</option>
            </select>
          </div>
          <div class="cs-goal-pills">${condsHtml}</div>
          ${tableHtml}
        </div>` : ""}
      </div>`;
    }

    function renderModPoolTable() {
      if (!st.pool || !Array.isArray(st.pool.groups)) return "";
      const q = (st.modSearch || "").trim().toLowerCase();
      const basePool = st.pool.groups.filter(g => g.pool === st.poolTab);

      // Collect all tags for positive/negative filter ribbon
      const tagCounts = new Map();
      for (const g of basePool) {
        for (const t of (g.modTags || [])) {
          tagCounts.set(t, (tagCounts.get(t) || 0) + 1);
        }
      }
      const topTags = [...tagCounts.entries()].sort((a, b) => b[1] - a[1]).slice(0, 14);

      const filtered = basePool.filter(g => {
        if (q) {
          const hay = `${g.group} ${g.topText} ${(g.modTags || []).join(" ")}`.toLowerCase();
          if (!hay.includes(q)) return false;
        }
        const gTags = new Set(g.modTags || []);
        for (const pt of st.posTags) {
          if (!gTags.has(pt)) return false;
        }
        for (const nt of st.negTags) {
          if (gTags.has(nt)) return false;
        }
        return true;
      });

      let pSum = 0;
      let sSum = 0;
      let cSum = 0;
      for (const g of basePool) {
        const w = Number(g.groupWeight) || 0;
        if (w <= 0) continue;
        if (g.kind === "Prefix") pSum += w;
        else if (g.kind === "Suffix") sSum += w;
        else if (g.kind === "Corrupted") cSum += w;
      }
      const pWeightTot = Math.max(1, pSum || (st.poolTab === "normal" ? (st.pool.totalPrefixWeight || 1) : 1));
      const sWeightTot = Math.max(1, sSum || (st.poolTab === "normal" ? (st.pool.totalSuffixWeight || 1) : 1));
      const cWeightTot = Math.max(1, cSum);
      const allWeightTot = Math.max(
        1,
        st.poolTab === "corrupted"
          ? cWeightTot
          : ((pSum + sSum) > 0 ? (pSum + sSum) : (pWeightTot + sWeightTot))
      );

      const sideDenomFor = (g) => {
        if (g.kind === "Prefix") return pWeightTot;
        if (g.kind === "Suffix") return sWeightTot;
        if (g.kind === "Corrupted") return cWeightTot;
        return allWeightTot;
      };
      const sorter = (a, b) => {
        if (st.modSort === "weight") return (b.groupWeight || 0) - (a.groupWeight || 0);
        if (st.modSort === "odds") return ((b.groupWeight || 0) / sideDenomFor(b)) - ((a.groupWeight || 0) / sideDenomFor(a));
        if (st.modSort === "ilvl") return (b.topLevel || 0) - (a.topLevel || 0);
        if (st.modSort === "name") return String(a.topText || a.group).localeCompare(String(b.topText || b.group));
        return (b.maxDeltaScore || 0) - (a.maxDeltaScore || 0) || (b.groupWeight || 0) - (a.groupWeight || 0);
      };
      filtered.sort(sorter);

      const existingIds = new Set((st.item && st.item.affixes || []).map(a => a.modId));
      const existingGroups = new Set((st.item && st.item.affixes || []).map(a => a.group));

      const renderGroupList = (list, sideTotalW, title) => `<div class="cs-pool-col">
        <div class="cs-pool-col-hdr">
          <b>${title}</b>
          <span class="dim num">${list.length} groups</span>
        </div>
        <div class="cs-pool-rows">
          ${list.map(g => {
            const gKey = `${g.pool}|${g.kind}|${g.group}`;
            const exp = st.expandedGroups.has(gKey);
            const hasGrp = existingGroups.has(g.group);
            const typePct = ((g.groupWeight / sideTotalW) * 100).toFixed(2);
            const allPct = ((g.groupWeight / allWeightTot) * 100).toFixed(2);
            const topTier = g.tiers && g.tiers[g.tiers.length - 1];
            return `<div class="cs-mod-grp ${hasGrp ? "is-on-item" : ""}">
              <div class="cs-mod-grp-row" data-grp-toggle="${ctx.escHtml(gKey)}">
                <div class="cs-mod-grp-name">
                  <span class="cs-exp-caret">${exp ? "▾" : "▸"}</span>
                  <span title="${ctx.escHtml(g.topText)}">${ctx.escHtml(g.topText || g.group)}</span>
                  ${g.lordTag ? `<span class="pill pill-amethyst pill-xs">${ctx.escHtml(g.lordTag)}</span>` : ""}
                  ${g.bloodvial ? `<span class="pill pill-red pill-xs">${ctx.escHtml(g.bloodvial.replace("Bloodvial of ", ""))}</span>` : ""}
                </div>
                <div class="cs-mod-grp-meta num">
                  ${st.pool.pobScored && Math.abs(g.maxDeltaDpsPct || 0) >= 0.1 ? `<span class="${g.maxDeltaDpsPct > 0 ? "is-good" : "is-bad"}">${ctx.fmtPobPct(g.maxDeltaDpsPct)}</span>` : ""}
                  <span class="dim" title="Available / Total Tiers">${g.eligibleTierCount}/${g.totalBaseTiers}T</span>
                  <span class="dim" title="Max Tier iLvl">i${g.topLevel}</span>
                  <span title="Empirical Spawn Weight">${Math.round(g.groupWeight)}</span>
                  <span class="cs-type-pct" title="Share within ${title} (${allPct}% overall)">${typePct}%</span>
                  ${topTier ? `<button type="button" class="cs-mini-btn" data-quick-toggle-mod="${ctx.escHtml(topTier.modId)}" title="Left-click to add/remove top tier directly on item">${hasGrp ? "−" : "+"}</button>` : ""}
                  <button type="button" class="cs-mini-btn" data-add-goal-grp="${ctx.escHtml(g.group)}" title="Add to Goal Calculator">Goal</button>
                </div>
              </div>
              ${exp ? `<div class="cs-tier-list">
                ${(g.tiers || []).slice().reverse().map(t => {
                  const on = existingIds.has(t.modId);
                  return `<button type="button" class="cs-tier-row ${on ? "is-on" : ""}" data-quick-toggle-mod="${ctx.escHtml(t.modId)}">
                    <span class="cs-tier-rank num">T${t.tierRank}</span>
                    <span class="cs-tier-txt">${ctx.escHtml(t.text)}</span>
                    <span class="cs-tier-meta num">i${t.level} · w:${Math.round(t.weight)} · ${((t.weight / sideTotalW) * 100).toFixed(2)}%${t.deltaDpsPct ? ` · ${ctx.fmtPobPct(t.deltaDpsPct)} DPS` : ""}</span>
                  </button>`;
                }).join("")}
              </div>` : ""}
            </div>`;
          }).join("") || `<div class="dim" style="padding:10px;font-size:11px;">No modifiers match filters.</div>`}
        </div>
      </div>`;

      const prefixes = filtered.filter(g => g.kind === "Prefix");
      const suffixes = filtered.filter(g => g.kind === "Suffix");
      const corrupted = filtered.filter(g => g.kind === "Corrupted");

      const poolBody = st.poolTab === "corrupted"
        ? renderGroupList(corrupted, cWeightTot, "Corrupted Implicits")
        : (st.splitModpool
          ? `<div class="cs-pool-split">${renderGroupList(prefixes, pWeightTot, "Prefixes")}${renderGroupList(suffixes, sWeightTot, "Suffixes")}</div>`
          : renderGroupList(filtered, allWeightTot, "All Modifiers"));

      return `<div class="cs-card cs-modpool-card">
        <div class="cs-pool-toolbar">
          <div class="seg-group">
            ${[["normal", "Explicit"], ["desecrated", "Desecrated"], ["bloodmarked", "Bloodmarked"], ["corrupted", "Corrupted"]].map(([k, lbl]) =>
              `<button type="button" class="seg-btn ${st.poolTab === k ? "active" : ""}" data-cs-pooltab="${k}">${lbl}</button>`
            ).join("")}
          </div>
          <input id="csModSearchInp" type="text" class="cs-input cs-mod-search" placeholder="Filter modifiers or tags..." value="${ctx.escHtml(st.modSearch)}" />
          <select id="csModSortSel" class="cs-select cs-select-xs">
            <option value="impact" ${st.modSort === "impact" ? "selected" : ""}>Sort: PoB2 Impact</option>
            <option value="weight" ${st.modSort === "weight" ? "selected" : ""}>Sort: Weight</option>
            <option value="odds" ${st.modSort === "odds" ? "selected" : ""}>Sort: Odds %</option>
            <option value="ilvl" ${st.modSort === "ilvl" ? "selected" : ""}>Sort: Max iLvl</option>
            <option value="name" ${st.modSort === "name" ? "selected" : ""}>Sort: Name</option>
          </select>
          <button type="button" class="btn btn-xs btn-ghost" id="csSplitToggleBtn">${st.splitModpool ? "Split P/S" : "Combined"}</button>
        </div>
        <div class="cs-tag-ribbon" title="Click tag to include (green); Right-click or Shift-click to exclude (Non-Tag crimson)">
          <span class="dim" style="font-size:10px;">Tags (Shift+Click = Non-Tag):</span>
          ${topTags.map(([tg]) => {
            const cls = st.posTags.has(tg) ? "is-pos" : (st.negTags.has(tg) ? "is-neg" : "");
            const prefix = st.negTags.has(tg) ? "Non-" : "";
            return `<button type="button" class="cs-tag-chip ${cls}" data-cs-tag="${ctx.escHtml(tg)}">${prefix}${ctx.escHtml(tg.replace(/_/g, " "))}</button>`;
          }).join("")}
          ${(st.posTags.size || st.negTags.size) ? `<button type="button" class="cs-tag-chip" id="csClearTagsBtn">Clear Tags</button>` : ""}
        </div>
        ${poolBody}
      </div>`;
    }

    function renderWorkbench() {
      const bases = (st.catalog && st.catalog.bases) || [];
      const groups = [...new Set(bases.map(b => b.group))];
      const groupBases = bases.filter(b => b.group === st.selectedGroup);
      const methods = (st.catalog && st.catalog.methods) || [];
      const catMethods = methods.filter(m => m.category === st.activeCategory);
      const omensCat = (st.catalog && st.catalog.omens) || [];
      const visibleOmens = st.showAllOmens
        ? omensCat
        : omensCat.filter(o => !o.appliesTo.length || o.appliesTo.includes(st.armedAction));
      const pricesMap = (st.catalog && st.catalog.pricesEx) || {};

      // Extra sub-picker for Essences / Socketables / Catalyst
      let subParamHtml = "";
      if (st.activeCategory === "Essences" && st.pool && Array.isArray(st.pool.essences)) {
        subParamHtml = `<div class="cs-param-row">
          <span class="dim" style="font-size:11px;">Essence:</span>
          <select id="csEssenceSel" class="cs-select">
            ${st.pool.essences.map(e => `<option value="${ctx.escHtml(e.essenceName)}" ${e.essenceName === st.selectedEssence ? "selected" : ""}>${ctx.escHtml(e.essenceName)} -> ${ctx.escHtml(e.text)}${e.spawnsFractured ? " [FRACTURED]" : ""}</option>`).join("")}
          </select>
        </div>`;
      } else if (st.activeCategory === "Socketables" && st.pool && Array.isArray(st.pool.augments)) {
        subParamHtml = `<div class="cs-param-row">
          <span class="dim" style="font-size:11px;">Rune / Soul Core / Idol:</span>
          <select id="csAugmentSel" class="cs-select">
            ${st.pool.augments.map(a => `<option value="${ctx.escHtml(a.name)}" ${a.name === st.selectedAugment ? "selected" : ""}>[${ctx.escHtml(a.augmentType)}] ${ctx.escHtml(a.name)} — ${ctx.escHtml(a.modSummary)}</option>`).join("")}
          </select>
        </div>`;
      } else if (st.activeCategory === "Misc" && st.armedAction === "catalyst") {
        subParamHtml = `<div class="cs-param-row">
          <span class="dim" style="font-size:11px;">Catalyst Type:</span>
          <select id="csCatalystSel" class="cs-select cs-select-xs">
            ${CATALYST_TYPES.map(c => `<option value="${c}" ${c === st.selectedCatalyst ? "selected" : ""}>${c[0].toUpperCase() + c.slice(1)} Modifiers</option>`).join("")}
          </select>
        </div>`;
      }

      return `<div class="cs-workbench-grid">
        <div class="cs-wb-main">
          <!-- Base Breadcrumb + iLvl Stepper -->
          <div class="cs-card cs-base-bar">
            <div class="cs-base-pickers">
              <select id="csGroupSel" class="cs-select cs-select-sm" aria-label="Item group">
                ${groups.map(g => `<option value="${ctx.escHtml(g)}" ${g === st.selectedGroup ? "selected" : ""}>${ctx.escHtml(g)}</option>`).join("")}
              </select>
              <span class="dim">›</span>
              <select id="csBaseSel" class="cs-select" aria-label="Base item">
                ${groupBases.map(b => `<option value="${ctx.escHtml(b.name)}" ${st.activeBase && b.name === st.activeBase.name ? "selected" : ""}>${ctx.escHtml(b.name)} (Lv ${b.reqLevel || 1})</option>`).join("")}
              </select>
              <label class="cs-ilvl-wrap num">
                <span>iLvl</span>
                <input id="csIlvlInp" type="number" min="1" max="100" class="cs-input cs-num-sm" value="${st.item ? st.item.itemLevel : 82}" />
              </label>
              <button type="button" class="btn btn-xs btn-ghost" id="csResetBaseBtn" title="Reset to fresh Normal base">Reset</button>
            </div>
            <div class="cs-base-badges">
              <span class="pill pill-green pill-xs" title="Empirical spawn weights from Schema v2 craft_weights.json">${ctx.escHtml(st.pool ? `${st.pool.weightSource} (${st.catalog ? st.catalog.gamePatch : "1.0.1.1"})` : "Weighted")}</span>
            </div>
          </div>

          <!-- 9-Category Crafting Method Bar -->
          <div class="cs-card cs-methods-card">
            <div class="cs-cat-tabs">
              ${METHOD_CATEGORIES.map(c => `<button type="button" class="cs-cat-tab ${st.activeCategory === c ? "active" : ""}" data-cs-cat="${c}">${c}</button>`).join("")}
            </div>
            <div class="cs-method-grid">
              ${catMethods.map(m => {
                const valid = isMethodValidForCurrentItem(m.id);
                const armed = st.armedAction === m.id;
                const px = pricesMap[(m.currencyName || "").toLowerCase()];
                return `<button type="button" class="cs-method-btn ${armed ? "is-armed" : ""} ${!valid ? "is-invalid" : ""}" data-cs-method="${ctx.escHtml(m.id)}" title="${ctx.escHtml(m.shortDesc)}">
                  <span class="cs-m-name">${ctx.escHtml(m.name)}</span>
                  ${px ? `<span class="cs-m-px num">${px < 1 ? px.toFixed(2) : Math.round(px)} Ex</span>` : ""}
                </button>`;
              }).join("")}
            </div>
            ${subParamHtml}
            <div class="cs-omen-strip">
              <div class="cs-omen-hdr">
                <span class="dim" style="font-size:10.5px;">Active Omens &amp; Kalguuran Sagas (${st.selectedOmens.size} armed):</span>
                <button type="button" class="btn btn-xs btn-ghost" id="csToggleAllOmensBtn">${st.showAllOmens ? "Compatible Only" : `Show All (${omensCat.length})`}</button>
              </div>
              <div class="cs-omen-chips">
                ${visibleOmens.map(o => {
                  const on = st.selectedOmens.has(o.name);
                  return `<button type="button" class="cs-omen-chip ${on ? "is-on" : ""} ${o.isSaga ? "is-saga" : ""}" data-cs-omen="${ctx.escHtml(o.name)}" title="${ctx.escHtml(o.shortDesc)}">${ctx.escHtml(o.name.replace(/^Omen of (the )?/i, ""))}</button>`;
                }).join("") || `<span class="dim" style="font-size:11px;">No Omens apply to this method.</span>`}
              </div>
            </div>
          </div>

          <!-- Merged Goal Calculator (Phase 2) -->
          ${renderCalculatorPanel()}

          <!-- Sortable Split Prefix/Suffix Modpool -->
          ${renderModPoolTable()}
        </div>
        ${renderItemCardDock()}
      </div>`;
    }

    function renderRecombinator() {
      const renderSide = (side, item, selSet, costVal) => {
        const aff = (item && item.affixes) || [];
        return `<div class="cs-card">
          <div class="cs-card-hdr">
            <b>Item ${side}: ${ctx.escHtml(item ? `${item.name || item.baseName} (iLvl ${item.itemLevel})` : "Empty")}</b>
            <div style="display:flex;gap:5px;align-items:center;">
              <button type="button" class="btn btn-xs btn-ghost" data-rec-load-wb="${side}">From Workbench</button>
              <label class="cs-field-inline num"><span>Cost Ex</span><input type="number" class="cs-input cs-num-sm" data-rec-cost="${side}" value="${costVal}" /></label>
            </div>
          </div>
          <div class="cs-rec-modlist">
            ${aff.length ? aff.map(a => {
              const on = selSet.has(a.modId);
              return `<label class="cs-rec-mod ${on ? "is-on" : ""}">
                <input type="checkbox" data-rec-chk="${side}" data-rec-mid="${ctx.escHtml(a.modId)}" ${on ? "checked" : ""} />
                <span class="cs-af-kind ${a.kind === "Prefix" ? "is-p" : "is-s"}">${a.kind[0]}${a.tierRank || ""}</span>
                <span>${ctx.escHtml((a.templateLines || [a.modId]).join(" / "))}</span>
                <span class="dim num">iLvl ${a.level}</span>
              </label>`;
            }).join("") : `<div class="dim" style="font-size:11px;">Add modifiers in Workbench or load from Craft Stash.</div>`}
          </div>
        </div>`;
      };

      const rr = st.recombResult;
      return `<div class="cs-recomb-wrap">
        <div class="cs-recomb-sides">
          ${renderSide("A", st.recombItemA, st.recombSelA, st.recombCostA)}
          ${renderSide("B", st.recombItemB, st.recombSelB, st.recombCostB)}
        </div>
        <div class="cs-card mt-10">
          <div class="cs-card-hdr">
            <label style="display:inline-flex;align-items:center;gap:8px;cursor:pointer;">
              <input type="checkbox" id="csRecLuckyChk" ${st.recombLucky ? "checked" : ""} />
              <b>Use Omen of Recombination (Lucky: 1 - (1 - p)^2)</b>
            </label>
            <button type="button" class="btn btn-sm btn-brass" id="csRecRunBtn">Calculate Recombinator Odds</button>
          </div>
          ${rr && rr.ok ? `
            <div class="cs-sim-kpis num mt-8">
              <div class="cs-kpi"><div class="cs-kpi-lbl">Effective Odds</div><div class="cs-kpi-val is-good">${rr.effectiveSuccessPct}%</div><div class="cs-kpi-sub">1 in ${rr.oneInX}</div></div>
              <div class="cs-kpi"><div class="cs-kpi-lbl">Raw vs Lucky</div><div class="cs-kpi-val">${rr.rawSuccessPct}% -> ${rr.luckySuccessPct}%</div><div class="cs-kpi-sub">${rr.recommendLucky ? `Lucky saves ${rr.luckySavesEx} Ex` : "Raw cheaper"}</div></div>
              <div class="cs-kpi"><div class="cs-kpi-lbl">Expected Cost</div><div class="cs-kpi-val is-gold">${rr.expectedCostEx} Ex</div><div class="cs-kpi-sub">${rr.expectedCostDiv} Div</div></div>
              <div class="cs-kpi"><div class="cs-kpi-lbl">Output Base / iLvl</div><div class="cs-kpi-val">iLvl ${rr.outputIlvl}</div><div class="cs-kpi-sub">Base A ${rr.baseARetentionPct}%</div></div>
            </div>
            ${(rr.warnings || []).map(w => `<div class="cs-alert-warn mt-8">${ctx.escHtml(w)}</div>`).join("")}
          ` : `<div class="dim mt-8" style="font-size:11.5px;">Select target modifiers from Item A and Item B, then click <b>Calculate Recombinator Odds</b>.</div>`}
        </div>
      </div>`;
    }

    function renderDataBrowser() {
      const bases = (st.catalog && st.catalog.bases) || [];
      const groups = ["All", ...new Set(bases.map(b => b.group))];
      const q = (st.dataSearch || "").trim().toLowerCase();
      const rows = bases.filter(b => {
        if (st.dataGroupFilter !== "All" && b.group !== st.dataGroupFilter) return false;
        if (q && !`${b.name} ${b.itemType} ${b.implicit}`.toLowerCase().includes(q)) return false;
        return true;
      });
      return `<div class="cs-card">
        <div class="cs-card-hdr">
          <div>
            <b>PoE 2 ${ctx.escHtml(st.catalog ? st.catalog.gamePatch : "1.0.1.1")} Local Bases &amp; Empirical Weights Database</b>
            <div class="dim num" style="font-size:11px;">${bases.length} craftable bases · ${st.catalog ? st.catalog.weightCount : 0} empirical weights · ${st.catalog ? st.catalog.overrideCount : 0} tagOverrides · Source: ${ctx.escHtml(st.catalog ? st.catalog.weightSource : "")}</div>
          </div>
          <div style="display:flex;gap:6px;">
            <select id="csDataGrpSel" class="cs-select cs-select-xs">${groups.map(g => `<option value="${ctx.escHtml(g)}" ${g === st.dataGroupFilter ? "selected" : ""}>${ctx.escHtml(g)}</option>`).join("")}</select>
            <input id="csDataSearchInp" class="cs-input" type="text" placeholder="Search bases or implicits..." value="${ctx.escHtml(st.dataSearch)}" />
          </div>
        </div>
        <div class="cs-data-table-wrap">
          <table class="cs-tbl num">
            <thead><tr><th>Base</th><th>Type</th><th>Lv</th><th>Sockets</th><th>Implicit</th><th></th></tr></thead>
            <tbody>
              ${rows.slice(0, 120).map(b => `<tr>
                <td style="text-align:left;font-weight:600;">${ctx.escHtml(b.name)}</td>
                <td>${ctx.escHtml(b.itemType)}</td>
                <td>${b.reqLevel || 1}</td>
                <td>${b.socketLimit || 0}</td>
                <td style="text-align:left;color:var(--text-2);">${ctx.escHtml(b.implicit || "—")}</td>
                <td><button type="button" class="btn btn-xs btn-ghost" data-data-open-base="${ctx.escHtml(b.name)}">Craft</button></td>
              </tr>`).join("")}
            </tbody>
          </table>
        </div>
      </div>`;
    }

    function renderStashView() {
      return `<div class="cs-card">
        <div class="cs-card-hdr">
          <b>Local Craft Stash (${st.stashItems.length} saved items in %APPDATA%\\Omen\\craft_stash.json)</b>
          <button type="button" class="btn btn-xs btn-brass" id="csStashSaveCurrentBtn">Save Active Workbench Item</button>
        </div>
        <div class="cs-stash-grid">
          ${st.stashItems.map((en, idx) => `<div class="cs-sample-card">
            <div class="cs-sample-hdr">
              <b>${ctx.escHtml(en.label)}</b>
              <div style="display:flex;gap:4px;">
                <button type="button" class="btn btn-xs btn-brass" data-stash-load="${idx}">Load</button>
                <button type="button" class="btn btn-xs btn-ghost" data-stash-reca="${idx}">Rec A</button>
                <button type="button" class="btn btn-xs btn-ghost" data-stash-recb="${idx}">Rec B</button>
                <button type="button" class="btn btn-xs btn-ghost" data-stash-del="${ctx.escHtml(en.id)}">×</button>
              </div>
            </div>
            <pre class="cs-raw-preview">${ctx.escHtml(en.rawText || "")}</pre>
          </div>`).join("") || `<div class="dim" style="font-size:11.5px;padding:12px;">No stashed crafts yet — click <b>Stash</b> on the Workbench item card to save imprints & projects.</div>`}
        </div>
      </div>`;
    }

    function render() {
      const root = getRoot();
      if (!root) return;

      if (!ctx.isLocalBridge) {
        root.innerHTML = `<div class="cs-empty-panel">Craft Studio requires the local Omen Rust + PoB2 bridge.</div>`;
        return;
      }
      if (st.loadingCatalog && !st.catalog) {
        root.innerHTML = `<div class="cs-empty-panel">Loading PoE 2 1.0.1.1 Base Catalog &amp; Empirical Spawn Weights...</div>`;
        return;
      }
      if (st.error && !st.catalog) {
        root.innerHTML = `<div class="cs-empty-panel">${ctx.escHtml(st.error)} <button type="button" class="btn btn-sm btn-brass mt-8" id="csRetryBootBtn">Retry</button></div>`;
        const rb = root.querySelector("#csRetryBootBtn");
        if (rb) rb.onclick = () => ensureBooted();
        return;
      }

      const effGear = ctx.getEffectiveGearMap ? ctx.getEffectiveGearMap() : {};
      const eqSlots = Object.entries(effGear).filter(([, v]) => v && v.raw);
      const lastEvalRaw = ctx.state && ctx.state.lastEvaluated && ctx.state.lastEvaluated.raw;

      let bodyHtml = "";
      if (st.subView === "workbench") bodyHtml = renderWorkbench();
      else if (st.subView === "simulator") bodyHtml = simMod ? simMod.render(studioHandle) : "";
      else if (st.subView === "recombinator") bodyHtml = renderRecombinator();
      else if (st.subView === "data") bodyHtml = renderDataBrowser();
      else bodyHtml = renderStashView();

      const importModalHtml = st.importModalOpen ? `<div class="cs-import-modal">
        <div class="cs-card-hdr">
          <b>Import PoE 2 Item (Supports BOTH Plain Ctrl+C &amp; Ctrl+Alt+C!)</b>
          <button type="button" class="btn btn-xs btn-ghost" id="csCloseImportBtn">×</button>
        </div>
        <textarea id="csImportTextarea" rows="7" class="mono-textarea" placeholder="Paste any PoE 2 item copied with Ctrl+C or Ctrl+Alt+C..."></textarea>
        <div style="display:flex;justify-content:flex-end;gap:6px;margin-top:8px;">
          <button type="button" class="btn btn-sm btn-brass" id="csDoImportBtn">Parse &amp; Load</button>
        </div>
      </div>` : "";

      root.innerHTML = `
        <div class="cs-header-bar">
          <div class="cs-subview-tabs">
            ${[
              ["workbench", "Workbench"],
              ["simulator", "Simulator"],
              ["recombinator", "Recombinator"],
              ["data", "Data & Weights"],
              ["stash", `Craft Stash (${st.stashItems.length})`]
            ].map(([k, lbl]) => `<button type="button" class="cs-sub-tab ${st.subView === k ? "active" : ""}" data-cs-sub="${k}">${lbl}</button>`).join("")}
          </div>
          <div class="cs-quick-loaders">
            ${eqSlots.length ? `<select id="csEquippedSel" class="cs-select cs-select-xs" title="Load equipped item from your character">
              <option value="">From Equipped Slot...</option>
              ${eqSlots.map(([sl, it]) => `<option value="${ctx.escHtml(sl)}">${ctx.escHtml(sl)}: ${ctx.escHtml(it.displayName || it.name || "Item")}</option>`).join("")}
            </select>` : ""}
            ${lastEvalRaw ? `<button type="button" class="btn btn-xs btn-ghost" id="csLoadLastCtrlDBtn" title="Load last Ctrl+D price-checked item">Last Ctrl+D</button>` : ""}
            <button type="button" class="btn btn-xs btn-ghost" id="csOpenImportBtn">Import Paste</button>
            <button type="button" class="btn btn-xs btn-ghost" id="csOpenCoeBtn" title="Open active item in Craft of Exile PoE 2 Beta">CoE 2 ↗</button>
            <label class="cs-toggle-pill ${st.holdAlt ? "is-on" : ""}" title="Show advanced Ctrl+Alt+C tier & roll ranges"><input type="checkbox" id="csHoldAltChk" ${st.holdAlt ? "checked" : ""} />ALT</label>
            <label class="cs-toggle-pill ${st.bypassLimits ? "is-on" : ""}" title="Sandbox mode: bypass rarity/corrupted/affix locks"><input type="checkbox" id="csBypassChk" ${st.bypassLimits ? "checked" : ""} />Sandbox</label>
          </div>
        </div>
        ${importModalHtml}
        <div class="cs-body-stage">${bodyHtml}</div>
      `;

      bindEvents(root, effGear, lastEvalRaw);
    }

    function bindEvents(root, effGear, lastEvalRaw) {
      root.querySelectorAll("[data-cs-sub]").forEach(b => {
        b.onclick = () => { st.subView = b.dataset.csSub; render(); };
      });
      const eqSel = root.querySelector("#csEquippedSel");
      if (eqSel) {
        eqSel.onchange = () => {
          const sl = eqSel.value;
          if (sl && effGear[sl] && effGear[sl].raw) importFromRawText(effGear[sl].raw, true);
        };
      }
      const lastBtn = root.querySelector("#csLoadLastCtrlDBtn");
      if (lastBtn && lastEvalRaw) lastBtn.onclick = () => importFromRawText(lastEvalRaw, true);
      const impBtn = root.querySelector("#csOpenImportBtn");
      if (impBtn) impBtn.onclick = () => { st.importModalOpen = !st.importModalOpen; render(); };
      const clsImp = root.querySelector("#csCloseImportBtn");
      if (clsImp) clsImp.onclick = () => { st.importModalOpen = false; render(); };
      const doImp = root.querySelector("#csDoImportBtn");
      if (doImp) {
        doImp.onclick = () => {
          const ta = root.querySelector("#csImportTextarea");
          if (ta && ta.value.trim()) importFromRawText(ta.value, true);
        };
      }
      const coeBtn = root.querySelector("#csOpenCoeBtn");
      if (coeBtn) coeBtn.onclick = () => openInCraftOfExile();
      const altChk = root.querySelector("#csHoldAltChk");
      if (altChk) altChk.onchange = () => { st.holdAlt = altChk.checked; render(); };
      const bypChk = root.querySelector("#csBypassChk");
      if (bypChk) bypChk.onchange = () => { st.bypassLimits = bypChk.checked; render(); };

      if (st.subView === "simulator" && simMod) {
        simMod.bindEvents(root, studioHandle);
        return;
      }

      if (st.subView === "recombinator") {
        root.querySelectorAll("[data-rec-load-wb]").forEach(btn => {
          btn.onclick = () => {
            if (!st.item) return;
            if (btn.dataset.recLoadWb === "A") { st.recombItemA = JSON.parse(JSON.stringify(st.item)); st.recombSelA.clear(); }
            else { st.recombItemB = JSON.parse(JSON.stringify(st.item)); st.recombSelB.clear(); }
            st.recombResult = null;
            render();
          };
        });
        root.querySelectorAll("[data-rec-chk]").forEach(chk => {
          chk.onchange = () => {
            const set = chk.dataset.recChk === "A" ? st.recombSelA : st.recombSelB;
            if (chk.checked) set.add(chk.dataset.recMid);
            else set.delete(chk.dataset.recMid);
            render();
          };
        });
        root.querySelectorAll("[data-rec-cost]").forEach(inp => {
          inp.onchange = () => {
            if (inp.dataset.recCost === "A") st.recombCostA = Number(inp.value) || 0;
            else st.recombCostB = Number(inp.value) || 0;
          };
        });
        const lk = root.querySelector("#csRecLuckyChk");
        if (lk) lk.onchange = () => { st.recombLucky = lk.checked; };
        const runRec = root.querySelector("#csRecRunBtn");
        if (runRec) runRec.onclick = () => runRecombinator();
        return;
      }

      if (st.subView === "data") {
        const gs = root.querySelector("#csDataGrpSel");
        if (gs) gs.onchange = () => { st.dataGroupFilter = gs.value; render(); };
        const ds = root.querySelector("#csDataSearchInp");
        if (ds) ds.oninput = () => { st.dataSearch = ds.value; render(); };
        root.querySelectorAll("[data-data-open-base]").forEach(b => {
          b.onclick = async () => {
            st.subView = "workbench";
            await selectBase(b.dataset.dataOpenBase, st.item ? st.item.itemLevel : 82);
          };
        });
        return;
      }

      if (st.subView === "stash") {
        const sv = root.querySelector("#csStashSaveCurrentBtn");
        if (sv) sv.onclick = () => saveCurrentToStash();
        root.querySelectorAll("[data-stash-load]").forEach(b => {
          b.onclick = () => {
            const en = st.stashItems[Number(b.dataset.stashLoad)];
            if (en && en.item) studioHandle.loadCraftItemObject(en.item, `Loaded "${en.label}"`);
          };
        });
        root.querySelectorAll("[data-stash-reca]").forEach(b => {
          b.onclick = () => {
            const en = st.stashItems[Number(b.dataset.stashReca)];
            if (en && en.item) { st.recombItemA = JSON.parse(JSON.stringify(en.item)); st.recombSelA.clear(); st.subView = "recombinator"; render(); }
          };
        });
        root.querySelectorAll("[data-stash-recb]").forEach(b => {
          b.onclick = () => {
            const en = st.stashItems[Number(b.dataset.stashRecb)];
            if (en && en.item) { st.recombItemB = JSON.parse(JSON.stringify(en.item)); st.recombSelB.clear(); st.subView = "recombinator"; render(); }
          };
        });
        root.querySelectorAll("[data-stash-del]").forEach(b => {
          b.onclick = () => deleteStashEntry(b.dataset.stashDel);
        });
        return;
      }

      // Workbench bindings
      const grpSel = root.querySelector("#csGroupSel");
      if (grpSel) {
        grpSel.onchange = () => {
          st.selectedGroup = grpSel.value;
          const first = st.catalog && st.catalog.bases.find(b => b.group === st.selectedGroup);
          if (first) selectBase(first.name, st.item ? st.item.itemLevel : 82);
          else render();
        };
      }
      const baseSel = root.querySelector("#csBaseSel");
      if (baseSel) baseSel.onchange = () => selectBase(baseSel.value, st.item ? st.item.itemLevel : 82);
      const ilvlInp = root.querySelector("#csIlvlInp");
      if (ilvlInp) {
        ilvlInp.onchange = () => applyEdit({ op: "set_meta", flag: "ilvl", numVal: Math.max(1, Math.min(100, Number(ilvlInp.value) || 82)) });
      }
      const rstBtn = root.querySelector("#csResetBaseBtn");
      if (rstBtn) rstBtn.onclick = () => applyArmedAction("generate_normal");

      root.querySelectorAll("[data-cs-cat]").forEach(b => {
        b.onclick = () => {
          st.activeCategory = b.dataset.csCat;
          const firstM = st.catalog && st.catalog.methods.find(m => m.category === st.activeCategory);
          if (firstM) st.armedAction = firstM.id;
          render();
        };
      });
      root.querySelectorAll("[data-cs-method]").forEach(b => {
        b.onclick = () => {
          const mid = b.dataset.csMethod;
          if (st.armedAction === mid && isMethodValidForCurrentItem(mid)) {
            applyArmedAction(mid);
          } else {
            st.armedAction = mid;
            render();
          }
        };
      });
      const essSel = root.querySelector("#csEssenceSel");
      if (essSel) essSel.onchange = () => { st.selectedEssence = essSel.value; };
      const augSel = root.querySelector("#csAugmentSel");
      if (augSel) augSel.onchange = () => { st.selectedAugment = augSel.value; };
      const catSel = root.querySelector("#csCatalystSel");
      if (catSel) catSel.onchange = () => { st.selectedCatalyst = catSel.value; };

      const togOmens = root.querySelector("#csToggleAllOmensBtn");
      if (togOmens) togOmens.onclick = () => { st.showAllOmens = !st.showAllOmens; render(); };
      root.querySelectorAll("[data-cs-omen]").forEach(b => {
        b.onclick = () => {
          const nm = b.dataset.csOmen;
          if (st.selectedOmens.has(nm)) st.selectedOmens.delete(nm);
          else st.selectedOmens.add(nm);
          render();
        };
      });

      // Right Dock Item Card + Unveil + Meta + Telemetry
      const applyBtn = root.querySelector("#csApplyArmedBtn");
      if (applyBtn) applyBtn.onclick = () => applyArmedAction();
      root.querySelectorAll("[data-unveil-idx]").forEach(b => {
        b.onclick = () => applyUnveil(Number(b.dataset.unveilIdx), false);
      });
      const rerBtn = root.querySelector("#csUnveilRerollBtn");
      if (rerBtn) rerBtn.onclick = () => applyUnveil(null, true);

      root.querySelectorAll("[data-af-rm]").forEach(b => {
        b.onclick = () => applyEdit({ op: "remove_affix", affixIndex: Number(b.dataset.afRm) });
      });
      root.querySelectorAll("[data-af-frac]").forEach(b => {
        b.onclick = () => applyEdit({ op: "toggle_flag", flag: "fractured", affixIndex: Number(b.dataset.afFrac) });
      });
      root.querySelectorAll("[data-af-edit]").forEach(b => {
        b.onclick = () => {
          const i = Number(b.dataset.afEdit);
          st.editingAffixIdx = st.editingAffixIdx === i ? -1 : i;
          render();
        };
      });
      root.querySelectorAll("[data-af-save]").forEach(b => {
        b.onclick = () => {
          const i = Number(b.dataset.afSave);
          const wrap = b.closest(".cs-af-editor");
          const vals = Array.from(wrap.querySelectorAll("[data-af-val]")).map(inp => Number(inp.value) || 0);
          applyEdit({ op: "set_values", affixIndex: i, values: vals });
        };
      });

      const rarSel = root.querySelector("#csRarityQuickSel");
      if (rarSel) rarSel.onchange = () => applyEdit({ op: "set_meta", flag: "rarity", strVal: rarSel.value });
      const mqBtn = root.querySelector("#csMetaQualBtn");
      if (mqBtn) mqBtn.onclick = () => applyEdit({ op: "set_meta", flag: "quality", numVal: (st.item && st.item.quality >= 20) ? 0 : 20 });
      const msBtn = root.querySelector("#csMetaSockBtn");
      if (msBtn) msBtn.onclick = () => applyEdit({ op: "set_meta", flag: "sockets", numVal: ((st.item && st.item.sockets) || 0) + 1 });
      const mcBtn = root.querySelector("#csMetaCorrBtn");
      if (mcBtn) mcBtn.onclick = () => applyEdit({ op: "toggle_flag", flag: "corrupted" });
      const msaBtn = root.querySelector("#csMetaSancBtn");
      if (msaBtn) msaBtn.onclick = () => applyEdit({ op: "toggle_flag", flag: "sanctified" });
      const clrR = root.querySelector("#csClearRunesBtn");
      if (clrR) clrR.onclick = () => applyEdit({ op: "clear_runes" });

      const uBtn = root.querySelector("#csUndoBtn");
      if (uBtn) uBtn.onclick = () => doUndo();
      const rBtn = root.querySelector("#csRedoBtn");
      if (rBtn) rBtn.onclick = () => doRedo();
      const cpBtn = root.querySelector("#csCopyItemBtn");
      if (cpBtn) cpBtn.onclick = () => ctx.copyText(st.holdAlt ? st.rawTextAdvanced : st.rawText, "Copied PoE 2 item text!");
      const stBtn = root.querySelector("#csSaveStashBtn");
      if (stBtn) stBtn.onclick = () => saveCurrentToStash();
      const trBtn = root.querySelector("#csOpenTrade2Btn");
      if (trBtn && st.liveTradeUrl) trBtn.onclick = () => ctx.openExternalUrl(st.liveTradeUrl);

      root.querySelectorAll("[data-cs-rtab]").forEach(b => {
        b.onclick = () => { st.rightTab = b.dataset.csRtab; render(); };
      });
      const rstSp = root.querySelector("#csResetSpendBtn");
      if (rstSp) rstSp.onclick = () => { st.spendMap = {}; st.totalSpendEx = 0; render(); };
      const svSnap = root.querySelector("#csSaveSnapBtn");
      if (svSnap && st.item) {
        svSnap.onclick = () => {
          st.snapshots.unshift({ label: `${st.item.rarity} ${st.item.affixes.length}m`, item: JSON.parse(JSON.stringify(st.item)) });
          if (st.snapshots.length > 6) st.snapshots.pop();
          ctx.showToast("Saved Snapshot Imprint");
          render();
        };
      }
      root.querySelectorAll("[data-restore-snap]").forEach(b => {
        b.onclick = () => {
          const sn = st.snapshots[Number(b.dataset.restoreSnap)];
          if (sn && sn.item) studioHandle.loadCraftItemObject(sn.item, "Restored Imprint Snapshot");
        };
      });
      const cpHist = root.querySelector("#csCopyHistRule10Btn");
      if (cpHist) {
        cpHist.onclick = () => {
          const md = `### Rule 10 Crafting History — ${st.item ? st.item.baseName : "Item"}\n`
            + st.history.slice().reverse().map((h, i) => `${i + 1}. ${h.summary}${h.costEx ? ` (${h.costEx} Ex)` : ""}`).join("\n");
          ctx.copyText(md, "Copied History Rule 10!");
        };
      }

      // Goal Calculator bindings
      const tcBtn = root.querySelector("#csToggleCalcBtn");
      if (tcBtn) tcBtn.onclick = () => { st.calcOpen = !st.calcOpen; render(); };
      const atBtn = root.querySelector("#csAutoTargetBtn");
      if (atBtn) atBtn.onclick = () => autoTargetFromBuild();
      const rcBtn = root.querySelector("#csRunCalcBtn");
      if (rcBtn) rcBtn.onclick = () => runGoalCalculator(false);
      const emBtn = root.querySelector("#csEmulateOutcomeBtn");
      if (emBtn) emBtn.onclick = () => runGoalCalculator(true);
      const clBtn = root.querySelector("#csClearCalcBtn");
      if (clBtn) clBtn.onclick = () => { st.calcConditions = []; st.calcResult = null; render(); };
      const opSel = root.querySelector("#csCalcOpSel");
      if (opSel) opSel.onchange = () => { st.calcOp = opSel.value; render(); };
      const kmInp = root.querySelector("#csCalcMinInp");
      if (kmInp) kmInp.onchange = () => { st.calcMinMatches = Math.max(1, Number(kmInp.value) || 1); };
      const addModSel = root.querySelector("#csCalcAddModSel");
      if (addModSel) {
        addModSel.onchange = () => {
          if (!addModSel.value) return;
          st.calcConditions.push({ condType: "mod_group", group: addModSel.value, maxTierRank: 3 });
          st.calcResult = null;
          render();
        };
      }
      const addPsSel = root.querySelector("#csCalcAddPseudoSel");
      if (addPsSel) {
        addPsSel.onchange = () => {
          if (!addPsSel.value) return;
          const [metric, val] = addPsSel.value.split(":");
          st.calcConditions.push({ condType: "pseudo", metric, minValue: Number(val) });
          st.calcResult = null;
          render();
        };
      }
      root.querySelectorAll("[data-calc-rm]").forEach(b => {
        b.onclick = () => { st.calcConditions.splice(Number(b.dataset.calcRm), 1); st.calcResult = null; render(); };
      });
      root.querySelectorAll("[data-calc-tier-idx]").forEach(sel => {
        sel.onchange = () => {
          const i = Number(sel.dataset.calcTierIdx);
          const v = Number(sel.value) || 0;
          if (st.calcConditions[i]) st.calcConditions[i].maxTierRank = v > 0 ? v : undefined;
        };
      });
      root.querySelectorAll("[data-calc-to-sim]").forEach(b => {
        b.onclick = () => {
          const row = st.calcResult && st.calcResult.methods && st.calcResult.methods[Number(b.dataset.calcToSim)];
          if (simMod && st.item) {
            simMod.importFromCalculator(st.item, {
              groups: [{ op: st.calcOp, minMatches: st.calcOp === "count" ? st.calcMinMatches : undefined, conditions: st.calcConditions }]
            }, row, st.pool);
            st.subView = "simulator";
            render();
          }
        };
      });

      // Modpool bindings
      root.querySelectorAll("[data-cs-pooltab]").forEach(b => {
        b.onclick = () => { st.poolTab = b.dataset.csPooltab; render(); };
      });
      const msInp = root.querySelector("#csModSearchInp");
      if (msInp) {
        msInp.oninput = () => {
          st.modSearch = msInp.value;
          const pos = msInp.selectionStart;
          render();
          const next = document.getElementById("csModSearchInp");
          if (next) { next.focus(); if (pos != null) next.setSelectionRange(pos, pos); }
        };
      }
      const mSort = root.querySelector("#csModSortSel");
      if (mSort) mSort.onchange = () => { st.modSort = mSort.value; render(); };
      const spBtn = root.querySelector("#csSplitToggleBtn");
      if (spBtn) spBtn.onclick = () => { st.splitModpool = !st.splitModpool; render(); };
      root.querySelectorAll("[data-cs-tag]").forEach(b => {
        const tg = b.dataset.csTag;
        b.onclick = (ev) => {
          if (ev.shiftKey) {
            st.posTags.delete(tg);
            if (st.negTags.has(tg)) st.negTags.delete(tg); else st.negTags.add(tg);
          } else {
            st.negTags.delete(tg);
            if (st.posTags.has(tg)) st.posTags.delete(tg); else st.posTags.add(tg);
          }
          render();
        };
        b.oncontextmenu = (ev) => {
          ev.preventDefault();
          st.posTags.delete(tg);
          if (st.negTags.has(tg)) st.negTags.delete(tg); else st.negTags.add(tg);
          render();
        };
      });
      const clrTg = root.querySelector("#csClearTagsBtn");
      if (clrTg) clrTg.onclick = () => { st.posTags.clear(); st.negTags.clear(); render(); };

      root.querySelectorAll("[data-grp-toggle]").forEach(row => {
        row.onclick = (ev) => {
          if (ev.target.closest("button")) return;
          const k = row.dataset.grpToggle;
          if (st.expandedGroups.has(k)) st.expandedGroups.delete(k);
          else st.expandedGroups.add(k);
          render();
        };
      });
      root.querySelectorAll("[data-quick-toggle-mod]").forEach(b => {
        b.onclick = (ev) => {
          ev.stopPropagation();
          applyEdit({ op: "toggle_mod", modId: b.dataset.quickToggleMod });
        };
      });
      root.querySelectorAll("[data-add-goal-grp]").forEach(b => {
        b.onclick = (ev) => {
          ev.stopPropagation();
          const grp = b.dataset.addGoalGrp;
          if (!st.calcConditions.some(c => c.condType === "mod_group" && c.group === grp)) {
            st.calcConditions.push({ condType: "mod_group", group: grp, maxTierRank: 3 });
          }
          st.calcOpen = true;
          st.calcResult = null;
          render();
        };
      });
    }

    function handleKeydown(e) {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") {
        e.preventDefault();
        if (e.shiftKey) doRedo();
        else doUndo();
        return true;
      }
      return false;
    }

    return {
      ensureBooted,
      render,
      openWithItem,
      handleKeydown
    };
  };
})();
