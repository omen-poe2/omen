/* ==========================================================================
   ARC Overdrive — PoE 2 Companion Frontend (Modular ES5/ES6, Zero Dependencies)
   ========================================================================== */
(() => {
  "use strict";

  const {
    VENDOR_REGEX,
    COOP_ARCHETYPES,
    normalizeCoopArchetypeKey,
    TOWN_ZONES,
    GEAR_SLOTS,
    POE2_GEM_OVERRIDES,
    ZONE_GPS,
    DEFAULT_STAGES,
    ACTS,
    NEUTRAL_WAYSTONE_FALLBACK_REGEX,
    DEFAULT_MAIN_TREE_STEPS,
    DEFAULT_ASC_TREE_STEPS,
    DEFAULT_LEVEL_UPGRADE_ROADMAP
  } = window.OmenModules.seedData;
  let STAGES = DEFAULT_STAGES;
  let MAIN_TREE_STEPS = DEFAULT_MAIN_TREE_STEPS;
  let ASC_TREE_STEPS = DEFAULT_ASC_TREE_STEPS;
  let LEVEL_UPGRADE_ROADMAP = DEFAULT_LEVEL_UPGRADE_ROADMAP;

  // =========================================================================
  // PERSISTED STATE & RUNTIME GLOBALS
  // =========================================================================
  const STORAGE_KEY = "arc_overdrive_poe2_1_0_state_v3";
  let rawSaved = null;
  try { rawSaved = JSON.parse(localStorage.getItem(STORAGE_KEY) || "null"); } catch (_) {}
  const hasLocalAllocated = !!(rawSaved && typeof rawSaved.allocatedCount === "number");
  const hasLocalAscAllocated = !!(rawSaved && typeof rawSaved.ascAllocatedCount === "number");

  let state = {
    level: 1, checked: {}, checkedUpgrades: {}, upgradeFilter: "due", activeTab: "overview", actFilter: "AUTO", hideDone: false,
    tradeBudget: "15ex", advisorView: "slots", advisorShowAllSlots: false, inspectorTab: "compare",
    buildProfile: "freeform", coopArchetype: "minion_witch", onboardingDismissed: false, onboardingClass: "",
    charName: "", currentZone: "", currentAreaLevel: null, zoneDeaths: 0,
    allocatedCount: 0, allocatedOrders: null, ascAllocatedCount: 0, freeformNodeIds: [], freeformAttrOverrides: {},
    equippedXbow: null, equippedGear: {}, lastEvaluated: null,
    zoneEnteredAt: Date.now(), townSeconds: 0, combatSeconds: 0, recentRuns: []
  };
  if (rawSaved && typeof rawSaved === "object") state = { ...state, ...rawSaved };
  if (typeof state.onboardingClass !== "string") state.onboardingClass = "";
  if (!Array.isArray(state.freeformNodeIds)) state.freeformNodeIds = [];
  state.freeformNodeIds = [...new Set(state.freeformNodeIds.map(String).filter(Boolean))];
  if (!state.freeformAttrOverrides || typeof state.freeformAttrOverrides !== "object" || Array.isArray(state.freeformAttrOverrides)) {
    state.freeformAttrOverrides = {};
  }
  if (!state.checkedUpgrades || typeof state.checkedUpgrades !== "object") state.checkedUpgrades = {};
  if (!["due", "all", "upcoming"].includes(state.upgradeFilter)) state.upgradeFilter = "due";
  if (!["any", "5ex", "15ex", "50ex", "1div"].includes(state.tradeBudget)) state.tradeBudget = "15ex";
  // Migrate legacy 6-tab advisorView keys cleanly to v6.0 4-tab model
  if (state.advisorView === "top") { state.advisorView = "slots"; state.advisorShowAllSlots = false; }
  else if (state.advisorView === "all") { state.advisorView = "slots"; state.advisorShowAllSlots = true; }
  else if (state.advisorView === "runes" || state.advisorView === "anoints") { state.advisorView = "augments"; }
  if (!["slots", "market", "uniques", "augments"].includes(state.advisorView)) state.advisorView = "slots";
  if (!["compare", "price", "craft"].includes(state.inspectorTab)) state.inspectorTab = "compare";
  if (!["arc_v2", "imported", "freeform"].includes(state.buildProfile) && !String(state.buildProfile || "").startsWith("guide:")) state.buildProfile = "freeform";
  if (state.buildProfile !== "arc_v2") {
    MAIN_TREE_STEPS = [];
    ASC_TREE_STEPS = [];
    STAGES = [];
    LEVEL_UPGRADE_ROADMAP = [];
  }
  state.coopArchetype = normalizeCoopArchetypeKey(state.coopArchetype);
  if (!["overview", "tree", "skills", "gear"].includes(state.activeTab)) state.activeTab = "overview";
  if (state.actFilter === "ALL" && !rawSaved?.actFilterUserChosen) state.actFilter = "AUTO";
  const DEFAULT_MAIN_TARGET = 101;
  const MAX_STARTUP_ALLOC_ORDER = 150;
  if (!Array.isArray(state.allocatedOrders)) {
    const n = Math.max(0, Math.min(MAX_STARTUP_ALLOC_ORDER, Number(state.allocatedCount) || 0));
    state.allocatedOrders = Array.from({ length: n }, (_, i) => i + 1);
  } else {
    state.allocatedOrders = [...new Set(state.allocatedOrders.map(Number).filter(x => Number.isInteger(x) && x >= 1 && x <= MAX_STARTUP_ALLOC_ORDER))].sort((a, b) => a - b);
    state.allocatedCount = state.allocatedOrders.length;
  }
  if (!state.equippedGear || typeof state.equippedGear !== "object") state.equippedGear = {};
  if (state.equippedGear.Charm1 && !state.equippedGear.Charms) {
    state.equippedGear.Charms = state.equippedGear.Charm1;
    delete state.equippedGear.Charm1;
  }
  if (state.equippedXbow && !state.equippedGear.Weapon) state.equippedGear.Weapon = state.equippedXbow;

  let isLocalBridge = false;
  let API_BASE = "";
  function getTauriInvoke() {
    if (window.__TAURI__ && window.__TAURI__.core && typeof window.__TAURI__.core.invoke === "function") {
      return window.__TAURI__.core.invoke;
    }
    if (window.__TAURI_INTERNALS__ && typeof window.__TAURI_INTERNALS__.invoke === "function") {
      return window.__TAURI_INTERNALS__.invoke;
    }
    return null;
  }
  const isTauriApp = !!(getTauriInvoke() || /tauri\.localhost/i.test(window.location.href));
  const apiUrl = (path) => `${API_BASE}${path}`;
  async function apiFetch(path, opts = {}) {
    const inv = getTauriInvoke();
    if (inv) {
      const txt = await inv("local_api", {
        method: (opts.method || "GET").toUpperCase(),
        path,
        body: opts.body != null ? String(opts.body) : null
      });
      return { ok: true, json: async () => JSON.parse(txt), text: async () => txt };
    }
    return fetch(apiUrl(path), opts);
  }
  function openExternalUrl(url) {
    if (!url) return;
    if (isTauriApp && isLocalBridge) {
      apiFetch("/api/open-url", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ url })
      }).catch(() => window.open(url, "_blank", "noopener"));
    } else {
      window.open(url, "_blank", "noopener");
    }
  }
  if (isTauriApp) {
    document.addEventListener("click", (e) => {
      const a = e.target && e.target.closest ? e.target.closest('a[target="_blank"]') : null;
      if (a && a.href && /^https?:\/\//i.test(a.href)) {
        e.preventDefault();
        openExternalUrl(a.href);
      }
    });
  }

  // =========================================================================
  // v8.0 CUSTOM OBSIDIAN & GOLD WINDOW TITLEBAR + REAL POE 2 ART ENGINE
  // =========================================================================
  function initCustomTitlebar() {
    const winApi = window.__TAURI__ && window.__TAURI__.window && typeof window.__TAURI__.window.getCurrentWindow === "function"
      ? window.__TAURI__.window
      : null;
    if (!winApi) return;
    let curWin = null;
    try { curWin = winApi.getCurrentWindow(); } catch (_) { curWin = null; }
    if (!curWin) return;

    const controls = document.getElementById("winControls");
    const topbarEl = document.querySelector(".topbar");
    const minBtn = document.getElementById("winMinBtn");
    const maxBtn = document.getElementById("winMaxBtn");
    const closeBtn = document.getElementById("winCloseBtn");
    if (controls) controls.style.display = "inline-flex";
    if (topbarEl) topbarEl.classList.add("has-win-controls");

    const MAX_SVG = `<svg viewBox="0 0 12 12" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.2" aria-hidden="true"><rect x="1.5" y="1.5" width="9" height="9" rx="0.6"/></svg>`;
    const RESTORE_SVG = `<svg viewBox="0 0 12 12" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.15" aria-hidden="true"><path d="M3.5 3.5V1.8h6.7v6.7H8.5"/><rect x="1.5" y="3.5" width="7" height="7" rx="0.5"/></svg>`;
    const syncMaxIcon = (isMax) => {
      if (!maxBtn) return;
      const maximized = Boolean(isMax);
      maxBtn.innerHTML = maximized ? RESTORE_SVG : MAX_SVG;
      maxBtn.title = maximized ? "Restore" : "Maximize";
      maxBtn.setAttribute("aria-label", maximized ? "Restore window" : "Maximize window");
    };
    const refreshMaxState = () => {
      if (typeof curWin.isMaximized === "function") {
        Promise.resolve(curWin.isMaximized()).then(syncMaxIcon).catch(() => {});
      }
    };

    if (minBtn) minBtn.onclick = () => { if (typeof curWin.minimize === "function") Promise.resolve(curWin.minimize()).catch(() => {}); };
    if (maxBtn) maxBtn.onclick = () => {
      if (typeof curWin.toggleMaximize === "function") {
        Promise.resolve(curWin.toggleMaximize()).then(() => setTimeout(refreshMaxState, 35)).catch(() => {});
      }
    };
    if (closeBtn) closeBtn.onclick = () => { if (typeof curWin.close === "function") Promise.resolve(curWin.close()).catch(() => {}); };
    refreshMaxState();
    if (typeof curWin.onResized === "function") {
      Promise.resolve(curWin.onResized(() => refreshMaxState())).catch(() => {});
    }
  }

  // =========================================================================
  // MODULAR DOMAIN BRIDGE (Live Getters/Setters + 1-Line Delegate Wrappers)
  // =========================================================================
  const omenCtx = {};
  Object.defineProperties(omenCtx, {
    // Core state & data constants
    state: { get: () => state },
    isLocalBridge: { get: () => isLocalBridge },
    isTauriApp: { get: () => isTauriApp },
    API_BASE: { get: () => API_BASE },
    COOP_ARCHETYPES: { get: () => COOP_ARCHETYPES },
    ACTS: { get: () => ACTS },
    ZONE_GPS: { get: () => ZONE_GPS },
    GEAR_SLOTS: { get: () => GEAR_SLOTS },
    STAGES: { get: () => STAGES },
    MAIN_TREE_STEPS: { get: () => MAIN_TREE_STEPS },
    ASC_TREE_STEPS: { get: () => ASC_TREE_STEPS },
    LEVEL_UPGRADE_ROADMAP: { get: () => LEVEL_UPGRADE_ROADMAP },
    NEUTRAL_WAYSTONE_FALLBACK_REGEX: { get: () => NEUTRAL_WAYSTONE_FALLBACK_REGEX },
    POB_SLOT_FROM_UI: { get: () => POB_SLOT_FROM_UI },
    UI_SLOT_FROM_POB: { get: () => UI_SLOT_FROM_POB },
    autoCheckedSet: { get: () => autoCheckedSet },
    // Live mutable shared variables (getters + setters!)
    liveDivinePrice: { get: () => liveDivinePrice, set: (v) => { liveDivinePrice = v; } },
    pobEngineStatus: { get: () => pobEngineStatus, set: (v) => { pobEngineStatus = v; } },
    pobSheet: { get: () => pobSheet, set: (v) => { pobSheet = v; } },
    pobWeaknessNote: { get: () => pobWeaknessNote, set: (v) => { pobWeaknessNote = v; } },
    liveServerState: { get: () => liveServerState, set: (v) => { liveServerState = v; } },
    liveStatusInfo: { get: () => liveStatusInfo },
    liveTreeData: { get: () => liveTreeData, set: (v) => { liveTreeData = v; } },
    liveBuildData: { get: () => liveBuildData },
    targetBuildState: { get: () => targetBuildState },
    targetBuildInputOpen: { get: () => targetBuildInputOpen, set: (v) => { targetBuildInputOpen = v; } },
    targetBuildBusy: { get: () => targetBuildBusy },
    targetBuildError: { get: () => targetBuildError, set: (v) => { targetBuildError = v; } },
    activeGuidePack: { get: () => activeGuidePack },
    activeGuideTargetBundle: { get: () => activeGuideTargetBundle },
    guideSelectedSpecIndex: { get: () => guideSelectedSpecIndex },
    pobImportState: { get: () => pobImportState },
    pobImportDirty: { get: () => pobImportDirty, set: (v) => { pobImportDirty = v; } },
    pobImportedGear: { get: () => pobImportedGear },
    lastItemAlertUntil: { get: () => lastItemAlertUntil, set: (v) => { lastItemAlertUntil = v; } },
    selectedBuildSlot: { get: () => selectedBuildSlot, set: (v) => { selectedBuildSlot = v; } },
    syncCenterOpen: { get: () => syncCenterOpen },
    toolsDrawerOpen: { get: () => toolsDrawerOpen },
    pobConfigOpen: { get: () => pobConfigOpen, set: (v) => { pobConfigOpen = v; } },
    // Cross-tab live state accessors
    treeState: { get: () => treeTabMod.treeState },
    pobNodePowerNodes: { get: () => treeTabMod.getNodePowerState().nodes },
    pobNodePowerIsMinion: { get: () => treeTabMod.getNodePowerState().isMinion },
    pobSkillsDraft: { get: () => skillsTabMod.getPobSkillsDraft() },
    pobSkillsCustomActive: { get: () => skillsTabMod.isPobSkillsCustomActive() },
    pobSlotAdvisor: { get: () => gearTabMod.getSlotAdvisorState().advisor },
    pobSlotAdvisorLoadingKey: { get: () => gearTabMod.getSlotAdvisorState().loadingKey },
    pobAnointAdvisor: { get: () => gearTabMod.getAnointAdvisorState().advisor },
    pobAnointAdvisorKey: { get: () => gearTabMod.getAnointAdvisorState().key },
    pobInspectorLiveListings: { get: () => gearTabMod.getInspectorLiveListings() },
    selectedPaperdollSlot: {
      get: () => gearTabMod.getSelectedPaperdollSlot(),
      set: (v) => { gearTabMod.setSelectedPaperdollSlot(v); }
    },
    // Submodule references
    stageSwitcherMod: { get: () => stageSwitcherMod },
    onboardingWizardMod: { get: () => onboardingWizardMod },
    waystoneMod: { get: () => waystoneMod },
    economyMod: { get: () => economyMod },
    roiMod: { get: () => roiMod },
    lensMod: { get: () => lensMod },
    templeMod: { get: () => templeMod },
    // Core utilities & shell actions
    apiFetch: { get: () => apiFetch },
    getTauriInvoke: { get: () => getTauriInvoke },
    openExternalUrl: { get: () => openExternalUrl },
    saveState: { get: () => saveState },
    escHtml: { get: () => escHtml },
    ico: { get: () => ico },
    showToast: { get: () => showToast },
    copyText: { get: () => copyText },
    confirmTwice: { get: () => confirmTwice },
    pulseElement: { get: () => pulseElement },
    fmtPobNum: { get: () => fmtPobNum },
    fmtPobPct: { get: () => fmtPobPct },
    fmtPobInt: { get: () => fmtPobInt },
    pobVerdictColor: { get: () => pobVerdictColor },
    formatExDivPrice: { get: () => formatExDivPrice },
    fmtSec: { get: () => fmtSec },
    shortTime: { get: () => shortTime },
    renderSkeletonRows: { get: () => renderSkeletonRows },
    renderEmotionChipHtml: { get: () => renderEmotionChipHtml },
    renderRingGaugeHtml: { get: () => renderRingGaugeHtml },
    formatSafeGuideText: { get: () => formatSafeGuideText },
    formatPoE2BuildText: { get: () => formatPoE2BuildText },
    stripBuildMarkup: { get: () => stripBuildMarkup },
    prettyGemName: { get: () => prettyGemName },
    isTownZone: { get: () => isTownZone },
    zoneMatches: { get: () => zoneMatches },
    detectCurrentActKey: { get: () => detectCurrentActKey },
    detectVendorArchetype: { get: () => detectVendorArchetype },
    getClassAwareVendorRegex: { get: () => getClassAwareVendorRegex },
    isAnointManaWarning: { get: () => isAnointManaWarning },
    isArcMercBuild: { get: () => isArcMercBuild },
    hasActiveGuidePack: { get: () => hasActiveGuidePack },
    isCustomGuidePackActive: { get: () => isCustomGuidePackActive },
    hasActiveTreeGuide: { get: () => hasActiveTreeGuide },
    getActiveGuideAscName: { get: () => getActiveGuideAscName },
    getActiveGuideStartKey: { get: () => getActiveGuideStartKey },
    isPobImportMatchingActiveGuide: { get: () => isPobImportMatchingActiveGuide },
    hasLoadedCharacter: { get: () => hasLoadedCharacter },
    getActiveClassLabel: { get: () => getActiveClassLabel },
    getFreeformNodeSet: { get: () => getFreeformNodeSet },
    normalizeAttrOverrideName: { get: () => normalizeAttrOverrideName },
    shortAttrCode: { get: () => shortAttrCode },
    findSpecByIndex: { get: () => findSpecByIndex },
    lookupAnointNodeByName: { get: () => lookupAnointNodeByName },
    getEquippedAmuletAnoint: { get: () => getEquippedAmuletAnoint },
    getPobSyncSig: { get: () => getPobSyncSig },
    getBossDpsInfo: { get: () => getBossDpsInfo },
    getManaSustainInfo: { get: () => getManaSustainInfo },
    getStrictSpiritInfo: { get: () => getStrictSpiritInfo },
    getEffectiveGearMap: { get: () => getEffectiveGearMap },
    getEffectiveGearSlot: { get: () => getEffectiveGearSlot },
    toPobSlotName: { get: () => toPobSlotName },
    isUtilitySlot: { get: () => isUtilitySlot },
    getTotalEarnedPoints: { get: () => getTotalEarnedPoints },
    getMainTargetCount: { get: () => getMainTargetCount },
    getAllocatedOrderSet: { get: () => getAllocatedOrderSet },
    setAllocatedOrderSet: { get: () => setAllocatedOrderSet },
    getAllocatedCount: { get: () => getAllocatedCount },
    invalidatePobCaches: { get: () => invalidatePobCaches },
    schedulePobResync: { get: () => schedulePobResync },
    pollPobCharacterSheet: { get: () => pollPobCharacterSheet },
    renderAll: { get: () => renderAll },
    setTab: { get: () => setTab },
    syncHud: { get: () => syncHud },
    resetHudPostCache: { get: () => resetHudPostCache },
    openSyncCenter: { get: () => openSyncCenter },
    openToolsDrawer: { get: () => openToolsDrawer },
    renderDynamicClassRegex: { get: () => renderDynamicClassRegex },
    exportCurrentBuildToPob: { get: () => exportCurrentBuildToPob },
    submitTargetBuild: { get: () => submitTargetBuild },
    clearTargetBuild: { get: () => clearTargetBuild },
    clearMyPobImport: { get: () => clearMyPobImport },
    getActiveTargetIntel: { get: () => getActiveTargetIntel },
    selectTargetStage: { get: () => selectTargetStage },
    selectCharacterStage: { get: () => selectCharacterStage },
    applyTargetBuildData: { get: () => applyTargetBuildData },
    applyPobImportData: { get: () => applyPobImportData },
    applyActiveGuidePack: { get: () => applyActiveGuidePack },
    fetchGuidePacksList: { get: () => fetchGuidePacksList },
    hydrateEquippedGearFromServer: { get: () => hydrateEquippedGearFromServer },
    maybeApplyBackgroundPobImport: { get: () => maybeApplyBackgroundPobImport },
    persistPobImportNodes: { get: () => persistPobImportNodes },
    deletePobImportedGearSlot: { get: () => deletePobImportedGearSlot },
    advanceServerStateRev: { get: () => advanceServerStateRev },
    importBuildPayload: { get: () => importBuildPayload },
    openBuildNotesModal: { get: () => openBuildNotesModal },
    openStarterBrowser: { get: () => openStarterBrowser },
    reopenOnboardingWizard: { get: () => reopenOnboardingWizard },
    hasCustomTargetBuild: { get: () => hasCustomTargetBuild },
    updateBrandProfileBadge: { get: () => updateBrandProfileBadge },
    renderSyncCenter: { get: () => renderSyncCenter },
    // Art / Parser / Craft / Updaters delegates
    renderSkillGemArt: { get: () => renderSkillGemArt },
    renderSupportGemVisual: { get: () => renderSupportGemVisual },
    resolveSkillMedallionVisual: { get: () => resolveSkillMedallionVisual },
    renderArtThumbFrame: { get: () => renderArtThumbFrame },
    renderItemArtImg: { get: () => renderItemArtImg },
    resolveRealItemArtUrl: { get: () => resolveRealItemArtUrl },
    parsePoE2Item: { get: () => parsePoE2Item },
    renderPobUpdaterCard: { get: () => renderPobUpdaterCard },
    ensureCraftAnalysis: { get: () => ensureCraftAnalysis },
    renderCraftLabPane: { get: () => renderCraftLabPane },
    renderCraftingNotesPane: { get: () => renderCraftingNotesPane },
    resetCraftLabCache: { get: () => resetCraftLabCache },
    openCraftStudioWithItem: { get: () => openCraftStudioWithItem },
    // Cross-tab delegates (Overview / Tree / Skills / Gear)
    renderOverview: { get: () => renderOverview },
    refreshTreeAtlas: { get: () => refreshTreeAtlas },
    fitBuildNodes: { get: () => fitBuildNodes },
    flyToNode: { get: () => flyToNode },
    flyToGuidedNext: { get: () => flyToGuidedNext },
    syncTreeToLevel: { get: () => syncTreeToLevel },
    getNextUnallocatedOrders: { get: () => getNextUnallocatedOrders },
    getCurrentActiveStep: { get: () => getCurrentActiveStep },
    computeGuidePackDiff: { get: () => computeGuidePackDiff },
    computeTargetAttrMismatches: { get: () => computeTargetAttrMismatches },
    computeUniversalTargetDiff: { get: () => computeUniversalTargetDiff },
    renderTreeStats: { get: () => renderTreeStats },
    ensurePobNodePower: { get: () => ensurePobNodePower },
    setInspectorTab: { get: () => setInspectorTab },
    clearTopAnointCache: { get: () => clearTopAnointCache },
    gemColorOrbClass: { get: () => gemColorOrbClass },
    fetchPobSkills: { get: () => fetchPobSkills },
    postPobSkills: { get: () => postPobSkills },
    renderPobSkillsManager: { get: () => renderPobSkillsManager },
    getEquippedGemNameSet: { get: () => getEquippedGemNameSet },
    isRoadmapItemAutoDone: { get: () => isRoadmapItemAutoDone },
    findPrimaryClearSkillGroupIndex: { get: () => findPrimaryClearSkillGroupIndex },
    swapEleArmamentToEfficiency: { get: () => swapEleArmamentToEfficiency },
    computeTargetGemsOverviewStats: { get: () => computeTargetGemsOverviewStats },
    computeGearSummary: { get: () => computeGearSummary },
    renderGear: { get: () => renderGear },
    renderUpgradeAdvisor: { get: () => renderUpgradeAdvisor },
    renderPobConfigBar: { get: () => renderPobConfigBar },
    ensurePobSlotAdvisor: { get: () => ensurePobSlotAdvisor },
    ensurePobBuildDiagnosis: { get: () => ensurePobBuildDiagnosis },
    setMarketScanSlot: { get: () => setMarketScanSlot },
    getActiveCompareSlotName: { get: () => getActiveCompareSlotName },
    refreshActiveCompareIfNeeded: { get: () => refreshActiveCompareIfNeeded }
  });

  const artMod = window.OmenModules.createArtEngine(omenCtx);
  const itemParserMod = window.OmenModules.createItemParser(omenCtx);
  const updatersMod = window.OmenModules.createUpdaters(omenCtx);
  const craftLabMod = window.OmenModules.createCraftLab(omenCtx);
  const waystoneMod = window.OmenModules.createToolsWaystone(omenCtx);
  const economyMod = window.OmenModules.createToolsEconomy(omenCtx);
  const roiMod = window.OmenModules.createToolsRoi(omenCtx);
  const macrosMod = window.OmenModules.createToolsMacros(omenCtx);
  const lensMod = window.OmenModules.createToolsLens(omenCtx);
  const templeMod = window.OmenModules.createToolsTemple(omenCtx);
  const stageSwitcherMod = window.OmenModules.stageSwitcher;
  const starterBrowserMod = window.OmenModules.createStarterBrowser(omenCtx);
  const onboardingWizardMod = window.OmenModules.createOnboardingWizard(omenCtx);
  const overviewTabMod = window.OmenModules.createOverviewTab(omenCtx);
  const treeTabMod = window.OmenModules.createTreeTab(omenCtx);
  const skillsTabMod = window.OmenModules.createSkillsTab(omenCtx);
  const gearTabMod = window.OmenModules.createGearTab(omenCtx);
  const craftStudioMod = window.OmenModules.createCraftStudio(omenCtx);
  const openCraftStudioWithItem = (...a) => craftStudioMod.openWithItem(...a);

  const loadPoe2ArtManifests = (...a) => artMod.loadPoe2ArtManifests(...a);
  const renderSkillGemArt = (...a) => artMod.renderSkillGemArt(...a);
  const renderSupportGemVisual = (...a) => artMod.renderSupportGemVisual(...a);
  const resolveSkillMedallionVisual = (...a) => artMod.resolveSkillMedallionVisual(...a);
  const resolveRealItemArtUrl = (...a) => artMod.resolveRealItemArtUrl(...a);
  const renderItemArtImg = (...a) => artMod.renderItemArtImg(...a);
  const renderArtThumbFrame = (...a) => artMod.renderArtThumbFrame(...a);
  const parsePoE2Item = (...a) => itemParserMod.parsePoE2Item(...a);
  const fetchPobUpdateStatus = (...a) => updatersMod.fetchPobUpdateStatus(...a);
  const renderPobUpdaterCard = (...a) => updatersMod.renderPobUpdaterCard(...a);
  const renderAppUpdateBanner = (...a) => updatersMod.renderAppUpdateBanner(...a);
  const checkAppUpdate = (...a) => updatersMod.checkAppUpdate(...a);
  const renderAppUpdaterCard = (...a) => updatersMod.renderAppUpdaterCard(...a);
  const ensureCraftAnalysis = (...a) => craftLabMod.ensureCraftAnalysis(...a);
  const renderCraftLabPane = (...a) => craftLabMod.renderCraftLabPane(...a);
  const renderCraftingNotesPane = (...a) => craftLabMod.renderCraftingNotesPane(...a);
  const resetCraftLabCache = (...a) => craftLabMod.resetCache(...a);
  const fetchWaystoneProfile = (...a) => waystoneMod.fetchWaystoneProfile(...a);
  const renderWaystoneRegexBuilder = (...a) => waystoneMod.renderWaystoneRegexBuilder(...a);
  const fetchLeaguesList = (...a) => economyMod.fetchLeaguesList(...a);
  const switchLeagueOverride = (...a) => economyMod.switchLeagueOverride(...a);
  const openEconomyPopover = (...a) => economyMod.openEconomyPopover(...a);
  const fetchEconomyRates = (...a) => economyMod.fetchEconomyRates(...a);
  const renderDiagEconomyTicker = (...a) => economyMod.renderDiagEconomyTicker(...a);
  const fetchRoiSession = (...a) => roiMod.fetchRoiSession(...a);
  const stageClipboardStackForRoi = (...a) => roiMod.stageClipboardStackForRoi(...a);
  const renderRoiLedger = (...a) => roiMod.renderRoiLedger(...a);
  const fetchChatMacros = (...a) => macrosMod.fetchChatMacros(...a);
  const renderChatMacros = (...a) => macrosMod.renderChatMacros(...a);
  const openStarterBrowser = (...a) => starterBrowserMod.open(...a);
  const closeStarterBrowser = (...a) => starterBrowserMod.close(...a);
  const reopenOnboardingWizard = (...a) => onboardingWizardMod.reopen(...a);

  // Core Tab 1-Line Delegates (Overview, Passive Tree, Skills & Gems, Gear & Trade)
  const renderOverview = (...a) => overviewTabMod.renderOverview(...a);
  const treeState = treeTabMod.treeState;
  const hasCustomTreeAllocation = (...a) => treeTabMod.hasCustomTreeAllocation(...a);
  const syncTreeToLevel = (...a) => treeTabMod.syncTreeToLevel(...a);
  const getNextUnallocatedOrders = (...a) => treeTabMod.getNextUnallocatedOrders(...a);
  const getStepCompletion = (...a) => treeTabMod.getStepCompletion(...a);
  const applyTreeAtlasData = (...a) => treeTabMod.applyTreeAtlasData(...a);
  const refreshTreeAtlas = (...a) => treeTabMod.refreshTreeAtlas(...a);
  const resizeTreeCanvas = (...a) => treeTabMod.resizeTreeCanvas(...a);
  const drawTree = (...a) => treeTabMod.drawTree(...a);
  const ensureAnimLoop = (...a) => treeTabMod.ensureAnimLoop(...a);
  const updateTreeDirective = (...a) => treeTabMod.updateTreeDirective(...a);
  const renderTreeStats = (...a) => treeTabMod.renderTreeStats(...a);
  const renderPobDiff = (...a) => treeTabMod.renderPobDiff(...a);
  const syncTreeAscSelectUi = (...a) => treeTabMod.syncTreeAscSelectUi(...a);
  const syncWeaponSetsUi = (...a) => treeTabMod.syncWeaponSetsUi(...a);
  const resolveAscBucketName = (...a) => treeTabMod.resolveAscBucketName(...a);
  const getEffectiveSelectedAscName = (...a) => treeTabMod.getEffectiveSelectedAscName(...a);
  const getActiveTreeNodes = (...a) => treeTabMod.getActiveTreeNodes(...a);
  const getCurrentActiveStep = (...a) => treeTabMod.getCurrentActiveStep(...a);
  const focusNextPassiveNode = (...a) => treeTabMod.focusNextPassiveNode(...a);
  const fitBuildNodes = (...a) => treeTabMod.fitBuildNodes(...a);
  const flyToNode = (...a) => treeTabMod.flyToNode(...a);
  const flyToGuidedNext = (...a) => treeTabMod.flyToGuidedNext(...a);
  const setInspectorTab = (...a) => treeTabMod.setInspectorTab(...a);
  const setTreeHeatmapOn = (...a) => treeTabMod.setTreeHeatmapOn(...a);
  const computeGuidePackDiff = (...a) => treeTabMod.computeGuidePackDiff(...a);
  const computeTargetAttrMismatches = (...a) => treeTabMod.computeTargetAttrMismatches(...a);
  const computeUniversalTargetDiff = (...a) => treeTabMod.computeUniversalTargetDiff(...a);
  const ensurePobNodePower = (...a) => treeTabMod.ensurePobNodePower(...a);
  const ensureTreeTopAnoint = (...a) => treeTabMod.ensureTreeTopAnoint(...a);
  const clearTopAnointCache = (...a) => treeTabMod.clearTopAnointCache(...a);

  const fetchPobGemCatalog = (...a) => skillsTabMod.fetchPobGemCatalog(...a);
  const gemColorOrbClass = (...a) => skillsTabMod.gemColorOrbClass(...a);
  const fetchPobSkills = (...a) => skillsTabMod.fetchPobSkills(...a);
  const postPobSkills = (...a) => skillsTabMod.postPobSkills(...a);
  const getEquippedGemNameSet = (...a) => skillsTabMod.getEquippedGemNameSet(...a);
  const isRoadmapItemAutoDone = (...a) => skillsTabMod.isRoadmapItemAutoDone(...a);
  const findPrimaryClearSkillGroupIndex = (...a) => skillsTabMod.findPrimaryClearSkillGroupIndex(...a);
  const swapEleArmamentToEfficiency = (...a) => skillsTabMod.swapEleArmamentToEfficiency(...a);
  const computeTargetGemsOverviewStats = (...a) => skillsTabMod.computeTargetGemsOverviewStats(...a);
  const renderPobSkillsManager = (...a) => skillsTabMod.renderPobSkillsManager(...a);
  const renderSkillsAndZone = (...a) => skillsTabMod.renderSkillsAndZone(...a);

  const setScanModeState = (...a) => gearTabMod.setScanModeState(...a);
  const setMarketScanSlot = (...a) => gearTabMod.setMarketScanSlot(...a);
  const getActiveCompareSlotName = (...a) => gearTabMod.getActiveCompareSlotName(...a);
  const refreshActiveCompareIfNeeded = (...a) => gearTabMod.refreshActiveCompareIfNeeded(...a);
  const computeGearSummary = (...a) => gearTabMod.computeGearSummary(...a);
  const renderPobConfigBar = (...a) => gearTabMod.renderPobConfigBar(...a);
  const renderUpgradeAdvisor = (...a) => gearTabMod.renderUpgradeAdvisor(...a);
  const renderGear = (...a) => gearTabMod.renderGear(...a);
  const fetchPriceHistory = (...a) => gearTabMod.fetchPriceHistory(...a);
  const ensurePobSlotAdvisor = (...a) => gearTabMod.ensurePobSlotAdvisor(...a);
  const ensurePobBuildDiagnosis = (...a) => gearTabMod.ensurePobBuildDiagnosis(...a);
  const ensurePobUniqueAdvisor = (...a) => gearTabMod.ensurePobUniqueAdvisor(...a);
  const ensurePobRuneAdvisor = (...a) => gearTabMod.ensurePobRuneAdvisor(...a);
  const ensurePobAnointAdvisor = (...a) => gearTabMod.ensurePobAnointAdvisor(...a);
  const fetchPobCompareAsync = (...a) => gearTabMod.fetchPobCompareAsync(...a);
  const evaluateItemText = (...a) => gearTabMod.evaluateItemText(...a);
  const evaluateItem = (...a) => gearTabMod.evaluateItem(...a);
  const autoEquipFromScan = (...a) => gearTabMod.autoEquipFromScan(...a);
  const importRecentLoadout = (...a) => gearTabMod.importRecentLoadout(...a);
  const openCraftLabFromHandoff = (...a) => gearTabMod.openCraftLabFromHandoff(...a);

  let lastItemAlertUntil = 0;
  let liveBuildData = null;
  let liveTreeData = null;
  let liveServerState = null;
  let liveStatusInfo = null;
  let selectedBuildSlot = "Weapon1";
  let autoCheckedSet = new Set();
  let dismissedBossKey = "";
  let pobImportState = null; // { nodes: Set<string>, nodeNames: {}, passiveWeaponSets: {}, attributeOverrides: {}, level, className, ascendClassName, specTitle, treeVersion, convertedFromTreeVersion }
  let pobImportDirty = false;
  let targetBuildState = null; // v7.0.2 Universal Target Build for ANY class diff (Gold=Matched, Red=Refund, Green=Next, Pink=Target)
  let lastAppliedTargetBuildHash = "";
  let targetBuildInputOpen = false;
  let targetBuildBusy = false;
  let targetBuildError = "";
  let pobImportedGear = {}; // H1: parsed equippedGearRaw fallback from imported PoB2 share code
  let lastCustomSkillsSig = "";
  let hudMoveMode = false;
  let lastTelemetrySig = "";
  // v6.0 Sync Center, OAuth, Local PoB2 Watcher, Tools Drawer & Authoritative Gear Rev
  let syncCenterOpen = false;
  let toolsDrawerOpen = false;
  let toolsDrawerTab = "utilities";
  let pobConfigOpen = false;
  let syncStatusData = null;
  let oauthStatusData = null;
  let oauthCharacters = [];
  let oauthLoginPollTimer = null;
  let pobWatcherData = null;
  let activeClipCandidate = null;
  let dismissedClipCandidate = "";
  let lastServerStateRev = -1;
  let lastServerGearSig = "";

  // Omen v7.0 Runtime State (Craft Lab, Waystone Builder, Economy Popover, ROI Ledger, Guide Packs, Chat Macros)
  let lastAppliedPobImportHash = "";
  let lastAppliedPobImportIdentity = "";
  let lastMirroredItemSig = "";
  let lastSyncCompletedAt = Date.now();
  let activeGuidePack = null;
  let activeGuideTargetSkills = [];
  let activeGuideTargetBundle = null;
  let guideSelectedSpecIndex = null;
  let guideSelectedSkillSetId = "";
  let guideSelectedItemSetId = "";
  let buildNotesModalOpen = false;
  let installedGuidePacks = [];
  let userManuallyToggledMercFilters = false;
  let omenRingUid = 0;

  function hasActiveGuidePack() {
    return !!(activeGuidePack && activeGuidePack.id);
  }
  function isCustomGuidePackActive() {
    return !!(activeGuidePack && activeGuidePack.id && activeGuidePack.id !== "arc_overdrive_v2_gemling");
  }
  function getFreeformNodeSet() {
    return new Set(Array.isArray(state.freeformNodeIds) ? state.freeformNodeIds.map(String) : []);
  }
  function formatSafeGuideText(raw) {
    let s = escHtml(raw == null ? "" : String(raw));
    s = s.replace(/\*\*([^*\n]+)\*\*/g, "<b>$1</b>");
    s = s.replace(/`([^`\n]+)`/g, "<code>$1</code>");
    return s;
  }

  // =========================================================================
  // v7.3.0 UNIFIED TARGET INTELLIGENCE (Specs, SkillSets, ItemSets, Blueprints,
  // Target Anoint, Target Jewels, Attribute Travel Diff & Build Notes)
  // =========================================================================
  function normalizeAttrOverrideName(v) {
    const s = String(v || "").trim().toLowerCase();
    if (!s) return "";
    if (s === "str" || s === "strength") return "Strength";
    if (s === "dex" || s === "dexterity") return "Dexterity";
    if (s === "int" || s === "intelligence") return "Intelligence";
    return String(v).trim();
  }

  function shortAttrCode(attr) {
    const n = normalizeAttrOverrideName(attr);
    if (n === "Strength") return "Str";
    if (n === "Dexterity") return "Dex";
    if (n === "Intelligence") return "Int";
    return n.slice(0, 3);
  }

  function cleanWeaponSetMap(raw) {
    const out = {};
    if (raw && typeof raw === "object") {
      for (const [k, v] of Object.entries(raw)) {
        const vn = Number(v);
        if (vn === 1 || vn === 2 || vn === 3) out[String(k)] = vn;
      }
    }
    return out;
  }

  function cleanAttrOverrideMap(raw) {
    const out = {};
    if (raw && typeof raw === "object") {
      for (const [k, v] of Object.entries(raw)) {
        const norm = normalizeAttrOverrideName(v);
        if (norm) out[String(k)] = norm;
      }
    }
    return out;
  }

  function cleanVariantOverrideMap(raw) {
    const out = {};
    if (raw && typeof raw === "object") {
      for (const [k, v] of Object.entries(raw)) {
        const vn = Number(v);
        if (Number.isFinite(vn) && vn > 0) out[String(k)] = Math.round(vn);
      }
    }
    return out;
  }

  function findSpecByIndex(specs, idx) {
    if (!Array.isArray(specs) || !specs.length) return null;
    if (idx !== null && idx !== undefined && idx !== "") {
      const nIdx = Number(idx);
      const byField = specs.find(s => Number(s.index) === nIdx);
      if (byField) return byField;
      if (Number.isInteger(nIdx) && nIdx >= 0 && nIdx < specs.length) return specs[nIdx];
    }
    return specs[0];
  }

  function normalizeTargetItemSummary(rawIt) {
    if (!rawIt || typeof rawIt !== "object") return null;
    const slotName = String(rawIt.slotName || rawIt.slot || "").trim();
    const title = String(rawIt.title || rawIt.name || "").trim();
    const baseName = String(rawIt.baseName || rawIt.base || "").trim();
    const rarity = String(rawIt.rarity || "RARE").trim().toUpperCase();
    const itemType = String(rawIt.itemType || rawIt.itemClass || "").trim();
    const anoint = typeof rawIt.anoint === "string" && rawIt.anoint.trim() ? rawIt.anoint.trim() : null;
    const runes = Array.isArray(rawIt.runes) ? rawIt.runes.map(r => String(r || "").trim()).filter(Boolean) : [];
    const keyMods = Array.isArray(rawIt.keyMods) ? rawIt.keyMods.map(m => String(m || "").trim()).filter(Boolean) : [];
    const raw = typeof rawIt.raw === "string" ? rawIt.raw : "";
    if (!title && !baseName && !raw) return null;
    return { slotName, title: title || baseName || "Target Item", baseName, rarity, itemType, anoint, runes, keyMods, raw };
  }

  function normalizeTargetJewelsMap(rawMap, jewelCatalog = null) {
    const out = {};
    if (rawMap && typeof rawMap === "object") {
      for (const [nodeId, val] of Object.entries(rawMap)) {
        if (val && typeof val === "object") {
          const norm = normalizeTargetItemSummary(val);
          if (norm) out[String(nodeId)] = norm;
        } else if ((typeof val === "number" || typeof val === "string") && jewelCatalog) {
          const hit = jewelCatalog[String(val)];
          if (hit) out[String(nodeId)] = { ...hit, slotName: `Jewel ${nodeId}` };
        }
      }
    }
    return out;
  }

  function normalizeTargetBundle(data) {
    if (!data || typeof data !== "object") return null;
    const allJewelsByItemId = normalizeTargetJewelsMap(data.allJewelsByItemId);
    const specs = Array.isArray(data.specs)
      ? data.specs.map((sp, i) => {
          const rawNodes = (sp && Array.isArray(sp.nodes) && sp.nodes.length)
            ? sp.nodes
            : ((sp && Array.isArray(sp.passiveNodeIds)) ? sp.passiveNodeIds : []);
          return {
            index: sp && sp.index != null ? Number(sp.index) : (i + 1),
            title: String((sp && sp.title) || `Tree ${i + 1}`).trim(),
            treeVersion: String((sp && sp.treeVersion) || ""),
            nodes: rawNodes.map(String),
            passiveWeaponSets: cleanWeaponSetMap(sp && sp.passiveWeaponSets),
            attributeOverrides: cleanAttrOverrideMap(sp && sp.attributeOverrides),
            variantOverrides: cleanVariantOverrideMap(sp && sp.variantOverrides),
            jewelSocketItems: normalizeTargetJewelsMap(sp && sp.jewelSocketItems, allJewelsByItemId)
          };
        })
      : [];
    const activeSpecObj = findSpecByIndex(specs, data.activeSpecIndex != null ? data.activeSpecIndex : (specs[0] ? specs[0].index : 0));
    const activeSpecIndex = activeSpecObj ? Number(activeSpecObj.index) : Number(data.activeSpecIndex || 0);

    const skillSets = Array.isArray(data.skillSets)
      ? data.skillSets.map((ss, i) => ({
          id: String((ss && ss.id != null) ? ss.id : (i + 1)),
          title: String((ss && ss.title) || `Skill Set ${i + 1}`).trim(),
          skills: Array.isArray(ss && ss.skills) ? ss.skills : []
        }))
      : [];
    const rawSkillSetId = data.activeSkillSetId != null ? String(data.activeSkillSetId) : "";
    const activeSkillSetObj = skillSets.find(s => s.id === rawSkillSetId) || skillSets[0] || null;
    const activeSkillSetId = activeSkillSetObj ? activeSkillSetObj.id : rawSkillSetId;

    const itemSets = Array.isArray(data.itemSets)
      ? data.itemSets.map((is, i) => ({
          id: String((is && is.id != null) ? is.id : (i + 1)),
          title: String((is && is.title) || `Gear Set ${i + 1}`).trim(),
          items: Array.isArray(is && is.items) ? is.items.map(normalizeTargetItemSummary).filter(Boolean) : [],
          anoint: (is && typeof is.anoint === "string" && is.anoint.trim()) ? is.anoint.trim() : null
        }))
      : [];
    const rawItemSetId = data.activeItemSetId != null ? String(data.activeItemSetId) : "";
    const activeItemSetObj = itemSets.find(is => is.id === rawItemSetId) || itemSets[0] || null;
    const activeItemSetId = activeItemSetObj ? activeItemSetObj.id : rawItemSetId;

    const directItems = Array.isArray(data.targetItems) ? data.targetItems.map(normalizeTargetItemSummary).filter(Boolean) : [];
    const targetItems = directItems.length ? directItems : (activeItemSetObj ? activeItemSetObj.items : []);
    const amuletTarget = targetItems.find(it => /amulet/i.test(it.slotName || ""));
    const targetAnoint = (typeof data.targetAnoint === "string" && data.targetAnoint.trim())
      ? data.targetAnoint.trim()
      : ((activeItemSetObj && activeItemSetObj.anoint) || (amuletTarget && amuletTarget.anoint) || null);
    const directJewels = normalizeTargetJewelsMap(data.targetJewels, allJewelsByItemId);
    const targetJewels = Object.keys(directJewels).length
      ? directJewels
      : ((activeSpecObj && activeSpecObj.jewelSocketItems) ? activeSpecObj.jewelSocketItems : {});
    const notes = typeof data.notes === "string" ? data.notes.trim() : "";
    const attributeOverrides = Object.keys(cleanAttrOverrideMap(data.attributeOverrides)).length
      ? cleanAttrOverrideMap(data.attributeOverrides)
      : ((activeSpecObj && activeSpecObj.attributeOverrides) || {});
    const passiveWeaponSets = Object.keys(cleanWeaponSetMap(data.passiveWeaponSets)).length
      ? cleanWeaponSetMap(data.passiveWeaponSets)
      : ((activeSpecObj && activeSpecObj.passiveWeaponSets) || {});
    const variantOverrides = Object.keys(cleanVariantOverrideMap(data.variantOverrides)).length
      ? cleanVariantOverrideMap(data.variantOverrides)
      : ((activeSpecObj && activeSpecObj.variantOverrides) || {});
    const skills = (Array.isArray(data.skills) && data.skills.length)
      ? data.skills
      : ((activeSkillSetObj && activeSkillSetObj.skills) ? activeSkillSetObj.skills : []);

    return {
      specs,
      activeSpecIndex,
      skillSets,
      activeSkillSetId,
      itemSets,
      activeItemSetId,
      targetItems,
      targetAnoint,
      targetJewels,
      allJewelsByItemId,
      notes,
      attributeOverrides,
      passiveWeaponSets,
      variantOverrides,
      skills
    };
  }

  function getActiveTargetIntel() {
    if (hasCustomTargetBuild()) {
      const tb = targetBuildState;
      const specs = Array.isArray(tb.specs) ? tb.specs : [];
      const activeSpec = findSpecByIndex(specs, tb.activeSpecIndex);
      const skillSets = Array.isArray(tb.skillSets) ? tb.skillSets : [];
      const activeSkillSet = skillSets.find(s => String(s.id) === String(tb.activeSkillSetId)) || skillSets[0] || null;
      const itemSets = Array.isArray(tb.itemSets) ? tb.itemSets : [];
      const activeItemSet = itemSets.find(is => String(is.id) === String(tb.activeItemSetId)) || itemSets[0] || null;
      const hasMultiItemSets = itemSets.length > 1;
      const hasJewelCatalog = Boolean(tb.allJewelsByItemId && Object.keys(tb.allJewelsByItemId).length > 0);
      const targetItems = (activeItemSet && hasMultiItemSets)
        ? (Array.isArray(activeItemSet.items) ? activeItemSet.items : [])
        : ((activeItemSet && Array.isArray(activeItemSet.items) && activeItemSet.items.length)
          ? activeItemSet.items
          : (Array.isArray(tb.targetItems) ? tb.targetItems : []));
      const amuletIt = targetItems.find(it => /amulet/i.test(it.slotName || ""));
      const targetAnoint = (activeItemSet && hasMultiItemSets)
        ? (activeItemSet.anoint || (amuletIt && amuletIt.anoint) || null)
        : ((activeItemSet && activeItemSet.anoint) || (amuletIt && amuletIt.anoint) || tb.targetAnoint || null);
      const targetJewels = (activeSpec && hasJewelCatalog)
        ? (activeSpec.jewelSocketItems || {})
        : ((activeSpec && activeSpec.jewelSocketItems && Object.keys(activeSpec.jewelSocketItems).length)
          ? activeSpec.jewelSocketItems
          : (tb.targetJewels || {}));
      const attributeOverrides = activeSpec
        ? (activeSpec.attributeOverrides || {})
        : (tb.attributeOverrides || {});
      const passiveWeaponSets = activeSpec
        ? (activeSpec.passiveWeaponSets || {})
        : (tb.passiveWeaponSets || {});
      const variantOverrides = activeSpec
        ? (activeSpec.variantOverrides || {})
        : (tb.variantOverrides || {});
      const skills = (activeSkillSet && Array.isArray(activeSkillSet.skills) && activeSkillSet.skills.length)
        ? activeSkillSet.skills
        : (Array.isArray(tb.skills) ? tb.skills : []);
      const sourceLabel = (activeSpec && activeSpec.title) || tb.specTitle || tb.ascendClassName || tb.className || "Target Build";
      return {
        hasIntel: true,
        sourceLabel,
        isCustomTarget: true,
        specs,
        activeSpecIndex: activeSpec ? Number(activeSpec.index) : Number(tb.activeSpecIndex || 0),
        activeSpec,
        skillSets,
        activeSkillSetId: activeSkillSet ? String(activeSkillSet.id) : String(tb.activeSkillSetId || ""),
        activeSkillSet,
        itemSets,
        activeItemSetId: activeItemSet ? String(activeItemSet.id) : String(tb.activeItemSetId || ""),
        activeItemSet,
        targetItems,
        targetAnoint,
        targetJewels,
        notes: tb.notes || "",
        attributeOverrides,
        passiveWeaponSets,
        variantOverrides,
        skills
      };
    }

    const gb = activeGuideTargetBundle;
    const gp = activeGuidePack;
    if (gb || gp) {
      const specs = (gb && Array.isArray(gb.specs)) ? gb.specs : [];
      const effSpecIdx = guideSelectedSpecIndex !== null ? guideSelectedSpecIndex : (gb ? gb.activeSpecIndex : 0);
      const activeSpec = findSpecByIndex(specs, effSpecIdx);
      const skillSets = (gb && Array.isArray(gb.skillSets)) ? gb.skillSets : [];
      const effSkId = guideSelectedSkillSetId || (gb ? gb.activeSkillSetId : "");
      const activeSkillSet = skillSets.find(s => String(s.id) === String(effSkId)) || skillSets[0] || null;
      const itemSets = (gb && Array.isArray(gb.itemSets)) ? gb.itemSets : [];
      const effItId = guideSelectedItemSetId || (gb ? gb.activeItemSetId : "");
      const activeItemSet = itemSets.find(is => String(is.id) === String(effItId)) || itemSets[0] || null;
      const hasMultiItemSets = itemSets.length > 1;
      const hasJewelCatalog = Boolean(gb && gb.allJewelsByItemId && Object.keys(gb.allJewelsByItemId).length > 0);

      const targetItems = (activeItemSet && hasMultiItemSets)
        ? (Array.isArray(activeItemSet.items) ? activeItemSet.items : [])
        : ((activeItemSet && Array.isArray(activeItemSet.items) && activeItemSet.items.length)
          ? activeItemSet.items
          : ((gb && Array.isArray(gb.targetItems)) ? gb.targetItems : []));
      const amuletIt = targetItems.find(it => /amulet/i.test(it.slotName || ""));
      const packAnointName = (gp && gp.tree && gp.tree.bisAnoint && gp.tree.bisAnoint.name) ? String(gp.tree.bisAnoint.name).trim() : null;
      const targetAnoint = (activeItemSet && hasMultiItemSets)
        ? (activeItemSet.anoint || (amuletIt && amuletIt.anoint) || null)
        : ((activeItemSet && activeItemSet.anoint)
          || (amuletIt && amuletIt.anoint)
          || (gb && gb.targetAnoint)
          || packAnointName
          || null);
      const targetJewels = (activeSpec && hasJewelCatalog)
        ? (activeSpec.jewelSocketItems || {})
        : ((activeSpec && activeSpec.jewelSocketItems && Object.keys(activeSpec.jewelSocketItems).length)
          ? activeSpec.jewelSocketItems
          : ((gb && gb.targetJewels) || {}));
      const attributeOverrides = activeSpec
        ? (activeSpec.attributeOverrides || {})
        : ((gb && gb.attributeOverrides) || {});
      const passiveWeaponSets = activeSpec
        ? (activeSpec.passiveWeaponSets || {})
        : ((gb && gb.passiveWeaponSets) || {});
      const variantOverrides = activeSpec
        ? (activeSpec.variantOverrides || {})
        : ((gb && gb.variantOverrides) || {});
      const skills = (activeSkillSet && Array.isArray(activeSkillSet.skills) && activeSkillSet.skills.length)
        ? activeSkillSet.skills
        : ((Array.isArray(activeGuideTargetSkills) && activeGuideTargetSkills.length)
          ? activeGuideTargetSkills
          : ((gb && Array.isArray(gb.skills)) ? gb.skills : []));
      const notes = (gb && gb.notes) || (gp && typeof gp.notes === "string" ? gp.notes.trim() : "") || "";
      const sourceLabel = (gp && gp.name) || (activeSpec && activeSpec.title) || "Active Guide Pack";

      return {
        hasIntel: Boolean(gb || isCustomGuidePackActive() || targetItems.length || skills.length || targetAnoint || notes),
        sourceLabel,
        isCustomTarget: false,
        specs,
        activeSpecIndex: activeSpec ? Number(activeSpec.index) : Number(effSpecIdx || 0),
        activeSpec,
        skillSets,
        activeSkillSetId: activeSkillSet ? String(activeSkillSet.id) : String(effSkId || ""),
        activeSkillSet,
        itemSets,
        activeItemSetId: activeItemSet ? String(activeItemSet.id) : String(effItId || ""),
        activeItemSet,
        targetItems,
        targetAnoint,
        targetJewels,
        notes,
        attributeOverrides,
        passiveWeaponSets,
        variantOverrides,
        skills
      };
    }

    return {
      hasIntel: false,
      sourceLabel: "",
      isCustomTarget: false,
      specs: [],
      activeSpecIndex: 0,
      activeSpec: null,
      skillSets: [],
      activeSkillSetId: "",
      activeSkillSet: null,
      itemSets: [],
      activeItemSetId: "",
      activeItemSet: null,
      targetItems: [],
      targetAnoint: null,
      targetJewels: {},
      notes: "",
      attributeOverrides: {},
      passiveWeaponSets: {},
      variantOverrides: {},
      skills: []
    };
  }

  function normalizeStageTitleKey(t) {
    return String(t || "").trim().toLowerCase().replace(/[^a-z0-9]+/g, " ").trim();
  }

  function findMatchingStageByTitle(list, title) {
    const key = normalizeStageTitleKey(title);
    if (!key || !Array.isArray(list) || list.length <= 1) return null;
    const exact = list.find(x => normalizeStageTitleKey(x.title) === key);
    if (exact) return exact;
    return list.find(x => {
      const xk = normalizeStageTitleKey(x.title);
      return xk && (xk.includes(key) || key.includes(xk));
    }) || null;
  }

  async function selectTargetStage({ specIndex = null, skillSetId = null, itemSetId = null, syncAll = true } = {}) {
    const isCustom = hasCustomTargetBuild();
    const container = isCustom ? targetBuildState : activeGuideTargetBundle;
    if (!container) return;

    const specs = Array.isArray(container.specs) ? container.specs : [];
    const skillSets = Array.isArray(container.skillSets) ? container.skillSets : [];
    const itemSets = Array.isArray(container.itemSets) ? container.itemSets : [];

    let nextSpec = null;
    let nextSkillSet = null;
    let nextItemSet = null;
    let anchorTitle = "";
    let anchorPos = -1;
    let anchorTotal = 0;

    if (specIndex !== null && specIndex !== undefined && specIndex !== "") {
      nextSpec = findSpecByIndex(specs, specIndex);
      if (nextSpec) {
        anchorTitle = nextSpec.title || "";
        anchorPos = specs.indexOf(nextSpec);
        anchorTotal = specs.length;
      }
    }
    if (skillSetId !== null && skillSetId !== undefined && skillSetId !== "") {
      nextSkillSet = skillSets.find(s => String(s.id) === String(skillSetId)) || null;
      if (nextSkillSet && !anchorTitle) {
        anchorTitle = nextSkillSet.title || "";
        anchorPos = skillSets.indexOf(nextSkillSet);
        anchorTotal = skillSets.length;
      }
    }
    if (itemSetId !== null && itemSetId !== undefined && itemSetId !== "") {
      nextItemSet = itemSets.find(is => String(is.id) === String(itemSetId)) || null;
      if (nextItemSet && !anchorTitle) {
        anchorTitle = nextItemSet.title || "";
        anchorPos = itemSets.indexOf(nextItemSet);
        anchorTotal = itemSets.length;
      }
    }

    if (syncAll) {
      const matchStage = (list) => {
        if (!Array.isArray(list) || list.length <= 1) return null;
        const byTitle = anchorTitle ? findMatchingStageByTitle(list, anchorTitle) : null;
        if (byTitle) return byTitle;
        if (anchorPos >= 0 && anchorTotal > 0 && list.length === anchorTotal && anchorPos < list.length) {
          return list[anchorPos];
        }
        return null;
      };
      if (!nextSpec && specs.length > 1) nextSpec = matchStage(specs);
      if (!nextSkillSet && skillSets.length > 1) nextSkillSet = matchStage(skillSets);
      if (!nextItemSet && itemSets.length > 1) nextItemSet = matchStage(itemSets);
    }

    const persistPayload = {};
    if (isCustom) {
      if (nextSpec) {
        targetBuildState.activeSpecIndex = Number(nextSpec.index);
        if (Array.isArray(nextSpec.nodes) && nextSpec.nodes.length) {
          targetBuildState.nodes = new Set(nextSpec.nodes.map(String));
        }
        targetBuildState.passiveWeaponSets = { ...(nextSpec.passiveWeaponSets || {}) };
        targetBuildState.attributeOverrides = { ...(nextSpec.attributeOverrides || {}) };
        targetBuildState.variantOverrides = { ...(nextSpec.variantOverrides || {}) };
        const hasAnySpecJewels = Boolean(
          (targetBuildState.allJewelsByItemId && Object.keys(targetBuildState.allJewelsByItemId).length > 0) ||
          specs.some(s => s && s.jewelSocketItems && Object.keys(s.jewelSocketItems).length > 0)
        );
        if (hasAnySpecJewels) {
          targetBuildState.targetJewels = { ...(nextSpec.jewelSocketItems || {}) };
        }
        if (nextSpec.title) targetBuildState.specTitle = nextSpec.title;
        persistPayload.selectSpecIndex = Number(nextSpec.index);
      }
      if (nextSkillSet) {
        targetBuildState.activeSkillSetId = String(nextSkillSet.id);
        targetBuildState.skills = Array.isArray(nextSkillSet.skills) ? nextSkillSet.skills : [];
        persistPayload.selectSkillSetId = String(nextSkillSet.id);
      }
      if (nextItemSet) {
        targetBuildState.activeItemSetId = String(nextItemSet.id);
        targetBuildState.targetItems = Array.isArray(nextItemSet.items) ? nextItemSet.items : [];
        const amIt = targetBuildState.targetItems.find(it => /amulet/i.test(it.slotName || ""));
        targetBuildState.targetAnoint = nextItemSet.anoint || (amIt && amIt.anoint) || null;
        persistPayload.selectItemSetId = String(nextItemSet.id);
      }
    } else {
      if (nextSpec) guideSelectedSpecIndex = Number(nextSpec.index);
      if (nextSkillSet) {
        guideSelectedSkillSetId = String(nextSkillSet.id);
        activeGuideTargetSkills = Array.isArray(nextSkillSet.skills) ? nextSkillSet.skills : activeGuideTargetSkills;
      }
      if (nextItemSet) guideSelectedItemSetId = String(nextItemSet.id);
    }

    if (nextSpec && targetBuildState) {
      treeState.selectedAscName = "";
      if (typeof treeTabMod.syncTreeAscSelectUi === "function") treeTabMod.syncTreeAscSelectUi();
    }
    treeTabMod.resetAttrSwapCycle();
    treeTabMod.resetDirectiveSig();
    syncWeaponSetsUi(true);
    renderPobDiff();
    updateTreeDirective(true);
    drawTree();
    renderPobSkillsManager(true);
    renderGear();
    renderOverview();

    const stageSummary = [
      nextSpec ? nextSpec.title : "",
      nextSkillSet && (!nextSpec || normalizeStageTitleKey(nextSkillSet.title) !== normalizeStageTitleKey(nextSpec.title)) ? nextSkillSet.title : "",
      nextItemSet && (!nextSpec || normalizeStageTitleKey(nextItemSet.title) !== normalizeStageTitleKey(nextSpec.title)) && (!nextSkillSet || normalizeStageTitleKey(nextItemSet.title) !== normalizeStageTitleKey(nextSkillSet.title)) ? nextItemSet.title : ""
    ].filter(Boolean).join(" · ");
    if (stageSummary) showToast(`Switched Target Stage → ${stageSummary}`);

    if (isCustom && isLocalBridge && Object.keys(persistPayload).length > 0) {
      try {
        const res = await (await apiFetch("/api/pob-target", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(persistPayload)
        })).json();
        if (res && typeof res.stateRev === "number") advanceServerStateRev(res.stateRev);
        if (res && res.ok && Array.isArray(res.nodes) && res.nodes.length) {
          if (res.activeSpecIndex == null && persistPayload.selectSpecIndex != null) res.activeSpecIndex = persistPayload.selectSpecIndex;
          if (!res.activeSkillSetId && persistPayload.selectSkillSetId) res.activeSkillSetId = persistPayload.selectSkillSetId;
          if (!res.activeItemSetId && persistPayload.selectItemSetId) res.activeItemSetId = persistPayload.selectItemSetId;
          applyTargetBuildData(res, false);
        }
      } catch (_) {}
    }
  }

  async function selectCharacterStage({ specIndex = null, skillSetId = null, itemSetId = null, syncAll = true } = {}) {
    if (!pobImportState) return;
    const specs = Array.isArray(pobImportState.specs) ? pobImportState.specs : [];
    const skillSets = Array.isArray(pobImportState.skillSets) ? pobImportState.skillSets : [];
    const itemSets = Array.isArray(pobImportState.itemSets) ? pobImportState.itemSets : [];

    let nextSpec = null;
    let nextSkillSet = null;
    let nextItemSet = null;
    let anchorTitle = "";
    let anchorPos = -1;
    let anchorTotal = 0;

    if (specIndex !== null && specIndex !== undefined && specIndex !== "") {
      nextSpec = findSpecByIndex(specs, specIndex);
      if (nextSpec) {
        anchorTitle = nextSpec.title || "";
        anchorPos = specs.indexOf(nextSpec);
        anchorTotal = specs.length;
      }
    }
    if (skillSetId !== null && skillSetId !== undefined && skillSetId !== "") {
      nextSkillSet = skillSets.find(s => String(s.id) === String(skillSetId)) || null;
      if (nextSkillSet && !anchorTitle) {
        anchorTitle = nextSkillSet.title || "";
        anchorPos = skillSets.indexOf(nextSkillSet);
        anchorTotal = skillSets.length;
      }
    }
    if (itemSetId !== null && itemSetId !== undefined && itemSetId !== "") {
      nextItemSet = itemSets.find(is => String(is.id) === String(itemSetId)) || null;
      if (nextItemSet && !anchorTitle) {
        anchorTitle = nextItemSet.title || "";
        anchorPos = itemSets.indexOf(nextItemSet);
        anchorTotal = itemSets.length;
      }
    }

    if (syncAll) {
      const matchStage = (list) => {
        if (!Array.isArray(list) || list.length <= 1) return null;
        const byTitle = anchorTitle ? findMatchingStageByTitle(list, anchorTitle) : null;
        if (byTitle) return byTitle;
        if (anchorPos >= 0 && anchorTotal > 0 && list.length === anchorTotal && anchorPos < list.length) {
          return list[anchorPos];
        }
        return null;
      };
      if (!nextSpec && specs.length > 1) nextSpec = matchStage(specs);
      if (!nextSkillSet && skillSets.length > 1) nextSkillSet = matchStage(skillSets);
      if (!nextItemSet && itemSets.length > 1) nextItemSet = matchStage(itemSets);
    }

    const persistPayload = {};
    if (nextSpec) {
      pobImportState.activeSpecIndex = Number(nextSpec.index);
      if (Array.isArray(nextSpec.nodes) && nextSpec.nodes.length) {
        pobImportState.nodes = new Set(nextSpec.nodes.map(String));
      }
      pobImportState.passiveWeaponSets = { ...(nextSpec.passiveWeaponSets || {}) };
      pobImportState.attributeOverrides = { ...(nextSpec.attributeOverrides || {}) };
      pobImportState.variantOverrides = { ...(nextSpec.variantOverrides || {}) };
      if (nextSpec.title) pobImportState.specTitle = nextSpec.title;
      persistPayload.selectSpecIndex = Number(nextSpec.index);
    }
    if (nextSkillSet) {
      pobImportState.activeSkillSetId = String(nextSkillSet.id);
      persistPayload.selectSkillSetId = String(nextSkillSet.id);
    }
    if (nextItemSet) {
      pobImportState.activeItemSetId = String(nextItemSet.id);
      persistPayload.selectItemSetId = String(nextItemSet.id);
    }

    treeTabMod.resetDirectiveSig();
    syncWeaponSetsUi(true);
    renderPobDiff();
    updateTreeDirective(true);
    drawTree();
    renderPobSkillsManager(true);
    renderGear();
    renderOverview();
    renderSyncCenter();

    const stageLabel = (nextSpec && nextSpec.title) || (nextSkillSet && nextSkillSet.title) || (nextItemSet && nextItemSet.title) || "";
    if (stageLabel) showToast(`Switched My Character Stage → ${stageLabel}`);

    if (isLocalBridge && Object.keys(persistPayload).length > 0) {
      try {
        const res = await (await apiFetch("/api/pob-import", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(persistPayload)
        })).json();
        if (res && res.ok === false) {
          showToast(res.error || "Could not persist stage switch on engine");
          return;
        }
        if (res && typeof res.stateRev === "number") advanceServerStateRev(res.stateRev);
        if (res && res.sheet) pobSheet = res.sheet;
        const impObj = res && (res.pobImport || (res.ok && Array.isArray(res.nodes) ? res : null));
        if (impObj && Array.isArray(impObj.nodes) && impObj.nodes.length) {
          if (impObj.activeSpecIndex == null && persistPayload.selectSpecIndex != null) impObj.activeSpecIndex = persistPayload.selectSpecIndex;
          if (!impObj.activeSkillSetId && persistPayload.selectSkillSetId) impObj.activeSkillSetId = persistPayload.selectSkillSetId;
          if (!impObj.activeItemSetId && persistPayload.selectItemSetId) impObj.activeItemSetId = persistPayload.selectItemSetId;
          applyPobImportData(impObj);
        }
        const freshSt = await apiFetch("/api/state", { cache: "no-store" }).then(r => r.json()).catch(() => null);
        if (freshSt) {
          liveServerState = freshSt;
          hydrateEquippedGearFromServer(freshSt, true);
        }
        pollPobCharacterSheet(true);
        fetchPobSkills(true);
      } catch (_) {}
    }
  }

  function formatSafeNotesHtml(rawText) {
    const clean = String(rawText || "").replace(/\r\n/g, "\n").trim();
    if (!clean) return `<div class="muted">No build notes available.</div>`;
    const urlRe = /https:\/\/[^\s<>"'`]+/gi;
    let out = "";
    let lastIdx = 0;
    let m;
    while ((m = urlRe.exec(clean)) !== null) {
      if (m.index > lastIdx) {
        out += escHtml(clean.slice(lastIdx, m.index));
      }
      const rawMatch = m[0];
      let candidate = rawMatch;
      let trailing = "";
      while (candidate.length > 8 && /[.,;:!?)]$/.test(candidate)) {
        trailing = candidate.slice(-1) + trailing;
        candidate = candidate.slice(0, -1);
      }
      let validHref = "";
      try {
        const u = new URL(candidate);
        if (u.protocol === "https:" && u.hostname) validHref = u.href;
      } catch (_) {}
      if (validHref) {
        out += `<a class="notes-safe-link" href="${escHtml(validHref)}" target="_blank" rel="noopener noreferrer">${escHtml(candidate)}</a>${escHtml(trailing)}`;
      } else {
        out += escHtml(rawMatch);
      }
      lastIdx = m.index + rawMatch.length;
    }
    if (lastIdx < clean.length) {
      out += escHtml(clean.slice(lastIdx));
    }
    return out.replace(/\n/g, "<br />");
  }

  function openBuildNotesModal(titleOverride = "", notesOverride = null) {
    const intel = getActiveTargetIntel();
    const notesText = notesOverride !== null ? String(notesOverride || "") : (intel.notes || "");
    if (!notesText.trim()) {
      showToast("No build notes in active Target Build or Guide Pack");
      return;
    }
    const modal = document.getElementById("buildNotesModal");
    const backdrop = document.getElementById("buildNotesModalBackdrop");
    const titleEl = document.getElementById("buildNotesModalTitle");
    const subEl = document.getElementById("buildNotesModalSub");
    const bodyEl = document.getElementById("buildNotesModalBody");
    const copyBtn = document.getElementById("copyBuildNotesBtn");
    if (!modal || !bodyEl) return;
    if (titleEl) titleEl.textContent = titleOverride || `${intel.sourceLabel || "Target Build"} — Notes`;
    if (subEl) subEl.textContent = intel.isCustomTarget ? "Imported Target Build notes (plain text, safe links)" : "Active Guide Pack notes";
    bodyEl.innerHTML = formatSafeNotesHtml(notesText);
    bodyEl.querySelectorAll("a.notes-safe-link").forEach(a => {
      a.onclick = (ev) => {
        ev.preventDefault();
        ev.stopPropagation();
        const href = a.getAttribute("href");
        if (href && /^https:\/\//i.test(href)) openExternalUrl(href);
      };
    });
    if (copyBtn) copyBtn.onclick = () => copyText(notesText, "Copied build notes to clipboard!");
    if (backdrop) backdrop.style.display = "block";
    modal.style.display = "flex";
    buildNotesModalOpen = true;
  }

  function closeBuildNotesModal() {
    const modal = document.getElementById("buildNotesModal");
    const backdrop = document.getElementById("buildNotesModalBackdrop");
    if (modal) modal.style.display = "none";
    if (backdrop) backdrop.style.display = "none";
    buildNotesModalOpen = false;
  }

  function lookupAnointNodeByName(notableName) {
    const target = String(notableName || "").trim().toLowerCase();
    if (!target || !liveTreeData || !Array.isArray(liveTreeData.nodes)) return null;
    const found = liveTreeData.nodes.find(n => n && String(n.name || "").trim().toLowerCase() === target);
    if (!found) return null;
    return {
      node: found,
      key: String(found.key || ""),
      name: found.name || notableName,
      recipe: Array.isArray(found.recipe) ? found.recipe : [],
      stats: Array.isArray(found.stats) ? found.stats : []
    };
  }

  function getEquippedAmuletAnoint() {
    const am = getEffectiveGearSlot("Amulet");
    if (am && typeof am.raw === "string") {
      const m = am.raw.match(/Allocates\s+([^\r\n(]+)/i);
      if (m && m[1]) return m[1].trim();
    }
    if (pobSheet && pobSheet.equippedSlots && pobSheet.equippedSlots["Amulet"]) {
      const slotInfo = pobSheet.equippedSlots["Amulet"];
      if (typeof slotInfo.anoint === "string" && slotInfo.anoint.trim()) return slotInfo.anoint.trim();
    }
    return "";
  }


  function getPobSyncSig() {
    const h = (pobEngineStatus && pobEngineStatus.stateHash) || "init";
    const g = Number((pobEngineStatus && pobEngineStatus.reloadGen) || 0);
    return `${h}|${g}`;
  }

  function renderEmotionChipHtml(emotionName) {
    const raw = String(emotionName || "").trim();
    const base = raw
      .replace(/^(?:ancient\s+)?(?:diluted|concentrated|potent|distilled)?\s*(?:liquid\s+)?/i, "")
      .trim() || "Greed";
    const icons = window.ICONS || window.ARC_ICONS || {};
    const crystalSvg = typeof icons.emotionCrystal === "function"
      ? icons.emotionCrystal(base)
      : `<svg class="omen-emotion-crystal-svg" viewBox="0 0 14 14" width="13" height="13" fill="none" aria-hidden="true"><path d="M7 1L12.5 7L7 13L1.5 7L7 1Z" fill="#c89e4f" stroke="#e8c57b" stroke-width="0.9"/></svg>`;
    const baseLo = base.toLowerCase();
    const label = (baseLo === "ire" || baseLo === "guilt" || baseLo === "greed")
      ? `Diluted Liquid ${base}`
      : (baseLo === "fear" || baseLo === "suffering" || baseLo === "isolation")
        ? `Concentrated Liquid ${base}`
        : (baseLo === "melancholy" || baseLo === "ferocity" || baseLo === "contempt")
          ? `Potent Liquid ${base}`
          : `Liquid ${base}`;
    return `<span class="omen-emotion-chip" title="${escHtml(label)}">${crystalSvg}<span>${escHtml(label)}</span></span>`;
  }

  // Reusable PoE 2 Wraeclast Ring Gauge SVG
  // Default: Burnished Gold (#e8c57b) -> Arcane Sapphire (#5b9ee6)
  // Supports danger:true (Crimson #c94a4a), tone:"health-good" (Gold -> Emerald #48a870), tone:"health-warn" (Amber -> Crimson)
  function renderRingGaugeHtml({ pct = 0, valueText = "0", subText = "", size = 100, idSuffix = "", large = false, danger = false, tone = "" } = {}) {
    const safePct = Number.isFinite(Number(pct)) ? Math.max(0, Math.min(100, Number(pct))) : 0;
    const isLg = Boolean(large) || (Number.isFinite(Number(size)) && Number(size) >= 126);
    const dim = isLg
      ? (Number.isFinite(Number(size)) && Number(size) >= 120 ? Number(size) : 132)
      : (Number.isFinite(Number(size)) && Number(size) >= 48 ? Number(size) : 100);
    const strokeW = isLg ? 7.5 : Math.max(6, Math.round(dim * 0.072));
    const r = Math.max(16, (dim / 2) - 9);
    const cx = dim / 2;
    const cy = dim / 2;
    const circ = 2 * Math.PI * r;
    const dashOffset = circ * (1 - safePct / 100);
    const uid = `omenRg_${idSuffix || (++omenRingUid)}`;

    const isDanger = Boolean(danger) || tone === "danger";
    const gradStops = isDanger
      ? [
          { off: "0%", col: "#e38686" },
          { off: "48%", col: "#c94a4a" },
          { off: "100%", col: "#993232" }
        ]
      : (tone === "health-good"
        ? [
            { off: "0%", col: "#e8c57b" },
            { off: "46%", col: "#c89e4f" },
            { off: "100%", col: "#48a870" }
          ]
        : (tone === "health-warn"
          ? [
              { off: "0%", col: "#e3a64b" },
              { off: "54%", col: "#cc763b" },
              { off: "100%", col: "#c94a4a" }
            ]
          : [
              { off: "0%", col: "#e8c57b" },
              { off: "46%", col: "#c89e4f" },
              { off: "100%", col: "#5b9ee6" }
            ]));

    // Smart unit split ("51 / 72 pts" or "63 / 30 Sp") prevents stroke overlap & preserves crisp typography
    const rawVal = String(valueText == null ? "0" : valueText);
    const unitMatch = rawVal.match(/^(.+?)\s+(pts|Sp|%)$/i);
    const valFontSize = isLg
      ? (rawVal.length > 10 ? 15 : 17)
      : Math.max(13, Math.round(dim * 0.165));
    const unitFontSize = Math.max(10, Math.round(valFontSize * 0.68));
    const subFontSize = isLg ? 10.5 : Math.max(9.5, Math.round(dim * 0.095));
    const valColor = isDanger
      ? "#e89494"
      : (tone === "health-good" ? "#e8c57b" : (tone === "health-warn" ? "#e3a64b" : "var(--gold-bright,#e8c57b)"));
    const formattedValHtml = unitMatch
      ? `<span class="omen-ring-num">${escHtml(unitMatch[1])}</span><span class="omen-ring-unit" style="font-size:${unitFontSize}px;font-weight:500;color:var(--text-2,#b5afa4);margin-left:2px;">${escHtml(unitMatch[2])}</span>`
      : escHtml(rawVal);

    return `<div class="omen-ring-gauge${isLg ? " is-lg" : ""}${isDanger ? " is-overcap" : ""}" style="width:${dim}px;height:${dim}px;position:relative;display:inline-flex;align-items:center;justify-content:center;flex-shrink:0;">
      <svg class="omen-ring-svg-el" viewBox="0 0 ${dim} ${dim}" width="${dim}" height="${dim}" fill="none" aria-hidden="true" style="display:block;overflow:visible;">
        <defs>
          <linearGradient id="${uid}_grad" x1="12%" y1="8%" x2="88%" y2="92%">
            ${gradStops.map(s => `<stop offset="${s.off}" stop-color="${s.col}"/>`).join("")}
          </linearGradient>
          <filter id="${uid}_glow" x="-28%" y="-28%" width="156%" height="156%">
            <feGaussianBlur stdDeviation="2.2" result="blur"/>
            <feMerge><feMergeNode in="blur"/><feMergeNode in="SourceGraphic"/></feMerge>
          </filter>
        </defs>
        <circle cx="${cx}" cy="${cy}" r="${r.toFixed(2)}" stroke="rgba(232,197,123,0.12)" stroke-width="${strokeW}" fill="rgba(10,12,16,0.72)"/>
        <circle cx="${cx}" cy="${cy}" r="${(r - strokeW * 0.64).toFixed(2)}" stroke="${isDanger ? "rgba(201,74,74,0.22)" : "rgba(200,158,79,0.18)"}" stroke-width="0.75" stroke-dasharray="2 4.5" fill="none"/>
        <circle class="omen-ring-progress" cx="${cx}" cy="${cy}" r="${r.toFixed(2)}" stroke="url(#${uid}_grad)" stroke-width="${strokeW}" stroke-linecap="round"
          stroke-dasharray="${circ.toFixed(2)}" stroke-dashoffset="${dashOffset.toFixed(2)}"
          transform="rotate(-90 ${cx} ${cy})" filter="url(#${uid}_glow)" style="transition:stroke-dashoffset 480ms cubic-bezier(0.22,1,0.36,1);"/>
      </svg>
      <div class="omen-ring-center" style="position:absolute;inset:0;display:flex;flex-direction:column;align-items:center;justify-content:center;text-align:center;pointer-events:none;padding:${isLg ? "12px" : "8px"};">
        <div class="omen-ring-val num" style="font-size:${valFontSize}px;font-weight:700;color:${valColor};line-height:1.12;letter-spacing:-0.02em;">${formattedValHtml}</div>
        ${subText ? `<div class="omen-ring-sub" style="font-size:${subFontSize}px;color:${isDanger ? "#e38686" : "var(--text-2,#b5afa4)"};margin-top:3px;line-height:1.18;max-width:${Math.round(dim * 0.80)}px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${escHtml(subText)}</div>` : ""}
      </div>
    </div>`;
  }

  function computePobImportIdentity(imp, includeGear = true) {
    if (!imp || typeof imp !== "object" || (!imp.ok && (!Array.isArray(imp.nodes) || !imp.nodes.length))) return "";
    const gearKeys = includeGear && imp.equippedGearRaw && typeof imp.equippedGearRaw === "object"
      ? Object.keys(imp.equippedGearRaw).sort().map(k => `${k}:${String(imp.equippedGearRaw[k] || "").length}`).join(",")
      : "";
    const impCfgCnt = imp.importedConfigInputs && typeof imp.importedConfigInputs === "object"
      ? Object.keys(imp.importedConfigInputs).length : 0;
    const jewelCnt = imp.targetJewels && typeof imp.targetJewels === "object"
      ? Object.keys(imp.targetJewels).length : 0;
    const parts = [
      imp.importedAt || imp.source || "",
      imp.level || 0,
      imp.className || "",
      imp.ascendClassName || "",
      imp.specTitle || "",
      Array.isArray(imp.skills) ? imp.skills.length : 0,
      imp.activeSpecIndex ?? "",
      imp.activeSkillSetId ?? "",
      imp.activeItemSetId ?? "",
      Array.isArray(imp.targetItems) ? imp.targetItems.length : 0,
      imp.targetAnoint || "",
      jewelCnt,
      typeof imp.notes === "string" ? imp.notes.length : 0,
      typeof imp.customMods === "string" ? imp.customMods.length : 0,
      impCfgCnt
    ];
    if (includeGear) parts.push(gearKeys);
    return parts.join("|");
  }

  function computePobImportHash(imp) {
    if (!imp || !Array.isArray(imp.nodes) || (!imp.ok && !imp.nodes.length)) return "";
    const gearKeys = imp.equippedGearRaw && typeof imp.equippedGearRaw === "object"
      ? Object.keys(imp.equippedGearRaw).sort().map(k => `${k}:${String(imp.equippedGearRaw[k] || "").length}`).join(",")
      : "";
    const attrSig = imp.attributeOverrides && typeof imp.attributeOverrides === "object"
      ? Object.keys(imp.attributeOverrides).sort().map(k => `${k}:${imp.attributeOverrides[k]}`).join(",")
      : "";
    const varSig = imp.variantOverrides && typeof imp.variantOverrides === "object"
      ? Object.keys(imp.variantOverrides).sort().map(k => `${k}:${imp.variantOverrides[k]}`).join(",")
      : "";
    const impCfgCnt = imp.importedConfigInputs && typeof imp.importedConfigInputs === "object"
      ? Object.keys(imp.importedConfigInputs).length : 0;
    const jewelCnt = imp.targetJewels && typeof imp.targetJewels === "object"
      ? Object.keys(imp.targetJewels).length : 0;
    return [
      imp.nodes.length,
      imp.nodes.join(","),
      imp.level || 0,
      imp.className || "",
      imp.ascendClassName || "",
      imp.specTitle || "",
      imp.importedAt || imp.source || "",
      Array.isArray(imp.skills) ? imp.skills.length : 0,
      imp.activeSpecIndex ?? "",
      imp.activeSkillSetId ?? "",
      imp.activeItemSetId ?? "",
      Array.isArray(imp.targetItems) ? imp.targetItems.length : 0,
      imp.targetAnoint || "",
      jewelCnt,
      typeof imp.notes === "string" ? imp.notes.length : 0,
      typeof imp.customMods === "string" ? imp.customMods.length : 0,
      impCfgCnt,
      attrSig,
      varSig,
      gearKeys
    ].join("|");
  }

  function deletePobImportedGearSlot(key) {
    if (!key) return;
    if (pobImportedGear && Object.prototype.hasOwnProperty.call(pobImportedGear, key)) {
      delete pobImportedGear[key];
    }
    if (liveServerState && liveServerState.pobImport && liveServerState.pobImport.equippedGearRaw && typeof liveServerState.pobImport.equippedGearRaw === "object") {
      const pobKey = POB_SLOT_FROM_UI[key] || key;
      delete liveServerState.pobImport.equippedGearRaw[pobKey];
      delete liveServerState.pobImport.equippedGearRaw[key];
      lastAppliedPobImportHash = computePobImportHash(liveServerState.pobImport);
      lastAppliedPobImportIdentity = computePobImportIdentity(liveServerState.pobImport, true);
    }
  }

  function getAllocatedNodeIdsForServer() {
    if (pobImportState && pobImportState.nodes) {
      return [...pobImportState.nodes];
    }
    if (!hasActiveTreeGuide()) {
      return [...(state.freeformNodeIds || [])];
    }
    const allocatedNodeIds = [];
    const allocSet = getAllocatedOrderSet();
    if (treeState.mainNodes && treeState.mainNodes.length) {
      const useKeys = isCustomGuidePackActive();
      for (const n of treeState.mainNodes) {
        if (n.build && !n.build.isAsc && n.build.weaponSet === 0 && allocSet.has(n.build.order)) {
          if (useKeys && n.key) allocatedNodeIds.push(String(n.key));
          else if (n.id) allocatedNodeIds.push(String(n.id));
          else if (n.key) allocatedNodeIds.push(String(n.key));
        }
      }
      if (useKeys && (state.ascAllocatedCount || 0) > 0) {
        const ascNodesNow = treeState.ascNodesByName[resolveAscBucketName(getActiveGuideAscName() || getEffectiveSelectedAscName())] || [];
        for (const n of ascNodesNow) {
          if (n.build && n.build.isAsc && n.build.order <= (state.ascAllocatedCount || 0) && n.key) {
            allocatedNodeIds.push(String(n.key));
          }
        }
      }
    }
    return allocatedNodeIds;
  }

  async function persistPobImportNodes(nodesOrOpts, attrOverrides = null, extraOpts = null) {
    if (!isLocalBridge) return null;
    let nodesArr = null;
    let attrRaw = attrOverrides;
    let wsRaw = null;
    let ascCount = undefined;
    if (nodesOrOpts && !Array.isArray(nodesOrOpts) && typeof nodesOrOpts === "object") {
      nodesArr = Array.isArray(nodesOrOpts.nodes) ? nodesOrOpts.nodes : getAllocatedNodeIdsForServer();
      attrRaw = nodesOrOpts.attributeOverrides !== undefined ? nodesOrOpts.attributeOverrides : nodesOrOpts.attrOverrides;
      wsRaw = nodesOrOpts.passiveWeaponSets !== undefined ? nodesOrOpts.passiveWeaponSets : nodesOrOpts.weaponSets;
      if (nodesOrOpts.ascAllocatedCount != null && Number.isFinite(Number(nodesOrOpts.ascAllocatedCount))) {
        ascCount = Math.max(0, Math.min(8, Math.round(Number(nodesOrOpts.ascAllocatedCount))));
      }
    } else if (Array.isArray(nodesOrOpts)) {
      nodesArr = nodesOrOpts;
      if (extraOpts && typeof extraOpts === "object") {
        wsRaw = extraOpts.passiveWeaponSets !== undefined ? extraOpts.passiveWeaponSets : extraOpts.weaponSets;
        if (extraOpts.ascAllocatedCount != null && Number.isFinite(Number(extraOpts.ascAllocatedCount))) {
          ascCount = Math.max(0, Math.min(8, Math.round(Number(extraOpts.ascAllocatedCount))));
        }
      }
    } else {
      nodesArr = getAllocatedNodeIdsForServer();
      if (pobImportState) {
        attrRaw = pobImportState.attributeOverrides || null;
        wsRaw = pobImportState.passiveWeaponSets || null;
      } else if (!hasActiveTreeGuide()) {
        attrRaw = state.freeformAttrOverrides || null;
      } else {
        ascCount = Math.max(0, Math.min(8, Math.round(Number(state.ascAllocatedCount || 0))));
      }
    }
    if (!Array.isArray(nodesArr)) return null;
    const cleanNodes = [...new Set(nodesArr.map(String).filter(Boolean))];
    const payload = { nodes: cleanNodes };
    if (attrRaw && typeof attrRaw === "object") {
      payload.attributeOverrides = cleanAttrOverrideMap(attrRaw);
    }
    if (wsRaw && typeof wsRaw === "object") {
      payload.passiveWeaponSets = cleanWeaponSetMap(wsRaw);
    }
    if (ascCount !== undefined) {
      payload.ascAllocatedCount = ascCount;
    } else if (!pobImportState) {
      payload.ascAllocatedCount = Math.max(0, Math.min(8, Math.round(Number(state.ascAllocatedCount || 0))));
    }
    try {
      const res = await (await apiFetch("/api/pob-import/nodes", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload)
      })).json();
      if (res && res.ok) {
        if (typeof res.stateRev === "number") {
          advanceServerStateRev(res.stateRev);
          lastHudPostBody = "";
        }
        if (liveServerState && typeof liveServerState === "object") {
          if (liveServerState.character && typeof liveServerState.character === "object") {
            liveServerState.character.allocatedNodeIds = cleanNodes;
            liveServerState.character.allocatedCount = cleanNodes.length;
            if (payload.ascAllocatedCount !== undefined) {
              liveServerState.character.ascAllocatedCount = payload.ascAllocatedCount;
            }
          }
          const srvImp = (res.pobImport && typeof res.pobImport === "object")
            ? res.pobImport
            : (liveServerState.pobImport && typeof liveServerState.pobImport === "object"
              ? {
                ...liveServerState.pobImport,
                nodes: cleanNodes,
                attributeOverrides: payload.attributeOverrides || liveServerState.pobImport.attributeOverrides || {},
                passiveWeaponSets: payload.passiveWeaponSets || liveServerState.pobImport.passiveWeaponSets || {}
              }
              : null);
          if (srvImp) {
            liveServerState.pobImport = srvImp;
            lastAppliedPobImportHash = computePobImportHash(srvImp);
            lastAppliedPobImportIdentity = computePobImportIdentity(srvImp, true);
          }
        }
        pobImportDirty = false;
      }
      return res;
    } catch (_) {
      return null;
    }
  }

  function pruneStalePobImportedGear(stObj) {
    if (!stObj || typeof stObj !== "object") return false;
    const imp = stObj.pobImport;
    if (!imp || !imp.ok) {
      if (Object.keys(pobImportedGear).length > 0) {
        pobImportedGear = {};
        return true;
      }
      return false;
    }
    if (!imp.equippedGearRaw || typeof imp.equippedGearRaw !== "object") return false;
    const serverUiKeys = new Set();
    for (const [rawSlot, rawTxt] of Object.entries(imp.equippedGearRaw)) {
      if (!rawTxt || typeof rawTxt !== "string") continue;
      serverUiKeys.add(UI_SLOT_FROM_POB[rawSlot] || rawSlot);
    }
    let pruned = false;
    for (const k of Object.keys(pobImportedGear)) {
      if (!serverUiKeys.has(k)) {
        delete pobImportedGear[k];
        pruned = true;
      }
    }
    return pruned;
  }

  function maybeApplyBackgroundPobImport(stObj) {
    if (!stObj) return false;
    let changed = false;
    const imp = (stObj.pobImport && stObj.pobImport.ok && Array.isArray(stObj.pobImport.nodes))
      ? stObj.pobImport : null;
    const nextHash = computePobImportHash(imp);
    if (nextHash !== lastAppliedPobImportHash) {
      const nextIdentity = computePobImportIdentity(imp, true);
      const nextIdentityNoGear = computePobImportIdentity(imp, false);
      const prevIdentityNoGear = lastAppliedPobImportIdentity
        ? lastAppliedPobImportIdentity.slice(0, lastAppliedPobImportIdentity.lastIndexOf("|"))
        : "";
      const isNodesOnlyUpdate = Boolean(imp && pobImportState && nextIdentity && nextIdentity === lastAppliedPobImportIdentity);
      let isGearPruneOnlyUpdate = false;
      if (!isNodesOnlyUpdate && imp && pobImportState && nextIdentityNoGear && nextIdentityNoGear === prevIdentityNoGear) {
        // Check if equippedGearRaw only had slots pruned (subset of existing pobImportedGear)
        const rawMap = (imp.equippedGearRaw && typeof imp.equippedGearRaw === "object") ? imp.equippedGearRaw : {};
        const allPresentInLocal = Object.entries(rawMap).every(([rawSlot, rawTxt]) => {
          if (!rawTxt || typeof rawTxt !== "string") return true;
          const uiKey = UI_SLOT_FROM_POB[rawSlot] || rawSlot;
          return Boolean(pobImportedGear[uiKey] && pobImportedGear[uiKey].raw === rawTxt);
        });
        if (allPresentInLocal) isGearPruneOnlyUpdate = true;
      }

      if (isNodesOnlyUpdate || isGearPruneOnlyUpdate) {
        pobImportState.nodes = new Set(imp.nodes.map(String));
        if (imp.attributeOverrides && typeof imp.attributeOverrides === "object") {
          pobImportState.attributeOverrides = cleanAttrOverrideMap(imp.attributeOverrides);
        } else if (imp.attributeOverrides === null) {
          pobImportState.attributeOverrides = {};
        }
        if (imp.passiveWeaponSets && typeof imp.passiveWeaponSets === "object") {
          pobImportState.passiveWeaponSets = cleanWeaponSetMap(imp.passiveWeaponSets);
        }
        if (imp.variantOverrides && typeof imp.variantOverrides === "object") {
          pobImportState.variantOverrides = cleanVariantOverrideMap(imp.variantOverrides);
        } else if (imp.variantOverrides === null) {
          pobImportState.variantOverrides = {};
        }
        if (isGearPruneOnlyUpdate) {
          pruneStalePobImportedGear(stObj);
        }
        lastAppliedPobImportHash = nextHash;
        lastAppliedPobImportIdentity = nextIdentity;
        treeTabMod.resetDirectiveSig();
        syncWeaponSetsUi(false);
        renderPobDiff();
        updateTreeDirective(true);
        drawTree();
        if (isGearPruneOnlyUpdate) renderGear();
        renderOverview();
        renderSyncCenter();
      } else {
        lastAppliedPobImportHash = nextHash;
        lastAppliedPobImportIdentity = nextIdentity;
        applyPobImportData(imp);
      }
      changed = true;
    }
    const tImp = (stObj.targetPobImport && stObj.targetPobImport.ok && Array.isArray(stObj.targetPobImport.nodes) && stObj.targetPobImport.nodes.length)
      ? stObj.targetPobImport : null;
    const nextTargetHash = computePobImportHash(tImp);
    if (nextTargetHash !== lastAppliedTargetBuildHash) {
      lastAppliedTargetBuildHash = nextTargetHash;
      applyTargetBuildData(tImp, false);
      changed = true;
    }
    return changed;
  }

  function maybeHydrateMirroredItem(stObj) {
    const mItem = stObj && stObj.lastEvaluatedItem;
    if (!mItem || !mItem.mirroredFromCtrlD || !mItem.raw) return false;
    const sig = `${mItem.mirroredAt || ""}|${mItem.raw}`;
    if (sig === lastMirroredItemSig) return false;
    lastMirroredItemSig = sig;
    const parsed = parsePoE2Item(mItem.raw);
    if (!parsed) return false;
    parsed.headline = mItem.headline || parsed.displayName;
    parsed.detail = mItem.detail || "";
    parsed.verdictColor = mItem.verdict ? pobVerdictColor(mItem.verdict) : "var(--gold-bright)";
    parsed._mirroredFromCtrlD = true;
    state.lastEvaluated = parsed;
    gearTabMod.setSelectedPaperdollSlot(null);
    craftLabMod.resetCache(true);
    saveState();
    // Refresh Tab 4 Inspector & Craft Lab cleanly WITHOUT stealing active tab focus!
    if (state.activeTab === "gear") {
      renderGear();
      if (state.inspectorTab === "craft") ensureCraftAnalysis(true);
    }
    fetchPriceHistory(true);
    if (isLocalBridge && !/waystone|tablet/i.test(parsed.itemClass || "")) {
      fetchPobCompareAsync(parsed, false);
    }
    return true;
  }

  function advanceServerStateRev(rev) {
    if (typeof rev === "number" && Number.isFinite(rev) && rev >= 0 && rev > lastServerStateRev) {
      lastServerStateRev = rev;
      return true;
    }
    return false;
  }

  let hudMode = "hidden";
  function syncHudModeUi(mode) {
    if (typeof mode === "string" && mode) hudMode = mode.toLowerCase();
    const isOn = hudMode !== "hidden";
    const tBtn = document.getElementById("toggleHudBtn");
    if (tBtn) {
      tBtn.textContent = isOn ? (hudMode === "compact" ? "HUD: Mini" : "HUD: On") : "HUD: Off";
      tBtn.classList.toggle("btn-brass", isOn);
      tBtn.classList.toggle("btn-ghost", !isOn);
    }
    const mBtn = document.getElementById("moveHudBtn");
    if (mBtn) {
      mBtn.style.display = isOn ? "inline-flex" : "none";
    }
  }
  function syncMoveHudBtnUi(val) {
    hudMoveMode = !!val;
    const btn = document.getElementById("moveHudBtn");
    if (btn) {
      btn.textContent = hudMoveMode ? "Lock HUD (F11)" : "Move (F11)";
      btn.classList.toggle("btn-brass", hudMoveMode);
    }
  }

  function isArcMercBuild() {
    if (isCustomGuidePackActive()) return false;
    if (state.buildProfile === "freeform" || state.buildProfile === "imported" || String(state.buildProfile || "").startsWith("guide:")) return false;
    if (pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0) return false;
    const cls = String((pobSheet && (pobSheet.ascendancyName || pobSheet.className)) || (liveServerState && liveServerState.character && liveServerState.character.class) || "");
    return !cls || /mercenary|gemling|witchhunter|tactician/i.test(cls);
  }
  function isGuidePackPayload(rawText) {
    const s = String(rawText || "").trim();
    if (!s.startsWith("{")) return false;
    return s.includes('"schemaVersion"') && (s.includes('"tree"') || s.includes('"stages"') || s.includes('"gemAdvice"'));
  }
  function getActiveGuideBaseClass() {
    if (activeGuidePack && activeGuidePack.class && activeGuidePack.class.baseClass) {
      return String(activeGuidePack.class.baseClass).trim().toLowerCase();
    }
    if (isArcMercBuild()) return "mercenary";
    return "";
  }
  function getActiveGuideAscName() {
    if (activeGuidePack && activeGuidePack.class && activeGuidePack.class.ascendancy) {
      return String(activeGuidePack.class.ascendancy).trim();
    }
    if (isArcMercBuild()) return "Gemling Legionnaire";
    return "";
  }
  function hasActiveTreeGuide() {
    if (isArcMercBuild()) return true;
    if (isCustomGuidePackActive()) {
      const hasPackPassives = Boolean(activeGuidePack.tree && Array.isArray(activeGuidePack.tree.passives) && activeGuidePack.tree.passives.length > 0);
      const hasShareCode = Boolean(activeGuidePack.pobShareCode && String(activeGuidePack.pobShareCode).trim().length > 10);
      const hasAtlasOverlay = Boolean(liveTreeData && liveTreeData.activeGuideId === activeGuidePack.id && (Number(liveTreeData.mainCount || 0) > 0 || Number(liveTreeData.ascCount || 0) > 0));
      return hasPackPassives || hasShareCode || hasAtlasOverlay;
    }
    // Bundled ARC Overdrive guide: match whenever activeGuidePack is arc_overdrive_v2_gemling or buildProfile is arc_v2
    if (activeGuidePack && activeGuidePack.id === "arc_overdrive_v2_gemling") return true;
    if (state.buildProfile === "arc_v2") return true;
    return false;
  }
  function getActiveGuideStartKey(forMode = "main") {
    if (!liveTreeData) return null;
    if (forMode === "asc") {
      if (isArcMercBuild() && liveTreeData.gemlingStartKey) return String(liveTreeData.gemlingStartKey);
      const ascBucket = resolveAscBucketName(getActiveGuideAscName() || getEffectiveSelectedAscName());
      const ascList = treeState.ascNodesByName[ascBucket] || getActiveTreeNodes();
      const startN = ascList.find(n => n.kind === "ascStart");
      if (startN) return String(startN.key);
      return liveTreeData.gemlingStartKey ? String(liveTreeData.gemlingStartKey) : null;
    }
    const baseCls = getActiveGuideBaseClass();
    if (!baseCls || baseCls === "mercenary") {
      if (liveTreeData.mercStartKey) return String(liveTreeData.mercStartKey);
    }
    if (baseCls && Array.isArray(treeState.mainNodes)) {
      const hit = treeState.mainNodes.find(n =>
        n.kind === "classStart" &&
        Array.isArray(n.classesStart) &&
        n.classesStart.some(c => String(c || "").trim().toLowerCase() === baseCls)
      );
      if (hit) return String(hit.key);
    }
    return liveTreeData.mercStartKey ? String(liveTreeData.mercStartKey) : null;
  }
  function isPobImportMatchingActiveGuide() {
    if (!pobImportState || !pobImportState.nodes || pobImportState.nodes.size === 0) return false;
    const impCls = String(pobImportState.className || "").trim().toLowerCase();
    const impAsc = String(pobImportState.ascendClassName || "").trim().toLowerCase();
    // Custom community guide pack (e.g. Oops's Witch/Infernalist guide)
    if (isCustomGuidePackActive() && hasActiveTreeGuide()) {
      const gCls = getActiveGuideBaseClass();
      const gAsc = getActiveGuideAscName().toLowerCase();
      if (!gCls && !gAsc) return true;
      if (!impCls && !impAsc) return true;
      if (gCls && impCls && impCls === gCls) return true;
      if (gAsc && impAsc) {
        if (impAsc === gAsc) return true;
        if (resolveAscBucketName(impAsc).toLowerCase() === resolveAscBucketName(gAsc).toLowerCase()) return true;
      }
      return false;
    }
    // Bundled ARC Overdrive Gemling guide:
    // - If user explicitly activated buildProfile === "arc_v2", match ANY Mercenary (incl. Witchhunter/Tactician planning to respec to Gemling!)
    // - Otherwise (e.g. default bundled guide lingering while buildProfile === "imported"), only match unascended Mercenary or Gemling Legionnaire
    if (state.buildProfile === "arc_v2") {
      return !impCls || impCls === "mercenary";
    }
    const arcPackActive = Boolean(activeGuidePack && activeGuidePack.id === "arc_overdrive_v2_gemling");
    if (!arcPackActive) return false;
    if (impAsc && !/gemling/i.test(impAsc)) return false;
    return !impCls || impCls === "mercenary";
  }
  function isPobImportArcGuide() {
    return isPobImportMatchingActiveGuide();
  }
  function hasLoadedCharacter() {
    if (pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0) return true;
    if (Array.isArray(state.freeformNodeIds) && state.freeformNodeIds.length > 0) return true;
    if (liveServerState && liveServerState.character && String(liveServerState.character.class || "").trim().length > 0) return true;
    if (Object.keys(getEffectiveGearMap() || {}).length > 0) return true;
    if (skillsTabMod && skillsTabMod.isPobSkillsCustomActive()) return true;
    if (Boolean(activeGuidePack) || state.buildProfile === "arc_v2") return true;
    return false;
  }
  function getActiveClassLabel() {
    const hasChar = hasLoadedCharacter();
    return String(
      (pobImportState && (pobImportState.ascendClassName || pobImportState.className)) ||
      (hasChar && pobSheet && (pobSheet.ascendancyName || pobSheet.className)) ||
      (activeGuidePack && activeGuidePack.class && (activeGuidePack.class.ascendancy || activeGuidePack.class.baseClass)) ||
      (liveServerState && liveServerState.character && liveServerState.character.class) ||
      (state.buildProfile === "arc_v2" ? "Gemling Legionnaire" : "") ||
      String(state.onboardingClass || "").trim() ||
      "All Classes"
    );
  }
  function getBossDpsInfo(sheet) {
    if (!sheet) return null;
    const m = sheet.metrics || {};
    const merged = Number(sheet.bossDpsMerged ?? m.bossDpsMerged ?? 0);
    const rawBoss = Number(sheet.bossDps ?? 0);
    const projCnt = Number(sheet.bossProjCount ?? m.bossProjCount ?? 0);
    const singleFrag = Number(sheet.bossDpsSingleFrag ?? m.bossDpsSingleFrag ?? 0);
    const pulse = Number(sheet.bossPulseDps ?? m.bossPulseDps ?? 0);
    const dps = merged > 0 ? merged : rawBoss;
    if (dps <= 0) return null;
    const isShockburst = /shockburst/i.test(sheet.bossSkillName || "");
    const tip = (merged > 0 && projCnt > 0)
      ? `${sheet.bossSkillName || "Boss"} point-blank: ${projCnt} frags (${fmtPobNum(singleFrag)} ea) + 1 Pulse (${fmtPobNum(pulse)})`
      : (isShockburst ? `${sheet.bossSkillName} point-blank DPS` : `${sheet.bossSkillName || "Boss"} DPS`);
    const sub = (merged > 0 && projCnt > 0) ? `${projCnt} frags + 1 Pulse` : "";
    return { dps, name: sheet.bossSkillName || "Boss", tip, sub, isMerged: merged > 0 };
  }
  function getManaSustainInfo(sheet) {
    const m = sheet && sheet.metrics;
    if (!m) return null;
    const burn = Number(m.manaCostPerSec ?? 0);
    const rec = Number(m.bossManaRecovery ?? ((Number(m.manaRegen || 0)) + (Number(m.manaLeechRate || 0))));
    const net = (m.manaSustainNet != null && (burn > 0 || m.manaSustainNet !== 0))
      ? Number(m.manaSustainNet)
      : (rec - burn);
    const manaCost = Number(m.manaCost ?? 0);
    return {
      burn, rec, net, manaCost,
      regen: Number(m.manaRegen || 0),
      leech: Number(m.manaLeechRate || 0),
      sustainable: burn <= 0 || net >= 0,
      starving: burn > 0 && net < -10
    };
  }
  function getStrictSpiritInfo(sheet) {
    const m = sheet && sheet.metrics;
    if (!m) return { total: 0, used: 0, free: 0, overcap: false, zeroHeadroom: false, warning: "" };
    const total = Math.round(Number(m.spirit || 0));
    const hasStrict = (m.spiritReservedStrict != null && m.spiritReservedStrict > 0) ||
      (m.spiritUnreservedStrict != null && m.spiritUnreservedStrict !== 0) ||
      !!m.spiritHeadroomWarning;
    const free = Math.round(Number(hasStrict ? m.spiritUnreservedStrict : (m.spiritUnreserved ?? 0)));
    const used = Math.round(Number(hasStrict && m.spiritReservedStrict != null ? m.spiritReservedStrict : Math.max(0, total - free)));
    const overcap = free < 0;
    const zeroHeadroom = !overcap && total > 0 && free <= 0;
    const warning = m.spiritHeadroomWarning || (overcap
      ? `Spirit OVERCAP (${free}/${total}) — a persistent buff is disabled!`
      : (zeroHeadroom ? "0 headroom — don't add mult supports!" : ""));
    return { total, used, free, overcap, zeroHeadroom, warning };
  }
  function detectVendorArchetype() {
    const cls = getActiveClassLabel().toLowerCase();
    const w1 = getEffectiveGearSlot("Weapon");
    const wCls = (w1 && w1.itemClass ? w1.itemClass : "").toLowerCase();
    const isMinionPob = Boolean(hasLoadedCharacter() && pobSheet && pobSheet.metrics && pobSheet.metrics.isMinionDps);
    const holdingCasterWeapon = /wand|focus|foci|\bstaff|\bstaves/.test(wCls) && !/quarterstaff|warstaff/.test(wCls);
    if (isArcMercBuild() || /crossbow/.test(wCls) || /mercenary|gemling|witchhunter|tactician/.test(cls)) return "crossbow";
    // Minion / Sceptre (don't misclassify Blood Mage / Lich / Abyssal Lich wand/staff casters as Minion!)
    if (/sceptre/.test(wCls) || isMinionPob || /minion/.test(cls) || ((/infernalist/.test(cls) || cls === "witch") && !holdingCasterWeapon)) return "minion";
    if (/sorceress|stormweaver|chronomancer|disciple of varashta|blood mage|abyssal lich|\blich\b|oracle/.test(cls) || holdingCasterWeapon) return "caster";
    if (/druid|shaman/.test(cls) || /talisman/.test(wCls)) return "druid";
    if (/shadow|assassin|infiltrator/.test(cls) || /dagger|claw|\btrap/.test(wCls)) return "shadow";
    if (/ranger|deadeye|pathfinder/.test(cls) || (/\bbow/.test(wCls) && !/crossbow/.test(wCls))) return "bow";
    if (/warrior|titan|warbringer|smith of kitava|duelist|master at arms|knight|monk|invoker|acolyte|martial artist|huntress|amazon|ritualist|spirit walker/.test(cls) || /mace|sword|axe|flail|quarterstaff|warstaff|spear/.test(wCls)) return "melee";
    return "universal";
  }
  function getClassAwareVendorRegex() {
    const arch = detectVendorArchetype();
    if (arch === "crossbow") {
      return {
        label: "Class-Aware Vendor Regex · Crossbow / Mercenary",
        str: VENDOR_REGEX
      };
    }
    if (arch === "minion") {
      return {
        label: "Class-Aware Vendor Regex · Minion / Sceptre",
        str: `"movement speed|minion skills|to.*spirit|life"`
      };
    }
    if (arch === "caster") {
      return {
        label: "Class-Aware Vendor Regex · Spellcaster",
        str: `"movement speed|cast speed|spell (skills|damage)"`
      };
    }
    if (arch === "druid") {
      return {
        label: "Class-Aware Vendor Regex · Druid / Talisman",
        str: `"movement speed|attack speed|cast speed|spirit"`
      };
    }
    if (arch === "shadow") {
      return {
        label: "Class-Aware Vendor Regex · Shadow / Dagger / Trap",
        str: `"movement speed|attack speed|critical|physical"`
      };
    }
    if (arch === "bow") {
      return {
        label: "Class-Aware Vendor Regex · Bow / Ranger",
        str: `"movement speed|attack speed|projectile|critical"`
      };
    }
    if (arch === "melee") {
      return {
        label: "Class-Aware Vendor Regex · Melee / Martial",
        str: `"movement speed|attack speed|physical|melee"`
      };
    }
    return {
      label: "Class-Aware Vendor Regex · Universal",
      str: `"movement speed|attack speed|cast speed|to level"`
    };
  }
  function getClassAwareRegexPresets() {
    const arch = detectVendorArchetype();
    const vendorRx = getClassAwareVendorRegex();
    const weaponPresets = {
      crossbow: {
        title: "2. Crossbow Upgrade Hunter",
        str: `crossbow "(physical|adds.*(phys|light)|attack)"`
      },
      minion: {
        title: "2. Sceptre & Minion Upgrade Hunter",
        str: `sceptre "(minion skills|spirit|allies in your)"`
      },
      caster: {
        title: "2. Wand, Staff & Focus Upgrade Hunter",
        str: `"(spell skills|spell damage|cast speed|extra)"`
      },
      druid: {
        title: "2. Talisman & Primal Upgrade Hunter",
        str: `talisman "(physical|attack speed|spell|spirit)"`
      },
      shadow: {
        title: "2. Dagger, Claw & Trap Upgrade Hunter",
        str: `"(physical|critical|attack speed|melee|trap)"`
      },
      bow: {
        title: "2. Bow & Quiver Upgrade Hunter",
        str: `"(physical|attack speed|projectile|critical)"`
      },
      melee: {
        title: "2. Melee Weapon Upgrade Hunter",
        str: `"(physical|attack speed|melee skills|critical)"`
      },
      universal: {
        title: "2. Weapon & Focus Upgrade Hunter",
        str: `"(physical|attack speed|cast speed|to level)"`
      }
    };
    const resPreset = arch === "crossbow" || arch === "bow" || arch === "melee"
      ? `"resistance|to.*spirit|leeched as mana|life"`
      : `"resistance|to.*spirit|energy shield|mana reg"`;
    return [
      { title: "1. Campaign Vendor Check (Every Level-Up)", str: vendorRx.str },
      weaponPresets[arch] || weaponPresets.universal,
      { title: "3. Salvage Bench (Quality / Sockets)", str: `"quality:|sockets:"` },
      { title: "4. Safe Endgame Waystones (Lvl 65+)", str: NEUTRAL_WAYSTONE_FALLBACK_REGEX },
      { title: "5. Resistance, Spirit & Sustain Fixer", str: resPreset }
    ];
  }
  function detectCurrentActKey() {
    const zl = (state.currentZone || "").toLowerCase();
    if (zl) {
      for (const a of ACTS) {
        if (a.items.some(it => (it.matchZones || []).some(mz => zoneMatches(zl, mz)))) return a.act;
      }
      const gps = ZONE_GPS.find(z => zoneMatches(zl, z.key));
      if (gps) {
        const m = gps.name.match(/Act\s+(\d)/i);
        if (m) return `Act ${m[1]}`;
      }
    }
    const splits = liveServerState && liveServerState.campaignSplits;
    if (splits) {
      for (const ak of ["Act 6", "Act 5", "Act 4", "Act 3", "Act 2", "Act 1"]) {
        if (splits[ak]) return ak;
      }
    }
    const lvl = Number((pobSheet && pobSheet.level) || state.level || 1);
    if (lvl >= 55) return "Act 6";
    if (lvl >= 45) return "Act 5";
    if (lvl >= 36) return "Act 4";
    if (lvl >= 26) return "Act 3";
    if (lvl >= 16) return "Act 2";
    return "Act 1";
  }
  function isAnointManaWarning(a) {
    if (!a) return "";
    if (a.manaWarning) return String(a.manaWarning);
    const manaSustain = getManaSustainInfo(pobSheet);
    if (!(manaSustain && manaSustain.starving) && !isArcMercBuild()) return "";
    const txt = `${a.name || ""} ${(a.stats || []).join(" ")}`.toLowerCase();
    if (/chakra of thought|mind over matter|taken from mana before life|not on low mana|while on full mana/.test(txt)) {
      return "MoM / Mana-threshold condition conflicts with high-APS mana-burning skills";
    }
    return "";
  }
  function hydrateEquippedGearFromServer(stObj, force = false) {
    if (!stObj || typeof stObj !== "object") return false;
    const pobGearPruned = pruneStalePobImportedGear(stObj);
    const rev = typeof stObj.stateRev === "number" ? stObj.stateRev : -1;
    const rawMap = (stObj.equippedGear && typeof stObj.equippedGear === "object") ? stObj.equippedGear : {};
    const keys = Object.keys(rawMap).sort();
    const sig = keys.map(k => `${k}:${(rawMap[k] && rawMap[k].raw) || ""}`).join("|");
    const revAdvanced = rev >= 0 && rev > lastServerStateRev;
    if (!force && !revAdvanced && sig === lastServerGearSig) {
      if (rev >= 0) advanceServerStateRev(rev);
      return pobGearPruned;
    }
    if (keys.length === 0 && !revAdvanced && !force) {
      if (rev >= 0) advanceServerStateRev(rev);
      return pobGearPruned;
    }
    // On initial load, only adopt server gear when server actually has items (or rev > 0);
    // once server rev advances (Ctrl+D Equip / Rust FIFO F6 Sweep), Rust is 100% authoritative!
    if (keys.length > 0 || (revAdvanced && lastServerStateRev >= 0)) {
      const nextGear = {};
      for (const rawKey of keys) {
        const entry = rawMap[rawKey];
        const rawTxt = typeof entry === "string" ? entry : (entry && entry.raw ? entry.raw : "");
        if (!rawTxt) continue;
        const uiKey = UI_SLOT_FROM_POB[rawKey] || (rawKey === "Charm1" ? "Charms" : rawKey);
        const parsed = parsePoE2Item(rawTxt);
        if (parsed) {
          if (entry && entry.price) parsed.price = entry.price;
          if (entry && entry.iconUrl) parsed.iconUrl = entry.iconUrl;
          if (pobImportedGear[uiKey] && pobImportedGear[uiKey].raw === rawTxt) {
            parsed._fromPobImport = true;
          }
          nextGear[uiKey] = parsed;
        }
      }
      state.equippedGear = nextGear;
      state.equippedXbow = nextGear.Weapon || null;
      lastServerGearSig = sig;
      if (rev >= 0) advanceServerStateRev(rev);
      saveState();
      return true;
    }
    if (rev >= 0) advanceServerStateRev(rev);
    return pobGearPruned;
  }
  function getEffectiveGearSlot(key) {
    return (state.equippedGear && state.equippedGear[key]) || pobImportedGear[key] || null;
  }
  function getEffectiveGearMap() {
    return { ...pobImportedGear, ...(state.equippedGear || {}) };
  }
  function confirmTwice(btn, label, fn) {
    if (!btn) return fn();
    if (btn.dataset.confirming === "1") {
      clearTimeout(Number(btn.dataset.confirmTimer || 0));
      delete btn.dataset.confirming;
      btn.textContent = btn.dataset.origLabel || label;
      btn.classList.remove("btn-red");
      return fn();
    }
    btn.dataset.origLabel = btn.textContent;
    btn.dataset.confirming = "1";
    btn.textContent = "Sure?";
    btn.classList.add("btn-red");
    btn.dataset.confirmTimer = String(setTimeout(() => {
      delete btn.dataset.confirming;
      btn.textContent = btn.dataset.origLabel || label;
      btn.classList.remove("btn-red");
    }, 3000));
  }

  // =========================================================================
  // UTILITIES
  // =========================================================================
  function saveState() {
    try { localStorage.setItem(STORAGE_KEY, JSON.stringify(state)); } catch (_) {}
  }
  function escHtml(s) {
    return String(s ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }
  function ico(name) {
    const lib = window.ICONS || window.ARC_ICONS || {};
    return lib[name] || "";
  }
  function renderSkeletonRows(count = 3, cls = "omen-skeleton-row") {
    return `<div class="omen-skeleton-stack" aria-busy="true">${Array.from({ length: count }, () => `<div class="omen-skeleton ${cls}"></div>`).join("")}</div>`;
  }
  function stripBuildMarkup(raw) {
    return String(raw || "").replace(/<[^>]+>/g, "").replace(/[{}]/g, "").replace(/\s+/g, " ").trim();
  }
  function formatPoE2BuildText(raw) {
    if (!raw) return "";
    let s = escHtml(raw);
    for (let i = 0; i < 6; i++) {
      const prev = s;
      s = s.replace(/&lt;rgb\((\d+,\s*\d+,\s*\d+)\)&gt;\{([^{}]*)\}/g, '<span style="color:rgb($1)">$2</span>');
      s = s.replace(/&lt;b&gt;\{([^{}]*)\}/g, "<b>$1</b>");
      s = s.replace(/&lt;l&gt;\{([^{}]*)\}/g, "<b>$1</b>");
      s = s.replace(/&lt;s&gt;\{([^{}]*)\}/g, '<span style="opacity:.88">$1</span>');
      if (s === prev) break;
    }
    return s.replace(/\r?\n/g, "<br>");
  }
  function prettyGemName(id) {
    if (!id) return "";
    let b = String(id).split("/").pop() || id;
    if (POE2_GEM_OVERRIDES[b]) return POE2_GEM_OVERRIDES[b];
    b = b.replace(/^SkillGemAscendancy/, "").replace(/^SkillGem/, "").replace(/^SupportGem/, "");
    b = b.replace(/Three$/, " III").replace(/Two$/, " II");
    return b.replace(/([a-z])([A-Z])/g, "$1 $2").trim();
  }
  function fmtSec(sec) {
    const s = Math.max(0, Math.floor(sec || 0));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const r = s % 60;
    if (h > 0) return `${h}:${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`;
    return `${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`;
  }
  function fmtBytes(bytes) {
    if (!bytes || bytes < 0) return "0 B";
    if (bytes >= 1048576) return `${(bytes / 1048576).toFixed(1)} MB`;
    if (bytes >= 1024) return `${(bytes / 1024).toFixed(0)} KB`;
    return `${bytes} B`;
  }
  function shortTime(ts) {
    if (!ts) return "";
    const m = String(ts).match(/(\d{2}:\d{2}:\d{2})/);
    if (m) return m[1];
    try {
      const d = new Date(ts);
      if (!isNaN(d.getTime())) return d.toLocaleTimeString([], { hour12: false });
    } catch (_) {}
    return String(ts);
  }
  function pulseElement(el) {
    if (!el) return;
    el.classList.remove("count-pop");
    void el.offsetWidth;
    el.classList.add("count-pop");
  }
  function showToast(msg) {
    const t = document.getElementById("toast");
    if (!t) return;
    t.textContent = msg;
    t.classList.add("show");
    clearTimeout(window.__toastTimer);
    window.__toastTimer = setTimeout(() => { t.classList.remove("show"); }, 2400);
  }
  function copyText(text, customToast = null) {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(() => {
        showToast(customToast || "Copied! Press Ctrl+F → Ctrl+V in PoE 2");
      }).catch(() => {});
    }
  }
  function isTownZone(z) {
    if (!z) return false;
    const zl = z.toLowerCase();
    return TOWN_ZONES.some(t => zl === t || zl.includes(t));
  }
  function zoneMatches(curLow, mz) {
    if (!curLow || !mz) return false;
    if (mz === "clearfell") return curLow === "clearfell";
    return curLow.includes(mz);
  }
  function getTotalEarnedPoints() {
    const lvlPts = Math.max(0, (state.level || 1) - 1);
    const qPts = (liveServerState && liveServerState.character && liveServerState.character.questPassivePoints)
      ? Number(liveServerState.character.questPassivePoints) : 0;
    const wsPts = (liveServerState && liveServerState.character && liveServerState.character.weaponSetPoints)
      ? Number(liveServerState.character.weaponSetPoints) : 0;
    return { lvlPts, qPts, total: lvlPts + qPts, wsPts };
  }
  function getMainTargetCount() {
    return (liveTreeData && Number(liveTreeData.mainCount)) || DEFAULT_MAIN_TARGET;
  }
  function getAllocatedOrderSet() {
    const cap = getMainTargetCount();
    if (!Array.isArray(state.allocatedOrders)) {
      const n = Math.max(0, Math.min(cap, Number(state.allocatedCount) || 0));
      state.allocatedOrders = Array.from({ length: n }, (_, i) => i + 1);
    }
    return new Set(state.allocatedOrders);
  }
  function setAllocatedOrderSet(setObj) {
    const cap = getMainTargetCount();
    state.allocatedOrders = [...setObj].map(Number).filter(x => Number.isInteger(x) && x >= 1 && x <= cap).sort((a, b) => a - b);
    state.allocatedCount = state.allocatedOrders.length;
  }
  function getAllocatedCount() {
    return getAllocatedOrderSet().size;
  }
  function getActiveInstanceSeconds() {
    const inst = liveServerState && liveServerState.instance;
    if (inst && inst.zone) {
      const accum = Number(inst.accumulatedSec) || 0;
      const inSameCombatZone = state.currentZone && !isTownZone(state.currentZone) &&
        inst.zone.toLowerCase() === state.currentZone.toLowerCase();
      if (inSameCombatZone && inst.startedAtUtc) {
        const startedMs = Date.parse(inst.startedAtUtc);
        if (!isNaN(startedMs)) {
          return { sec: accum + Math.max(0, (Date.now() - startedMs) / 1000), active: true, resumed: !!inst.isSameInstance, zone: inst.zone, areaLevel: inst.areaLevel, deaths: Number(inst.deaths) || 0 };
        }
      }
      return { sec: accum, active: false, resumed: !!inst.isSameInstance, zone: inst.zone, areaLevel: inst.areaLevel, deaths: Number(inst.deaths) || 0 };
    }
    const fallbackSec = state.zoneEnteredAt ? Math.max(0, (Date.now() - state.zoneEnteredAt) / 1000) : 0;
    return { sec: fallbackSec, active: !isTownZone(state.currentZone), resumed: false, zone: state.currentZone || "", areaLevel: state.currentAreaLevel, deaths: state.zoneDeaths || 0 };
  }

  // =========================================================================
  // SKILL TREE CANVAS RENDERER, SPRING CAMERA, RIPPLES & LIVE NODE SEARCH
  // =========================================================================

  function hasCustomTargetBuild() {
    return Boolean(targetBuildState && targetBuildState.nodes && targetBuildState.nodes.size > 0);
  }

  // v7.0.4 + v7.3.0: Universal Guide Pack Diff (works for ANY class guide pack + multi-stage spec switcher!)

  function applyPobImportData(data) {
    pobImportedGear = {};
    pobImportDirty = false;
    lastAppliedPobImportHash = computePobImportHash(data);
    lastAppliedPobImportIdentity = computePobImportIdentity(data, true);
    lastSyncCompletedAt = Date.now();
    if (!data || !Array.isArray(data.nodes) || (!data.ok && !data.nodes.length)) {
      pobImportState = null;
    } else {
      const cleanWs = cleanWeaponSetMap(data.passiveWeaponSets);
      const cleanAttr = cleanAttrOverrideMap(data.attributeOverrides);
      const charBundle = normalizeTargetBundle(data) || {};
      const cleanVariants = cleanVariantOverrideMap(data.variantOverrides || charBundle.variantOverrides);
      pobImportState = {
        nodes: new Set(data.nodes.map(String)),
        nodeNames: data.nodeNames || {},
        passiveWeaponSets: cleanWs,
        attributeOverrides: cleanAttr,
        variantOverrides: cleanVariants,
        specs: Array.isArray(charBundle.specs) ? charBundle.specs : [],
        activeSpecIndex: charBundle.activeSpecIndex != null ? charBundle.activeSpecIndex : 0,
        skillSets: Array.isArray(charBundle.skillSets) ? charBundle.skillSets : [],
        activeSkillSetId: charBundle.activeSkillSetId || "",
        itemSets: Array.isArray(charBundle.itemSets) ? charBundle.itemSets : [],
        activeItemSetId: charBundle.activeItemSetId || "",
        customMods: typeof data.customMods === "string" ? data.customMods : "",
        importedConfigInputs: (data.importedConfigInputs && typeof data.importedConfigInputs === "object") ? { ...data.importedConfigInputs } : null,
        level: Number(data.level || (data.pobCalc && data.pobCalc.level) || 0),
        className: data.className || "",
        ascendClassName: data.ascendClassName || "",
        specTitle: data.specTitle || "",
        treeVersion: data.treeVersion || "",
        convertedFromTreeVersion: data.convertedFromTreeVersion || ""
      };
      // Sync live character level & name from import so stale localStorage never clobbers imports or starters
      const rawImpLvl = Number(data.level || (data.pobCalc && data.pobCalc.level) || 0);
      if (Number.isFinite(rawImpLvl) && rawImpLvl > 0) {
        state.level = Math.max(1, Math.min(100, Math.round(rawImpLvl)));
      }
      const rawImpName = String(data.charName || data.characterName || data.name || "").trim();
      if (rawImpName) {
        state.charName = rawImpName;
        const ciEl = document.getElementById("charNameInput");
        if (ciEl && ciEl.value !== state.charName) ciEl.value = state.charName;
      }
      // Clear stale freeform nodes so previous clicks never bleed into a freshly imported character
      if (Array.isArray(state.freeformNodeIds) && state.freeformNodeIds.length) {
        state.freeformNodeIds = [];
      }
      if (state.freeformAttrOverrides && Object.keys(state.freeformAttrOverrides).length) {
        state.freeformAttrOverrides = {};
      }
      // H1 fix + v7.1.2: Hydrate ALL imported PoB2 gear & runes into Paperdoll AND replace stale scanned gear!
      if (data.equippedGearRaw && typeof data.equippedGearRaw === "object") {
        const gearIconsMap = (data.equippedGearIcons && typeof data.equippedGearIcons === "object") ? data.equippedGearIcons : null;
        let importedCount = 0;
        for (const [rawSlot, rawTxt] of Object.entries(data.equippedGearRaw)) {
          if (!rawTxt || typeof rawTxt !== "string") continue;
          const uiKey = UI_SLOT_FROM_POB[rawSlot] || rawSlot;
          const parsed = parsePoE2Item(rawTxt, uiKey);
          if (parsed) {
            parsed._fromPobImport = true;
            const ic = gearIconsMap && (gearIconsMap[rawSlot] || gearIconsMap[uiKey]);
            if (ic && typeof ic === "string") parsed.iconUrl = ic;
            pobImportedGear[uiKey] = parsed;
            importedCount++;
          }
        }
        if (importedCount > 0) {
          state.equippedGear = { ...pobImportedGear };
          state.equippedXbow = state.equippedGear.Weapon || null;
        }
      }
      if (data.pobCalc) {
        pobSheet = data.pobCalc;
      }
      saveState();
      const chEl = document.getElementById("charLabel");
      if (chEl) chEl.textContent = state.charName || "Auto-Detect";
      const lvEl = document.getElementById("lvlDisplay");
      if (lvEl) lvEl.textContent = `Lv ${state.level}`;
    }
    invalidatePobCaches();
    skillsTabMod.setPobSkillsDirty(false);
    // Gate #4 M3 & Gate #5 C2: Reset manual ascendancy override, refresh tree/skills/HUD & frame imported build!
    treeState.selectedAscName = "";
    treeTabMod.resetDirectiveSig();
    syncWeaponSetsUi(true);
    syncTreeAscSelectUi();
    renderPobDiff();
    updateTreeDirective(true);
    if (data && pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0 && liveTreeData) {
      fitBuildNodes(true);
    } else {
      drawTree();
    }
    ensureAnimLoop();
    renderSkillsAndZone();
    renderGear();
    renderOverview();
    renderSyncCenter();
    updateBrandProfileBadge();
    syncHud();
    if (data) {
      pollPobCharacterSheet(false);
      fetchPobSkills(true);
    } else {
      schedulePobResync(200);
      setTimeout(() => fetchPobSkills(true), 350);
    }
  }

  function applyTargetBuildData(data, shouldFit = false) {
    const prevTargetHash = lastAppliedTargetBuildHash;
    lastAppliedTargetBuildHash = computePobImportHash(data);
    if (!data || !Array.isArray(data.nodes) || !data.nodes.length) {
      targetBuildState = null;
    } else {
      const bundle = normalizeTargetBundle(data) || {};
      targetBuildState = {
        nodes: new Set(data.nodes.map(String)),
        nodeNames: data.nodeNames || {},
        passiveWeaponSets: bundle.passiveWeaponSets || cleanWeaponSetMap(data.passiveWeaponSets),
        attributeOverrides: bundle.attributeOverrides || cleanAttrOverrideMap(data.attributeOverrides),
        variantOverrides: bundle.variantOverrides || cleanVariantOverrideMap(data.variantOverrides),
        skills: Array.isArray(bundle.skills) && bundle.skills.length ? bundle.skills : (Array.isArray(data.skills) ? data.skills : []),
        specs: Array.isArray(bundle.specs) ? bundle.specs : [],
        activeSpecIndex: bundle.activeSpecIndex != null ? bundle.activeSpecIndex : 0,
        skillSets: Array.isArray(bundle.skillSets) ? bundle.skillSets : [],
        activeSkillSetId: bundle.activeSkillSetId || "",
        itemSets: Array.isArray(bundle.itemSets) ? bundle.itemSets : [],
        activeItemSetId: bundle.activeItemSetId || "",
        targetItems: Array.isArray(bundle.targetItems) ? bundle.targetItems : [],
        targetAnoint: bundle.targetAnoint || null,
        targetJewels: bundle.targetJewels || {},
        allJewelsByItemId: bundle.allJewelsByItemId || {},
        notes: bundle.notes || "",
        level: Number(data.level) || 0,
        className: data.className || "",
        ascendClassName: data.ascendClassName || "",
        specTitle: data.specTitle || "",
        treeVersion: data.treeVersion || "",
        convertedFromTreeVersion: data.convertedFromTreeVersion || "",
        sourceSite: data.sourceSite || "",
        sourceUrl: data.sourceUrl || ""
      };
    }
    if (lastAppliedTargetBuildHash !== prevTargetHash && targetBuildState) {
      treeState.selectedAscName = "";
      if (typeof treeTabMod.syncTreeAscSelectUi === "function") treeTabMod.syncTreeAscSelectUi();
    }
    treeTabMod.resetAttrSwapCycle();
    treeTabMod.setCanvasDiffDismissed(false);
    treeTabMod.resetDirectiveSig();
    syncWeaponSetsUi(true);
    renderPobDiff();
    updateTreeDirective(true);
    renderSkillsAndZone();
    renderGear();
    renderOverview();
    updateBrandProfileBadge();
    renderSyncCenter();
    if (shouldFit && targetBuildState && liveTreeData) {
      fitBuildNodes(true);
    } else {
      drawTree();
    }
    ensureAnimLoop();
  }


  async function submitTargetBuild(rawCode) {
    if (!isLocalBridge || targetBuildBusy) return;
    // Smart detection: if the user pastes a *.guide.json pack into Target Build, activate it as a full Guide Pack!
    if (isGuidePackPayload(rawCode)) {
      targetBuildInputOpen = false;
      targetBuildError = "";
      await importGuidePackJson(rawCode, "pasted.guide.json");
      return;
    }
    targetBuildBusy = true;
    targetBuildError = "";
    treeTabMod.resetDirectiveSig();
    updateTreeDirective(true);
    try {
      const res = await (await apiFetch("/api/pob-target", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ code: rawCode })
      })).json();
      if (res && typeof res.stateRev === "number") advanceServerStateRev(res.stateRev);
      if (res && res.ok && Array.isArray(res.nodes) && res.nodes.length) {
        targetBuildInputOpen = false;
        targetBuildError = "";
        applyTargetBuildData(res, true);
        const td = computeUniversalTargetDiff("main");
        const refCnt = td ? td.refunds.length : 0;
        const tSkCnt = Array.isArray(res.skills) ? res.skills.length : 0;
        showToast(`Target Build active: ${res.nodes.length} nodes${refCnt ? ` · ${refCnt} to refund (Red)` : " · 0 refunds"}${tSkCnt ? ` · ${tSkCnt} target skills` : ""}!`);
      } else {
        targetBuildError = (res && res.error) || "Could not decode Target Build — paste a valid PoB2 link or share code.";
        showToast(targetBuildError);
      }
    } catch (e) {
      targetBuildError = String(e || "Target build request failed");
      showToast(targetBuildError);
    } finally {
      targetBuildBusy = false;
      treeTabMod.resetDirectiveSig();
      updateTreeDirective(true);
    }
  }

  async function clearTargetBuild() {
    targetBuildInputOpen = false;
    targetBuildError = "";
    if (isLocalBridge) {
      try {
        const clrRes = await apiFetch("/api/pob-target", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ clear: true })
        }).then(r => r.json()).catch(() => null);
        if (clrRes && typeof clrRes.stateRev === "number") advanceServerStateRev(clrRes.stateRev);
      } catch (_) {}
    }
    applyTargetBuildData(null, false);
    showToast("Cleared Target Build comparison");
  }

  async function clearMyPobImport() {
    const inp = document.getElementById("pobCodeInput");
    if (inp) inp.value = "";
    if (isLocalBridge) {
      const clrRes = await apiFetch("/api/pob-import", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ clear: true })
      }).then(r => r.json()).catch(() => null);
      if (clrRes && typeof clrRes.stateRev === "number") advanceServerStateRev(clrRes.stateRev);
    }
    if (state.buildProfile === "imported") {
      state.buildProfile = isCustomGuidePackActive()
        ? `guide:${activeGuidePack.id}`
        : ((hasActiveGuidePack() && activeGuidePack.id === "arc_overdrive_v2_gemling") ? "arc_v2" : "freeform");
      await persistActiveProfile(state.buildProfile);
    }
    if (state.equippedGear && typeof state.equippedGear === "object") {
      for (const k of Object.keys(state.equippedGear)) {
        const it = state.equippedGear[k];
        const impIt = pobImportedGear && pobImportedGear[k];
        if (it && (it._fromPobImport || (impIt && impIt.raw && it.raw === impIt.raw))) {
          delete state.equippedGear[k];
        }
      }
      state.equippedXbow = state.equippedGear.Weapon || null;
    }
    pobImportedGear = {};
    saveState();
    applyPobImportData(null);
    showToast("Cleared imported character build.");
  }


  // Gear Parser & 10-Slot Loadout helpers extracted to ui/assets/modules/item_parser.js

  // =========================================================================
  // EMBEDDED PATH OF BUILDING 2 ENGINE STATE, LIVE SHEET & ADVISORS
  // =========================================================================
  const POB_SLOT_FROM_UI = {
    Weapon: "Weapon 1", Weapon2: "Weapon 2", Helm: "Helmet", BodyArmour: "Body Armour",
    Gloves: "Gloves", Boots: "Boots", Amulet: "Amulet",
    Ring1: "Ring 1", Ring2: "Ring 2", Ring3: "Ring 3", Belt: "Belt",
    Flask1: "Flask 1", Flask2: "Flask 2",
    Charms: "Charm 1", Charm1: "Charm 1", Charm2: "Charm 2", Charm3: "Charm 3",
    Charm4: "Charm 4", Charm5: "Charm 5", Charm6: "Charm 6",
    Arm1: "Arm 1", Arm2: "Arm 2", Leg1: "Leg 1", Leg2: "Leg 2"
  };
  const UI_SLOT_FROM_POB = {
    "Weapon 1": "Weapon", "Weapon 2": "Weapon2", "Helmet": "Helm", "Body Armour": "BodyArmour",
    "Gloves": "Gloves", "Boots": "Boots", "Amulet": "Amulet",
    "Ring 1": "Ring1", "Ring 2": "Ring2", "Ring 3": "Ring3", "Belt": "Belt",
    "Flask 1": "Flask1", "Flask 2": "Flask2",
    "Charm 1": "Charms", "Charm1": "Charms", "Charm 2": "Charm2", "Charm 3": "Charm3",
    "Charm 4": "Charm4", "Charm 5": "Charm5", "Charm 6": "Charm6",
    "Arm 1": "Arm1", "Arm 2": "Arm2", "Leg 1": "Leg1", "Leg 2": "Leg2"
  };
  function toPobSlotName(uiKey) {
    if (!uiKey) return "";
    return POB_SLOT_FROM_UI[uiKey] || uiKey;
  }
  function isUtilitySlot(uiKey) {
    return /^Charms?$/i.test(String(uiKey || "")) || /^Charm[1-6]$/i.test(String(uiKey || ""))
      || uiKey === "Flask1" || uiKey === "Flask2" || /^Jewel/i.test(String(uiKey || ""));
  }

  let liveDivinePrice = 300;
  let pobEngineStatus = { ready: false, booting: true, error: null, stateHash: "", pobCommit: "", tradeStatCount: 0, reloadGen: 0, usingUserOverride: false };
  let pobSheet = null;
  let pobWeaknessNote = "";
  let pobResyncTimer = null;

  function invalidatePobCaches() {
    gearTabMod.invalidateCaches();
    treeTabMod.invalidateCaches();
    if (state.activeTab === "tree" && treeState.showNodePower) drawTree();
  }


  function fmtPobNum(v) {
    const n = Number(v || 0);
    if (!Number.isFinite(n)) return "0";
    if (Math.abs(n) >= 10000) return `${(n / 1000).toFixed(1)}k`;
    if (Math.abs(n) >= 1000) return Math.round(n).toLocaleString();
    return n >= 100 ? Math.round(n).toString() : n.toFixed(1).replace(/\.0$/, "");
  }
  function fmtPobPct(v) {
    const n = Number(v || 0);
    return `${n >= 0 ? "+" : ""}${n.toFixed(1)}%`;
  }
  function fmtPobInt(v) {
    const n = Math.round(Number(v || 0));
    return `${n >= 0 ? "+" : ""}${n}`;
  }
  function pobVerdictColor(v) {
    const up = String(v || "").toUpperCase();
    if (up === "UPGRADE" || up === "POTENTIAL_UPGRADE" || up === "DPS_UPGRADE" || up === "SURVIVAL_UPGRADE") return "#34d399";
    if (up === "DOWNGRADE" || up === "BLOCKED") return "#f87171";
    if (up === "ACTIVE_BUFF" || up === "UTILITY") return "#60a5fa";
    return "#f5b942";
  }


  function formatExDivPrice(costEx, costDiv, fallbackDisplay = "") {
    const divRate = (Number.isFinite(liveDivinePrice) && liveDivinePrice > 1) ? liveDivinePrice : 300;
    const exNum = (costEx != null && Number.isFinite(Number(costEx)) && Number(costEx) > 0) ? Number(costEx) : null;
    const divNum = (costDiv != null && Number.isFinite(Number(costDiv)) && Number(costDiv) > 0)
      ? Number(costDiv)
      : (exNum != null && exNum >= divRate ? (exNum / divRate) : null);
    const effEx = exNum != null ? exNum : (divNum != null ? divNum * divRate : null);
    if (divNum != null && (divNum >= 1 || (effEx != null && effEx >= divRate))) {
      const divStr = divNum >= 10 ? divNum.toFixed(1).replace(/\.0$/, "") : divNum.toFixed(2).replace(/\.?0+$/, "");
      return {
        short: `${divStr} Div`,
        full: effEx != null ? `${divStr} Div (${Math.round(effEx).toLocaleString()} Ex)` : `${divStr} Div`,
        costEx: exNum != null ? exNum : Math.round(effEx)
      };
    }
    if (divNum != null && divNum > 0 && divNum < 1) {
      const divStr = divNum.toFixed(2).replace(/\.?0+$/, "");
      const exRounded = Math.round(effEx);
      const exStr = effEx >= 10 ? `${exRounded.toLocaleString()} Ex` : `${effEx.toFixed(1).replace(/\.0$/, "")} Ex`;
      return {
        short: exNum != null ? exStr : `${divStr} Div`,
        full: `${divStr} Div (${exStr})`,
        costEx: exNum != null ? exNum : exRounded
      };
    }
    if (effEx != null) {
      const exStr = effEx >= 10 ? `${Math.round(effEx).toLocaleString()} Ex` : `${effEx.toFixed(1).replace(/\.0$/, "")} Ex`;
      return { short: exStr, full: exStr, costEx: effEx };
    }
    return { short: fallbackDisplay || "", full: fallbackDisplay || "", costEx: null };
  }


  function schedulePobResync(delayMs = 220) {
    if (!isLocalBridge) return;
    clearTimeout(pobResyncTimer);
    pobResyncTimer = setTimeout(async () => {
      try {
        const prevHash = pobEngineStatus && pobEngineStatus.stateHash;
        const res = await (await apiFetch("/api/calc/sync", { method: "POST" })).json();
        if (res && res.ok && res.sheet) {
          pobSheet = res.sheet;
          pobWeaknessNote = res.weaknessNote || "";
          const st = await (await apiFetch("/api/calc/status", { cache: "no-store" })).json().catch(() => null);
          if (st && st.ok) pobEngineStatus = st;
          invalidatePobCaches();
          renderGear();
          if (treeState.showNodePower) ensurePobNodePower(true);
          if (!prevHash || (pobEngineStatus && pobEngineStatus.stateHash && pobEngineStatus.stateHash !== prevHash)) {
            refreshActiveCompareIfNeeded();
          }
        }
      } catch (_) {}
    }, delayMs);
  }

  async function pollPobCharacterSheet(retryOnBoot = true) {
    if (!isLocalBridge) return;
    try {
      const [stRes, chRes] = await Promise.all([
        apiFetch("/api/calc/status", { cache: "no-store" }).then(r => r.json()).catch(() => null),
        apiFetch("/api/calc/character", { cache: "no-store" }).then(r => r.json()).catch(() => null)
      ]);
      const prevHash = pobEngineStatus && pobEngineStatus.stateHash;
      const prevReloadGen = Number((pobEngineStatus && pobEngineStatus.reloadGen) || 0);
      const wasReady = !!(pobEngineStatus && pobEngineStatus.ready);
      if (stRes && stRes.ok) pobEngineStatus = stRes;
      const nextReloadGen = Number((pobEngineStatus && pobEngineStatus.reloadGen) || 0);
      // v5.2 Pass 4: Automatically upgrade static fallback to full 5,009-node PoE 2 1.0 atlas once PoB2 boots,
      // AND automatically reload tree atlas whenever PoB2 hot-reloads (reloadGen increments)!
      if (pobEngineStatus.ready && ((!liveTreeData || !liveTreeData.fullAtlas) || nextReloadGen !== prevReloadGen || treeState.atlasReloadGen !== nextReloadGen)) {
        refreshTreeAtlas(true);
      }
      if (chRes && chRes.sheet) {
        pobSheet = chRes.sheet;
        pobWeaknessNote = chRes.weaknessNote || "";
        syncTreeAscSelectUi();
        if (!wasReady && pobEngineStatus.ready || (pobEngineStatus.stateHash && pobEngineStatus.stateHash !== prevHash) || nextReloadGen !== prevReloadGen) {
          invalidatePobCaches();
          fetchPobSkills(false);
          fetchPobGemCatalog(nextReloadGen !== prevReloadGen);
          if (treeState.showNodePower && state.activeTab === "tree") ensurePobNodePower(false);
          refreshActiveCompareIfNeeded();
        }
        renderGear();
        renderOverview();
        renderSyncCenter();
        updateBrandProfileBadge();
        if (pobEngineStatus.ready && (state.activeTab === "overview" || state.activeTab === "gear")) {
          ensurePobSlotAdvisor(false);
          if (state.activeTab === "gear") ensurePobBuildDiagnosis(false);
        }
        if (pobEngineStatus.ready && state.activeTab === "tree") {
          ensureTreeTopAnoint(false);
        }
      } else {
        renderPobConfigBar();
        renderOverview();
        renderSyncCenter();
      }
      // C1 fix: ALWAYS keep polling while PoB2 is booting, even when a persisted fallback sheet was loaded!
      if (stRes && !stRes.ready && stRes.booting && retryOnBoot) {
        setTimeout(() => pollPobCharacterSheet(true), 650);
      }
    } catch (_) {}
  }


  function getPrimaryZoneAlert() {
    const zl = (state.currentZone || "").toLowerCase();
    if (!zl) return null;
    for (const act of ACTS) {
      for (const item of act.items) {
        if (!state.checked[item.id] && (item.matchZones || []).some(mz => zoneMatches(zl, mz))) {
          return { title: `Don't miss in ${state.currentZone}`, body: `${item.reward} — ${item.task}`, item };
        }
      }
    }
    if (!isTownZone(zl)) {
      const gps = ZONE_GPS.find(z => zoneMatches(zl, z.key));
      if (gps) return { title: `Boss · ${gps.boss}`, body: gps.counter, item: null };
    }
    return null;
  }

  function renderBossBanner() {
    const banner = document.getElementById("bossBanner");
    if (!banner) return;
    const boss = liveServerState && liveServerState.bossEncounter;
    if (!boss || !boss.name || (boss.expiresAt && Date.now() >= Number(boss.expiresAt))) {
      banner.style.display = "none";
      return;
    }
    const bossKey = `${boss.name}|${boss.startedAt || ""}`;
    if (bossKey === dismissedBossKey) {
      banner.style.display = "none";
      return;
    }
    document.getElementById("bossBannerName").textContent = boss.name;
    document.getElementById("bossBannerElement").textContent = boss.element || "Boss";
    document.getElementById("bossBannerTip").textContent = boss.tip || "";
    const deathsEl = document.getElementById("bossBannerDeaths");
    if (Number(boss.deaths) > 0) {
      deathsEl.style.display = "inline-flex";
      deathsEl.textContent = `${boss.deaths} death${boss.deaths === 1 ? "" : "s"}`;
    } else {
      deathsEl.style.display = "none";
    }
    banner.style.display = "block";
  }

  function renderTopbarAutomations() {
    const ch = liveServerState && liveServerState.character;
    const vendorBtn = document.getElementById("vendorRefreshBtn");
    if (vendorBtn) vendorBtn.style.display = (ch && ch.vendorCheckPending) ? "inline-flex" : "none";

    const afkEl = document.getElementById("afkPill");
    if (afkEl) afkEl.style.display = (ch && ch.isAfk) ? "inline-flex" : "none";

    const dot = document.getElementById("syncDot");
    const locPill = document.getElementById("locateClientLogPill");
    const logFound = Boolean(isLocalBridge && liveStatusInfo && liveStatusInfo.clientLogFound);
    if (logFound) {
      if (dot) {
        dot.classList.add("live");
        dot.style.background = "";
        dot.title = `Streaming Client.txt (${fmtBytes(liveStatusInfo.size)}) · Updated ${shortTime(liveStatusInfo.lastModifiedUtc)} · ${liveStatusInfo.path}`;
      }
      if (locPill) locPill.style.display = "none";
    } else if (isLocalBridge) {
      if (dot) {
        dot.classList.remove("live");
        dot.style.background = "var(--amber)";
        dot.title = "PoE 2 Client.txt not located yet — click 'Locate Client.txt…' to connect live tracking";
      }
      if (locPill) locPill.style.display = "inline-flex";
    } else {
      if (dot) {
        dot.classList.remove("live");
        dot.style.background = "";
        dot.title = "Restart Omen to reconnect the local PoE 2 companion engine";
      }
      if (locPill) locPill.style.display = "none";
    }

    updateInstanceTimerDisplay();
  }

  function updateInstanceTimerDisplay() {
    const pill = document.getElementById("instanceTimerPill");
    const activeInfo = document.getElementById("activeInstanceInfo");
    const instBadge = document.getElementById("instanceBadge");
    const info = getActiveInstanceSeconds();

    if (pill) {
      if (state.currentZone && info.active) {
        pill.style.display = "inline-block";
        pill.textContent = fmtSec(info.sec);
        pill.classList.toggle("resumed", info.resumed);
        pill.title = info.resumed
          ? `Resumed combat instance: ${info.zone} (${fmtSec(info.sec)})`
          : `Combat instance timer: ${info.zone} (${fmtSec(info.sec)})`;
      } else {
        pill.style.display = "none";
      }
    }

    if (activeInfo) {
      if (info.zone) {
        if (instBadge) {
          instBadge.style.display = info.resumed ? "inline-flex" : "none";
          instBadge.className = "pill pill-blue pill-xs";
          instBadge.textContent = "Resumed";
        }
        activeInfo.innerHTML = `
          <div class="instance-card-top">
            <div>
              <b>${escHtml(info.zone)}</b>
              <div class="dim" style="font-size:11px;margin-top:2px;">
                ${info.areaLevel ? `Area Lvl ${info.areaLevel} · ` : ""}${info.active ? "Active combat timer" : "Paused in town"} · Deaths: ${info.deaths}
              </div>
            </div>
            <span class="instance-time num">${fmtSec(info.sec)}</span>
          </div>
        `;
      } else {
        if (instBadge) instBadge.style.display = "none";
        activeInfo.innerHTML = `<div class="dim">Enter a combat zone to start instance timing (auto-resumes after town portals).</div>`;
      }
    }

    const totalTracked = (state.townSeconds || 0) + (state.combatSeconds || 0);
    const townPctEl = document.getElementById("townIdlePct");
    if (townPctEl) {
      const pct = totalTracked >= 10 ? Math.round(((state.townSeconds || 0) / totalTracked) * 100) : 0;
      townPctEl.textContent = `Town: ${pct}%`;
    }
  }

  function renderTelemetry(force = false) {
    const metaEl = document.getElementById("telemetryMetaLine");
    const streamBadge = document.getElementById("telemetryStreamBadge");
    const logFound = Boolean(isLocalBridge && liveStatusInfo && liveStatusInfo.clientLogFound);
    const stats = (liveServerState && liveServerState.sessionStats) ? liveServerState.sessionStats : {};
    const whispers = (liveServerState && Array.isArray(liveServerState.recentWhispers)) ? liveServerState.recentWhispers : [];
    const events = (liveServerState && Array.isArray(liveServerState.recentEvents)) ? liveServerState.recentEvents : [];
    const runs = (liveServerState && Array.isArray(liveServerState.recentRuns)) ? liveServerState.recentRuns : [];

    // Gate #5 M2: Skip DOM thrash on unchanged 2.5s polls & preserve scroll positions on feed lists!
    const telSig = JSON.stringify([
      isLocalBridge, logFound,
      liveStatusInfo ? [liveStatusInfo.version, liveStatusInfo.size, liveStatusInfo.league] : null,
      stats, whispers, events.slice(0, 18), runs
    ]);
    if (!force && telSig === lastTelemetrySig) {
      updateInstanceTimerDisplay();
      return;
    }
    lastTelemetrySig = telSig;

    if (metaEl && liveStatusInfo) {
      metaEl.textContent = logFound
        ? `v${liveStatusInfo.version || "6.0"} · Client.txt ${fmtBytes(liveStatusInfo.size)} · ${liveStatusInfo.league || ""}`
        : `v${liveStatusInfo.version || "6.0"} · Select PoE 2 logs\\Client.txt to enable live tracking`;
    }
    if (streamBadge) {
      streamBadge.className = logFound ? "pill pill-green pill-xs" : (isLocalBridge ? "pill pill-amber pill-xs" : "pill pill-xs");
      streamBadge.textContent = logFound ? "Client.txt Live" : (isLocalBridge ? "Client.txt Not Found" : "Offline");
    }

    const statsRow = document.getElementById("sessionStatsRow");
    if (statsRow) {
      statsRow.innerHTML = `
        <div class="stat-tile"><div class="stat-tile-lbl">Instances Cleared</div><div class="stat-tile-val">${Number(stats.instancesCleared) || 0}</div></div>
        <div class="stat-tile"><div class="stat-tile-lbl">Trades Accepted</div><div class="stat-tile-val" style="color:var(--green)">${Number(stats.tradesAccepted) || 0}</div></div>
        <div class="stat-tile"><div class="stat-tile-lbl">Trades Cancelled</div><div class="stat-tile-val" style="color:var(--text-2)">${Number(stats.tradesCancelled) || 0}</div></div>
        <div class="stat-tile"><div class="stat-tile-lbl">Total Deaths</div><div class="stat-tile-val" style="color:${Number(stats.totalDeaths) > 0 ? "var(--red)" : "var(--text)"}">${Number(stats.totalDeaths) || 0}</div></div>
      `;
    }

    // Live Whispers
    const wBadge = document.getElementById("whispersCountBadge");
    if (wBadge) wBadge.textContent = String(whispers.length);
    const wList = document.getElementById("whispersList");
    if (wList) {
      const prevScroll = wList.scrollTop;
      wList.innerHTML = whispers.length ? whispers.map(w => `
        <div class="feed-row">
          <div class="feed-row-main">
            <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
              <b style="color:var(--text);">${escHtml(w.from)}</b>
              ${w.isTrade ? `<span class="pill pill-amber pill-xs">Trade</span>` : ""}
              <button type="button" class="btn btn-sm btn-ghost copy-whisper-btn" data-from="${escHtml(w.from)}" style="padding:1px 5px;font-size:10.5px;">Copy @</button>
            </div>
            <div class="muted" style="margin-top:2px;word-break:break-word;">${escHtml(w.message)}</div>
          </div>
          <span class="feed-ts">${escHtml(shortTime(w.ts))}</span>
        </div>
      `).join("") : `<div class="feed-empty">No incoming whispers yet — @From messages appear here live.</div>`;

      wList.querySelectorAll(".copy-whisper-btn").forEach(btn => {
        btn.onclick = () => copyText(`@${btn.dataset.from} `, `Copied @${btn.dataset.from}`);
      });
      wList.scrollTop = prevScroll;
    }

    // Recent Events
    const eBadge = document.getElementById("eventsCountBadge");
    if (eBadge) eBadge.textContent = String(events.length);
    const eList = document.getElementById("recentEventsList");
    if (eList) {
      const prevScroll = eList.scrollTop;
      eList.innerHTML = events.length ? events.slice(0, 18).map(ev => {
        const k = String(ev.kind || "zone").toLowerCase().replace(/[^a-z]/g, "");
        return `<div class="feed-row">
          <div class="feed-row-main"><span class="ev-dot ev-${k}"></span>${escHtml(ev.text)}</div>
          <span class="feed-ts">${escHtml(shortTime(ev.ts))}</span>
        </div>`;
      }).join("") : `<div class="feed-empty">Client.txt events (zones, levels, bosses, rewards) appear here live.</div>`;
      eList.scrollTop = prevScroll;
    }

    // Recent Instance Runs
    const rBadge = document.getElementById("runsCountBadge");
    if (rBadge) rBadge.textContent = String(runs.length);
    const rList = document.getElementById("recentRunsList");
    if (rList) {
      const prevScroll = rList.scrollTop;
      rList.innerHTML = runs.length ? runs.map(run => `
        <div class="feed-row">
          <div class="feed-row-main">
            <b>${escHtml(run.zone)}</b>
            <span class="muted"> ${run.areaLevel ? `· Lvl ${run.areaLevel}` : ""}${Number(run.deaths) > 0 ? ` · <span style="color:var(--red)">${run.deaths} death${run.deaths === 1 ? "" : "s"}</span>` : ""}</span>
          </div>
          <span class="feed-ts" style="color:var(--blue);font-weight:600;">${fmtSec(run.durationSec)}</span>
        </div>
      `).join("") : `<div class="feed-empty">Completed combat instance runs will be logged automatically.</div>`;
      rList.scrollTop = prevScroll;
    }

    updateInstanceTimerDisplay();
  }

  // =========================================================================
  // v6.0 — OVERVIEW COMMAND CENTER, SYNC CENTER, OAUTH, WATCHER & TOOLS DRAWER
  // =========================================================================
  function updateBrandProfileBadge() {
    const el = document.getElementById("brandProfileBadge");
    if (!el) return;
    const cls = getActiveClassLabel();
    if (hasCustomTargetBuild()) {
      const tName = targetBuildState.specTitle || targetBuildState.ascendClassName || targetBuildState.className || "Target Build";
      el.textContent = `${cls} → ${tName}`;
    } else if (activeGuidePack && activeGuidePack.name) {
      el.textContent = `${cls} · ${activeGuidePack.name}`;
    } else if (pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0) {
      el.textContent = `${cls} · Imported`;
    } else if (!hasLoadedCharacter()) {
      const onbCls = String(state.onboardingClass || "").trim();
      el.textContent = onbCls ? `${onbCls} · Freeform` : "Freeform · All Classes";
    } else {
      el.textContent = cls;
    }
  }

  function renderDynamicClassRegex() {
    const dynEl = document.getElementById("dynamicClassRegexCard");
    if (dynEl) {
      const rx = getClassAwareVendorRegex();
      dynEl.innerHTML = `
        <div class="dynamic-regex-hero">
          <div style="min-width:0;flex:1;">
            <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;margin-bottom:4px;">
              <b style="color:var(--gold-bright);font-size:12px;">${escHtml(rx.label)}</b>
              <span class="pill pill-green pill-xs">Active Profile</span>
            </div>
            <code style="display:block;overflow-x:auto;">${escHtml(rx.str)}</code>
          </div>
          <button id="copyDynamicVendorRegexBtn" type="button" class="btn btn-sm btn-brass">Copy Active Regex</button>
        </div>
      `;
      const btn = document.getElementById("copyDynamicVendorRegexBtn");
      if (btn) btn.onclick = () => copyText(rx.str, `Copied ${rx.label}!`);
    }

    const rWrap = document.getElementById("regexCards");
    if (rWrap) {
      const presets = getClassAwareRegexPresets();
      rWrap.innerHTML = presets.map((r, i) => `
        <div class="subbox" style="display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;">
          <div style="min-width:0;flex:1;"><div style="font-weight:600;margin-bottom:4px;">${escHtml(r.title)}</div><code style="display:block;overflow-x:auto;">${escHtml(r.str)}</code></div>
          <button type="button" data-ridx="${i}" class="btn btn-sm btn-blue copy-r-btn">Copy</button>
        </div>
      `).join("");
      rWrap.querySelectorAll(".copy-r-btn").forEach(b => {
        b.onclick = () => copyText(presets[Number(b.dataset.ridx)].str);
      });
    }
  }

  function updateCoopArchetypeUi(fromSelect = false) {
    const sel = document.getElementById("ovCoopArchetype");
    const desc = document.getElementById("ovCoopArchetypeDesc");
    const rawKey = fromSelect
      ? ((sel && sel.value) || state.coopArchetype || "minion_witch")
      : (state.coopArchetype || (sel && sel.value) || "minion_witch");
    const key = normalizeCoopArchetypeKey(rawKey);
    state.coopArchetype = key;
    if (sel && sel.value !== key) sel.value = key;
    const arch = COOP_ARCHETYPES[key] || COOP_ARCHETYPES.minion_witch;
    if (desc) desc.textContent = arch.desc;
    const arcMerc = isArcMercBuild();
    document.querySelectorAll(".merc-only-filter").forEach(el => {
      el.classList.toggle("dimmed-profile", !arcMerc);
      el.title = arcMerc ? "" : "Mercenary ARC v2.0 profile filter (unchecked by default on non-Mercenary builds)";
    });
    // Phase 0 Fix #1: Automatically uncheck Mercenary-specific loot filter presets when !isArcMercBuild()!
    if (!arcMerc && !userManuallyToggledMercFilters) {
      const hr = document.getElementById("ovHumanRhoa");
      const xb = document.getElementById("ovCrossbows");
      if (hr) hr.checked = false;
      if (xb) xb.checked = false;
    }
  }


  // =========================================================================
  // SYNC CENTER POPOVER, PROFILE SWITCHER, OFFICIAL GGG OAUTH & WATCHER
  // =========================================================================
  function openSyncCenter(open, focusPobInput = false) {
    syncCenterOpen = !!open;
    const pop = document.getElementById("syncCenterPopover");
    const btn = document.getElementById("syncCenterBtn");
    if (pop) pop.style.display = syncCenterOpen ? "flex" : "none";
    if (btn) btn.setAttribute("aria-expanded", String(syncCenterOpen));
    if (syncCenterOpen) {
      if (toolsDrawerOpen) openToolsDrawer(false);
      if (economyMod.isOpen()) openEconomyPopover(false);
      if (pobConfigOpen) { pobConfigOpen = false; renderPobConfigBar(); }
      renderSyncCenter();
      fetchOAuthStatus(false);
      fetchPobWatcher(false);
      fetchGuidePacksList();
      if (focusPobInput) {
        setTimeout(() => {
          const inp = document.getElementById("pobCodeInput");
          if (inp) { inp.focus(); inp.select(); }
        }, 40);
      }
    }
  }

  function updateSyncCenterPill() {
    const btn = document.getElementById("syncCenterBtn");
    const lbl = document.getElementById("syncCenterLabel");
    if (!btn || !lbl) return;
    const logOk = !!(isLocalBridge && liveStatusInfo && liveStatusInfo.clientLogFound);
    const pobOk = !!(pobEngineStatus && pobEngineStatus.ready);
    const hasChar = hasLoadedCharacter() || (Array.isArray(state.freeformNodeIds) && state.freeformNodeIds.length > 0);

    const syncedLvl = hasChar ? Number((pobImportState && pobImportState.level) || (pobSheet && pobSheet.level) || 0) : 0;
    const liveLvl = Number(state.level || 0);
    const levelDiff = (syncedLvl > 0 && liveLvl > syncedLvl + 2) ? (liveLvl - syncedLvl) : 0;

    if (!hasChar) {
      btn.classList.remove("is-synced");
      btn.classList.add("has-actions");
      lbl.textContent = "Import / Sync";
      btn.title = "Import your live PoE 2 character or set an optional Target Build";
    } else if (levelDiff > 0) {
      btn.classList.remove("is-synced");
      btn.classList.add("has-actions");
      lbl.textContent = `Update Build (+${levelDiff} Lv)`;
      btn.title = `Your live character (Lv ${liveLvl}) is +${levelDiff} levels ahead of your imported snapshot (Lv ${syncedLvl}) — click to update`;
    } else if (!logOk || !pobOk) {
      btn.classList.remove("is-synced");
      btn.classList.add("has-actions");
      lbl.textContent = "Update Build";
      btn.title = !logOk ? "Locate PoE 2 Client.txt to enable live sync" : "Embedded PoB2 engine is warming up";
    } else {
      btn.classList.add("is-synced");
      btn.classList.remove("has-actions");
      const ageMin = Math.max(0, Math.floor((Date.now() - lastSyncCompletedAt) / 60000));
      const ageTxt = ageMin < 1 ? "<1m ago" : `${ageMin}m ago`;
      lbl.textContent = "Import / Sync";
      btn.title = `Synced (${ageTxt}) with Client.txt & embedded PoB2 — click to import/update character or set a Target Build`;
    }
  }

  function renderSyncCenter() {
    updateSyncCenterPill();

    // Section 1: My Character Live Summary Card
    const gearCnt = Object.keys(getEffectiveGearMap()).length;
    const hasImp = !!(pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0);
    const passiveCnt = hasImp
      ? pobImportState.nodes.size
      : (hasActiveTreeGuide() ? getAllocatedCount() : (state.freeformNodeIds || []).length);
    const hasChar = hasLoadedCharacter() || (Array.isArray(state.freeformNodeIds) && state.freeformNodeIds.length > 0);
    const _skillsDraftNow = skillsTabMod.getPobSkillsDraft();
    const skillCnt = hasChar
      ? (Array.isArray(_skillsDraftNow) ? _skillsDraftNow.length : ((pobSheet && Array.isArray(pobSheet.skills)) ? pobSheet.skills.length : 0))
      : 0;
    const effLvl = Number((hasChar && pobSheet && pobSheet.level) || (pobImportState && pobImportState.level) || state.level || 1);
    const charCard = document.getElementById("syncMyCharSummary");
    if (charCard) {
      charCard.classList.toggle("is-loaded", hasChar);
      if (hasChar) {
        const charTitle = state.charName || (pobImportState && pobImportState.specTitle) || "Your Character";
        const clsLabel = getActiveClassLabel();
        const syncedLvl = Number((pobImportState && pobImportState.level) || 0);
        const liveLvl = Number(state.level || 0);
        const behind = (syncedLvl > 0 && liveLvl > syncedLvl + 2) ? (liveLvl - syncedLvl) : 0;
        const syncCharStageHtml = stageSwitcherMod
          ? stageSwitcherMod.renderCharacterHtml(omenCtx, { kind: "auto", label: "Stage", compact: true })
          : "";
        charCard.innerHTML = `
          <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;">
            <div style="font-weight:700;color:var(--gold-bright);font-size:12px;">${escHtml(charTitle)} <span class="dim" style="font-weight:500;">· ${escHtml(clsLabel)} · Lv ${effLvl}</span></div>
            ${behind > 0
              ? `<span class="pill pill-amber pill-xs num">Snapshot Lv ${syncedLvl} (+${behind} behind)</span>`
              : `<span class="pill pill-green pill-xs">Loaded</span>`}
          </div>
          <div class="dim num" style="font-size:11px;">
            <b>${gearCnt}</b> Gear slot${gearCnt === 1 ? "" : "s"} · <b>${passiveCnt}</b> Passive${passiveCnt === 1 ? "" : "s"} · <b>${skillCnt}</b> Skill group${skillCnt === 1 ? "" : "s"}
          </div>
          ${syncCharStageHtml ? `<div style="margin-top:6px;">${syncCharStageHtml}</div>` : ""}
        `;
        if (syncCharStageHtml && stageSwitcherMod) stageSwitcherMod.wire(charCard, omenCtx);
      } else {
        charCard.innerHTML = `
          <div style="font-weight:600;color:var(--text);font-size:12px;">No character imported yet</div>
          <div class="dim" style="font-size:11px;">Paste your PoB2 code/link below and click <b>Update My Character</b>, or run an <b>F6 In-Game Sweep</b>.</div>
        `;
      }
    }

    // Section 2: Target Build / Guide Status Card
    const tgtCard = document.getElementById("syncTargetStatusCard");
    if (tgtCard) {
      const hasTgt = hasCustomTargetBuild();
      const hasPack = hasActiveGuidePack();
      tgtCard.classList.toggle("is-active", hasTgt || hasPack);
      if (hasTgt) {
        const tTitle = targetBuildState.specTitle || targetBuildState.ascendClassName || targetBuildState.className || "Target Build";
        const tNodes = targetBuildState.nodes ? targetBuildState.nodes.size : 0;
        const tSkills = Array.isArray(targetBuildState.skills) ? targetBuildState.skills.length : 0;
        const tItems = Array.isArray(targetBuildState.targetItems) ? targetBuildState.targetItems.length : 0;
        tgtCard.innerHTML = `
          <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;">
            <div style="display:flex;align-items:center;gap:6px;min-width:0;">
              <span class="pill pill-pink pill-xs">Target Build</span>
              <b style="color:var(--text);font-size:12px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${escHtml(tTitle)}</b>
            </div>
            <button id="syncClearTargetBtn" type="button" class="btn btn-sm btn-ghost" style="color:var(--crimson-bright);padding:1px 7px;font-size:10.5px;">Clear Target</button>
          </div>
          <div class="dim num" style="font-size:10.5px;">${tNodes} passives${tSkills ? ` · ${tSkills} skill groups` : ""}${tItems ? ` · ${tItems} gear blueprints` : ""} — compares without modifying your character.</div>
        `;
        const ctBtn = document.getElementById("syncClearTargetBtn");
        if (ctBtn) ctBtn.onclick = () => clearTargetBuild();
      } else if (hasPack) {
        tgtCard.innerHTML = `
          <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;">
            <div style="display:flex;align-items:center;gap:6px;min-width:0;">
              <span class="pill pill-amber pill-xs">Guide Pack</span>
              <b style="color:var(--text);font-size:12px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${escHtml(activeGuidePack.name || "Active Guide")}</b>
            </div>
            <button id="syncClearGuideBtn" type="button" class="btn btn-sm btn-ghost" style="color:var(--crimson-bright);padding:1px 7px;font-size:10.5px;">Clear Target</button>
          </div>
          <div class="dim" style="font-size:10.5px;">v${escHtml(activeGuidePack.guideVersion || "1.0")} by ${escHtml(activeGuidePack.author || "Community")} — select another pack below or paste any build link above.</div>
        `;
        const cgBtn = document.getElementById("syncClearGuideBtn");
        if (cgBtn) cgBtn.onclick = () => {
          const gpSel = document.getElementById("guidePackSelect");
          if (gpSel) { gpSel.value = ""; gpSel.dispatchEvent(new Event("change")); }
        };
      } else {
        tgtCard.innerHTML = `
          <div style="font-size:11.5px;color:var(--text-2);"><b>No Target Build active</b></div>
          <div class="dim" style="font-size:10.5px;">Paste any <code>pobb.in</code> / <code>maxroll.gg</code> / <code>poe.ninja</code> guide above and click <b>Set as Target Build</b>, or choose a Community Guide Pack below.</div>
        `;
      }
    }

    // Layer 1: Client.txt
    const logOk = !!(isLocalBridge && liveStatusInfo && liveStatusInfo.clientLogFound);
    const l1Dot = document.getElementById("syncLayerLogDot");
    const l1Sub = document.getElementById("syncLayerLogSub");
    if (l1Dot) {
      l1Dot.classList.toggle("live", logOk);
      l1Dot.style.background = logOk ? "" : "var(--amber)";
    }
    if (l1Sub) {
      l1Sub.textContent = logOk
        ? `Live (${fmtBytes(liveStatusInfo.size)}) · ${state.charName || "Auto-Detect"} Lv ${state.level}`
        : (isLocalBridge ? "Client.txt not found — click Select… to point at PoE 2 logs\\Client.txt" : "Companion offline");
    }

    // Layer 2: PoB2 Engine
    const pobOk = !!(pobEngineStatus && pobEngineStatus.ready);
    const l2Dot = document.getElementById("syncLayerPobDot");
    const l2Sub = document.getElementById("syncLayerPobSub");
    if (l2Dot) {
      l2Dot.classList.toggle("live", pobOk);
      l2Dot.style.background = pobOk ? "" : (pobEngineStatus && pobEngineStatus.booting ? "var(--amber)" : "var(--crimson)");
    }
    if (l2Sub) {
      const lg = (pobEngineStatus && pobEngineStatus.league) || (liveStatusInfo && liveStatusInfo.league) || "";
      l2Sub.textContent = pobOk
        ? `Ready · ${getActiveClassLabel()}${lg ? ` · ${lg}` : ""}`
        : (pobEngineStatus && pobEngineStatus.booting ? "Warming up embedded PoB2 LuaJIT engine…" : ((pobEngineStatus && pobEngineStatus.error) || "PoB2 offline"));
    }

    renderOAuthBlock();
    renderPobWatcher();
  }

  async function persistActiveProfile(profile) {
    if (!isLocalBridge || !profile) return;
    const srvVal = profile === "arc_v2" ? "arc_v2_merc" : profile;
    try {
      const res = await (await apiFetch("/api/profile", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ activeProfile: srvVal })
      })).json();
      if (res && typeof res.stateRev === "number" && advanceServerStateRev(res.stateRev)) {
        lastHudPostBody = "";
      }
    } catch (_) {}
  }

  async function switchBuildProfile(profile) {
    const valid = ["arc_v2", "imported", "freeform"];
    if (!valid.includes(profile)) return;
    state.buildProfile = profile;
    saveState();
    const targetGuideId = profile === "arc_v2" ? "arc_overdrive_v2_gemling" : null;
    if (isLocalBridge) {
      try {
        const res = await (await apiFetch("/api/guides/select", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id: targetGuideId })
        })).json();
        if (res && typeof res.stateRev === "number") advanceServerStateRev(res.stateRev);
        applyActiveGuidePack(
          (res && res.guide) || null,
          (res && Array.isArray(res.targetSkills)) ? res.targetSkills : [],
          (res && res.targetBundle) || null
        );
      } catch (_) {
        applyActiveGuidePack(profile === "arc_v2" ? { id: "arc_overdrive_v2_gemling", name: "ARC Overdrive v2.0" } : null, [], null);
      }
    } else {
      applyActiveGuidePack(profile === "arc_v2" ? { id: "arc_overdrive_v2_gemling", name: "ARC Overdrive v2.0" } : null, [], null);
    }
    await persistActiveProfile(profile);
    treeState.selectedAscName = "";
    treeTabMod.resetDirectiveSig();
    await refreshTreeAtlas(true);
    syncWeaponSetsUi(true);
    updateBrandProfileBadge();
    updateCoopArchetypeUi(false);
    renderAll();
    const labels = {
      arc_v2: "ARC Overdrive v2.0 (Gemling Guide)",
      imported: "Imported Build (PoB2 / OAuth)",
      freeform: "Freeform (All PoE 2 Classes)"
    };
    showToast(`Switched Build Profile → ${labels[profile]}`);
  }

  // --- Official GGG OAuth (100% ToS-Safe — NEVER spoofs client_id=pob!) ---
  async function fetchOAuthStatus(showErr = false) {
    if (!isLocalBridge) return;
    try {
      const res = await (await apiFetch("/api/oauth/status", { cache: "no-store" })).json();
      if (res) {
        oauthStatusData = res;
        if (res.authenticated && !oauthCharacters.length) {
          fetchOAuthCharacters(false);
        }
        renderOAuthBlock();
      }
    } catch (e) {
      if (showErr) showToast(`OAuth status unavailable: ${e}`);
    }
  }

  async function fetchOAuthCharacters(notify = false) {
    if (!isLocalBridge) return;
    try {
      const res = await (await apiFetch("/api/oauth/characters", { cache: "no-store" })).json();
      if (res && res.ok && Array.isArray(res.characters)) {
        oauthCharacters = res.characters;
        renderOAuthBlock();
        if (notify) showToast(`Loaded ${oauthCharacters.length} Path of Exile characters`);
      } else if (notify) {
        showToast((res && res.error) || "Could not load characters");
      }
    } catch (e) {
      if (notify) showToast(`Character fetch failed: ${e}`);
    }
  }

  function renderOAuthBlock() {
    const el = document.getElementById("oauthSyncBlock");
    if (!el) return;
    const st = oauthStatusData;
    const configured = !!(st && st.configured);
    const authed = !!(st && st.authenticated);
    const guidePath = (st && st.registrationGuide) || "docs/GGG_OAUTH_REGISTRATION.md";

    if (authed) {
      const user = (st && st.username) || "Connected Account";
      el.innerHTML = `
        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;">
          <div class="sync-layer-head">
            <span class="dot live"></span>
            <b>4. Path of Exile OAuth</b>
            <span class="pill pill-green pill-xs">${escHtml(user)}</span>
          </div>
          <div style="display:flex;gap:4px;">
            <button id="oauthRefreshCharsBtn" type="button" class="btn btn-sm btn-ghost" title="Refresh character list" aria-label="Refresh character list">${ico("refresh")}</button>
            <button id="oauthLogoutBtn" type="button" class="btn btn-sm btn-ghost">Sign Out</button>
          </div>
        </div>
        <div class="oauth-char-bar">
          <select id="oauthCharSelect" aria-label="Select Path of Exile character">
            ${oauthCharacters.length
              ? oauthCharacters.map(c => {
                  const nm = c.name || c.id || "Character";
                  const cls = c.class || c.ascendancy || "";
                  const lv = c.level ? `Lv ${c.level}` : "";
                  const lg = c.league ? ` · ${c.league}` : "";
                  return `<option value="${escHtml(nm)}" ${state.charName && nm.toLowerCase() === state.charName.toLowerCase() ? "selected" : ""}>${escHtml(`${nm} (${[lv, cls].filter(Boolean).join(" ")}${lg})`)}</option>`;
                }).join("")
              : `<option value="">Click Refresh to load characters…</option>`}
          </select>
          <button id="oauthSyncCharBtn" type="button" class="btn btn-sm btn-brass" ${!oauthCharacters.length ? "disabled" : ""}>Sync Character</button>
        </div>
        <div class="dim" style="font-size:10.5px;margin-top:4px;">1-click syncs Passive Tree + Equipped Gear + Skill Gems via official GGG API.</div>
      `;
      const refBtn = document.getElementById("oauthRefreshCharsBtn");
      if (refBtn) refBtn.onclick = () => fetchOAuthCharacters(true);
      const outBtn = document.getElementById("oauthLogoutBtn");
      if (outBtn) {
        outBtn.onclick = async () => {
          await apiFetch("/api/oauth/logout", { method: "POST" }).catch(() => {});
          oauthCharacters = [];
          await fetchOAuthStatus(false);
          showToast("Signed out of Path of Exile OAuth.");
        };
      }
      const syncBtn = document.getElementById("oauthSyncCharBtn");
      if (syncBtn) {
        syncBtn.onclick = async () => {
          const sel = document.getElementById("oauthCharSelect");
          const charName = sel ? sel.value : "";
          if (!charName) return;
          syncBtn.disabled = true;
          syncBtn.textContent = "Syncing…";
          try {
            const res = await (await apiFetch("/api/oauth/import", {
              method: "POST",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({ characterName: charName })
            })).json();
            if (res && res.ok) {
              if (typeof res.stateRev === "number") advanceServerStateRev(res.stateRev);
              if (res.sheet) pobSheet = res.sheet;
              const freshSt = await apiFetch("/api/state", { cache: "no-store" }).then(r => r.json()).catch(() => null);
              if (freshSt) {
                liveServerState = freshSt;
                hydrateEquippedGearFromServer(freshSt, true);
              }
              // Preserve active Custom Guide Pack (e.g. guide:*) or ARC Gemling profile cleanly on OAuth sync!
              const syncedCls = String((res.pobImport && res.pobImport.className) || (res.sheet && res.sheet.className) || "").trim().toLowerCase();
              const syncedAsc = String((res.pobImport && res.pobImport.ascendClassName) || (res.sheet && res.sheet.ascendancyName) || "").trim().toLowerCase();
              if (isCustomGuidePackActive()) {
                state.buildProfile = `guide:${activeGuidePack.id}`;
                lastSyncCompletedAt = Date.now();
                saveState();
              } else {
                const keepArc = state.buildProfile === "arc_v2"
                  && (!syncedCls || syncedCls === "mercenary")
                  && (!syncedAsc || /gemling/i.test(syncedAsc));
                const nextProf = keepArc ? "arc_v2" : "imported";
                state.buildProfile = nextProf;
                lastSyncCompletedAt = Date.now();
                saveState();
                await persistActiveProfile(nextProf);
              }
              if (res.pobImport) applyPobImportData(res.pobImport);
              renderAll();
              showToast(`Synced ${charName} (Tree + Gear + Gems)!`);
            } else {
              showToast((res && res.error) || "Character sync failed");
            }
          } catch (e) {
            showToast(`OAuth sync failed: ${e}`);
          } finally {
            syncBtn.disabled = false;
            syncBtn.textContent = "Sync Character";
          }
        };
      }
      return;
    }

    if (configured) {
      el.innerHTML = `
        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;">
          <div>
            <div class="sync-layer-head">
              <span class="dot" style="background:var(--amber);"></span>
              <b>4. Official GGG OAuth</b>
              <span class="pill pill-blue pill-xs">Configured</span>
            </div>
            <div class="dim" style="font-size:11px;">1-click sync for Passive Tree + Gear + Gems (PKCE loopback)</div>
          </div>
          <button id="oauthConnectBtn" type="button" class="btn btn-sm btn-brass">Connect Path of Exile</button>
        </div>
      `;
      const connBtn = document.getElementById("oauthConnectBtn");
      if (connBtn) {
        connBtn.onclick = async () => {
          connBtn.disabled = true;
          connBtn.textContent = "Opening Browser…";
          try {
            const res = await (await apiFetch("/api/oauth/login", { method: "POST" })).json();
            if (res && res.ok) {
              if (res.authorizeUrl && !res.openedBrowser) window.open(res.authorizeUrl, "_blank", "noopener");
              showToast("Complete authorization in your browser — Omen will connect automatically!");
              if (oauthLoginPollTimer) clearInterval(oauthLoginPollTimer);
              let ticks = 0;
              oauthLoginPollTimer = setInterval(async () => {
                ticks++;
                await fetchOAuthStatus(false);
                if ((oauthStatusData && oauthStatusData.authenticated) || ticks >= 45) {
                  clearInterval(oauthLoginPollTimer);
                  oauthLoginPollTimer = null;
                }
              }, 2000);
            } else {
              showToast((res && res.error) || "Could not start GGG OAuth login");
            }
          } catch (e) {
            showToast(`OAuth login failed: ${e}`);
          } finally {
            connBtn.disabled = false;
            connBtn.textContent = "Connect Path of Exile";
          }
        };
      }
      return;
    }

    // Not configured yet: clean collapsible Client ID registration form (zero spoofing!)
    el.innerHTML = `
      <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;">
        <div>
          <div class="sync-layer-head">
            <span class="dot"></span>
            <b>4. Official GGG OAuth</b>
            <span class="pill pill-xs">Optional</span>
          </div>
          <div class="dim" style="font-size:11px;">1-click Tree + Gear + Gems sync once registered with GGG</div>
        </div>
      </div>
      <details class="oauth-config-details">
        <summary>Developer: Configure GGG OAuth Client ID ▾</summary>
        <div class="dim" style="font-size:10.5px;margin-top:5px;line-height:1.45;">
          Register your official public PKCE Client ID with Grinding Gear Games (see <code>${escHtml(guidePath)}</code>). Never spoof third-party IDs such as <code>pob</code>.
        </div>
        <div class="dim" style="font-size:10px;margin-top:4px;opacity:0.8;">
          This product isn&#39;t affiliated with or endorsed by Grinding Gear Games in any way.
        </div>
        <div style="display:flex;gap:6px;margin-top:6px;">
          <input id="oauthClientIdInput" type="text" style="flex:1;padding:4px 7px;font-size:11.5px;font-family:var(--mono);" placeholder="Your registered GGG OAuth client_id…" autocomplete="off" spellcheck="false" />
          <button id="oauthSaveClientIdBtn" type="button" class="btn btn-sm btn-brass">Save</button>
        </div>
      </details>
    `;
    const saveBtn = document.getElementById("oauthSaveClientIdBtn");
    if (saveBtn) {
      saveBtn.onclick = async () => {
        const inp = document.getElementById("oauthClientIdInput");
        const cid = inp ? inp.value.trim() : "";
        if (!cid) { showToast("Enter your registered GGG OAuth Client ID first."); return; }
        if (/^(pob|pathofbuilding|path-of-building)$/i.test(cid)) {
          showToast("Refused: never spoof third-party client_id 'pob'. Register an official client ID per docs/GGG_OAUTH_REGISTRATION.md.");
          return;
        }
        saveBtn.disabled = true;
        try {
          const res = await (await apiFetch("/api/oauth/config", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ clientId: cid })
          })).json();
          if (res && res.ok) {
            showToast("Saved GGG OAuth Client ID!");
            await fetchOAuthStatus(false);
          } else {
            showToast((res && res.error) || "Could not save Client ID");
          }
        } catch (e) {
          showToast(`OAuth config error: ${e}`);
        } finally {
          saveBtn.disabled = false;
        }
      };
    }
  }

  // --- Local PoB2 Auto-Watch ---
  async function fetchPobWatcher(notify = false) {
    if (!isLocalBridge) return;
    try {
      const res = await (await apiFetch("/api/pob/watcher", { cache: "no-store" })).json();
      if (res) {
        pobWatcherData = res;
        renderPobWatcher();
        if (notify) showToast(`Found ${(res.builds && res.builds.length) || 0} local PoB2 XML builds`);
      }
    } catch (_) {}
  }

  function renderPobWatcher() {
    const tog = document.getElementById("pobWatcherToggle");
    const stEl = document.getElementById("pobWatcherStatus");
    const listEl = document.getElementById("localPobBuildsList");
    if (!tog || !stEl || !listEl) return;
    const d = pobWatcherData;
    if (d && typeof d.enabled === "boolean") tog.checked = d.enabled;
    const builds = (d && Array.isArray(d.builds)) ? d.builds : [];
    const oneDrive = !!(d && (d.oneDriveDetected || (d.discovery && d.discovery.oneDriveDetected)));
    stEl.textContent = d
      ? `${d.enabled ? "Watching" : "Paused"} · ${builds.length} local XML build${builds.length === 1 ? "" : "s"}${oneDrive ? " (OneDrive detected)" : ""}`
      : "Monitors local Path of Building (PoE2)\\Builds\\*.xml (OneDrive-aware)";
    if (!builds.length) {
      listEl.innerHTML = `<div class="dim" style="font-size:10.5px;">No local Path of Building (PoE2) XML builds detected yet.</div>`;
      return;
    }
    listEl.innerHTML = builds.slice(0, 8).map((b, i) => `
      <div class="local-build-row">
        <div style="min-width:0;flex:1;">
          <div class="local-build-name" title="${escHtml(b.path || b.name)}">${escHtml(b.name || "Build.xml")}</div>
          <div class="dim num" style="font-size:9.5px;">${b.sizeBytes ? fmtBytes(b.sizeBytes) : ""}${b.modifiedAtUtc ? ` · ${shortTime(b.modifiedAtUtc)}` : ""}</div>
        </div>
        <button type="button" class="btn btn-sm btn-ghost load-local-pob-btn" data-bidx="${i}">Load</button>
      </div>
    `).join("");
    listEl.querySelectorAll(".load-local-pob-btn").forEach(btn => {
      btn.onclick = async () => {
        const b = builds[Number(btn.dataset.bidx)];
        if (!b || !b.path) return;
        btn.disabled = true;
        btn.textContent = "…";
        try {
          const res = await (await apiFetch("/api/pob/import-file", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ path: b.path })
          })).json();
          if (res && res.ok) {
            if (typeof res.stateRev === "number") advanceServerStateRev(res.stateRev);
            if (res.sheet) pobSheet = res.sheet;
            const freshSt = await apiFetch("/api/state", { cache: "no-store" }).then(r => r.json()).catch(() => null);
            if (freshSt) {
              liveServerState = freshSt;
              hydrateEquippedGearFromServer(freshSt, true);
            }
            const watchObj = res.pobImport || res;
            const watchCls = String(watchObj.className || (res.sheet && res.sheet.className) || "").trim().toLowerCase();
            const watchAsc = String(watchObj.ascendClassName || (res.sheet && res.sheet.ascendancyName) || "").trim().toLowerCase();
            if (isCustomGuidePackActive()) {
              state.buildProfile = `guide:${activeGuidePack.id}`;
              saveState();
            } else if ((state.buildProfile === "arc_v2" || (activeGuidePack && activeGuidePack.id === "arc_overdrive_v2_gemling")) && (!watchCls || watchCls === "mercenary") && (!watchAsc || /gemling/i.test(watchAsc))) {
              state.buildProfile = "arc_v2";
              saveState();
            } else {
              state.buildProfile = "imported";
              saveState();
              await persistActiveProfile("imported");
            }
            if (res.pobImport) applyPobImportData(res.pobImport);
            else if (res.nodes) applyPobImportData(res);
            renderAll();
            showToast(`Loaded local PoB2 build: ${b.name}`);
          } else {
            showToast((res && res.error) || "Could not load local PoB2 XML");
          }
        } catch (e) {
          showToast(`Local build load failed: ${e}`);
        } finally {
          btn.disabled = false;
          btn.textContent = "Load";
        }
      };
    });
  }

  // --- Universal 8-Site PoB2 / XML / GGG Character JSON Importer ---
  async function importBuildPayload(rawInput, sourceLabel = "build") {
    const code = String(rawInput || "").trim();
    if (!code) {
      showToast("Paste a PoB2 link, share code, XML, or GGG character JSON first.");
      return false;
    }
    if (!isLocalBridge) {
      showToast("Waiting for local companion engine...");
      return false;
    }
    // Smart detection: if the user pastes a *.guide.json pack into the Build Importer, activate it as a full Guide Pack!
    if (isGuidePackPayload(code)) {
      return await importGuidePackJson(code, sourceLabel || "guide.json");
    }
    const looksLikeJson = code.startsWith("{") && (code.includes('"character"') || code.includes('"items"') || code.includes('"hashes"') || code.includes('"equipment"'));
    try {
      let res = null;
      if (looksLikeJson) {
        res = await (await apiFetch("/api/import/character-json", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ json: code })
        })).json().catch(() => null);
      }
      if (!res || (!res.ok && looksLikeJson && /not found|404/i.test(String(res.error || "")))) {
        res = await (await apiFetch("/api/pob-import", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ code })
        })).json();
      }
      if (res && res.ok) {
        const importObj = res.pobImport || res;
        if (typeof res.stateRev === "number") advanceServerStateRev(res.stateRev);
        if (res.sheet) pobSheet = res.sheet;
        const freshSt = res.state || await apiFetch("/api/state", { cache: "no-store" }).then(r => r.json()).catch(() => null);
        if (freshSt) {
          liveServerState = freshSt;
          hydrateEquippedGearFromServer(freshSt, true);
          if (!res.sheet && freshSt.pobCalc) pobSheet = freshSt.pobCalc;
        }
        // Preserve any active Custom Guide Pack (e.g. Oops's Infernalist Guide Pack!) so importing your
        // live character IMMEDIATELY diffs against your Guide Pack instead of wiping it!
        if (isCustomGuidePackActive()) {
          state.buildProfile = `guide:${activeGuidePack.id}`;
          saveState();
        } else {
          const impCls = String(importObj.className || "").trim().toLowerCase();
          const impAsc = String(importObj.ascendClassName || "").trim().toLowerCase();
          if ((state.buildProfile === "arc_v2" || (activeGuidePack && activeGuidePack.id === "arc_overdrive_v2_gemling")) && (!impCls || impCls === "mercenary") && (!impAsc || /gemling/i.test(impAsc))) {
            state.buildProfile = "arc_v2";
            saveState();
          } else {
            state.buildProfile = "imported";
            saveState();
            await persistActiveProfile("imported");
          }
        }
        applyPobImportData(importObj);
        updateBrandProfileBadge();
        renderAll();
        const gearCnt = importObj.equippedGearRaw ? Object.keys(importObj.equippedGearRaw).length : 0;
        const convTag = importObj.convertedFromTreeVersion ? ` · converted ${importObj.convertedFromTreeVersion}→${importObj.treeVersion || "1_0"}` : "";
        showToast(`Imported ${sourceLabel} (${importObj.nodeCount || (importObj.nodes && importObj.nodes.length) || 0} nodes${gearCnt ? ` · ${gearCnt} gear slots` : ""}${convTag})!`);
        return true;
      }
      showToast((res && res.error) || `Could not decode ${sourceLabel}.`);
      return false;
    } catch (_) {
      showToast("Failed to reach local PoB2 decoder.");
      return false;
    }
  }

  // --- Clipboard & Dropped-File PoB2 Build Auto-Detect Banner & /api/sync/status ---
  function renderPobClipBanner() {
    const bar = document.getElementById("pobClipBanner");
    const msgEl = document.getElementById("pobClipBannerMsg");
    const badgeEl = document.getElementById("pobClipBannerBadge");
    if (!bar || !msgEl) return;
    if (activeClipCandidate && activeClipCandidate.code && activeClipCandidate.code !== dismissedClipCandidate) {
      const src = activeClipCandidate.source || "PoB2 Build";
      if (badgeEl) badgeEl.textContent = activeClipCandidate.fromDrop ? "Dropped File" : "Clipboard";
      msgEl.textContent = `${src} detected — update Your Character or set as Target Build?`;
      bar.style.display = "block";
    } else {
      bar.style.display = "none";
    }
  }

  async function pollSyncStatus() {
    if (!isLocalBridge) return;
    try {
      const res = await (await apiFetch("/api/sync/status", { cache: "no-store" })).json();
      if (!res || !res.ok) return;
      syncStatusData = res;
      const srvProfRaw = String(res.activeProfile || res.profile || "");
      const srvProf = srvProfRaw === "arc_v2_merc" ? "arc_v2" : srvProfRaw;
      const isValidSrvProf = ["arc_v2", "imported", "freeform"].includes(srvProf) || srvProf.startsWith("guide:");
      if (isValidSrvProf && srvProf !== state.buildProfile) {
        state.buildProfile = srvProf;
        saveState();
        treeTabMod.resetDirectiveSig();
        if (srvProf.startsWith("guide:") && (!activeGuidePack || `guide:${activeGuidePack.id}` !== srvProf)) {
          fetchGuidePacksList(true);
        } else if (srvProf === "arc_v2" && (!activeGuidePack || activeGuidePack.id !== "arc_overdrive_v2_gemling")) {
          fetchGuidePacksList(true);
        } else if (!srvProf.startsWith("guide:") && srvProf !== "arc_v2" && activeGuidePack) {
          fetchGuidePacksList(true);
        }
        updateBrandProfileBadge();
        renderAll();
      }
      if (typeof res.stateRev === "number" && res.stateRev >= 0) {
        const prevRev = lastServerStateRev;
        if (prevRev >= 0 && res.stateRev > prevRev) {
          const targetRev = res.stateRev;
          lastSyncCompletedAt = Date.now();
          apiFetch("/api/state", { cache: "no-store" }).then(r => r.json()).then(stObj => {
            if (stObj) {
              liveServerState = stObj;
              if (typeof stObj.stateRev !== "number") stObj.stateRev = targetRev;
              hydrateEquippedGearFromServer(stObj, true);
              if (stObj.pobCalc) pobSheet = stObj.pobCalc;
              maybeApplyBackgroundPobImport(stObj);
              maybeHydrateMirroredItem(stObj);
              renderAll();
            }
            if (advanceServerStateRev(targetRev)) lastHudPostBody = "";
          }).catch(() => {});
        } else if (advanceServerStateRev(res.stateRev)) {
          lastSyncCompletedAt = Date.now();
          lastHudPostBody = "";
        }
      }
      if (!(activeClipCandidate && activeClipCandidate.fromDrop)) {
        const cand = res.clipboardPobCandidate;
        if (cand) {
          const code = typeof cand === "string" ? cand : (cand.code || cand.raw || cand.url || "");
          const source = typeof cand === "string" ? "PoB2 Build" : (cand.site || cand.source || cand.label || "PoB2 Build");
          if (code && code !== dismissedClipCandidate) {
            activeClipCandidate = { code, source };
          }
        } else {
          activeClipCandidate = null;
        }
      }
      renderPobClipBanner();
      updateSyncCenterPill();
      if (syncCenterOpen) renderSyncCenter();
    } catch (_) {}
  }

  // --- Tools Slide-Over Drawer ---
  function setToolsDrawerTab(tab) {
    if (tab === "temple") {
      if (toolsDrawerOpen) openToolsDrawer(false);
      setTab("temple");
      return;
    }
    const prevTab = toolsDrawerTab;
    toolsDrawerTab =
      tab === "diag" ? "diag" :
      tab === "lens" ? "lens" : "utilities";
    const ut = document.getElementById("toolsTabUtilities");
    const ln = document.getElementById("toolsTabLens");
    const dg = document.getElementById("toolsTabDiag");
    const dr = document.getElementById("toolsDrawer");
    if (ut) ut.style.display = toolsDrawerTab === "utilities" ? "flex" : "none";
    if (ln) ln.style.display = toolsDrawerTab === "lens" ? "flex" : "none";
    if (dg) dg.style.display = toolsDrawerTab === "diag" ? "flex" : "none";
    if (dr) {
      dr.classList.remove("is-temple-wide");
      dr.classList.toggle("is-lens-wide", toolsDrawerTab === "lens");
    }
    const tabsEl = document.getElementById("toolsDrawerTabs");
    if (tabsEl) {
      tabsEl.querySelectorAll("[data-tools-tab]").forEach(b => {
        const act = b.dataset.toolsTab === toolsDrawerTab;
        b.classList.toggle("active", act);
        b.setAttribute("aria-selected", String(act));
      });
    }
    if (prevTab === "lens" && toolsDrawerTab !== "lens" && lensMod && typeof lensMod.onTabDeactivated === "function") {
      lensMod.onTabDeactivated();
    }
    if (toolsDrawerTab === "diag") {
      renderAppUpdaterCard();
      renderPobUpdaterCard();
      renderTelemetry(true);
      renderSplitsAndCoop();
      fetchRoiSession();
      renderDiagEconomyTicker();
      if (!updatersMod.getPobUpdateStatus()) fetchPobUpdateStatus(false);
    } else if (toolsDrawerTab === "lens") {
      if (lensMod && typeof lensMod.onTabActivated === "function") {
        lensMod.onTabActivated();
      }
    } else {
      renderDynamicClassRegex();
      updateCoopArchetypeUi();
      fetchWaystoneProfile();
      fetchChatMacros();
    }
  }

  function openToolsDrawer(open, tab = null) {
    if (open && tab === "temple") {
      if (toolsDrawerOpen) openToolsDrawer(false);
      setTab("temple");
      return;
    }
    toolsDrawerOpen = !!open;
    const dr = document.getElementById("toolsDrawer");
    const bd = document.getElementById("toolsDrawerBackdrop");
    const btn = document.getElementById("toolsDrawerBtn");
    if (dr) dr.style.display = toolsDrawerOpen ? "flex" : "none";
    if (bd) bd.style.display = toolsDrawerOpen ? "block" : "none";
    if (btn) btn.setAttribute("aria-expanded", String(toolsDrawerOpen));
    if (toolsDrawerOpen) {
      if (syncCenterOpen) openSyncCenter(false);
      if (economyMod.isOpen()) openEconomyPopover(false);
      if (pobConfigOpen) { pobConfigOpen = false; renderPobConfigBar(); }
      setToolsDrawerTab(tab || toolsDrawerTab);
    } else {
      if (lensMod && typeof lensMod.onTabDeactivated === "function") {
        lensMod.onTabDeactivated();
      }
    }
  }

  // Waystone Danger Profile, Live Economy Popover & ROI Ledger extracted to:
  // ui/assets/modules/tools_waystone.js, tools_economy.js, tools_roi.js

  // =========================================================================
  // OMEN v7.0 — PORTABLE COMMUNITY GUIDE PACKS (*.guide.json, FEATURE #4A)
  // =========================================================================
  function applyActiveGuidePack(pack, targetSkills = undefined, targetBundle = undefined) {
    const prevGuideId = activeGuidePack ? activeGuidePack.id : "";
    activeGuidePack = (pack && pack.id) ? pack : null;
    const nextGuideId = activeGuidePack ? activeGuidePack.id : "";
    if (nextGuideId !== prevGuideId) {
      guideSelectedSpecIndex = null;
      guideSelectedSkillSetId = "";
      guideSelectedItemSetId = "";
      if (treeState) treeState.selectedAscName = "";
      if (treeTabMod && typeof treeTabMod.syncTreeAscSelectUi === "function") treeTabMod.syncTreeAscSelectUi();
    }
    if (!activeGuidePack) {
      activeGuideTargetSkills = [];
      activeGuideTargetBundle = null;
    } else {
      if (Array.isArray(targetSkills)) {
        activeGuideTargetSkills = targetSkills;
      }
      if (targetBundle !== undefined) {
        activeGuideTargetBundle = targetBundle ? normalizeTargetBundle(targetBundle) : null;
      }
    }
    const isBundledArc = Boolean(activeGuidePack && activeGuidePack.id === "arc_overdrive_v2_gemling");
    if (activeGuidePack) {
      if (activeGuidePack.tree && Array.isArray(activeGuidePack.tree.mainSteps) && activeGuidePack.tree.mainSteps.length) {
        MAIN_TREE_STEPS = activeGuidePack.tree.mainSteps.map((s, i) => ({
          idx: Number(s.idx) || (i + 1),
          start: Number(s.start) || 1,
          end: Number(s.end) || 1,
          dir: s.dir || "",
          title: s.title || `Step ${i + 1}`,
          lvl: s.levelRange || s.lvl || "Lv 1+",
          hasAttr: !!s.hasAttr,
          benefit: s.benefit || "",
          hint: s.hint || ""
        }));
      } else {
        MAIN_TREE_STEPS = isBundledArc ? DEFAULT_MAIN_TREE_STEPS : [];
      }
      if (activeGuidePack.tree && Array.isArray(activeGuidePack.tree.ascSteps) && activeGuidePack.tree.ascSteps.length) {
        ASC_TREE_STEPS = activeGuidePack.tree.ascSteps.map((s, i) => ({
          idx: Number(s.idx) || (i + 1),
          start: Number(s.start) || 1,
          end: Number(s.end) || 2,
          dir: s.dir || "",
          title: s.title || `Trial ${i + 1}`,
          lvl: s.levelRange || s.lvl || "Lv 22+",
          hasAttr: !!s.hasAttr,
          benefit: s.benefit || "",
          hint: s.hint || ""
        }));
      } else {
        ASC_TREE_STEPS = isBundledArc ? DEFAULT_ASC_TREE_STEPS : [];
      }
      if (Array.isArray(activeGuidePack.stages) && activeGuidePack.stages.length) {
        STAGES = activeGuidePack.stages.map(s => ({
          min: Number(s.minLevel) || 1,
          max: Number(s.maxLevel) || 100,
          act: s.actLabel || "Guide Stage",
          loop: s.loopSummary || ""
        }));
      } else {
        STAGES = isBundledArc ? DEFAULT_STAGES : [];
      }
      if (Array.isArray(activeGuidePack.upgradeRoadmap) && activeGuidePack.upgradeRoadmap.length) {
        LEVEL_UPGRADE_ROADMAP = activeGuidePack.upgradeRoadmap.map(t => ({
          minLvl: Number(t.minLevel) || 1,
          maxLvl: Number(t.maxLevel) || 100,
          label: t.label || `Lv ${t.minLevel || 1}`,
          title: t.title || "Milestone",
          items: Array.isArray(t.items) ? t.items : []
        }));
      } else {
        LEVEL_UPGRADE_ROADMAP = isBundledArc ? DEFAULT_LEVEL_UPGRADE_ROADMAP : [];
      }
    } else {
      MAIN_TREE_STEPS = [];
      ASC_TREE_STEPS = [];
      STAGES = [];
      LEVEL_UPGRADE_ROADMAP = [];
    }
    treeTabMod.resetDirectiveSig();
    renderGuidePackPicker();
    updateBrandProfileBadge();
  }

  async function fetchGuidePacksList(rerenderIfChanged = false) {
    if (!isLocalBridge) return;
    try {
      const prevId = activeGuidePack ? activeGuidePack.id : "";
      const [listRes, actRes] = await Promise.all([
        apiFetch("/api/guides", { cache: "no-store" }).then(r => r.json()).catch(() => null),
        apiFetch("/api/guides/active", { cache: "no-store" }).then(r => r.json()).catch(() => null)
      ]);
      if (listRes && listRes.ok && Array.isArray(listRes.guides)) {
        installedGuidePacks = listRes.guides;
      }
      if (actRes && actRes.ok) {
        applyActiveGuidePack(
          actRes.guide || null,
          Array.isArray(actRes.targetSkills) ? actRes.targetSkills : [],
          actRes.targetBundle || null
        );
        const nextId = activeGuidePack ? activeGuidePack.id : "";
        if (rerenderIfChanged && nextId !== prevId) {
          await refreshTreeAtlas(true);
          renderAll();
        }
      } else {
        renderGuidePackPicker();
      }
    } catch (_) {}
  }

  function renderGuidePackPicker() {
    const sel = document.getElementById("guidePackSelect");
    const meta = document.getElementById("activeGuideMeta");
    const delBtn = document.getElementById("deleteGuidePackBtn");
    if (!sel) return;
    const curId = activeGuidePack ? activeGuidePack.id : "";
    const opts = [
      `<option value="">None (No Guide Pack)</option>`,
      ...installedGuidePacks.map(g => {
        const cls = [g.baseClass, g.ascendancy].filter(Boolean).join(" · ");
        return `<option value="${escHtml(g.id)}" ${g.id === curId ? "selected" : ""}>${escHtml(g.name)}${cls ? ` (${escHtml(cls)})` : ""}${g.bundled ? " [Bundled]" : ""}</option>`;
      })
    ];
    sel.innerHTML = opts.join("");
    sel.value = curId;
    const activeSummary = installedGuidePacks.find(g => g.id === curId) || null;
    if (delBtn) delBtn.style.display = (activeSummary && !activeSummary.bundled) ? "inline-flex" : "none";
    if (meta) {
      if (activeGuidePack) {
        meta.innerHTML = `Active: <b>${escHtml(activeGuidePack.name)}</b> v${escHtml(activeGuidePack.guideVersion || "1.0")} by ${escHtml(activeGuidePack.author || "Community")}`;
      } else {
        meta.innerHTML = `Drop any <code>*.guide.json</code> anywhere to import.`;
      }
    }
  }

  async function importGuidePackJson(rawJsonText, filename = "guide.json") {
    if (!isLocalBridge) return false;
    try {
      const res = await (await apiFetch("/api/guides/import", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ json: rawJsonText, select: true })
      })).json();
      if (res && res.ok && res.guide) {
        if (typeof res.stateRev === "number") advanceServerStateRev(res.stateRev);
        const srvProfRaw = String(res.activeProfile || "");
        if (srvProfRaw === "arc_v2_merc") state.buildProfile = "arc_v2";
        else if (srvProfRaw.startsWith("guide:")) state.buildProfile = srvProfRaw;
        else state.buildProfile = res.guide.id === "arc_overdrive_v2_gemling" ? "arc_v2" : `guide:${res.guide.id}`;
        saveState();
        // If user previously pasted a manual Target Build override, clear it so the newly imported Guide Pack's
        // tree diff & roadmap are immediately visible instead of masked!
        const hasGuidePassives = Boolean(
          (res.guide.tree && Array.isArray(res.guide.tree.passives) && res.guide.tree.passives.length > 0) ||
          (res.guide.pobShareCode && String(res.guide.pobShareCode).trim().length > 10)
        );
        if (hasGuidePassives && hasCustomTargetBuild()) {
          try {
            await apiFetch("/api/pob-target", {
              method: "POST",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({ clear: true })
            });
          } catch (_) {}
          applyTargetBuildData(null, false);
        }
        treeState.selectedAscName = "";
        if (res.targetBundle || Array.isArray(res.targetSkills)) {
          applyActiveGuidePack(
            res.guide || null,
            Array.isArray(res.targetSkills) ? res.targetSkills : [],
            res.targetBundle || null
          );
        }
        await fetchGuidePacksList(false);
        await refreshTreeAtlas(false);
        // v8.8.1: Explicitly importing/selecting a Guide Pack focuses its Ascendancy immediately even if
        // another class is currently imported as My Character (stale guides still never hijack on import!).
        if (res.guide && res.guide.class && res.guide.class.ascendancy && !isPobImportMatchingActiveGuide()) {
          treeState.selectedAscName = treeTabMod.normalizeAscName(res.guide.class.ascendancy) || String(res.guide.class.ascendancy).trim();
          syncTreeAscSelectUi();
        }
        syncWeaponSetsUi(true);
        fitBuildNodes(true);
        renderAll();
        showToast(`Activated Guide Pack: ${res.guide.name}!`);
        return true;
      }
      showToast((res && res.error) || `Could not import ${filename}`);
      return false;
    } catch (e) {
      showToast(`Guide pack import error: ${e}`);
      return false;
    }
  }

  async function exportCurrentGuidePack() {
    if (!isLocalBridge) return;
    try {
      const res = await (await apiFetch("/api/guides/export", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({})
      })).json();
      if (res && res.ok && res.guide) {
        const pretty = JSON.stringify(res.guide, null, 2);
        const fname = res.filename || `${res.guide.id || "omen_build"}.guide.json`;
        try {
          const blob = new Blob([pretty], { type: "application/json" });
          const url = URL.createObjectURL(blob);
          const a = document.createElement("a");
          a.href = url;
          a.download = fname;
          document.body.appendChild(a);
          a.click();
          a.remove();
          setTimeout(() => URL.revokeObjectURL(url), 1500);
          showToast(`Exported ${fname}!`);
        } catch (_) {
          copyText(pretty, `Copied ${fname} JSON to clipboard!`);
        }
      } else {
        showToast((res && res.error) || "Could not export guide pack");
      }
    } catch (e) {
      showToast(`Export error: ${e}`);
    }
  }

  // Safe 1-Key Chat QoL Macros extracted to ui/assets/modules/tools_macros.js

  // --- Global Drag-and-Drop (.xml, .build, poe_api_response.json) ---
  function setupGlobalDragAndDrop() {
    const overlay = document.getElementById("dropOverlay");
    if (!overlay) return;
    let dragDepth = 0;
    const hasFiles = (ev) => ev.dataTransfer && Array.from(ev.dataTransfer.types || []).includes("Files");
    const isTempleOpen = () => toolsDrawerOpen && toolsDrawerTab === "temple";
    const isLensOpen = () => toolsDrawerOpen && toolsDrawerTab === "lens";
    window.addEventListener("dragenter", (ev) => {
      if (!hasFiles(ev)) return;
      ev.preventDefault();
      if (isTempleOpen() || isLensOpen()) return;
      dragDepth++;
      overlay.style.display = "flex";
    });
    window.addEventListener("dragover", (ev) => {
      if (!hasFiles(ev)) return;
      ev.preventDefault();
      if (ev.dataTransfer) ev.dataTransfer.dropEffect = "copy";
    });
    window.addEventListener("dragleave", (ev) => {
      if (!hasFiles(ev)) return;
      dragDepth = Math.max(0, dragDepth - 1);
      if (dragDepth === 0) overlay.style.display = "none";
    });
    window.addEventListener("drop", async (ev) => {
      if (!hasFiles(ev)) return;
      ev.preventDefault();
      dragDepth = 0;
      overlay.style.display = "none";
      const file = ev.dataTransfer && ev.dataTransfer.files && ev.dataTransfer.files[0];
      if (!file) return;
      const nm = file.name || "dropped file";
      const isImg = (file.type && file.type.startsWith("image/")) || /\.(png|jpe?g|webp|bmp|gif)$/i.test(nm);
      if (isTempleOpen() && isImg) {
        if (templeMod && typeof templeMod.handleImageBlob === "function") {
          templeMod.handleImageBlob(file);
        }
        return;
      }
      if (isLensOpen() && isImg) {
        if (lensMod && typeof lensMod.handleImageFile === "function") {
          lensMod.handleImageFile(file);
        }
        return;
      }
      if (!/\.(xml|json|build|txt)$/i.test(nm)) {
        showToast("Unsupported file — drop a PoB2 .xml, poe_api_response.json, or .build file.");
        return;
      }
      try {
        const text = await file.text();
        const isGuidePack = /\.guide\.json$/i.test(nm) || (text.trim().startsWith("{") && text.includes('"schemaVersion"') && text.includes('"class"') && (text.includes('"stages"') || text.includes('"tree"')));
        if (isGuidePack) {
          await importGuidePackJson(text, nm);
        } else {
          if (dismissedClipCandidate === text) dismissedClipCandidate = "";
          activeClipCandidate = { code: text, source: nm, fromDrop: true };
          renderPobClipBanner();
          showToast(`Dropped "${nm}" — choose Update My Character or Set as Target Build in the banner above.`);
        }
      } catch (e) {
        showToast(`Could not read ${nm}: ${e}`);
      }
    });
  }

  function renderSplitsAndCoop() {
    const splits = (liveServerState && liveServerState.campaignSplits) ? liveServerState.campaignSplits : {};
    document.getElementById("campaignSplitsList").innerHTML = ["Act 1", "Act 2", "Act 3", "Act 4", "Act 5", "Act 6", "Endgame"].map(ak => {
      const sp = splits[ak];
      if (!sp) return `<div style="display:flex;justify-content:space-between;opacity:.45;"><span>${ak}</span><span>—</span></div>`;
      return `<div style="display:flex;justify-content:space-between;"><b>${ak}</b><span class="muted">Lvl ${sp.maxLevel || "?"} · Deaths: ${sp.deaths || 0}</span></div>`;
    }).join("");

    const partners = (liveServerState && liveServerState.coopPartners)
      ? Object.values(liveServerState.coopPartners).sort((a, b) => {
          const inDiff = (b.inArea ? 1 : 0) - (a.inArea ? 1 : 0);
          if (inDiff !== 0) return inDiff;
          return String(b.lastSeen || "").localeCompare(String(a.lastSeen || ""));
        })
      : [];

    const cp = document.getElementById("coopPill");
    const cpDot = document.getElementById("coopDot");
    const cpTxt = document.getElementById("coopPillText");
    if (partners.length && cp && cpDot && cpTxt) {
      const lead = partners[0];
      cp.style.display = "inline-flex";
      cpDot.classList.toggle("live", !!lead.inArea);
      cpTxt.textContent = `${lead.name} Lvl ${lead.level}`;
      cp.title = `${lead.name} (${lead.class}) · ${lead.inArea ? "In your area" : (lead.lastZone ? `Last seen: ${lead.lastZone}` : "Party member")} · Deaths: ${lead.deaths || 0}`;
    } else if (cp) {
      cp.style.display = "none";
    }

    document.getElementById("coopPartyList").innerHTML = [
      `<div class="coop-row">
        <div><span class="coop-dot live" style="display:inline-block;margin-right:6px;"></span><b>${escHtml(state.charName || "Character")}</b> <span class="muted">(You)</span></div>
        <span class="num">Lvl ${state.level}</span>
      </div>`,
      ...partners.map(p => `<div class="coop-row">
        <div style="min-width:0;">
          <div>
            <span class="coop-dot ${p.inArea ? "live" : ""}" style="display:inline-block;margin-right:6px;"></span>
            <b>${escHtml(p.name)}</b> <span class="muted">(${escHtml(p.class || "Party")})</span>
            ${p.inArea ? `<span class="pill pill-green pill-xs" style="margin-left:4px;">In Area</span>` : ""}
          </div>
          <div class="dim" style="font-size:11px;margin-top:1px;">
            ${p.lastZone ? `Last: ${escHtml(p.lastZone)} · ` : ""}Deaths: ${Number(p.deaths) || 0}
          </div>
        </div>
        <span class="num">Lvl ${p.level || "?"}</span>
      </div>`)
    ].join("");
  }

  function compactItemForState(it) {
    if (!it) return null;
    return {
      displayName: it.displayName, name: it.name, base: it.base, itemClass: it.itemClass,
      rarity: it.rarity, slot: it.slot, ilvl: it.ilvl, totalDps: it.totalDps,
      physDps: it.physDps, eleDps: it.eleDps, aps: it.aps,
      fireRes: it.fireRes, coldRes: it.coldRes, lightRes: it.lightRes, chaosRes: it.chaosRes,
      life: it.life, spirit: it.spirit, moveSpeed: it.moveSpeed,
      iconUrl: it.iconUrl || (it.price && it.price.iconUrl) || "",
      headline: it.headline || "", detail: it.detail || "", raw: it.raw
    };
  }

  let lastHudPostBody = "";
  function resetHudPostCache() { lastHudPostBody = ""; }
  let lastStateUiSig = "";
  let pendingHiddenUiFlush = false;

  function syncHud() {
    if (!isLocalBridge) return;
    const instInfo = getActiveInstanceSeconds();
    const elapsed = (instInfo.active && instInfo.zone)
      ? fmtSec(instInfo.sec)
      : (state.zoneEnteredAt ? fmtSec((Date.now() - state.zoneEnteredAt) / 1000) : "00:00");
    const primary = getPrimaryZoneAlert();
    const hasItem = state.lastEvaluated && Date.now() < lastItemAlertUntil;
    const gSum = computeGearSummary();
    let effectiveAllocCount = getAllocatedCount();
    if (pobImportState && pobImportState.nodes) {
      effectiveAllocCount = pobImportState.nodes.size;
    } else if (!hasActiveTreeGuide()) {
      effectiveAllocCount = (state.freeformNodeIds || []).length;
    }
    const bodyStr = JSON.stringify({
      zone: state.currentZone || `Lvl ${state.level}`,
      level: state.level,
      zoneTimer: elapsed,
      alertTitle: primary ? primary.title : "",
      alertBody: primary ? primary.body : "",
      itemHeadline: hasItem ? state.lastEvaluated.headline : "",
      itemDetail: hasItem ? state.lastEvaluated.detail : "",
      itemPrice: (hasItem && state.lastEvaluated.price && state.lastEvaluated.price.found)
        ? `${state.lastEvaluated.price.label} (${state.lastEvaluated.price.league})` : "",
      itemColor: hasItem ? state.lastEvaluated.verdictColor : "#38bdf8",
      itemExpiresAt: lastItemAlertUntil,
      weaknessNote: gSum.weaknessNote,
      passiveHint: treeTabMod.getHudDirectiveSnapshot().latestPassiveHint,
      stepPct: treeTabMod.getHudDirectiveSnapshot().latestStepPct,
      stepLabel: treeTabMod.getHudDirectiveSnapshot().latestStepLabel,
      allocatedCount: effectiveAllocCount,
      ascAllocatedCount: state.ascAllocatedCount || 0,
      charName: state.charName || "",
      areaLevel: state.currentAreaLevel,
      zoneDeaths: state.zoneDeaths || 0,
      baseStateRev: lastServerStateRev >= 0 ? lastServerStateRev : undefined,
      gearSummary: gSum,
      lastEvaluatedItem: compactItemForState(state.lastEvaluated)
    });
    if (bodyStr === lastHudPostBody) return;
    lastHudPostBody = bodyStr;
    apiFetch("/api/hud", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: bodyStr
    }).then(r => r.json()).then(res => {
      if (res && res.ok && !res.staleRejected) {
        if (typeof res.stateRev === "number") advanceServerStateRev(res.stateRev);
      } else if (res && res.staleRejected) {
        lastHudPostBody = "";
      }
    }).catch(() => {
      lastHudPostBody = "";
    });
  }

  function renderAll() {
    const chEl = document.getElementById("charLabel");
    if (chEl) chEl.textContent = state.charName || "Auto-Detect";
    const lvEl = document.getElementById("lvlDisplay");
    if (lvEl) lvEl.textContent = `Lv ${state.level}`;
    const zpEl = document.getElementById("zonePill");
    if (zpEl) {
      zpEl.textContent = state.currentZone
        ? `${state.currentZone}${state.currentAreaLevel ? ` · Area ${state.currentAreaLevel}` : ""}`
        : "Waiting for PoE 2…";
    }
    const templeDot = document.getElementById("templeNavLiveDot");
    if (templeDot) {
      const inTempleZone = /atziri'?s?\s+temple|vaal\s+ruins|temple\s+of\s+atziri/i.test(String(state.currentZone || ""));
      templeDot.style.display = inTempleZone ? "inline-block" : "none";
    }
    updateBrandProfileBadge();
    renderTopbarAutomations();
    renderBossBanner();
    renderOverview();
    updateTreeDirective();
    drawTree();
    renderSkillsAndZone();
    renderGear();
    renderTelemetry();
    renderAppUpdaterCard();
    renderPobUpdaterCard();
    renderSplitsAndCoop();
    renderSyncCenter();
    updateCoopArchetypeUi();
  }

  function setTab(name) {
    if (name === "tools") {
      openToolsDrawer(true);
      return;
    }
    const valid = ["overview", "tree", "skills", "gear", "craft", "temple"];
    const prevTab = state.activeTab;
    const resolved = valid.includes(name) ? name : "overview";
    state.activeTab = resolved;
    saveState();
    document.querySelectorAll(".tab-btn").forEach(b => b.setAttribute("aria-selected", String(b.dataset.tab === resolved)));
    valid.forEach(t => {
      const el = document.getElementById(`tab-${t}`);
      if (el) el.classList.toggle("active", t === resolved);
    });
    if (prevTab === "temple" && resolved !== "temple" && templeMod && typeof templeMod.onTabDeactivated === "function") {
      templeMod.onTabDeactivated();
    }
    if (resolved === "overview") { renderOverview(); ensurePobSlotAdvisor(false); }
    if (resolved === "tree") {
      resizeTreeCanvas();
      drawTree();
      ensureAnimLoop();
      renderTreeStats();
      if (treeState.showNodePower) ensurePobNodePower(false);
      if (pobEngineStatus && pobEngineStatus.ready) ensureTreeTopAnoint(false);
    }
    if (resolved === "skills") {
      fetchPobSkills(false);
      renderPobSkillsManager(true);
    }
    if (resolved === "gear") { renderGear(); fetchPriceHistory(false); if (pobEngineStatus && pobEngineStatus.ready) ensurePobBuildDiagnosis(false); }
    if (resolved === "craft") { craftStudioMod.ensureBooted(); }
    if (resolved === "temple") {
      if (templeMod && typeof templeMod.onTabActivated === "function") {
        templeMod.onTabActivated();
      }
    }
  }

  function mergeServerAutoBonuses(stObj) {
    if (!stObj || !Array.isArray(stObj.autoCheckedBonuses)) return false;
    const incomingSet = new Set(stObj.autoCheckedBonuses.filter(Boolean));
    let changed = false;
    for (const existing of Array.from(autoCheckedSet)) {
      if (!incomingSet.has(existing)) {
        autoCheckedSet.delete(existing);
        changed = true;
      }
    }
    for (const bid of incomingSet) {
      if (!autoCheckedSet.has(bid)) {
        autoCheckedSet.add(bid);
        changed = true;
      }
      if (!state.checked[bid]) {
        state.checked[bid] = true;
        changed = true;
      }
    }
    return changed;
  }

  function processLogChunk(text, isBackfill = false) {
    let changed = false;
    for (const raw of text.split(/\r?\n/)) {
      if (!raw) continue;
      const gm = raw.match(/Generating level (\d+) area "([^"]+)"/i);
      if (gm) { state.currentAreaLevel = Number(gm[1]); changed = true; continue; }

      let zoneName = null;
      const em = raw.match(/:\s+You have entered ([^.\r\n]+)\./);
      const lm2 = raw.match(/\[LOADING SCREEN\]\s*\(([^)]+)\)/);
      const sm = raw.match(/\[SCENE\]\s+Set Source \[([^\]]+)\]/);
      if (em) zoneName = em[1].trim();
      else if (lm2 && !/^(login|character|loading|splash|\(null\)|\(unknown\)|act\s*\d+|world\s*map)$/i.test(lm2[1].trim())) zoneName = lm2[1].trim();
      else if (sm && !/^(login|character|loading|splash|\(null\)|\(unknown\)|act\s*\d+|world\s*map)$/i.test(sm[1].trim())) zoneName = sm[1].trim();
      if (zoneName && zoneName !== state.currentZone) {
        state.currentZone = zoneName;
        state.zoneEnteredAt = Date.now();
        state.zoneDeaths = 0;
        changed = true;
        continue;
      }
      const lm = raw.match(/:\s+([^\s:(]+)\s*\(([^)]+)\)\s+is now level (\d+)/i);
      if (lm) {
        const [, who, , nl] = lm;
        const wanted = (state.charName || "").toLowerCase();
        const knownPartners = (liveServerState && liveServerState.coopPartners) ? liveServerState.coopPartners : {};
        const isPartner = !wanted && Object.keys(knownPartners).some(p => p.toLowerCase() === who.toLowerCase());
        if (wanted ? who.toLowerCase() === wanted : !isPartner) {
          if (!state.charName) state.charName = who;
          if (Number(nl) !== state.level) {
            state.level = Number(nl);
            changed = true;
            if (!isBackfill) showToast(`Level ${state.level}! +1 passive point added automatically.`);
          }
        }
      }
    }
    if (changed) { saveState(); renderAll(); syncHud(); }
  }

  // =========================================================================
  // LOCAL BRIDGE CONNECTION & LIVE POLLING
  // =========================================================================
  let fileOffset = 0;
  let bridgeRetryCount = 0;
  async function connectBridge() {
    const inv = getTauriInvoke();
    if (inv) {
      try {
        const port = await inv("get_api_port");
        API_BASE = port ? `http://127.0.0.1:${port}` : "http://127.0.0.1:8765";
      } catch (_) {
        API_BASE = "http://127.0.0.1:8765";
      }
    } else if (/tauri\.localhost/i.test(window.location.href)) {
      API_BASE = "http://127.0.0.1:8765";
    } else if (!/^https?:\/\/(localhost|127\.0\.0\.1)/i.test(window.location.href)) {
      return;
    }
    try {
      const info = await (await apiFetch("/api/status", { cache: "no-store" })).json();
      if (!info || !info.ok) throw new Error("status not ok");
      isLocalBridge = true;
      liveStatusInfo = info;
      if (typeof info.moveMode === "boolean") syncMoveHudBtnUi(info.moveMode);
      if (typeof info.hudMode === "string") syncHudModeUi(info.hudMode);
      renderTopbarAutomations();

      // Load local instant endpoints first (<5ms!) including Active Guide Pack so the Skill Tree & Guide Diff hydrate on frame 1!
      const [treeRes, buildRes, stRes, ovRes, chRes, guidesListRes, activeGuideRes] = await Promise.all([
        apiFetch("/api/tree", { cache: "no-store" }).then(r => r.json()).catch(() => null),
        apiFetch("/api/build", { cache: "no-store" }).then(r => r.json()).catch(() => null),
        apiFetch("/api/state", { cache: "no-store" }).then(r => r.json()).catch(() => null),
        apiFetch("/api/overrides", { cache: "no-store" }).then(r => r.json()).catch(() => null),
        apiFetch("/api/config-health", { cache: "no-store" }).then(r => r.json()).catch(() => null),
        apiFetch("/api/guides", { cache: "no-store" }).then(r => r.json()).catch(() => null),
        apiFetch("/api/guides/active", { cache: "no-store" }).then(r => r.json()).catch(() => null)
      ]);

      // Apply Guide Pack metadata BEFORE tree & PoB import so 20-step Guide Route & Diff work on first render!
      if (guidesListRes && guidesListRes.ok && Array.isArray(guidesListRes.guides)) {
        installedGuidePacks = guidesListRes.guides;
      }
      if (activeGuideRes && activeGuideRes.ok) {
        if (activeGuideRes.guide && activeGuideRes.guide.id) {
          state.buildProfile = activeGuideRes.guide.id === "arc_overdrive_v2_gemling"
            ? "arc_v2"
            : `guide:${activeGuideRes.guide.id}`;
        }
        applyActiveGuidePack(
          activeGuideRes.guide || null,
          Array.isArray(activeGuideRes.targetSkills) ? activeGuideRes.targetSkills : [],
          activeGuideRes.targetBundle || null
        );
      } else {
        renderGuidePackPicker();
      }

      // Fetch live league pricing asynchronously in background (never blocks tree!)
      apiFetch("/api/league", { cache: "no-store" }).then(r => r.json()).then(lgRes => {
        if (lgRes && lgRes.league) {
          if (lgRes.divinePrice > 0) liveDivinePrice = Number(lgRes.divinePrice);
          const lp = document.getElementById("leaguePill");
          if (lp) {
            lp.style.display = "inline-flex";
            lp.innerHTML = `${(window.ARC_ICONS && window.ARC_ICONS.coin) || ""}<span>1 Div = ${Math.round(lgRes.divinePrice)} Ex</span>`;
          }
        }
      }).catch(() => {});

      if (treeRes && treeRes.ok) {
        applyTreeAtlasData(treeRes);
        treeState.atlasReloadGen = Number(info.reloadGen || 0);
      }
      if (buildRes && buildRes.ok) liveBuildData = buildRes;
      if (stRes) {
        liveServerState = stRes;
        if (stRes.character) {
          if (stRes.character.name) state.charName = stRes.character.name;
          if (Number(stRes.character.level) > 0) state.level = Math.max(1, Math.min(100, Math.round(Number(stRes.character.level))));
          // Sync persisted allocatedCount / ascAllocatedCount from server ONLY if local has never been initialized
          if (typeof stRes.character.allocatedCount === "number" && !hasLocalAllocated) {
            const n = Math.max(0, Math.min(getMainTargetCount(), stRes.character.allocatedCount));
            setAllocatedOrderSet(new Set(Array.from({ length: n }, (_, i) => i + 1)));
          }
          if (typeof stRes.character.ascAllocatedCount === "number" && (!hasLocalAscAllocated || (state.ascAllocatedCount === 0 && stRes.character.ascAllocatedCount > 0))) {
            state.ascAllocatedCount = Math.max(0, Math.min(8, stRes.character.ascAllocatedCount));
          }
          if (Array.isArray(stRes.character.allocatedNodeIds) && stRes.character.allocatedNodeIds.length && (!state.freeformNodeIds || !state.freeformNodeIds.length) && !isArcMercBuild()) {
            state.freeformNodeIds = [...new Set(stRes.character.allocatedNodeIds.map(String))];
          }
        }
        if (stRes.location && stRes.location.zone) state.currentZone = stRes.location.zone;
        if (stRes.location && stRes.location.areaLevel) state.currentAreaLevel = stRes.location.areaLevel;
        mergeServerAutoBonuses(stRes);
        if (stRes.pobCalc) pobSheet = stRes.pobCalc;
        lastCustomSkillsSig = JSON.stringify(stRes.customSkills || null);
        if (typeof stRes.stateRev !== "number" && typeof info.stateRev === "number") {
          stRes.stateRev = info.stateRev;
        }
        const hydratedFromServer = hydrateEquippedGearFromServer(stRes, true);
        if (!hydratedFromServer) importRecentLoadout(true);
        if (stRes.pobImport && stRes.pobImport.ok) applyPobImportData(stRes.pobImport);
        if (stRes.targetPobImport && stRes.targetPobImport.ok) applyTargetBuildData(stRes.targetPobImport, false);
        saveState();
      }
      if (typeof info.stateRev === "number") advanceServerStateRev(info.stateRev);
      if (ovRes) {
        const tcEl = document.getElementById("ovTieredCrafting");
        if (tcEl) tcEl.checked = ovRes.tieredAndCrafting !== false;
        const hrEl = document.getElementById("ovHumanRhoa");
        if (hrEl) hrEl.checked = ovRes.humanRhoaV2 === true;
        const xbEl = document.getElementById("ovCrossbows");
        if (xbEl) xbEl.checked = !!ovRes.campaignCrossbows;
        const t4El = document.getElementById("ovEndgameT4");
        if (t4El) t4El.checked = !!ovRes.endgameTier4;
        const brEl = document.getElementById("ovBossRings");
        if (brEl) brEl.checked = !!ovRes.bossResRings;
        const spEl = document.getElementById("ovSpiritGear");
        if (spEl) spEl.checked = !!ovRes.spiritGear;
        const cpEl = document.getElementById("ovCoopPartner");
        if (cpEl) cpEl.checked = !!ovRes.coopPartner;
        if (ovRes.coopArchetype) {
          state.coopArchetype = normalizeCoopArchetypeKey(ovRes.coopArchetype);
          saveState();
        }
        updateCoopArchetypeUi(false);
        const sqEl = document.getElementById("ovSquad");
        if (sqEl) sqEl.checked = !!ovRes.squadWeapons;
        const svEl = document.getElementById("ovSalvage");
        if (svEl) svEl.checked = !!ovRes.campaignSalvage;
        const msb = document.getElementById("medalSafeBadge");
        if (msb) msb.textContent = ovRes.medalDetected ? "Medal.tv Hooks Preserved" : "Medal.tv Safe";
        const ovn = document.getElementById("overridesNotice");
        if (ovn) ovn.textContent = `Editing: ${ovRes.path}`;
      }
      if (chRes && chRes.exists) {
        const chl = document.getElementById("configHealthList");
        if (chl) {
          chl.innerHTML = chRes.checks.map(c =>
            `<div class="subbox" style="display:flex;justify-content:space-between;align-items:center;gap:6px;">
              <div><div style="font-weight:600;">${escHtml(c.label)}</div><div class="dim" style="font-size:11px;">${escHtml(c.key)}=${escHtml(c.current ?? "default")}</div></div>
              <span class="pill ${c.ok ? "pill-green" : "pill-amber"}">${c.ok ? "OK" : "Tweak"}</span>
            </div>`
          ).join("");
        }
      }

      fileOffset = info.size || 0;
      syncWeaponSetsUi(true);
      resizeTreeCanvas();
      if (state.activeTab === "craft") {
        craftStudioMod.ensureBooted();
      }
      if (!treeState.initializedCamera) { focusNextPassiveNode(false); }
      renderAll();
      ensureAnimLoop();
      syncHud();
      pollPobCharacterSheet(true);
      fetchPobUpdateStatus(false);
      pollSyncStatus();
      fetchOAuthStatus(false);
      fetchPobWatcher(false);
      fetchWaystoneProfile();
      fetchRoiSession();
      fetchChatMacros();
      fetchLeaguesList();
      if (liveServerState) maybeHydrateMirroredItem(liveServerState);

      // Periodic /api/sync/status poll (4s — clipboard PoB2 auto-detect & sync center health)
      setInterval(() => {
        if (!document.hidden) pollSyncStatus();
      }, 4000);

      // Stream Client.txt tail
      setInterval(async () => {
        try {
          const d = await (await apiFetch(`/api/tail?offset=${fileOffset}`, { cache: "no-store" })).json();
          if (d.text) processLogChunk(d.text, false);
          if (typeof d.nextOffset === "number") fileOffset = d.nextOffset;
        } catch (_) {}
      }, 1100);

      // Fast FIFO Clipboard poll (450ms — responsive for Ctrl+C with minimal idle wakeups)
      setInterval(async () => {
        try {
          const c = await (await apiFetch("/api/clipboard", { cache: "no-store" })).json();
          if (c && c.changed) {
            const batch = (Array.isArray(c.items) && c.items.length) ? c.items : (c.text ? [c.text] : []);
            for (const raw of batch) {
              if (roiMod.isDumpStageActive()) stageClipboardStackForRoi(raw);
              else if (gearTabMod.isScanMode()) autoEquipFromScan(raw);
              else evaluateItem(raw, true);
            }
          }
        } catch (_) {}
      }, 450);

      // Overlay action queue poll (800ms)
      setInterval(async () => {
        try {
          const a = await (await apiFetch("/api/actions", { cache: "no-store" })).json();
          for (const act of (a && a.actions) || []) {
            if (act.action === "set_scan_mode") {
              setScanModeState(!!act.value);
            } else if (act.action === "set_move_mode") {
              syncMoveHudBtnUi(!!act.value);
            } else if (act.action === "set_hud_mode") {
              syncHudModeUi(act.value || "hidden");
              if (typeof act.moveMode === "boolean") syncMoveHudBtnUi(act.moveMode);
            } else if (act.action === "open_craft_lab") {
              openCraftLabFromHandoff(act.rawText || act.raw || null, act.slotName || null, Number(act.ts || 0));
            } else if (act.action === "open_craft_studio") {
              openCraftStudioWithItem(act.rawText || act.raw || null);
            } else if (act.action === "mark_zone_done") {
              const zl = (state.currentZone || "").toLowerCase();
              const addedIds = [];
              for (const a2 of ACTS) for (const it of a2.items) {
                if (!state.checked[it.id] && (it.matchZones || []).some(mz => zoneMatches(zl, mz))) {
                  state.checked[it.id] = true;
                  addedIds.push(it.id);
                }
              }
              saveState(); renderAll();
              if (addedIds.length > 0 && isLocalBridge) {
                apiFetch("/api/bonuses", {
                  method: "POST",
                  headers: { "Content-Type": "application/json" },
                  body: JSON.stringify({ add: addedIds })
                }).then(r => r.json()).then(res => {
                  if (res && res.ok && typeof res.stateRev === "number") {
                    advanceServerStateRev(res.stateRev);
                    lastHudPostBody = "";
                  }
                }).catch(() => {});
              }
              syncHud();
            }
          }
        } catch (_) {}
      }, 800);

      // Live full state poll (3.5s): skip heavy DOM renders when unchanged or window hidden
      setInterval(async () => {
        try {
          const prevQ = (liveServerState && liveServerState.character) ? Number(liveServerState.character.questPassivePoints || 0) : 0;
          const prevL = state.level;
          const st = await (await apiFetch("/api/state", { cache: "no-store" })).json();
          if (st) {
            liveServerState = st;
            const newL = st.character && st.character.level ? Number(st.character.level) : prevL;
            const newQ = st.character ? Number(st.character.questPassivePoints || 0) : prevQ;
            const newAuto = mergeServerAutoBonuses(st);
            const gearHydrated = hydrateEquippedGearFromServer(st, false);
            const pobImportUpdated = maybeApplyBackgroundPobImport(st);
            const mirroredUpdated = maybeHydrateMirroredItem(st);
            let pobChanged = pobImportUpdated;
            const newPobHash = st.pobCalc ? `${st.pobCalc.level}|${st.pobCalc.allocatedPassives}|${st.pobCalc.metrics && st.pobCalc.metrics.combinedDps}|${st.pobCalc.metrics && st.pobCalc.metrics.totalEhp}|${st.pobCalc.metrics && st.pobCalc.metrics.spirit}` : "";
            const oldPobHash = pobSheet ? `${pobSheet.level}|${pobSheet.allocatedPassives}|${pobSheet.metrics && pobSheet.metrics.combinedDps}|${pobSheet.metrics && pobSheet.metrics.totalEhp}|${pobSheet.metrics && pobSheet.metrics.spirit}` : "";
            if (st.pobCalc && newPobHash !== oldPobHash) {
              pobSheet = st.pobCalc;
              pobChanged = true;
            }
            const nextSkillsSig = JSON.stringify(st.customSkills || null);
            const skillsChanged = lastCustomSkillsSig !== "" && nextSkillsSig !== lastCustomSkillsSig;
            lastCustomSkillsSig = nextSkillsSig;
            if (skillsChanged && !skillsTabMod.isPobSkillsDirty()) {
              fetchPobSkills(true);
            }
            if (newL > 0 && newL !== state.level) state.level = newL;
            if (st.location && st.location.zone && st.location.zone !== state.currentZone) {
              state.currentZone = st.location.zone;
              if (st.location.areaLevel) state.currentAreaLevel = st.location.areaLevel;
            }
            const bossSig = st.bossEncounter
              ? `${st.bossEncounter.name || ""}:${st.bossEncounter.startedAt || ""}:${st.bossEncounter.deaths || 0}`
              : "";
            const stateUiSig = `${newL}|${newQ}|${st.location && st.location.zone}|${newPobHash}|${st.stateRev ?? ""}|${bossSig}|${(st.recentEvents || []).length}|${(st.recentWhispers || []).length}|${!!(st.character && st.character.vendorCheckPending)}`;
            if (newAuto || gearHydrated || newQ !== prevQ || newL !== prevL) {
              saveState();
              syncHud();
              if (document.hidden) { pendingHiddenUiFlush = true; }
              else { renderAll(); }
              if (gearHydrated) {
                invalidatePobCaches();
                refreshActiveCompareIfNeeded();
                pollPobCharacterSheet(false);
              }
              if (newQ > prevQ) showToast(`+${newQ - prevQ} Quest Passive Points detected automatically!`);
            } else if (stateUiSig !== lastStateUiSig || pobChanged || !pobEngineStatus.ready) {
              lastStateUiSig = stateUiSig;
              if (document.hidden) {
                pendingHiddenUiFlush = true;
              } else {
                renderTopbarAutomations();
                renderBossBanner();
                renderOverview();
                updateTreeDirective();
                renderTelemetry();
                renderSplitsAndCoop();
                renderSyncCenter();
              }
              if (pobChanged) {
                invalidatePobCaches();
                pollPobCharacterSheet(false);
              } else if (!pobEngineStatus.ready) {
                pollPobCharacterSheet(false);
              }
            }
          }
        } catch (_) {}
      }, 3500);

      // Periodic /api/status heartbeat (15s) to refresh Client.txt size, lastModifiedUtc & external hot-reloads
      setInterval(async () => {
        try {
          const infoFresh = await (await apiFetch("/api/status", { cache: "no-store" })).json();
          if (infoFresh && infoFresh.ok) {
            const extReload = typeof infoFresh.reloadGen === "number"
              && infoFresh.reloadGen !== Number((pobEngineStatus && pobEngineStatus.reloadGen) || 0);
            liveStatusInfo = infoFresh;
            if (typeof infoFresh.moveMode === "boolean") syncMoveHudBtnUi(infoFresh.moveMode);
            if (typeof infoFresh.hudMode === "string") syncHudModeUi(infoFresh.hudMode);
            if (typeof infoFresh.stateRev === "number" && infoFresh.stateRev >= 0) {
              if (lastServerStateRev < 0) {
                advanceServerStateRev(infoFresh.stateRev);
              } else if (infoFresh.stateRev > lastServerStateRev) {
                const targetRev = infoFresh.stateRev;
                apiFetch("/api/state", { cache: "no-store" }).then(r => r.json()).then(stObj => {
                  if (stObj) {
                    liveServerState = stObj;
                    if (typeof stObj.stateRev !== "number") stObj.stateRev = targetRev;
                    if (stObj.character) {
                      if (stObj.character.name) state.charName = stObj.character.name;
                      if (Number(stObj.character.level) > 0) state.level = Math.max(1, Math.min(100, Math.round(Number(stObj.character.level))));
                      saveState();
                    }
                    const hbGearHydrated = hydrateEquippedGearFromServer(stObj, true);
                    if (stObj.pobCalc) pobSheet = stObj.pobCalc;
                    maybeApplyBackgroundPobImport(stObj);
                    maybeHydrateMirroredItem(stObj);
                    if (hbGearHydrated) refreshActiveCompareIfNeeded();
                    if (!document.hidden) renderAll();
                    else pendingHiddenUiFlush = true;
                  }
                  if (advanceServerStateRev(targetRev)) {
                    lastSyncCompletedAt = Date.now();
                    lastHudPostBody = "";
                  }
                }).catch(() => {});
              }
            }
            if (!document.hidden) {
              renderTopbarAutomations();
              renderTelemetry();
            } else {
              pendingHiddenUiFlush = true;
            }
            if (extReload) {
              pollPobCharacterSheet(false);
              fetchPobUpdateStatus(false);
            }
          }
        } catch (_) {}
      }, 15000);

      setInterval(syncHud, 3000);
    } catch (err) {
      if (bridgeRetryCount < 25) {
        bridgeRetryCount++;
        setTimeout(connectBridge, 450);
      } else {
        const dir = document.getElementById("treeNextDirective");
        if (dir) dir.innerHTML = `<div class="muted">Reconnect error: ${escHtml(String(err || "Engine unreachable"))}</div>`;
      }
    }
  }

  document.addEventListener("visibilitychange", () => {
    if (!document.hidden && pendingHiddenUiFlush) {
      pendingHiddenUiFlush = false;
      renderAll();
    }
  });

  // 1-second UI tick for instance timer, town ratio & boss banner expiration
  setInterval(() => {
    if (state.currentZone) {
      if (isTownZone(state.currentZone)) state.townSeconds = (state.townSeconds || 0) + 1;
      else state.combatSeconds = (state.combatSeconds || 0) + 1;
    }
    if (!document.hidden) {
      updateInstanceTimerDisplay();
      renderBossBanner();
    }
  }, 1000);

  // =========================================================================
  // GLOBAL KEYBOARD SHORTCUTS (v6.0: 1–4 tabs, 5 or , Tools drawer, /, C, F, Esc)
  // =========================================================================
  window.addEventListener("keydown", (e) => {
    const tag = (e.target && e.target.tagName) ? e.target.tagName.toUpperCase() : "";
    const inEditable = tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || (e.target && e.target.isContentEditable);
    if (e.ctrlKey || e.metaKey || e.altKey) return;

    if (e.key === "Escape") {
      if (starterBrowserMod.isOpen()) { closeStarterBrowser(); return; }
      if (buildNotesModalOpen) { closeBuildNotesModal(); return; }
      if (toolsDrawerOpen) { openToolsDrawer(false); return; }
      if (economyMod.isOpen()) { openEconomyPopover(false); return; }
      if (syncCenterOpen) { openSyncCenter(false); return; }
      if (pobConfigOpen) { pobConfigOpen = false; renderPobConfigBar(); return; }
      if (state.activeTab === "skills" && skillsTabMod.handleEscapeSearch()) {
        return;
      }
      treeTabMod.handleEscapeSearch();
      const bBan = document.getElementById("bossBanner");
      if (bBan && bBan.style.display === "block") {
        const bClose = document.getElementById("bossBannerClose");
        if (bClose) bClose.click();
      }
      return;
    }
    if (inEditable) return;
    if (state.activeTab === "craft" && craftStudioMod.handleKeydown(e)) return;

    if (e.key === "1") setTab("overview");
    else if (e.key === "2") setTab("tree");
    else if (e.key === "3") setTab("skills");
    else if (e.key === "4") setTab("gear");
    else if (e.key === "5") setTab("craft");
    else if (e.key === "6") setTab("temple");
    else if (e.key === ",") {
      e.preventDefault();
      openToolsDrawer(!toolsDrawerOpen);
    } else if (e.key === "/") {
      e.preventDefault();
      if (state.activeTab === "skills") {
        const skSearch = document.getElementById("skillsSearchInput");
        if (skSearch) { skSearch.focus(); skSearch.select(); }
      } else {
        if (state.activeTab !== "tree") setTab("tree");
        treeTabMod.focusSearch();
      }
    } else if ((e.key === "c" || e.key === "C") && state.activeTab === "tree") {
      e.preventDefault();
      focusNextPassiveNode(true);
    } else if ((e.key === "f" || e.key === "F") && state.activeTab === "tree") {
      e.preventDefault();
      fitBuildNodes(true);
    }
  });

  // =========================================================================
  // WIRE UI CONTROLS (v6.0)
  // =========================================================================
  document.querySelectorAll(".tab-btn").forEach(b => { b.onclick = () => setTab(b.dataset.tab); });

  // Outside click closes popovers cleanly
  document.addEventListener("click", (ev) => {
    const t = ev.target;
    if (syncCenterOpen) {
      const pop = document.getElementById("syncCenterPopover");
      const btn = document.getElementById("syncCenterBtn");
      if (pop && !pop.contains(t) && (!btn || !btn.contains(t))) {
        openSyncCenter(false);
      }
    }
    if (economyMod.isOpen()) {
      const pop = document.getElementById("economyPopover");
      const btn = document.getElementById("leaguePill");
      if (pop && !pop.contains(t) && (!btn || !btn.contains(t))) {
        openEconomyPopover(false);
      }
    }
    if (pobConfigOpen) {
      const pop = document.getElementById("pobConfigPopover");
      const btn = document.getElementById("pobConfigToggleBtn");
      if (pop && !pop.contains(t) && (!btn || !btn.contains(t))) {
        pobConfigOpen = false;
        renderPobConfigBar();
      }
    }
  });

  // Sync Center & Tools Drawer Controls
  const syncCenterBtn = document.getElementById("syncCenterBtn");
  if (syncCenterBtn) syncCenterBtn.onclick = (ev) => { ev.stopPropagation(); openSyncCenter(!syncCenterOpen); };
  const closeSyncCenterBtn = document.getElementById("closeSyncCenterBtn");
  if (closeSyncCenterBtn) closeSyncCenterBtn.onclick = () => openSyncCenter(false);
  const syncQuickSetupBtn = document.getElementById("syncQuickSetupBtn");
  if (syncQuickSetupBtn) syncQuickSetupBtn.onclick = () => reopenOnboardingWizard();
  const syncBrowseStartersBtn = document.getElementById("syncBrowseStartersBtn");
  if (syncBrowseStartersBtn) syncBrowseStartersBtn.onclick = () => openStarterBrowser({ className: hasLoadedCharacter() ? getActiveClassLabel() : (state.onboardingClass || "All") });

  const syncPickLogBtn = document.getElementById("syncPickClientLogBtn");
  if (syncPickLogBtn) syncPickLogBtn.onclick = () => pickClientLogFlow();
  const syncRefPobBtn = document.getElementById("syncRefreshPobBtn");
  if (syncRefPobBtn) syncRefPobBtn.onclick = () => { pollPobCharacterSheet(true); showToast("Refreshing PoB2 character calculation…"); };
  const syncTogScanBtn = document.getElementById("syncToggleScanBtn");
  if (syncTogScanBtn) syncTogScanBtn.onclick = () => { const tb = document.getElementById("toggleScanModeBtn"); if (tb) tb.click(); };
  const syncImpRecBtn = document.getElementById("syncImportRecentBtn");
  if (syncImpRecBtn) syncImpRecBtn.onclick = () => { const ib = document.getElementById("importRecentGearBtn"); if (ib) ib.click(); };

  const pobWatchTog = document.getElementById("pobWatcherToggle");
  if (pobWatchTog) {
    pobWatchTog.onchange = async () => {
      if (!isLocalBridge) return;
      try {
        const res = await (await apiFetch("/api/pob/watcher", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ enabled: pobWatchTog.checked })
        })).json();
        if (res) pobWatcherData = res;
        renderPobWatcher();
        showToast(pobWatchTog.checked ? "Local PoB2 XML Auto-Watch ON" : "Local PoB2 XML Auto-Watch paused");
      } catch (_) {}
    };
  }
  const refWatchBtn = document.getElementById("refreshWatcherBtn");
  if (refWatchBtn) refWatchBtn.onclick = () => fetchPobWatcher(true);

  const clipImpBtn = document.getElementById("pobClipImportBtn");
  if (clipImpBtn) {
    clipImpBtn.onclick = async () => {
      if (!activeClipCandidate || !activeClipCandidate.code) return;
      const cand = activeClipCandidate;
      if (!cand.fromDrop) {
        dismissedClipCandidate = cand.code;
        apiFetch("/api/clipboard-pob/dismiss", { method: "POST" }).catch(() => {});
      }
      activeClipCandidate = null;
      renderPobClipBanner();
      await importBuildPayload(cand.code, cand.source || "Clipboard PoB2 Build");
    };
  }
  const clipTargetBtn = document.getElementById("pobClipTargetBtn");
  if (clipTargetBtn) {
    clipTargetBtn.onclick = async () => {
      if (!activeClipCandidate || !activeClipCandidate.code) return;
      const cand = activeClipCandidate;
      if (!cand.fromDrop) {
        dismissedClipCandidate = cand.code;
        apiFetch("/api/clipboard-pob/dismiss", { method: "POST" }).catch(() => {});
      }
      activeClipCandidate = null;
      renderPobClipBanner();
      await submitTargetBuild(cand.code);
      if (syncCenterOpen) renderSyncCenter();
    };
  }
  const clipDisBtn = document.getElementById("pobClipDismissBtn");
  if (clipDisBtn) {
    clipDisBtn.onclick = () => {
      const cand = activeClipCandidate;
      if (cand && !cand.fromDrop) {
        if (cand.code) dismissedClipCandidate = cand.code;
        apiFetch("/api/clipboard-pob/dismiss", { method: "POST" }).catch(() => {});
      }
      activeClipCandidate = null;
      renderPobClipBanner();
    };
  }

  const toolsBtn = document.getElementById("toolsDrawerBtn");
  if (toolsBtn) toolsBtn.onclick = () => openToolsDrawer(!toolsDrawerOpen);
  const closeToolsBtn = document.getElementById("closeToolsDrawerBtn");
  if (closeToolsBtn) closeToolsBtn.onclick = () => openToolsDrawer(false);
  const toolsBackdrop = document.getElementById("toolsDrawerBackdrop");
  if (toolsBackdrop) toolsBackdrop.onclick = () => openToolsDrawer(false);
  const toolsTabs = document.getElementById("toolsDrawerTabs");
  if (toolsTabs) {
    toolsTabs.querySelectorAll("[data-tools-tab]").forEach(b => {
      b.onclick = () => setToolsDrawerTab(b.dataset.toolsTab);
    });
  }
  const coopArchSel = document.getElementById("ovCoopArchetype");
  if (coopArchSel) {
    coopArchSel.onchange = () => {
      updateCoopArchetypeUi(true);
      saveState();
    };
  }


  const vendorBtnEl = document.getElementById("vendorRefreshBtn");
  if (vendorBtnEl) {
    vendorBtnEl.onclick = async () => {
      if (liveServerState && liveServerState.character) liveServerState.character.vendorCheckPending = false;
      renderTopbarAutomations();
      const wsVendor = waystoneMod.getVendorRegexPart1();
      const rx = getClassAwareVendorRegex();
      const safe50Rx = (wsVendor && wsVendor.length <= 50) ? wsVendor : rx.str;
      if (isLocalBridge) {
        try {
          const r = await apiFetch("/api/action", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ action: "copy_vendor_regex" })
          }).then(res => res.json()).catch(() => null);
          if (r && typeof r.text === "string" && r.text.length > 0 && r.text.length <= 50) {
            showToast(`Copied ${r.name || rx.label} (${r.text.length}/50 chars)!`);
            return;
          }
        } catch (_) {}
      }
      copyText(safe50Rx, `Copied ${rx.label} (${safe50Rx.length}/50 chars)!`);
    };
  }

  const bossCloseBtn = document.getElementById("bossBannerClose");
  if (bossCloseBtn) {
    bossCloseBtn.onclick = () => {
      const boss = liveServerState && liveServerState.bossEncounter;
      if (boss) dismissedBossKey = `${boss.name}|${boss.startedAt || ""}`;
      const bEl = document.getElementById("bossBanner");
      if (bEl) bEl.style.display = "none";
    };
  }

  const rescanBtn = document.getElementById("rescanNowBtn");
  if (rescanBtn) {
    rescanBtn.onclick = async () => {
      if (!isLocalBridge) { showToast("Waiting for local companion engine..."); return; }
      rescanBtn.classList.add("spinning");
      rescanBtn.disabled = true;
      try {
        const r = await (await apiFetch("/api/rescan", { method: "POST", cache: "no-store" })).json();
        if (r && r.ok) {
          if (r.status) {
            liveStatusInfo = r.status;
            if (typeof r.status.moveMode === "boolean") syncMoveHudBtnUi(r.status.moveMode);
          }
          if (r.build && r.build.ok) liveBuildData = r.build;
          if (r.state) {
            liveServerState = r.state;
            if (r.state.character) {
              if (r.state.character.name) state.charName = r.state.character.name;
              if (Number(r.state.character.level) > 0) state.level = Math.max(1, Math.min(100, Math.round(Number(r.state.character.level))));
            }
            if (r.state.location && r.state.location.zone) state.currentZone = r.state.location.zone;
            if (r.state.location && r.state.location.areaLevel) state.currentAreaLevel = r.state.location.areaLevel;
            mergeServerAutoBonuses(r.state);
            if (r.state.pobCalc) pobSheet = r.state.pobCalc;
            if (r.state.pobImport && r.state.pobImport.ok) applyPobImportData(r.state.pobImport);
            if (r.status && typeof r.status.stateRev === "number" && typeof r.state.stateRev !== "number") {
              r.state.stateRev = r.status.stateRev;
            }
            if (!hydrateEquippedGearFromServer(r.state, true)) importRecentLoadout(true);
          }
          if (r.status && typeof r.status.stateRev === "number") advanceServerStateRev(r.status.stateRev);
          if (r.status && typeof r.status.size === "number") fileOffset = r.status.size;
          saveState();
          renderAll();
          syncHud();
          schedulePobResync(160);
          const pts = getTotalEarnedPoints().total;
          showToast(`Synced! Lv ${state.level} · ${pts} pts · ${state.currentZone || "Ready"}`);
        } else {
          showToast("Sync failed — check companion status.");
        }
      } catch (_) {
        showToast("Could not reach local companion.");
      } finally {
        rescanBtn.classList.remove("spinning");
        rescanBtn.disabled = false;
      }
    };
  }

  const toggleHudBtn = document.getElementById("toggleHudBtn");
  if (toggleHudBtn) {
    toggleHudBtn.onclick = async () => {
      if (!isLocalBridge) { showToast("Waiting for local companion engine..."); return; }
      const targetMode = hudMode === "hidden" ? "expanded" : "hidden";
      try {
        const r = await (await apiFetch("/api/action", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ action: "set_hud_mode", value: targetMode })
        })).json();
        if (r && r.ok) {
          syncHudModeUi(r.hudMode || targetMode);
          if (typeof r.moveMode === "boolean") syncMoveHudBtnUi(r.moveMode);
          showToast(targetMode === "hidden"
            ? "In-game HUD overlay turned OFF (saved)."
            : "In-game HUD overlay turned ON (visible in PoE 2).");
        }
      } catch (_) {}
    };
  }

  const moveHudBtn = document.getElementById("moveHudBtn");
  if (moveHudBtn) {
    moveHudBtn.onclick = async () => {
      if (!isLocalBridge) { showToast("Waiting for local companion engine..."); return; }
      try {
        const inv = getTauriInvoke();
        if (inv) {
          syncMoveHudBtnUi(await inv("toggle_move_hud"));
        } else {
          const r = await (await apiFetch("/api/action", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ action: "toggle_move_mode" })
          })).json();
          syncMoveHudBtnUi(r && r.moveMode);
        }
        showToast(hudMoveMode
          ? "Overlay unlocked — drag it anywhere, then press F11 or click Lock HUD."
          : "Overlay locked & position saved.");
      } catch (_) {}
    };
  }


  async function exportCurrentBuildToPob(btn) {
    if (!btn) return;
    btn.disabled = true;
    const orig = btn.textContent;
    btn.textContent = "Exporting…";
    try {
      if (isLocalBridge && pobEngineStatus.ready) {
        try {
          const res = await (await apiFetch("/api/calc/export-pob", { method: "POST" })).json();
          if (res && res.ok && res.shareCode) {
            copyText(res.shareCode, "Copied full Path of Building 2 Share Code (Tree + Skills + Gear + Config)!");
            return;
          }
        } catch (_) {}
      }
      const eff = getEffectiveGearMap();
      const blocks = [];
      for (const k of Object.keys(eff)) {
        const it = eff[k];
        if (it && it.raw) blocks.push(it.raw.trim());
      }
      if (!blocks.length) { showToast("No equipped gear scanned yet — press F6 in PoE 2 first!"); return; }
      copyText(blocks.join("\n\n"), `Copied ${blocks.length} items for Path of Building 2!`);
    } finally {
      btn.disabled = false;
      btn.textContent = orig;
    }
  }

  const importPobBtn = document.getElementById("importPobBtn");
  if (importPobBtn) {
    importPobBtn.onclick = async () => {
      const inp = document.getElementById("pobCodeInput");
      const code = (inp ? inp.value : "").trim();
      if (!code) { showToast("Paste a PoB2 link, share code, XML, or GGG character JSON first."); return; }
      importPobBtn.disabled = true;
      importPobBtn.textContent = "Updating…";
      try {
        await importBuildPayload(code, "My Character");
      } finally {
        importPobBtn.disabled = false;
        importPobBtn.textContent = "Update My Character";
      }
    };
  }

  const setTargetFromSyncBtn = document.getElementById("setTargetFromSyncBtn");
  if (setTargetFromSyncBtn) {
    setTargetFromSyncBtn.onclick = async () => {
      const inp = document.getElementById("pobCodeInput");
      const code = (inp ? inp.value : "").trim();
      if (!code) { showToast("Paste a PoB2 link, share code, or .guide.json to follow as a Target Build."); return; }
      setTargetFromSyncBtn.disabled = true;
      setTargetFromSyncBtn.textContent = "Setting Target…";
      try {
        await submitTargetBuild(code);
        renderSyncCenter();
      } finally {
        setTargetFromSyncBtn.disabled = false;
        setTargetFromSyncBtn.textContent = "Set as Target Build";
      }
    };
  }

  const clearPobBtn = document.getElementById("clearPobDiffBtn");
  if (clearPobBtn) {
    clearPobBtn.onclick = (e) => {
      confirmTwice(e.currentTarget, "Clear My Build", () => clearMyPobImport());
    };
  }

  const exportPobBtn = document.getElementById("exportPobGearBtn");
  if (exportPobBtn) exportPobBtn.onclick = (e) => exportCurrentBuildToPob(e.currentTarget);

  const saveOverridesBtn = document.getElementById("saveOverridesBtn");
  if (saveOverridesBtn) {
    saveOverridesBtn.onclick = async (e) => {
      const btn = e.currentTarget;
      btn.disabled = true;
      const orig = btn.textContent;
      btn.textContent = "Saving…";
      const body = {
        tieredAndCrafting: document.getElementById("ovTieredCrafting") ? document.getElementById("ovTieredCrafting").checked : true,
        humanRhoaV2: document.getElementById("ovHumanRhoa") ? document.getElementById("ovHumanRhoa").checked : false,
        campaignCrossbows: document.getElementById("ovCrossbows") ? document.getElementById("ovCrossbows").checked : false,
        endgameTier4: document.getElementById("ovEndgameT4") ? document.getElementById("ovEndgameT4").checked : false,
        bossResRings: document.getElementById("ovBossRings") ? document.getElementById("ovBossRings").checked : false,
        spiritGear: document.getElementById("ovSpiritGear") ? document.getElementById("ovSpiritGear").checked : false,
        coopPartner: document.getElementById("ovCoopPartner") ? document.getElementById("ovCoopPartner").checked : false,
        coopArchetype: (() => {
          const norm = normalizeCoopArchetypeKey((document.getElementById("ovCoopArchetype") && document.getElementById("ovCoopArchetype").value) || state.coopArchetype);
          return norm === "crossbow_merc" ? "crossbow" : norm;
        })(),
        squadWeapons: document.getElementById("ovSquad") ? document.getElementById("ovSquad").checked : false,
        campaignSalvage: document.getElementById("ovSalvage") ? document.getElementById("ovSalvage").checked : false
      };
      try {
        const r = await (await apiFetch("/api/overrides", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) })).json();
        if (r && r.ok === true) showToast("Saved (Medal-safe)! Reload filter in PoE 2.");
        else showToast((r && r.error) || "Could not save loot filter overrides — check Documents/OneDrive write permissions.");
      } catch (err) {
        showToast(`Failed to save overrides: ${err}`);
      } finally {
        btn.disabled = false;
        btn.textContent = orig;
      }
    };
  }

  async function pickClientLogFlow() {
    if (!isLocalBridge) { showToast("Waiting for local companion engine..."); return; }
    try {
      const r = await (await apiFetch("/api/pick-client-log", { method: "POST" })).json();
      if (r && r.ok) {
        showToast(`Connected Client.txt: ${r.path}`);
        const rs = document.getElementById("rescanNowBtn");
        if (rs) rs.click();
      }
    } catch (_) { showToast("Could not open file picker."); }
  }
  const pickLogBtn = document.getElementById("pickClientLogBtn");
  if (pickLogBtn) pickLogBtn.onclick = pickClientLogFlow;
  const locateLogPill = document.getElementById("locateClientLogPill");
  if (locateLogPill) locateLogPill.onclick = pickClientLogFlow;
  const openDocsBtn = document.getElementById("openDocsFolderBtn");
  if (openDocsBtn) {
    openDocsBtn.onclick = () => {
      if (!isLocalBridge) return;
      apiFetch("/api/open-docs-folder", { method: "POST" }).catch(() => {});
    };
  }

  const backupCfgBtn = document.getElementById("backupConfigBtn");
  if (backupCfgBtn) {
    backupCfgBtn.onclick = async (e) => {
      const btn = e.currentTarget;
      btn.disabled = true;
      const orig = btn.textContent;
      btn.textContent = "Backing up…";
      try {
        const r = await (await apiFetch("/api/backup-config", { method: "POST" })).json();
        showToast(r.ok ? "INI backup saved" : (r.error || "Backup failed"));
      } catch (err) {
        showToast(`INI backup failed: ${err}`);
      } finally {
        btn.disabled = false;
        btn.textContent = orig;
      }
    };
  }

  const ci = document.getElementById("charNameInput");
  if (ci) {
    ci.value = state.charName || "";
    ci.onchange = () => { state.charName = ci.value.trim(); saveState(); renderAll(); syncHud(); };
  }

  // Re-hydrate stored gear (incl. multi-class dynamic slots!) & lastEvaluated with latest PoE 2 parser
  for (const k of Object.keys(state.equippedGear || {})) {
    const it = state.equippedGear[k];
    if (it && it.raw) {
      const fresh = parsePoE2Item(it.raw);
      if (fresh) {
        fresh.price = it.price || null;
        if (it.iconUrl) fresh.iconUrl = it.iconUrl;
        if (it._fromPobImport) fresh._fromPobImport = true;
        state.equippedGear[k] = fresh;
        if (k === "Weapon") state.equippedXbow = fresh;
      }
    }
  }
  if (state.lastEvaluated && state.lastEvaluated.raw) {
    const freshLast = parsePoE2Item(state.lastEvaluated.raw);
    if (freshLast) {
      freshLast.headline = state.lastEvaluated.headline || freshLast.displayName;
      freshLast.detail = state.lastEvaluated.detail || "";
      freshLast.verdictColor = state.lastEvaluated.verdictColor || "var(--text)";
      freshLast.advisorNote = state.lastEvaluated.advisorNote || "";
      freshLast.price = state.lastEvaluated.price || null;
      if (state.lastEvaluated.iconUrl) freshLast.iconUrl = state.lastEvaluated.iconUrl;
      state.lastEvaluated = freshLast;
    }
  }

  // Inject Omen Astrolabe SVG crest, backdrop, icons & engraved dividers + Zero Gaming FPS Loss Pause!
  const omenIcons = window.ICONS || window.ARC_ICONS;
  const astrolabeBgEl = document.getElementById("omenAstrolabeBg");
  if (astrolabeBgEl) {
    astrolabeBgEl.innerHTML = (omenIcons && typeof omenIcons.astrolabeBackdrop === "function")
      ? omenIcons.astrolabeBackdrop()
      : `<svg class="omen-astrolabe-svg" viewBox="0 0 1200 1200" fill="none" aria-hidden="true"><g class="omen-astrolabe-wheel"><circle cx="600" cy="600" r="548" stroke="#c8a86b" stroke-opacity="0.24" stroke-width="0.95"/><circle cx="600" cy="600" r="344" stroke="#c8a86b" stroke-opacity="0.18" stroke-width="0.75" stroke-dasharray="1 24"/></g></svg>`;
  }
  function setBackdropPaused(paused) {
    const isPaused = Boolean(paused);
    if (astrolabeBgEl) astrolabeBgEl.classList.toggle("omen-bg-paused", isPaused);
    if (document.body) document.body.classList.toggle("omen-bg-paused", isPaused);
  }
  document.addEventListener("visibilitychange", () => setBackdropPaused(document.hidden));
  window.addEventListener("blur", () => setBackdropPaused(true));
  window.addEventListener("focus", () => setBackdropPaused(document.hidden));
  setBackdropPaused(document.hidden || (typeof document.hasFocus === "function" && !document.hasFocus()));

  if (omenIcons) {
    const bc = document.getElementById("brandCrestSlot");
    if (bc) bc.innerHTML = omenIcons.crest;
    const si = document.getElementById("syncSpinIcon");
    if (si) si.innerHTML = omenIcons.sync;
    const d2 = document.getElementById("divRouteSlot");
    if (d2) d2.innerHTML = omenIcons.divider;
  }

  // Wire Omen v7.0 Controls: Economy Popover, ROI Ledger, Community Guide Packs, Filter Checkbox Guards, & Craft Lab Handoff
  const leaguePillBtn = document.getElementById("leaguePill");
  if (leaguePillBtn) leaguePillBtn.onclick = (ev) => { ev.stopPropagation(); openEconomyPopover(!economyMod.isOpen()); };
  const closeEconBtn = document.getElementById("closeEconomyPopoverBtn");
  if (closeEconBtn) closeEconBtn.onclick = () => openEconomyPopover(false);
  const econRefBtn = document.getElementById("econRefreshBtn");
  if (econRefBtn) econRefBtn.onclick = () => fetchEconomyRates(economyMod.getActiveCat(), true);
  const leagueOverrideSel = document.getElementById("leagueOverrideSelect");
  if (leagueOverrideSel) {
    leagueOverrideSel.onchange = () => switchLeagueOverride(leagueOverrideSel.value);
  }
  const econTabsEl = document.getElementById("econCategoryTabs");
  if (econTabsEl) {
    econTabsEl.querySelectorAll("[data-econ-cat]").forEach(b => {
      b.onclick = () => {
        economyMod.setActiveCat(b.dataset.econCat || "currency");
        fetchEconomyRates(economyMod.getActiveCat(), false);
      };
    });
  }
  const diagEconDet = document.getElementById("diagEconomyDetails");
  if (diagEconDet) {
    diagEconDet.addEventListener("toggle", () => {
      if (diagEconDet.open) fetchEconomyRates(economyMod.getActiveCat(), false);
    });
  }
  const roiRefBtn = document.getElementById("roiRefreshBtn");
  if (roiRefBtn) roiRefBtn.onclick = () => fetchRoiSession();
  const roiRstBtn = document.getElementById("roiResetSessionBtn");
  if (roiRstBtn) {
    roiRstBtn.onclick = (ev) => confirmTwice(ev.currentTarget, "Reset Session", async () => {
      const res = await apiFetch("/api/roi/reset-session", { method: "POST" }).then(r => r.json()).catch(() => null);
      if (res && res.ok && res.summary) {
        roiMod.applySessionSummary(res.summary);
        renderRoiLedger();
        if (state.activeTab === "overview") renderOverview();
        showToast("Session ROI ledger reset!");
      }
    });
  }

  // Community Guide Pack Picker Controls
  const gpSel = document.getElementById("guidePackSelect");
  if (gpSel) {
    gpSel.onchange = async () => {
      const id = gpSel.value || "";
      const res = await apiFetch("/api/guides/select", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id: id || null })
      }).then(r => r.json()).catch(() => null);
      if (res && res.ok) {
        if (typeof res.stateRev === "number") advanceServerStateRev(res.stateRev);
        const srvProfRaw = String(res.activeProfile || "");
        if (srvProfRaw === "arc_v2_merc") state.buildProfile = "arc_v2";
        else if (srvProfRaw === "freeform" || srvProfRaw === "imported" || srvProfRaw.startsWith("guide:")) state.buildProfile = srvProfRaw;
        else if (res.guide && res.guide.id) state.buildProfile = res.guide.id === "arc_overdrive_v2_gemling" ? "arc_v2" : `guide:${res.guide.id}`;
        saveState();
        if (res.guide && hasCustomTargetBuild()) {
          try {
            const clrTgtRes = await apiFetch("/api/pob-target", {
              method: "POST",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({ clear: true })
            }).then(r => r.json()).catch(() => null);
            if (clrTgtRes && typeof clrTgtRes.stateRev === "number") advanceServerStateRev(clrTgtRes.stateRev);
          } catch (_) {}
          applyTargetBuildData(null, false);
        }
        treeState.selectedAscName = "";
        applyActiveGuidePack(
          res.guide || null,
          Array.isArray(res.targetSkills) ? res.targetSkills : [],
          res.targetBundle || null
        );
        await refreshTreeAtlas(false);
        // v8.8.1: Explicitly selecting a Guide Pack in the picker focuses its Ascendancy immediately
        // even when another class is imported as My Character (stale guides still never hijack on import!).
        if (res.guide && res.guide.class && res.guide.class.ascendancy && !isPobImportMatchingActiveGuide()) {
          treeState.selectedAscName = treeTabMod.normalizeAscName(res.guide.class.ascendancy) || String(res.guide.class.ascendancy).trim();
          syncTreeAscSelectUi();
        }
        syncWeaponSetsUi(true);
        fitBuildNodes(true);
        renderAll();
        showToast(res.guide ? `Activated guide pack: ${res.guide.name}` : "Switched to Freeform (no guide pack)");
      }
    };
  }
  const impGpBtn = document.getElementById("importGuidePackBtn");
  const gpFileInp = document.getElementById("guidePackFileInput");
  if (impGpBtn && gpFileInp) {
    impGpBtn.onclick = () => { gpFileInp.value = ""; gpFileInp.click(); };
    gpFileInp.onchange = async () => {
      const f = gpFileInp.files && gpFileInp.files[0];
      if (!f) return;
      try { await importGuidePackJson(await f.text(), f.name); } catch (e) { showToast(`Read failed: ${e}`); }
    };
  }
  const expGpBtn = document.getElementById("exportGuidePackBtn");
  if (expGpBtn) expGpBtn.onclick = () => exportCurrentGuidePack();
  const delGpBtn = document.getElementById("deleteGuidePackBtn");
  if (delGpBtn) {
    delGpBtn.onclick = (ev) => {
      const id = gpSel ? gpSel.value : "";
      if (!id) return;
      confirmTwice(ev.currentTarget, "Delete", async () => {
        const res = await apiFetch(`/api/guides/${encodeURIComponent(id)}`, { method: "DELETE" }).then(r => r.json()).catch(() => null);
        if (res && res.ok) {
          if (typeof res.stateRev === "number") advanceServerStateRev(res.stateRev);
          await fetchGuidePacksList();
          await refreshTreeAtlas(true);
          renderAll();
          showToast(`Deleted guide pack '${id}'`);
        } else {
          showToast((res && res.error) || "Could not delete guide pack");
        }
      });
    };
  }

  // Build Notes Modal Close Controls
  const closeNotesBtn = document.getElementById("closeBuildNotesBtn");
  if (closeNotesBtn) closeNotesBtn.onclick = () => closeBuildNotesModal();
  const notesBackdrop = document.getElementById("buildNotesModalBackdrop");
  if (notesBackdrop) notesBackdrop.onclick = () => closeBuildNotesModal();

  ["ovHumanRhoa", "ovCrossbows"].forEach(fid => {
    const cb = document.getElementById(fid);
    if (cb) cb.addEventListener("change", () => { userManuallyToggledMercFilters = true; });
  });


  // Enable global drag-and-drop (.xml, poe_api_response.json, .build), custom Obsidian & Gold titlebar, PoE 2 art manifests & Recent Price Checks
  initCustomTitlebar();
  loadPoe2ArtManifests();
  setupGlobalDragAndDrop();
  treeTabMod.bindEvents();
  skillsTabMod.bindEvents();
  gearTabMod.bindEvents();

  // Initialize UI (v7.0 default tab: Overview! Also honors ?openCraftLab=1 / #craftlab handoff)
  const qaParams = new URLSearchParams(window.location.search);
  const initialTab = qaParams.get("qaTab");
  const initialAdv = qaParams.get("qaAdvisor");
  const wantCraftLab = qaParams.get("openCraftLab") === "1" || /craftlab/i.test(window.location.hash || "");
  if (initialAdv === "top" || initialAdv === "all" || initialAdv === "slots") state.advisorView = "slots";
  else if (initialAdv === "runes" || initialAdv === "anoints" || initialAdv === "augments") state.advisorView = "augments";
  else if (["market", "uniques"].includes(initialAdv)) state.advisorView = initialAdv;
  if (wantCraftLab) {
    state.inspectorTab = "craft";
    setTab("gear");
  } else if (initialTab === "tools") {
    setTab("overview");
    openToolsDrawer(true);
  } else {
    setTab(["overview", "tree", "skills", "gear", "craft", "temple"].includes(initialTab) ? initialTab : "overview");
  }
  resizeTreeCanvas();
  renderAll();
  connectBridge();
  if (isTauriApp) {
    if (window.__TAURI__ && window.__TAURI__.event && typeof window.__TAURI__.event.listen === "function") {
      window.__TAURI__.event.listen("omen-update-progress", (ev) => {
        if (!ev || !ev.payload) return;
        updatersMod.setAppUpdateProgress(ev.payload);
        renderAppUpdateBanner();
        renderAppUpdaterCard();
      }).catch(() => {});
    }
    setTimeout(() => { checkAppUpdate(true); }, 3500);
    setInterval(() => { checkAppUpdate(true); }, 15 * 60 * 1000);
    window.addEventListener("focus", () => {
      if (Date.now() - updatersMod.getAppUpdateLastCheckedMs() > 10 * 60 * 1000) {
        checkAppUpdate(true);
      }
    });
  }
})();
