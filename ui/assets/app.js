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
    buildProfile: "freeform", coopArchetype: "minion_witch", onboardingDismissed: false,
    charName: "", currentZone: "", currentAreaLevel: null, zoneDeaths: 0,
    allocatedCount: 0, allocatedOrders: null, ascAllocatedCount: 0, freeformNodeIds: [],
    equippedXbow: null, equippedGear: {}, lastEvaluated: null,
    zoneEnteredAt: Date.now(), townSeconds: 0, combatSeconds: 0, recentRuns: []
  };
  if (rawSaved && typeof rawSaved === "object") state = { ...state, ...rawSaved };
  if (!Array.isArray(state.freeformNodeIds)) state.freeformNodeIds = [];
  state.freeformNodeIds = [...new Set(state.freeformNodeIds.map(String).filter(Boolean))];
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
    state: { get: () => state },
    isLocalBridge: { get: () => isLocalBridge },
    isTauriApp: { get: () => isTauriApp },
    API_BASE: { get: () => API_BASE },
    COOP_ARCHETYPES: { get: () => COOP_ARCHETYPES },
    liveDivinePrice: { get: () => liveDivinePrice, set: (v) => { liveDivinePrice = v; } },
    pobEngineStatus: { get: () => pobEngineStatus },
    pobSheet: { get: () => pobSheet, set: (v) => { pobSheet = v; } },
    liveServerState: { get: () => liveServerState, set: (v) => { liveServerState = v; } },
    liveStatusInfo: { get: () => liveStatusInfo },
    liveTreeData: { get: () => liveTreeData },
    liveBuildData: { get: () => liveBuildData },
    targetBuildState: { get: () => targetBuildState },
    activeGuidePack: { get: () => activeGuidePack },
    pobInspectorLiveListings: { get: () => pobInspectorLiveListings },
    pobImportState: { get: () => pobImportState },
    selectedPaperdollSlot: { get: () => selectedPaperdollSlot },
    selectedBuildSlot: { get: () => selectedBuildSlot, set: (v) => { selectedBuildSlot = v; } },
    syncCenterOpen: { get: () => syncCenterOpen },
    toolsDrawerOpen: { get: () => toolsDrawerOpen },
    pobConfigOpen: { get: () => pobConfigOpen, set: (v) => { pobConfigOpen = v; } },
    apiFetch: { get: () => apiFetch },
    getTauriInvoke: { get: () => getTauriInvoke },
    openExternalUrl: { get: () => openExternalUrl },
    saveState: { get: () => saveState },
    escHtml: { get: () => escHtml },
    ico: { get: () => ico },
    showToast: { get: () => showToast },
    copyText: { get: () => copyText },
    confirmTwice: { get: () => confirmTwice },
    fmtPobPct: { get: () => fmtPobPct },
    formatExDivPrice: { get: () => formatExDivPrice },
    fmtSec: { get: () => fmtSec },
    shortTime: { get: () => shortTime },
    renderSkeletonRows: { get: () => renderSkeletonRows },
    gemColorOrbClass: { get: () => gemColorOrbClass },
    renderEmotionChipHtml: { get: () => renderEmotionChipHtml },
    formatSafeGuideText: { get: () => formatSafeGuideText },
    formatPoE2BuildText: { get: () => formatPoE2BuildText },
    isArcMercBuild: { get: () => isArcMercBuild },
    getActiveClassLabel: { get: () => getActiveClassLabel },
    getEffectiveGearMap: { get: () => getEffectiveGearMap },
    toPobSlotName: { get: () => toPobSlotName },
    computeGearSummary: { get: () => computeGearSummary },
    invalidatePobCaches: { get: () => invalidatePobCaches },
    pollPobCharacterSheet: { get: () => pollPobCharacterSheet },
    refreshTreeAtlas: { get: () => refreshTreeAtlas },
    renderPobSkillsManager: { get: () => renderPobSkillsManager },
    renderAll: { get: () => renderAll },
    renderGear: { get: () => renderGear },
    renderOverview: { get: () => renderOverview },
    renderUpgradeAdvisor: { get: () => renderUpgradeAdvisor },
    setTab: { get: () => setTab },
    syncHud: { get: () => syncHud },
    openSyncCenter: { get: () => openSyncCenter },
    openToolsDrawer: { get: () => openToolsDrawer },
    renderPobConfigBar: { get: () => renderPobConfigBar },
    renderSkillGemArt: { get: () => renderSkillGemArt },
    resolveSkillMedallionVisual: { get: () => resolveSkillMedallionVisual },
    renderArtThumbFrame: { get: () => renderArtThumbFrame },
    resolveRealItemArtUrl: { get: () => resolveRealItemArtUrl },
    parsePoE2Item: { get: () => parsePoE2Item },
    getActiveTargetIntel: { get: () => getActiveTargetIntel },
    selectTargetStage: { get: () => selectTargetStage },
    selectCharacterStage: { get: () => selectCharacterStage },
    applyTargetBuildData: { get: () => applyTargetBuildData },
    applyPobImportData: { get: () => applyPobImportData },
    applyActiveGuidePack: { get: () => applyActiveGuidePack },
    fetchGuidePacksList: { get: () => fetchGuidePacksList },
    fetchPobSkills: { get: () => fetchPobSkills },
    hydrateEquippedGearFromServer: { get: () => hydrateEquippedGearFromServer },
    maybeApplyBackgroundPobImport: { get: () => maybeApplyBackgroundPobImport },
    advanceServerStateRev: { get: () => advanceServerStateRev },
    importBuildPayload: { get: () => importBuildPayload },
    fitBuildNodes: { get: () => fitBuildNodes },
    openBuildNotesModal: { get: () => openBuildNotesModal },
    openStarterBrowser: { get: () => openStarterBrowser },
    reopenOnboardingWizard: { get: () => reopenOnboardingWizard },
    hasCustomTargetBuild: { get: () => hasCustomTargetBuild },
    updateBrandProfileBadge: { get: () => updateBrandProfileBadge },
    renderSyncCenter: { get: () => renderSyncCenter }
  });

  const artMod = window.OmenModules.createArtEngine(omenCtx);
  const itemParserMod = window.OmenModules.createItemParser(omenCtx);
  const updatersMod = window.OmenModules.createUpdaters(omenCtx);
  const craftLabMod = window.OmenModules.createCraftLab(omenCtx);
  const waystoneMod = window.OmenModules.createToolsWaystone(omenCtx);
  const economyMod = window.OmenModules.createToolsEconomy(omenCtx);
  const roiMod = window.OmenModules.createToolsRoi(omenCtx);
  const macrosMod = window.OmenModules.createToolsMacros(omenCtx);
  const stageSwitcherMod = window.OmenModules.stageSwitcher;
  const starterBrowserMod = window.OmenModules.createStarterBrowser(omenCtx);
  const onboardingWizardMod = window.OmenModules.createOnboardingWizard(omenCtx);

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

  let recentPriceHistory = [];
  let recentPriceHistoryLoading = false;
  let recentPriceHistoryLastFetchMs = 0;

  function formatRelativeAgeMs(tsRaw) {
    const n = Number(tsRaw || 0);
    if (!Number.isFinite(n) || n <= 0) return "";
    const ms = n < 1e12 ? n * 1000 : n;
    const diffSec = Math.max(0, Math.round((Date.now() - ms) / 1000));
    if (diffSec < 60) return `${diffSec}s ago`;
    if (diffSec < 3600) return `${Math.floor(diffSec / 60)}m ago`;
    if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}h ago`;
    return `${Math.floor(diffSec / 86400)}d ago`;
  }

  function buildPriceCheckBoNote(entry) {
    if (!entry) return "";
    if (entry.fairTag && String(entry.fairTag).trim()) return String(entry.fairTag).trim();
    if (entry.boNote && String(entry.boNote).trim()) return String(entry.boNote).trim();
    if (entry.buyoutNote && String(entry.buyoutNote).trim()) return String(entry.buyoutNote).trim();
    const disp = String(entry.fairDisplay || entry.priceDisplay || entry.medianPriceDisplay || entry.minPriceDisplay || "").trim();
    const m = disp.match(/(\d+(?:\.\d+)?)\s*(div|ex|chaos|c)/i);
    if (m) {
      const cur = m[2].toLowerCase().startsWith("div") ? "divine" : (m[2].toLowerCase().startsWith("ex") ? "exalted" : "chaos");
      return `~b/o ${m[1]} ${cur}`;
    }
    const divVal = Number(entry.divinePrice ?? entry.priceDiv ?? entry.medianDiv ?? 0);
    const exVal = Number(entry.fairEx ?? entry.fastEx ?? entry.exaltedPrice ?? entry.priceEx ?? entry.medianEx ?? entry.minEx ?? 0);
    if (Number.isFinite(divVal) && divVal >= 1) {
      const clean = divVal >= 10 ? Math.round(divVal) : Number(divVal.toFixed(1));
      return `~b/o ${clean} divine`;
    }
    if (Number.isFinite(exVal) && exVal > 0) {
      const clean = exVal >= 10 ? Math.round(exVal) : Number(exVal.toFixed(1));
      return `~b/o ${clean} exalted`;
    }
    return "";
  }

  function renderRecentPriceChecks() {
    const body = document.getElementById("recentPriceChecksBody");
    const pill = document.getElementById("recentPriceCountPill");
    if (!body) return;
    const list = Array.isArray(recentPriceHistory) ? recentPriceHistory : [];
    if (pill) {
      pill.textContent = String(list.length);
      pill.style.display = list.length > 0 ? "inline-flex" : "none";
    }
    if (recentPriceHistoryLoading && !list.length) {
      body.innerHTML = `<div class="dim" style="font-size:11px;padding:4px 2px;">Loading recent Ctrl+D price checks…</div>`;
      return;
    }
    if (!list.length) {
      body.innerHTML = `<div class="dim" style="font-size:11px;padding:4px 2px;">No recent Ctrl+D price checks yet — hover an item in PoE 2 and press <b>Ctrl+D</b>.</div>`;
      return;
    }
    body.innerHTML = list.slice(0, 12).map((entry, idx) => {
      const nm = String(entry.itemName || entry.name || entry.displayName || entry.baseName || "Item");
      const base = String(entry.baseName || entry.base || entry.baseType || "");
      const rarLo = String(entry.rarity || "").toLowerCase();
      const rarCls = (rarLo === "unique" || rarLo === "relic") ? "rar-unique" : (rarLo === "magic" ? "rar-magic" : (rarLo === "rare" ? "rar-rare" : ""));
      const fairExNum = Number(entry.fairEx ?? entry.exaltedPrice ?? 0);
      const pxDisplay = String(
        entry.fairDisplay ||
        entry.priceDisplay ||
        entry.medianPriceDisplay ||
        entry.minPriceDisplay ||
        (Number.isFinite(fairExNum) && fairExNum > 0 ? `${fairExNum >= 10 ? Math.round(fairExNum) : Number(fairExNum.toFixed(1))} ex` : "") ||
        "—"
      );
      const ageTxt = entry.ageLabel || formatRelativeAgeMs(entry.tsMs || entry.checkedAt || entry.timestamp || entry.ts || entry.createdAt);
      const boNote = buildPriceCheckBoNote(entry);
      const artUrl = resolveRealItemArtUrl(nm, base, entry.iconUrl || entry.icon || "");
      const hasRaw = Boolean(entry.raw || entry.rawText);
      const slotTxt = String(entry.slotName || entry.slot || "");
      const dpsPctNum = Number(entry.clearDpsPct || 0);
      const dpsBit = Number.isFinite(dpsPctNum) && Math.abs(dpsPctNum) >= 0.1
        ? `${dpsPctNum > 0 ? "+" : ""}${dpsPctNum.toFixed(1)}% DPS`
        : "";
      const listBit = Number(entry.listingCount || 0) > 0 ? `${Number(entry.listingCount)} listings` : "";
      const subBits = [base && base.toLowerCase() !== nm.toLowerCase() ? base : "", slotTxt, dpsBit, listBit, ageTxt].filter(Boolean).join(" · ");
      return `<div class="recent-price-row ${hasRaw ? "clickable" : ""}" data-rp-idx="${idx}" title="${hasRaw ? "Click to open in Item Inspector" : escHtml(nm)}">
        ${renderArtThumbFrame(artUrl, "is-sm")}
        <div class="recent-price-info">
          <div class="recent-price-name ${rarCls}">${escHtml(nm)}</div>
          ${subBits ? `<div class="recent-price-sub">${escHtml(subBits)}</div>` : ""}
        </div>
        <div class="recent-price-actions">
          <span class="pill pill-brass pill-xs num">${escHtml(pxDisplay)}</span>
          ${boNote ? `<button type="button" class="btn btn-sm btn-ghost rp-copy-bo" data-bo="${escHtml(boNote)}" title="Copy ${escHtml(boNote)} for merchant / stash pricing">~b/o</button>` : ""}
          ${entry.tradeUrl && /^https:\/\//i.test(String(entry.tradeUrl).trim()) ? `<a href="${escHtml(String(entry.tradeUrl).trim())}" target="_blank" rel="noopener" class="btn btn-sm btn-ghost" title="Open Trade 2 search" onclick="event.stopPropagation()">↗</a>` : ""}
        </div>
      </div>`;
    }).join("");

    body.querySelectorAll(".rp-copy-bo").forEach(btn => {
      btn.onclick = (ev) => {
        ev.stopPropagation();
        const note = btn.dataset.bo || "";
        if (note) copyText(note, `Copied ${note}`);
      };
    });
    body.querySelectorAll(".recent-price-row.clickable").forEach(row => {
      row.onclick = () => {
        const entry = list[Number(row.dataset.rpIdx)];
        const rawTxt = entry && (entry.raw || entry.rawText);
        if (rawTxt && typeof evaluateItem === "function") {
          state.inspectorTab = "price";
          selectedPaperdollSlot = null;
          evaluateItem(rawTxt, true);
        }
      };
    });
  }

  async function fetchPriceHistory(force = false) {
    if (!isLocalBridge) {
      renderRecentPriceChecks();
      return;
    }
    const now = Date.now();
    if (!force && (recentPriceHistoryLoading || (now - recentPriceHistoryLastFetchMs < 4000))) {
      renderRecentPriceChecks();
      return;
    }
    recentPriceHistoryLoading = true;
    recentPriceHistoryLastFetchMs = now;
    try {
      const res = await (await apiFetch("/api/price-history", { cache: "no-store" })).json();
      const arr = Array.isArray(res)
        ? res
        : (Array.isArray(res && res.items) ? res.items
          : (Array.isArray(res && res.history) ? res.history
            : (Array.isArray(res && res.entries) ? res.entries : [])));
      recentPriceHistory = arr;
    } catch (_) {
      // Endpoint may not have entries yet; keep current list cleanly
    } finally {
      recentPriceHistoryLoading = false;
      renderRecentPriceChecks();
    }
  }

  let scanMode = false;
  let scanSessionSeq = new Map();
  let scanSessionCounter = 0;
  function setScanModeState(nextVal) {
    const prev = scanMode;
    scanMode = !!nextVal;
    if (scanMode && !prev) {
      scanSessionSeq.clear();
      scanSessionCounter = 0;
    }
    const btn = document.getElementById("toggleScanModeBtn");
    if (btn) {
      btn.textContent = scanMode ? "Scan (F6): ON" : "Scan (F6): OFF";
      btn.classList.toggle("active", scanMode);
    }
    const syncBtn = document.getElementById("syncToggleScanBtn");
    if (syncBtn) {
      syncBtn.textContent = scanMode ? "F6 In-Game Sweep: ON" : "F6 In-Game Sweep";
      syncBtn.classList.toggle("active", scanMode);
    }
  }
  let lastItemAlertUntil = 0;
  let liveBuildData = null;
  let liveTreeData = null;
  let liveServerState = null;
  let liveStatusInfo = null;
  let selectedBuildSlot = "Weapon1";
  let latestPassiveHint = "";
  let latestStepPct = 0;
  let latestStepLabel = "";
  let autoCheckedSet = new Set();
  let dismissedBossKey = "";
  let lastEarnedRendered = null;
  let lastAllocRendered = null;
  let pobImportState = null; // { nodes: Set<string>, nodeNames: {}, passiveWeaponSets: {}, attributeOverrides: {}, level, className, ascendClassName, specTitle, treeVersion, convertedFromTreeVersion }
  let pobImportDirty = false;
  let targetBuildState = null; // v7.0.2 Universal Target Build for ANY class diff (Gold=Matched, Red=Refund, Green=Next, Pink=Target)
  let lastAppliedTargetBuildHash = "";
  let targetBuildInputOpen = false;
  let targetBuildBusy = false;
  let targetBuildError = "";
  let pobImportedGear = {}; // H1: parsed equippedGearRaw fallback from imported PoB2 share code
  let hoveredRoadmapStepIdx = null;
  let lastCustomSkillsSig = "";
  let pobCfgReqSeq = 0;
  let hudMoveMode = false;
  let lastTreeDirectiveSig = "";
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
  let canvasDiffDismissed = false;
  let canvasDiffExpanded = false;
  let lastServerStateRev = -1;
  let lastServerGearSig = "";
  let overviewZoneOverrideKey = null;

  // Omen v7.0 Runtime State (Craft Lab, Waystone Builder, Economy Popover, ROI Ledger, Guide Packs, Chat Macros)
  let lastAppliedPobImportHash = "";
  let lastMirroredItemSig = "";
  let lastSyncCompletedAt = Date.now();
  let skillsViewFilter = "all";
  let skillsRailTab = "links";
  let skillsSearchQuery = "";
  let treeTopAnointCache = null; // { sig, advisor }
  let treeTopAnointLoadingSig = "";
  let treeTopAnointFailedSig = "";
  let advisorMaxBudgetKey = "all";
  let activeGuidePack = null;
  let activeGuideTargetSkills = [];
  let activeGuideTargetBundle = null;
  let guideSelectedSpecIndex = null;
  let guideSelectedSkillSetId = "";
  let guideSelectedItemSetId = "";
  let buildNotesModalOpen = false;
  let attrSwapCycleIdx = 0;
  let skillsDiffOnlyChanges = false;
  let skillsPriorityQueueOpen = true;
  let skillsQueueShowAllMissing = false;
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
        if (vn === 1 || vn === 2) out[String(k)] = vn;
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

    attrSwapCycleIdx = 0;
    lastTreeDirectiveSig = "";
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

    lastTreeDirectiveSig = "";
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

  function normalizePobSlotKeyForMatch(slotName) {
    const s = String(slotName || "").trim().toLowerCase().replace(/\s+/g, " ");
    const map = {
      "weapon 1": "weapon 1", "weapon": "weapon 1", "weapon1": "weapon 1", "main hand": "weapon 1",
      "weapon 2": "weapon 2", "weapon2": "weapon 2", "offhand": "weapon 2", "off hand": "weapon 2",
      "helmet": "helmet", "helm": "helmet",
      "body armour": "body armour", "bodyarmour": "body armour", "body": "body armour", "chest": "body armour",
      "gloves": "gloves", "boots": "boots", "amulet": "amulet", "belt": "belt",
      "ring 1": "ring 1", "ring1": "ring 1", "ring 2": "ring 2", "ring2": "ring 2", "ring 3": "ring 3", "ring3": "ring 3",
      "flask 1": "flask 1", "flask1": "flask 1", "flask 2": "flask 2", "flask2": "flask 2",
      "charm 1": "charm 1", "charm1": "charm 1", "charms": "charm 1",
      "charm 2": "charm 2", "charm2": "charm 2", "charm 3": "charm 3", "charm3": "charm 3",
      "charm 4": "charm 4", "charm4": "charm 4", "charm 5": "charm 5", "charm5": "charm 5", "charm 6": "charm 6", "charm6": "charm 6"
    };
    return map[s] || s;
  }

  function findTargetItemForUiSlot(uiSlotKey) {
    if (!uiSlotKey) return null;
    const intel = getActiveTargetIntel();
    if (!Array.isArray(intel.targetItems) || !intel.targetItems.length) return null;
    const want = normalizePobSlotKeyForMatch(toPobSlotName(uiSlotKey));
    return intel.targetItems.find(it => it && normalizePobSlotKeyForMatch(it.slotName) === want) || null;
  }

  function buildShopQueryForTargetItem(targetItem, uiSlotKey) {
    if (!targetItem) return "";
    const rar = String(targetItem.rarity || "").toUpperCase();
    if (rar === "UNIQUE" || rar === "RELIC") {
      const uTitle = String(targetItem.title || targetItem.baseName || "").replace(/"/g, "").trim();
      return uTitle ? `unique:"${uTitle}"` : "";
    }
    const pobSlot = toPobSlotName(uiSlotKey || targetItem.slotName || "");
    const slotWord = (targetItem.itemType && !/^ring|amulet|belt|helmet|gloves|boots|body armour$/i.test(targetItem.itemType))
      ? targetItem.itemType.toLowerCase().replace(/s$/, "")
      : (pobSlot === "Body Armour" ? "body armour" : (pobSlot === "Weapon 1" || pobSlot === "Weapon 2" || pobSlot === "Weapon 1 Swap" || pobSlot === "Weapon 2 Swap" ? (targetItem.itemType || "weapon").toLowerCase() : pobSlot.toLowerCase().replace(/\s+\d+$/, "")));

    const kwList = [];
    const pushKw = (k) => {
      if (k && !kwList.includes(k)) kwList.push(k);
    };
    for (const mod of (targetItem.keyMods || [])) {
      const m = String(mod || "");
      const lvlM = m.match(/\+(\d+)\s+to Level of all\s+([A-Za-z ]+?)\s+Skills/i);
      if (lvlM) { pushKw(`+${lvlM[1]} ${lvlM[2].trim().toLowerCase()} skills`); continue; }
      if (/movement speed/i.test(m)) { pushKw("movement speed"); continue; }
      if (/to maximum spirit|increased spirit/i.test(m)) { pushKw("spirit"); continue; }
      if (/maximum life/i.test(m)) { pushKw("life"); continue; }
      if (/maximum energy shield|increased energy shield/i.test(m)) { pushKw("energy shield"); continue; }
      if (/all elemental resistances/i.test(m)) { pushKw("elemental res"); continue; }
      if (/fire resistance/i.test(m)) { pushKw("fire res"); continue; }
      if (/cold resistance/i.test(m)) { pushKw("cold res"); continue; }
      if (/lightning resistance/i.test(m)) { pushKw("lightning res"); continue; }
      if (/chaos resistance/i.test(m)) { pushKw("chaos res"); continue; }
      if (/attack speed/i.test(m)) { pushKw("attack speed"); continue; }
      if (/cast speed/i.test(m)) { pushKw("cast speed"); continue; }
      if (/critical hit chance|critical damage/i.test(m)) { pushKw("crit"); continue; }
      if (/spell damage/i.test(m)) { pushKw("spell damage"); continue; }
      if (/physical damage/i.test(m)) { pushKw("physical damage"); continue; }
      if (/minion.*damage/i.test(m)) { pushKw("minion damage"); continue; }
      if (/mana regeneration|maximum mana/i.test(m)) { pushKw("mana"); continue; }
      if (/rarity of items found/i.test(m)) { pushKw("item rarity"); continue; }
      if (/strength|dexterity|intelligence|all attributes/i.test(m)) { pushKw("attributes"); continue; }
    }
    const topKw = kwList.slice(0, 3);
    if (!topKw.length) return targetItem.baseName || slotWord || targetItem.title || "";
    return `${slotWord || targetItem.baseName || "item"} with ${topKw.join(", ")}`.trim();
  }

  function normalizeMarketSlotForUi(rawSlot) {
    const s = String(rawSlot || "").trim();
    if (!s) return "";
    if (/^jewel/i.test(s)) return "Jewel";
    if (/^flask\s*1$/i.test(s)) return "Flask 1";
    if (/^flask\s*2$/i.test(s)) return "Flask 2";
    if (/^charm\s*([1-3])$/i.test(s)) return `Charm ${s.match(/([1-3])/)[1]}`;
    if (/^weapon\s*1\s*swap$/i.test(s)) return "Weapon 1 Swap";
    if (/^weapon\s*2\s*swap$/i.test(s)) return "Weapon 2 Swap";
    return toPobSlotName(s) || s;
  }

  function shopTargetItem(targetItem, uiSlotKey) {
    if (!targetItem) return;
    const query = buildShopQueryForTargetItem(targetItem, uiSlotKey);
    const rar = String(targetItem.rarity || "").toUpperCase();
    const isUniq = rar === "UNIQUE" || rar === "RELIC";
    const normSlot = normalizeMarketSlotForUi(uiSlotKey || targetItem.slotName || "");
    state.advisorView = "market";
    if (normSlot) marketScanSlot = normSlot;
    if (isUniq) marketScanNonUnique = false;
    marketScanPrompt = query;
    saveState();
    setTab("gear");
    renderUpgradeAdvisor(computeGearSummary());
    const advCard = document.getElementById("upgradeAdvisorCard");
    if (advCard) advCard.scrollIntoView({ behavior: "smooth", block: "start" });
    setTimeout(() => {
      const inp = document.getElementById("mktPromptInput");
      if (inp) { inp.value = query; inp.focus(); }
    }, 30);
    if (pobEngineStatus.ready) {
      runMarketUpgradeScan(query);
    } else {
      showToast(`Prepared Target Shop query: "${query}" — click Shop Now once PoB2 is ready`);
    }
  }

  function formatPobConfigKey(key) {
    return String(key || "")
      .replace(/^condition/i, "")
      .replace(/^override/i, "")
      .replace(/^enemyCondition/i, "Enemy ")
      .replace(/([a-z])([A-Z])/g, "$1 $2")
      .replace(/[_-]+/g, " ")
      .replace(/\s+/g, " ")
      .trim() || String(key || "");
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

  function computePobImportHash(imp) {
    if (!imp || !Array.isArray(imp.nodes) || !imp.nodes.length) return "";
    const gearKeys = imp.equippedGearRaw && typeof imp.equippedGearRaw === "object"
      ? Object.keys(imp.equippedGearRaw).sort().map(k => `${k}:${String(imp.equippedGearRaw[k] || "").length}`).join(",")
      : "";
    const attrCnt = imp.attributeOverrides && typeof imp.attributeOverrides === "object"
      ? Object.keys(imp.attributeOverrides).length : 0;
    const impCfgCnt = imp.importedConfigInputs && typeof imp.importedConfigInputs === "object"
      ? Object.keys(imp.importedConfigInputs).length : 0;
    const jewelCnt = imp.targetJewels && typeof imp.targetJewels === "object"
      ? Object.keys(imp.targetJewels).length : 0;
    return [
      imp.nodes.length,
      imp.nodes.slice(0, 12).join(","),
      imp.nodes.slice(-6).join(","),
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
      attrCnt,
      gearKeys
    ].join("|");
  }

  function maybeApplyBackgroundPobImport(stObj) {
    if (!stObj) return false;
    let changed = false;
    const imp = (stObj.pobImport && stObj.pobImport.ok && Array.isArray(stObj.pobImport.nodes) && stObj.pobImport.nodes.length)
      ? stObj.pobImport : null;
    const nextHash = computePobImportHash(imp);
    if (nextHash !== lastAppliedPobImportHash) {
      lastAppliedPobImportHash = nextHash;
      applyPobImportData(imp);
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
    selectedPaperdollSlot = null;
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
    // Bundled ARC Overdrive Gemling guide: match whenever arc_overdrive_v2_gemling is active OR buildProfile is arc_v2 (strictly Mercenary/Gemling only — never Witchhunter/Tactician!)
    const arcGuideActive = state.buildProfile === "arc_v2" || Boolean(activeGuidePack && activeGuidePack.id === "arc_overdrive_v2_gemling");
    if (!arcGuideActive) return false;
    if (impAsc && !/gemling/i.test(impAsc)) return false;
    return !impCls || impCls === "mercenary";
  }
  function isPobImportArcGuide() {
    return isPobImportMatchingActiveGuide();
  }
  function getActiveClassLabel() {
    return String(
      (pobImportState && (pobImportState.ascendClassName || pobImportState.className)) ||
      (pobSheet && (pobSheet.ascendancyName || pobSheet.className)) ||
      (activeGuidePack && activeGuidePack.class && (activeGuidePack.class.ascendancy || activeGuidePack.class.baseClass)) ||
      (liveServerState && liveServerState.character && liveServerState.character.class) ||
      (state.buildProfile === "arc_v2" ? "Gemling Legionnaire" : "All Classes")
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
  function getBaseSpiritCostForSkillName(skillName) {
    const lo = String(skillName || "").toLowerCase().trim();
    if (!lo) return 0;
    if (/virtuous barrier/.test(lo)) return 0;
    // 1. Live PoB2 1.0 gem catalog (/api/calc/gems) is always authoritative when available
    const meta = typeof lookupGemMeta === "function" ? lookupGemMeta(skillName) : null;
    if (meta && typeof meta.spiritCost === "number" && Number.isFinite(meta.spiritCost) && meta.spiritCost > 0) {
      return Math.round(meta.spiritCost);
    }
    // 2. Accurate PoE 2 1.0 offline fallback table (validated against Data/Skills/*.lua)
    // Skeletal Minions
    if (/skeletal brute/.test(lo)) return 165;
    if (/skeletal (frost|storm) mage/.test(lo)) return 120;
    if (/skeletal (arsonist|reaver|sniper)/.test(lo)) return 90;
    if (/skeletal (cleric|warrior)/.test(lo)) return 60;
    // 100-Spirit Meta triggers & major persistent buffs
    if (/cast on (critical|dodge|elemental ailment|freeze|ignite|shock)|archmage|trinity|rhoa mount|eternal rage|dead ringer/.test(lo)) return 100;
    // 60-Spirit triggers, invocations & buffs
    if (/cast on melee (kill|stun)|blasphemy|\bblink\b|elemental invocation|feral invocation|elemental conflux|grim bargain|cloak of darkness|projected mirage|sacrifice|wolf pack|enduring legacy/.test(lo)) return 60;
    // 50-Spirit Spectre
    if (/^spectre:|bind spectre|raise spectre/.test(lo)) return 50;
    // 30-Spirit persistent buffs, heralds, banners & invocations (complete PoE 2 1.0 set)
    if (/cast on minion death|grim feast|barrier invocation|reaper'?s invocation|herald of|wind dancer|combat frenzy|charge regulation|charge infusion|ghost dance|scavenged plating|overwhelming presence|attrition|berserk|lingering illusion|time of need|alchemist|magma barrier|arctic armour|barkskin|convalescence|raging spirits|banner|withering presence|siphon elements|mana remnants|arcane parry|briarpatch|explosive transmutation|iron ward|jagged edge|leylines|plague bearer|ravenous swarm|remnants of kalguur|savage fury|scrap collector|seething metal|shard scavenger|spirits of solerai|trail of caltrops|verisium manifestations/.test(lo)) return 30;
    return 0;
  }
  function getSpiritSupportExtraCost(gemName, baseBuffSpirit = 30) {
    const lo = String(gemName || "").toLowerCase().trim();
    if (!lo) return { flat: 0, mult: 1.0, total: 0 };
    const calcMultDelta = (m) => {
      if (m > 1.0) return Math.ceil(baseBuffSpirit * (m - 1.0) - 1e-6);
      if (m < 1.0) return -Math.floor(baseBuffSpirit * (1.0 - m) + 1e-6);
      return 0;
    };
    // 1. Live PoB2 1.0 gem catalog (/api/calc/gems) first
    const meta = typeof lookupGemMeta === "function" ? lookupGemMeta(gemName) : null;
    if (meta && (Number(meta.supportSpiritFlat || 0) !== 0 || (meta.reservationMult != null && Math.abs(Number(meta.reservationMult) - 1.0) > 1e-6))) {
      const flat = Number(meta.supportSpiritFlat || 0);
      const mult = (meta.reservationMult != null && Number.isFinite(Number(meta.reservationMult))) ? Number(meta.reservationMult) : 1.0;
      return { flat, mult, total: flat + calcMultDelta(mult) };
    }
    // 2. Accurate PoE 2 1.0 offline fallback table (validated against Data/Skills/sup_*.lua)
    const isT2 = /\bii$/.test(lo) || /two$/i.test(lo);
    // Flat Spirit supports
    if (lo.includes("clarity")) return { flat: isT2 ? 20 : 10, mult: 1.0, total: isT2 ? 20 : 10 };
    if (lo.includes("cannibalism")) return { flat: isT2 ? 30 : 15, mult: 1.0, total: isT2 ? 30 : 15 };
    if (lo.includes("vitality")) return { flat: isT2 ? 40 : 20, mult: 1.0, total: isT2 ? 40 : 20 };
    if (lo.includes("precision")) return { flat: isT2 ? 20 : 10, mult: 1.0, total: isT2 ? 20 : 10 };
    if (lo.includes("herbalism") || lo.includes("mysticism") || lo.includes("upwelling") || lo.includes("puppet master") || lo.includes("puppetmaster")) return { flat: isT2 ? 30 : 15, mult: 1.0, total: isT2 ? 30 : 15 };
    if (lo.includes("direstrike") || lo.includes("thornskin")) return { flat: isT2 ? 40 : 20, mult: 1.0, total: isT2 ? 40 : 20 };
    if (lo.includes("warm blooded") || lo.includes("warmblooded") || lo.includes("strong hearted") || lo.includes("stronghearted") || lo.includes("cool headed") || lo.includes("coolheaded")) return { flat: 15, mult: 1.0, total: 15 };
    if (lo.includes("deadly herald") || lo.includes("deadlyherald")) return { flat: 20, mult: 1.0, total: 20 };
    if (lo.includes("seraph's heart") || lo.includes("seraphs heart")) return { flat: 45, mult: 1.0, total: 45 };
    if (lo.includes("atmospheric mana") || lo.includes("arbiter's reach") || lo.includes("arbiters reach") || lo.includes("her declaration") || lo.includes("tangmazu's thurible") || lo.includes("tangmazus thurible")) return { flat: 30, mult: 1.0, total: 30 };
    if (lo.includes("refraction") || lo.includes("subjugation") || lo.includes("healing runes")) return { flat: 10, mult: 1.0, total: 10 };
    // Reservation multiplier supports (including negative reduction on Dialla's Desire!)
    if (lo.includes("heightened curse")) return { flat: 0, mult: 1.40, total: calcMultDelta(1.40) };
    if (lo.includes("hulking minions")) return { flat: 0, mult: 1.30, total: calcMultDelta(1.30) };
    if (lo.includes("catha's brilliance") || lo.includes("cathas brilliance")) return { flat: 0, mult: 1.25, total: calcMultDelta(1.25) };
    if (lo.includes("charge profusion") || lo.includes("profusion") || lo.includes("find weakness") || lo.includes("khatal's rejuvenation") || lo.includes("khatals rejuvenation")) return { flat: 0, mult: 1.20, total: calcMultDelta(1.20) };
    if (lo.includes("surprise attack") || lo.includes("blinding potency") || lo.includes("durability") || lo.includes("essence harvest") || lo.includes("energy retention")) return { flat: 0, mult: 1.10, total: calcMultDelta(1.10) };
    if (lo.includes("dialla's desire") || lo.includes("diallas desire")) return { flat: 0, mult: 0.90, total: calcMultDelta(0.90) };
    return { flat: 0, mult: 1.0, total: 0 };
  }
  function detectVendorArchetype() {
    const cls = getActiveClassLabel().toLowerCase();
    const w1 = getEffectiveGearSlot("Weapon");
    const wCls = (w1 && w1.itemClass ? w1.itemClass : "").toLowerCase();
    const isMinionPob = Boolean(pobSheet && pobSheet.metrics && pobSheet.metrics.isMinionDps);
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
  function hasCustomTreeAllocation() {
    const s = getAllocatedOrderSet();
    for (let o = 1; o <= s.size; o++) {
      if (!s.has(o)) return true;
    }
    return false;
  }
  function syncTreeToLevel(btnEl = null) {
    if (pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0) {
      showToast("Clear your imported PoB2 tree first to sync the step guide.");
      return;
    }
    const doSync = () => {
      const target = Math.min(getMainTargetCount(), getTotalEarnedPoints().total);
      const s = getAllocatedOrderSet();
      if (target > s.size) {
        for (const o of getNextUnallocatedOrders(target - s.size)) s.add(o);
      } else if (target < s.size) {
        const arr = [...s].sort((a, b) => a - b);
        while (arr.length > target) s.delete(arr.pop());
      }
      setAllocatedOrderSet(s);
      saveState();
      updateTreeDirective(true);
      drawTree();
      renderOverview();
      renderGear();
      syncHud();
      schedulePobResync(220);
      showToast(`Synced Passive Tree to Lv ${state.level} (${s.size} pts)!`);
    };
    if (hasCustomTreeAllocation() && btnEl) {
      confirmTwice(btnEl, `Sync to Lv ${state.level}`, doSync);
    } else {
      doSync();
    }
  }
  function hydrateEquippedGearFromServer(stObj, force = false) {
    if (!stObj || typeof stObj !== "object") return false;
    const rev = typeof stObj.stateRev === "number" ? stObj.stateRev : -1;
    const rawMap = (stObj.equippedGear && typeof stObj.equippedGear === "object") ? stObj.equippedGear : {};
    const keys = Object.keys(rawMap).sort();
    const sig = keys.map(k => `${k}:${(rawMap[k] && rawMap[k].raw) || ""}`).join("|");
    const revAdvanced = rev >= 0 && rev > lastServerStateRev;
    if (!force && !revAdvanced && sig === lastServerGearSig) {
      if (rev >= 0) advanceServerStateRev(rev);
      return false;
    }
    if (keys.length === 0 && !revAdvanced && !force) {
      if (rev >= 0) advanceServerStateRev(rev);
      return false;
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
    return false;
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
  function buildMainGraphAdjacency() {
    const adj = {};
    if (!liveTreeData || !liveTreeData.edges) return adj;
    const valid = new Set();
    const startKey = getActiveGuideStartKey("main");
    if (startKey) valid.add(startKey);
    for (const n of treeState.mainNodes) {
      if (n.build && !n.build.isAsc && n.build.weaponSet === 0) valid.add(n.key);
    }
    for (const e of liveTreeData.edges) {
      if (!valid.has(e.a) || !valid.has(e.b)) continue;
      if (!adj[e.a]) adj[e.a] = [];
      if (!adj[e.b]) adj[e.b] = [];
      adj[e.a].push(e.b);
      adj[e.b].push(e.a);
    }
    for (const k of Object.keys(adj)) {
      adj[k].sort((a, b) => {
        const na = treeState.nodeByKey[a], nb = treeState.nodeByKey[b];
        const oa = (na && na.build) ? na.build.order : 0;
        const ob = (nb && nb.build) ? nb.build.order : 0;
        return oa - ob;
      });
    }
    return adj;
  }

  function computePathToAllocateNode(targetNode) {
    if (!targetNode || !targetNode.build || targetNode.build.isAsc || targetNode.build.weaponSet !== 0) return [];
    const startKey = getActiveGuideStartKey("main");
    if (!startKey) return [targetNode];
    const allocSet = getAllocatedOrderSet();
    if (allocSet.has(targetNode.build.order)) return [];

    const adj = buildMainGraphAdjacency();
    const seeds = [startKey];
    for (const n of treeState.mainNodes) {
      if (n.build && !n.build.isAsc && n.build.weaponSet === 0 && allocSet.has(n.build.order)) {
        seeds.push(n.key);
      }
    }
    const parent = {};
    const visited = new Set(seeds);
    const queue = [...seeds];
    let found = false;
    while (queue.length) {
      const cur = queue.shift();
      if (cur === targetNode.key) { found = true; break; }
      for (const nb of (adj[cur] || [])) {
        if (!visited.has(nb)) {
          visited.add(nb);
          parent[nb] = cur;
          queue.push(nb);
        }
      }
    }
    if (!found) return [targetNode];
    const path = [];
    let walk = targetNode.key;
    while (walk && parent[walk] !== undefined) {
      const nObj = treeState.nodeByKey[walk];
      if (nObj && nObj.build && !allocSet.has(nObj.build.order)) path.push(nObj);
      walk = parent[walk];
    }
    path.reverse();
    return path.length ? path : [targetNode];
  }

  function pruneDisconnectedAllocatedOrders(orderSet) {
    const startKey = getActiveGuideStartKey("main");
    if (!startKey || !orderSet.size) return orderSet;
    const adj = buildMainGraphAdjacency();
    const allocKeys = new Set([startKey]);
    for (const n of treeState.mainNodes) {
      if (n.build && !n.build.isAsc && n.build.weaponSet === 0 && orderSet.has(n.build.order)) {
        allocKeys.add(n.key);
      }
    }
    const reachable = new Set([startKey]);
    const queue = [startKey];
    while (queue.length) {
      const cur = queue.shift();
      for (const nb of (adj[cur] || [])) {
        if (allocKeys.has(nb) && !reachable.has(nb)) {
          reachable.add(nb);
          queue.push(nb);
        }
      }
    }
    const kept = new Set();
    for (const n of treeState.mainNodes) {
      if (n.build && !n.build.isAsc && n.build.weaponSet === 0 && orderSet.has(n.build.order) && reachable.has(n.key)) {
        kept.add(n.build.order);
      }
    }
    return kept;
  }

  function getNextUnallocatedOrders(count) {
    const s = getAllocatedOrderSet();
    const cap = getMainTargetCount();
    const out = [];
    for (let o = 1; o <= cap && out.length < count; o++) {
      if (!s.has(o)) out.push(o);
    }
    return out;
  }
  function getStepCompletion(step, forMode = treeState.mode) {
    if (!step) return { done: 0, total: 1, complete: true };
    const total = Math.max(1, step.end - step.start + 1);
    if (isPobImportMatchingActiveGuide() && liveTreeData) {
      const src = forMode === "asc"
        ? (treeState.ascNodesByName[resolveAscBucketName(getActiveGuideAscName() || getEffectiveSelectedAscName())] || treeState.ascNodes || [])
        : treeState.mainNodes;
      let done = 0;
      let stepNodeCount = 0;
      for (const n of src) {
        if (!n.build) continue;
        if (forMode === "asc" ? !n.build.isAsc : (n.build.isAsc || n.build.weaponSet !== 0)) continue;
        if (n.build.order >= step.start && n.build.order <= step.end) {
          stepNodeCount++;
          if (pobImportState.nodes.has(n.key)) done++;
        }
      }
      const effTotal = stepNodeCount > 0 ? stepNodeCount : total;
      return { done, total: effTotal, complete: done >= effTotal };
    }
    if (forMode === "asc") {
      const ascDone = state.ascAllocatedCount || 0;
      const done = Math.max(0, Math.min(total, ascDone - (step.start - 1)));
      return { done, total, complete: done >= total };
    }
    const s = getAllocatedOrderSet();
    let done = 0;
    for (let o = step.start; o <= step.end; o++) if (s.has(o)) done++;
    return { done, total, complete: done >= total };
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
    if (!raw) return "";
    const s = String(raw).trim();
    if (!s) return "";
    return treeState.ascAliasToName[s] || treeState.ascAliasToName[s.toLowerCase()] || s;
  }

  function resolveAscBucketName(displayName) {
    const norm = normalizeAscName(displayName);
    if (!norm) return "";
    return treeState.ascReplacesToBucket[norm] || norm;
  }

  function getEffectiveSelectedAscName() {
    if (treeState.selectedAscName && treeState.ascNodesByName[resolveAscBucketName(treeState.selectedAscName)]) {
      return treeState.selectedAscName;
    }
    const charAsc = normalizeAscName(
      (pobSheet && pobSheet.ascendancyName)
      || (pobImportState && pobImportState.ascendClassName)
      || (hasCustomTargetBuild() && targetBuildState && targetBuildState.ascendClassName)
      || (activeGuidePack && activeGuidePack.class && activeGuidePack.class.ascendancy)
      || (targetBuildState && targetBuildState.ascendClassName)
      || ""
    );
    if (charAsc && treeState.ascNodesByName[resolveAscBucketName(charAsc)]) {
      return charAsc;
    }
    const baseCls = String(
      (pobSheet && pobSheet.className)
      || (pobImportState && pobImportState.className)
      || (hasCustomTargetBuild() && targetBuildState && targetBuildState.className)
      || (activeGuidePack && activeGuidePack.class && activeGuidePack.class.baseClass)
      || (liveServerState && liveServerState.character && liveServerState.character.class)
      || (targetBuildState && targetBuildState.className)
      || ""
    ).trim().toLowerCase();
    if (baseCls && Array.isArray(treeState.ascList) && treeState.ascList.length) {
      const byClass = treeState.ascList.find(a =>
        a && a.className && a.className.trim().toLowerCase() === baseCls &&
        treeState.ascNodesByName[resolveAscBucketName(a.name)]
      );
      if (byClass) return byClass.name;
    }
    if (isArcMercBuild() && treeState.ascNodesByName["Gemling Legionnaire"]) return "Gemling Legionnaire";
    const firstKey = Object.keys(treeState.ascNodesByName)[0];
    return firstKey || (isArcMercBuild() ? "Gemling Legionnaire" : "");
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

  function applyTreeAtlasData(treeRes) {
    if (!treeRes || !treeRes.ok || !Array.isArray(treeRes.nodes)) return;
    liveTreeData = treeRes;
    treeState.nodeByKey = {};
    treeState.mainNodes = [];
    treeState.ascNodesByName = {};
    treeState.ascAliasToName = {
      "Mercenary3": "Gemling Legionnaire",
      "mercenary3": "Gemling Legionnaire",
      "gemling": "Gemling Legionnaire"
    };
    treeState.ascReplacesToBucket = {};
    treeState.ascList = [];
    treeState.allStartKeys = new Set();

    if (treeRes.mercStartKey) treeState.allStartKeys.add(String(treeRes.mercStartKey));
    if (treeRes.gemlingStartKey) treeState.allStartKeys.add(String(treeRes.gemlingStartKey));

    // Build ascendancy metadata maps (internalId + Abyssal Lich replaces="Lich")
    if (Array.isArray(treeRes.classes)) {
      for (const cls of treeRes.classes) {
        const clsName = cls && cls.name ? String(cls.name) : "";
        for (const asc of (cls && Array.isArray(cls.ascendancies) ? cls.ascendancies : [])) {
          if (!asc || !asc.name) continue;
          const nm = String(asc.name);
          treeState.ascAliasToName[nm] = nm;
          treeState.ascAliasToName[nm.toLowerCase()] = nm;
          if (asc.internalId) {
            treeState.ascAliasToName[String(asc.internalId)] = nm;
            treeState.ascAliasToName[String(asc.internalId).toLowerCase()] = nm;
          }
          if (asc.replaces) {
            treeState.ascReplacesToBucket[nm] = String(asc.replaces);
          }
          treeState.ascList.push({
            className: clsName,
            name: nm,
            internalId: asc.internalId || "",
            replaces: asc.replaces || ""
          });
        }
      }
    }

    for (const n of treeRes.nodes) {
      treeState.nodeByKey[n.key] = n;
      if (n.kind === "classStart" || n.kind === "ascStart") {
        treeState.allStartKeys.add(n.key);
      }
      if (n.asc) {
        const ascNorm = normalizeAscName(n.asc);
        if (!treeState.ascNodesByName[ascNorm]) treeState.ascNodesByName[ascNorm] = [];
        treeState.ascNodesByName[ascNorm].push(n);
      } else {
        treeState.mainNodes.push(n);
      }
    }

    // Keep legacy treeState.ascNodes pointing to Gemling Legionnaire for ARC Overdrive Trials guide
    treeState.ascNodes = treeState.ascNodesByName["Gemling Legionnaire"]
      || Object.values(treeState.ascNodesByName)[0]
      || [];

    // Pre-partition edges & build full-atlas adjacency maps once for 60 FPS rendering & instant shortest-path auto-fill!
    treeState.mainEdges = [];
    treeState.ascEdgesByName = {};
    treeState.mainAdj = {};
    treeState.ascAdjByName = {};
    for (const e of (treeRes.edges || [])) {
      const na = treeState.nodeByKey[e.a], nb = treeState.nodeByKey[e.b];
      if (!na || !nb) continue;
      if (na.asc || nb.asc) {
        const ascA = normalizeAscName(na.asc);
        const ascB = normalizeAscName(nb.asc);
        if (ascA && ascA === ascB) {
          if (!treeState.ascEdgesByName[ascA]) treeState.ascEdgesByName[ascA] = [];
          treeState.ascEdgesByName[ascA].push({ na, nb, e });
          if (!treeState.ascAdjByName[ascA]) treeState.ascAdjByName[ascA] = {};
          const aa = treeState.ascAdjByName[ascA];
          if (!aa[e.a]) aa[e.a] = [];
          if (!aa[e.b]) aa[e.b] = [];
          aa[e.a].push(e.b);
          aa[e.b].push(e.a);
        }
      } else {
        treeState.mainEdges.push({ na, nb, e });
        if (!treeState.mainAdj[e.a]) treeState.mainAdj[e.a] = [];
        if (!treeState.mainAdj[e.b]) treeState.mainAdj[e.b] = [];
        treeState.mainAdj[e.a].push(e.b);
        treeState.mainAdj[e.b].push(e.a);
      }
    }

    // Pre-partition cluster groups once for 60 FPS rendering & per-ascendancy isolation!
    treeState.mainGroups = [];
    treeState.ascGroupsByName = {};
    for (const g of (treeRes.groups || [])) {
      if (g.isAsc) {
        const gAsc = normalizeAscName(g.asc || "");
        const bucket = gAsc || "Gemling Legionnaire";
        if (!treeState.ascGroupsByName[bucket]) treeState.ascGroupsByName[bucket] = [];
        treeState.ascGroupsByName[bucket].push(g);
      } else {
        treeState.mainGroups.push(g);
      }
    }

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
        optsHtml += `<optgroup label="${escHtml(clsName)}">`;
        for (const a of list) {
          optsHtml += `<option value="${escHtml(a.name)}">${escHtml(a.name)}</option>`;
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
    if (!isLocalBridge || treeAtlasRefreshing) return;
    treeAtlasRefreshing = true;
    try {
      const treeRes = await (await apiFetch("/api/tree", { cache: "no-store" })).json();
      if (treeRes && treeRes.ok && Array.isArray(treeRes.nodes)) {
        const hadCam = treeState.initializedCamera;
        applyTreeAtlasData(treeRes);
        treeState.atlasReloadGen = Number(pobEngineStatus.reloadGen || 0);
        if (!preserveCamera || !hadCam) {
          focusNextPassiveNode(false);
        }
        updateTreeDirective();
        drawTree();
        ensureAnimLoop();
        renderPobUpdaterCard();
      }
    } catch (_) {
    } finally {
      treeAtlasRefreshing = false;
    }
  }

  const canvas = document.getElementById("treeCanvas");
  const ctx = canvas.getContext("2d");
  const treeWrap = document.getElementById("treeWrap");

  function resizeTreeCanvas() {
    const r = treeWrap.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) return;
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.round(r.width * dpr);
    canvas.height = Math.round(r.height * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }
  window.addEventListener("resize", () => { resizeTreeCanvas(); drawTree(); });

  function worldToScreen(wx, wy) {
    const r = treeWrap.getBoundingClientRect();
    return {
      x: (wx - treeState.camX) * treeState.zoom + r.width / 2,
      y: (wy - treeState.camY) * treeState.zoom + r.height / 2
    };
  }
  function screenToWorld(sx, sy) {
    const r = treeWrap.getBoundingClientRect();
    return {
      x: (sx - r.width / 2) / treeState.zoom + treeState.camX,
      y: (sy - r.height / 2) / treeState.zoom + treeState.camY
    };
  }
  function getActiveTreeNodes() {
    if (!liveTreeData) return [];
    if (treeState.mode === "asc") {
      const bucket = resolveAscBucketName(getEffectiveSelectedAscName());
      return treeState.ascNodesByName[bucket] || treeState.ascNodes || [];
    }
    return treeState.mainNodes;
  }
  function getActiveTreeEdges() {
    if (!liveTreeData) return [];
    if (treeState.mode === "asc") {
      const bucket = resolveAscBucketName(getEffectiveSelectedAscName());
      return treeState.ascEdgesByName[bucket] || [];
    }
    return treeState.mainEdges;
  }
  function getActiveTreeGroups() {
    if (!liveTreeData) return [];
    if (treeState.mode === "asc") {
      const bucket = resolveAscBucketName(getEffectiveSelectedAscName());
      return treeState.ascGroupsByName[bucket] || [];
    }
    return treeState.mainGroups;
  }
  function getOrderedSteps() { return treeState.mode === "asc" ? ASC_TREE_STEPS : MAIN_TREE_STEPS; }
  function getCurrentActiveStep(forMode = treeState.mode) {
    const steps = forMode === "asc" ? ASC_TREE_STEPS : MAIN_TREE_STEPS;
    return steps.find(s => !getStepCompletion(s, forMode).complete) || steps[steps.length - 1];
  }
  function isViewingGemlingAscGuide() {
    if (!hasActiveTreeGuide() && !isPobImportMatchingActiveGuide()) return false;
    const guideAsc = getActiveGuideAscName();
    if (!guideAsc) return false;
    const curBucket = resolveAscBucketName(getEffectiveSelectedAscName());
    const guideBucket = resolveAscBucketName(guideAsc);
    if (!curBucket || !guideBucket || curBucket !== guideBucket) return false;
    // Ensure this ascendancy actually has guide overlay nodes or ascSteps
    const ascNodesNow = getActiveTreeNodes();
    const hasAscBuildNodes = ascNodesNow.some(n => n.build && n.build.isAsc);
    return hasAscBuildNodes || (isArcMercBuild() && curBucket === "Gemling Legionnaire");
  }
  function getStepNodes(step) {
    if (!liveTreeData || !step) return [];
    if (treeState.mode === "asc" && !isViewingGemlingAscGuide()) {
      return getActiveTreeNodes();
    }
    const src = treeState.mode === "asc" ? getActiveTreeNodes() : treeState.mainNodes;
    const list = src.filter(n => n.build && (treeState.mode === "asc" ? n.build.isAsc : (!n.build.isAsc && n.build.weaponSet === 0)) && n.build.order >= step.start && n.build.order <= step.end)
      .sort((a, b) => a.build.order - b.build.order);
    if (step.idx === 1 && treeState.mode === "main") {
      const sk = getActiveGuideStartKey("main");
      if (sk && treeState.nodeByKey[sk]) return [treeState.nodeByKey[sk], ...list];
    }
    if (step.idx === 1 && treeState.mode === "asc") {
      const ask = getActiveGuideStartKey("asc");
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
    if (!nodes || !nodes.length) return;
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
    if (!liveTreeData || !step) return;
    treeState.focusedStepIdx = step.idx;
    const sNodes = getStepNodes(step);
    if (sNodes.length) fitNodesInView(sNodes, 108, smooth);
    else fitNodesInView(getActiveTreeNodes(), 90, smooth);
    updateTreeDirective();
    drawTree();
  }

  let lastGuidedNextKey = null;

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

  function flyToGuidedNext(node = null, smooth = true) {
    const fctx = !node ? buildNodeStateFrameCtx() : null;
    const nd = node || (fctx && fctx.guidedNextKey && treeState.nodeByKey[fctx.guidedNextKey]) ||
      (lastGuidedNextKey && treeState.nodeByKey[lastGuidedNextKey]) || null;
    if (!nd) return false;
    flyToNode(nd, "#52c480", smooth);
    return true;
  }

  function focusNextPassiveNode(smooth = true) {
    if (!liveTreeData) return;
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
    const hasPob = !!(pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0);
    // When imported character matches active guide, fit BOTH character + guide path cleanly;
    // non-matching imports & freeform builds fit their own nodes!
    if ((hasPob && !isPobImportMatchingActiveGuide()) || (!hasPob && !hasActiveTreeGuide())) {
      fitBuildNodes(smooth);
      return;
    }
    if (hasPob && isPobImportMatchingActiveGuide()) {
      fitBuildNodes(smooth);
      return;
    }
    const cur = getCurrentActiveStep("main");
    if (cur) focusStep(cur, smooth);
    else fitNodesInView(liveTreeData.nodes.filter(n => !n.asc && n.build), 80, smooth);
  }

  // v7.0.6 + v8.0: Strict active-class start key resolver (NEVER seeds all 6 class starts when class or tree is known!)
  function getActiveModeStartKeys(forMode = treeState.mode) {
    const out = [];
    if (!liveTreeData) return out;
    if (forMode === "asc") {
      const nodes = getActiveTreeNodes();
      for (const n of nodes) if (n.kind === "ascStart") out.push(String(n.key));
      return out;
    }
    const rawCls = String(
      (pobImportState && pobImportState.className) ||
      (pobSheet && pobSheet.className) ||
      (hasCustomTargetBuild() && targetBuildState && targetBuildState.className) ||
      (activeGuidePack && activeGuidePack.class && activeGuidePack.class.baseClass) ||
      (liveServerState && liveServerState.character && liveServerState.character.class) || ""
    ).trim();
    let cls = rawCls.toLowerCase();
    // Map ascendancy name -> base class if character.class holds an ascendancy (e.g. "Gemling Legionnaire" -> "mercenary")
    if (cls && Array.isArray(treeState.ascList) && treeState.ascList.length) {
      const ascHit = treeState.ascList.find(a =>
        a && (String(a.name || "").toLowerCase() === cls || String(a.internalId || "").toLowerCase() === cls)
      );
      if (ascHit && ascHit.className) cls = String(ascHit.className).trim().toLowerCase();
    }
    const matched = [];
    const allMainStarts = [];
    for (const n of treeState.mainNodes) {
      if (n.kind !== "classStart") continue;
      allMainStarts.push(String(n.key));
      if (cls && Array.isArray(n.classesStart) && n.classesStart.some(c => {
        const cl = String(c || "").trim().toLowerCase();
        return cl === cls || cls.includes(cl);
      })) {
        matched.push(String(n.key));
      }
    }
    if (matched.length) return matched;
    // Fallback: infer start hub directly connected to allocated or target nodes (strictly 1 hub, not all 6!)
    const probeSet = (pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0)
      ? pobImportState.nodes
      : (hasCustomTargetBuild() ? targetBuildState.nodes : null);
    if (probeSet && probeSet.size && treeState.mainAdj) {
      const adjHits = [];
      for (const sk of allMainStarts) {
        const nbrs = treeState.mainAdj[sk] || [];
        if (nbrs.some(nb => probeSet.has(nb))) adjHits.push(sk);
      }
      if (adjHits.length) return [adjHits[0]];
    }
    return allMainStarts.length ? [allMainStarts[0]] : [];
  }

  function computeUniversalShortestPath(targetNode, allocatedSet) {
    if (!targetNode || !liveTreeData || targetNode.kind === "classStart" || targetNode.kind === "ascStart") return [];
    const tKey = String(targetNode.key);
    if (allocatedSet && allocatedSet.has(tKey)) return [];
    const isAsc = Boolean(targetNode.asc);
    const adj = isAsc
      ? (treeState.ascAdjByName[resolveAscBucketName(targetNode.asc || getEffectiveSelectedAscName())] || {})
      : (treeState.mainAdj || {});
    if (!adj[tKey]) return [targetNode];

    const seeds = [];
    const seedSet = new Set();
    const startKeys = getActiveModeStartKeys(isAsc ? "asc" : "main");
    for (const sk of startKeys) {
      if (adj[sk] && !seedSet.has(sk)) { seedSet.add(sk); seeds.push(sk); }
    }
    if (allocatedSet) {
      for (const k of allocatedSet) {
        const ks = String(k);
        if (adj[ks] && !seedSet.has(ks)) { seedSet.add(ks); seeds.push(ks); }
      }
    }
    if (!seeds.length) return [targetNode];

    const preferSet = hasCustomTargetBuild()
      ? targetBuildState.nodes
      : null;
    const isPreferred = (k) => {
      if (preferSet && preferSet.has(k)) return true;
      const nd = treeState.nodeByKey[k];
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
      // Tie-break equal-length shortest paths in favor of Target Build / Guide Pack nodes!
      for (let pass = 0; pass < 2; pass++) {
        for (let i = 0; i < nbrs.length; i++) {
          const nb = nbrs[i];
          if (visited.has(nb)) continue;
          const pref = isPreferred(nb);
          if ((pass === 0) !== pref) continue;
          const nbNode = treeState.nodeByKey[nb];
          // Never path THROUGH a classStart/ascStart hub into another class's side of the tree
          if (nb !== tKey && nbNode && (nbNode.kind === "classStart" || nbNode.kind === "ascStart")) continue;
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
      const nObj = treeState.nodeByKey[walk];
      if (nObj && nObj.kind !== "classStart" && nObj.kind !== "ascStart" && !(allocatedSet && allocatedSet.has(walk))) {
        path.push(nObj);
      }
      walk = parent[walk];
    }
    path.reverse();
    return path.length ? path : [targetNode];
  }

  function pruneDisconnectedUniversal(allocatedSet, forMode = treeState.mode) {
    if (!allocatedSet || !allocatedSet.size || !liveTreeData) return 0;
    const isAsc = forMode === "asc";
    const adj = isAsc
      ? (treeState.ascAdjByName[resolveAscBucketName(getEffectiveSelectedAscName())] || {})
      : (treeState.mainAdj || {});
    const modeKeys = new Set();
    const activeNodes = isAsc ? getActiveTreeNodes() : treeState.mainNodes;
    for (const n of activeNodes) {
      if (n && n.key && n.kind !== "classStart" && n.kind !== "ascStart") modeKeys.add(String(n.key));
    }
    const startSeeds = [];
    for (const n of activeNodes) {
      if (n && (n.kind === "classStart" || n.kind === "ascStart")) startSeeds.push(String(n.key));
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
        const nb = nbrs[i];
        if (!reachable.has(nb) && modeKeys.has(nb) && allocatedSet.has(nb)) {
          reachable.add(nb);
          q.push(nb);
        }
      }
    }
    // Only prune if at least 1 start-connected node remains OR all remaining nodes in this mode became isolated
    let pruned = 0;
    for (const k of [...allocatedSet]) {
      if (modeKeys.has(k) && !reachable.has(k)) {
        allocatedSet.delete(k);
        pruned++;
      }
    }
    return pruned;
  }

  function fitBuildNodes(smooth = true) {
    if (!liveTreeData) return;
    treeState.focusedStepIdx = null;
    let ns;
    if (treeState.mode === "asc") {
      ns = getActiveTreeNodes();
    } else if (targetBuildState && targetBuildState.nodes && targetBuildState.nodes.size > 0) {
      const curSet = getCurrentAllocatedKeySet();
      ns = treeState.mainNodes.filter(n => targetBuildState.nodes.has(n.key) || curSet.has(n.key));
      if (!ns.length) ns = getActiveTreeNodes();
    } else if (pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0) {
      const matchGuide = isPobImportMatchingActiveGuide();
      ns = treeState.mainNodes.filter(n =>
        pobImportState.nodes.has(n.key) ||
        (matchGuide && n.build && !n.build.isAsc && (treeState.showWeaponSets || n.build.weaponSet === 0))
      );
      if (!ns.length) ns = getActiveTreeNodes();
    } else if (!hasActiveTreeGuide()) {
      const fSet = getFreeformNodeSet();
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
    if (!node || !liveTreeData) return;
    const isAscNode = Boolean(node.asc);
    if (isAscNode) {
      const normAsc = normalizeAscName(node.asc);
      if (normAsc) treeState.selectedAscName = normAsc;
      if (treeState.mode !== "asc") {
        treeState.mode = "asc";
        document.getElementById("viewAscBtn").classList.add("active");
        document.getElementById("viewMainBtn").classList.remove("active");
      }
      syncTreeAscSelectUi();
      updateTreeDirective();
    } else if (treeState.mode !== "main") {
      treeState.mode = "main";
      document.getElementById("viewMainBtn").classList.add("active");
      document.getElementById("viewAscBtn").classList.remove("active");
      syncTreeAscSelectUi();
      updateTreeDirective();
    }
    if (node.build && (node.build.weaponSet === 1 || node.build.weaponSet === 2) && !treeState.showWeaponSets) {
      treeState.showWeaponSets = true;
      const wsBtn = document.getElementById("toggleWsBtn");
      wsBtn.classList.add("btn-blue");
      wsBtn.classList.remove("btn-ghost");
      document.getElementById("wsLegendSpan").style.display = "inline";
    }
    treeState.searchHighlight = { key: node.key, until: performance.now() + 6500 };
    spawnRipple(node, rippleColor || "#38bdf8");
    setCameraTarget(node.x, node.y, isAscNode ? 0.28 : 0.34, smooth !== false);
    drawTree();
  }

  function getCurrentAllocatedKeySet() {
    if (pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0) {
      return pobImportState.nodes;
    }
    if (!hasActiveTreeGuide()) {
      return getFreeformNodeSet();
    }
    const out = new Set();
    if (!liveTreeData) return out;
    const allocOrders = getAllocatedOrderSet();
    const ascDone = state.ascAllocatedCount || 0;
    for (const n of liveTreeData.nodes) {
      if (!n.build) continue;
      if (n.build.isAsc) {
        if (n.build.order <= ascDone) out.add(String(n.key));
      } else if (n.build.weaponSet === 0 && allocOrders.has(n.build.order)) {
        out.add(String(n.key));
      }
    }
    return out;
  }

  function hasCustomTargetBuild() {
    return Boolean(targetBuildState && targetBuildState.nodes && targetBuildState.nodes.size > 0);
  }

  // v7.0.4 + v7.3.0: Universal Guide Pack Diff (works for ANY class guide pack + multi-stage spec switcher!)
  function getGuideSpecOverrideSet() {
    if (hasCustomTargetBuild() || guideSelectedSpecIndex === null || !activeGuideTargetBundle) return null;
    const sp = findSpecByIndex(activeGuideTargetBundle.specs, guideSelectedSpecIndex);
    if (!sp || !Array.isArray(sp.nodes) || !sp.nodes.length) return null;
    return new Set(sp.nodes.map(String));
  }

  // v8.0 Single Guided Next-Node Algorithm (Eliminates competing green frontier paths!)
  function computeGuidedNextPath({ mode = treeState.mode, ownedSet = null, remainingSet = null, activeStartKeys = null, adj = null, orderedGuideNodes = null } = {}) {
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
    if (!liveTreeData || !remainingSet || remainingSet.size === 0) return emptyRes;

    const isAsc = mode === "asc";
    const graphAdj = adj || (isAsc
      ? (treeState.ascAdjByName[resolveAscBucketName(getEffectiveSelectedAscName())] || {})
      : (treeState.mainAdj || {}));
    const startKeysList = Array.isArray(activeStartKeys) && activeStartKeys.length
      ? activeStartKeys.map(String)
      : getActiveModeStartKeys(mode);

    const ownedOrStart = new Set();
    const seeds = [];
    for (const sk of startKeysList) {
      if (graphAdj[sk] && !ownedOrStart.has(sk)) {
        ownedOrStart.add(sk);
        seeds.push(sk);
      }
    }
    if (ownedSet) {
      for (const ok of ownedSet) {
        const ks = String(ok);
        if (graphAdj[ks] && !ownedOrStart.has(ks)) {
          ownedOrStart.add(ks);
          seeds.push(ks);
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

    const isMajorMilestone = (nd) => Boolean(nd && (nd.kind === "keystone" || nd.kind === "notable" || nd.kind === "jewel"));

    // Branch A: Sequential guide order exists (n.build.order & no specOverrideSet)
    const hasSeqOrder = Array.isArray(orderedGuideNodes) && orderedGuideNodes.length > 0 &&
      orderedGuideNodes.some(n => n && n.build && typeof n.build.order === "number");
    if (hasSeqOrder) {
      const seqList = orderedGuideNodes
        .filter(n => n && n.key && remainingSet.has(String(n.key)))
        .slice()
        .sort((a, b) => ((a.build && a.build.order) || 9999) - ((b.build && b.build.order) || 9999));
      if (!seqList.length) return emptyRes;

      let firstNode = null;
      let firstParent = null;
      for (const rn of seqList) {
        const nbrs = graphAdj[rn.key] || [];
        let bestP = null;
        for (const nb of nbrs) {
          if (ownedOrStart.has(nb)) {
            if (!bestP || (ownedSet && ownedSet.has(nb))) bestP = nb;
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
          // Prefer lowest-order remaining node directly adjacent to current tail
          const tailNbrs = new Set(graphAdj[tailKey] || []);
          for (const cand of seqList) {
            const ck = String(cand.key);
            if (!usedInTrail.has(ck) && tailNbrs.has(ck)) {
              picked = cand;
              break;
            }
          }
          // Otherwise lowest-order remaining node adjacent to any node already in trail
          if (!picked) {
            for (const cand of seqList) {
              const ck = String(cand.key);
              if (usedInTrail.has(ck)) continue;
              const cnbrs = graphAdj[ck] || [];
              if (cnbrs.some(nb => usedInTrail.has(nb))) {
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
          const nb = nbrs[i];
          if (visited.has(nb)) continue;
          const nbNode = treeState.nodeByKey[nb];
          if (nbNode && (nbNode.kind === "classStart" || nbNode.kind === "ascStart")) continue;
          const inRem = remainingSet.has(nb);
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
      const fallbackKey = [...remainingSet][0];
      return fallbackKey ? finalizeTrail([fallbackKey], null) : emptyRes;
    }

    const activeIntel = getActiveTargetIntel();
    const targetJewelsMap = (activeIntel && activeIntel.targetJewels) ? activeIntel.targetJewels : {};
    let bestGoal = null;
    let bestScore = -Infinity;
    let bestDist = Infinity;
    let bestKindW = -1;

    for (const gk of bfs.reachedGoals) {
      const nd = treeState.nodeByKey[gk];
      const d = bfs.dist[gk];
      let kindW = 20;
      if (nd) {
        if (nd.kind === "keystone") kindW = 105;
        else if (nd.kind === "jewel" && targetJewelsMap[gk]) kindW = 95;
        else if (nd.kind === "notable") kindW = 88;
        else if (nd.kind === "jewel") kindW = 78;
      }
      let powerBonus = 0;
      const np = nd ? getNodePowerForNode(nd) : null;
      if (np) {
        const normP = Number(np.normalizedPower || 0);
        if (normP > 0) powerBonus = treeClamp(normP * 50, 0, 50);
        else if (Number(np.clearDpsPct || 0) > 0) powerBonus = treeClamp(Number(np.clearDpsPct) * 6, 0, 50);
      }
      const nbrs = graphAdj[gk] || [];
      let ownedNeighbors = 0;
      for (let i = 0; i < nbrs.length; i++) {
        if (ownedOrStart.has(nbrs[i])) ownedNeighbors++;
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

  function computeGuidePackDiff(forMode = treeState.mode) {
    if (!isPobImportMatchingActiveGuide() || !liveTreeData) return null;
    const isAsc = forMode === "asc";
    const startKeys = new Set(treeState.allStartKeys);
    const ascBucket = isAsc ? resolveAscBucketName(getActiveGuideAscName() || getEffectiveSelectedAscName()) : "";
    const activeNodes = isAsc
      ? (treeState.ascNodesByName[ascBucket] || getActiveTreeNodes())
      : treeState.mainNodes;
    const specOverrideSet = getGuideSpecOverrideSet();
    const validKeySet = new Set();
    const guideCoreKeys = new Set();
    const guideAnyKeys = new Set();
    const remainingNodes = [];
    for (const n of activeNodes) {
      if (!n || !n.key || n.kind === "classStart" || n.kind === "ascStart") continue;
      validKeySet.add(n.key);
      if (specOverrideSet) {
        if (specOverrideSet.has(n.key)) {
          guideAnyKeys.add(n.key);
          guideCoreKeys.add(n.key);
          if (!pobImportState.nodes.has(n.key)) remainingNodes.push(n);
        }
      } else if (n.build && (isAsc ? n.build.isAsc : !n.build.isAsc)) {
        guideAnyKeys.add(n.key);
        if (isAsc || n.build.weaponSet === 0) {
          guideCoreKeys.add(n.key);
          if (!pobImportState.nodes.has(n.key)) remainingNodes.push(n);
        }
      }
    }
    remainingNodes.sort((a, b) => ((a.build && a.build.order) || 9999) - ((b.build && b.build.order) || 9999));

    const matched = [];
    const refunds = [];
    for (const nk of pobImportState.nodes) {
      if (startKeys.has(nk) || !validKeySet.has(nk)) continue;
      if (guideCoreKeys.has(nk)) matched.push(nk);
      else if (!guideAnyKeys.has(nk)) refunds.push(nk);
    }
    const remaining = remainingNodes.map(n => n.key);
    const remainingSet = new Set(remaining);

    // Count refunds on the OTHER mode (e.g. ascendancy refunds while viewing main tree) so nothing is ever hidden
    const otherNodes = isAsc
      ? treeState.mainNodes
      : (treeState.ascNodesByName[resolveAscBucketName(getActiveGuideAscName() || getEffectiveSelectedAscName())] || []);
    const otherValid = new Set();
    const otherGuide = new Set();
    for (const n of otherNodes) {
      if (!n || !n.key || n.kind === "classStart" || n.kind === "ascStart") continue;
      otherValid.add(n.key);
      if (specOverrideSet) {
        if (specOverrideSet.has(n.key)) otherGuide.add(n.key);
      } else if (n.build && (isAsc ? !n.build.isAsc : n.build.isAsc)) {
        otherGuide.add(n.key);
      }
    }
    let otherRefundCount = 0;
    for (const nk of pobImportState.nodes) {
      if (!startKeys.has(nk) && otherValid.has(nk) && !otherGuide.has(nk)) otherRefundCount++;
    }

    const adj = isAsc ? (treeState.ascAdjByName[ascBucket] || {}) : (treeState.mainAdj || {});
    const guided = computeGuidedNextPath({
      mode: forMode,
      ownedSet: pobImportState.nodes,
      remainingSet,
      activeStartKeys: getActiveModeStartKeys(forMode),
      adj,
      orderedGuideNodes: specOverrideSet ? null : remainingNodes
    });
    const nextKeys = guided.guidedNextKey ? new Set([guided.guidedNextKey]) : new Set();
    return { matched, refunds, remaining, remainingSet, nextKeys, guided, otherRefundCount, totalTarget: guideCoreKeys.size };
  }

  function computeTargetAttrMismatches(forMode = "main") {
    if (forMode === "asc") return [];
    if (!pobImportState || !pobImportState.nodes || !pobImportState.nodes.size) return [];
    const myMap = pobImportState.attributeOverrides;
    if (!myMap || typeof myMap !== "object") return [];
    const intel = getActiveTargetIntel();
    const tgtMap = intel.attributeOverrides;
    if (!tgtMap || typeof tgtMap !== "object") return [];

    let targetNodeSet = null;
    if (hasCustomTargetBuild()) {
      targetNodeSet = targetBuildState.nodes;
    } else if (isPobImportMatchingActiveGuide()) {
      const specOv = getGuideSpecOverrideSet();
      if (specOv) {
        targetNodeSet = specOv;
      } else if (intel.activeSpec && Array.isArray(intel.activeSpec.nodes) && intel.activeSpec.nodes.length) {
        targetNodeSet = new Set(intel.activeSpec.nodes.map(String));
      } else if (treeState.mainNodes && treeState.mainNodes.length) {
        targetNodeSet = new Set(treeState.mainNodes.filter(n => n && n.build && !n.build.isAsc).map(n => n.key));
      }
    }
    if (!targetNodeSet || !targetNodeSet.size) return [];

    const out = [];
    for (const nk of pobImportState.nodes) {
      if (!targetNodeSet.has(nk)) continue;
      const myAttr = normalizeAttrOverrideName(myMap[nk]);
      const targetAttr = normalizeAttrOverrideName(tgtMap[nk]);
      if (myAttr && targetAttr && myAttr !== targetAttr) {
        out.push({ key: String(nk), myAttr, targetAttr, node: treeState.nodeByKey[String(nk)] || null });
      }
    }
    return out;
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
      showToast(`Attr Swap ${pos}/${list.length}: ${item.myAttr} → ${item.targetAttr}${list.length > 1 ? " (click again for next)" : ""}`);
    } else {
      if (treeState.mode !== "main") {
        treeState.mode = "main";
        const vm = document.getElementById("viewMainBtn");
        const va = document.getElementById("viewAscBtn");
        if (vm) vm.classList.add("active");
        if (va) va.classList.remove("active");
        syncTreeAscSelectUi();
        updateTreeDirective();
      }
      showToast(`Attr Swap ${pos}/${list.length}: Node #${item.key} (${item.myAttr} → ${item.targetAttr})`);
    }
  }

  function computeUniversalTargetDiff(forMode = treeState.mode) {
    if (!hasCustomTargetBuild()) return null;
    const curAlloc = getCurrentAllocatedKeySet();
    const targetSet = targetBuildState.nodes;
    const startKeys = new Set(treeState.allStartKeys);
    if (liveTreeData && liveTreeData.mercStartKey) startKeys.add(liveTreeData.mercStartKey);
    if (liveTreeData && liveTreeData.gemlingStartKey) startKeys.add(liveTreeData.gemlingStartKey);

    // Filter strictly to real passive nodes that exist in the requested tree mode (excludes hidden PoE 2 campaign
    // quest reward nodes like Tattoo of Ngamahu / Venom Draught and prevents Ascendancy nodes leaking into Main count!)
    const useAsc = forMode === "asc";
    const ascBucket = useAsc ? resolveAscBucketName(getEffectiveSelectedAscName()) : "";
    const activeNodes = !liveTreeData
      ? []
      : (useAsc ? (treeState.ascNodesByName[ascBucket] || treeState.ascNodes || []) : treeState.mainNodes);
    const validKeySet = new Set();
    for (const n of activeNodes) {
      if (n && n.key && n.kind !== "classStart" && n.kind !== "ascStart") validKeySet.add(n.key);
    }

    const matched = [];
    const refunds = [];
    const remaining = [];
    for (const nk of curAlloc) {
      if (startKeys.has(nk) || !validKeySet.has(nk)) continue;
      if (targetSet.has(nk)) matched.push(nk);
      else refunds.push(nk);
    }
    const remainingSet = new Set();
    for (const nk of targetSet) {
      if (startKeys.has(nk) || curAlloc.has(nk) || !validKeySet.has(nk)) continue;
      remaining.push(nk);
      remainingSet.add(nk);
    }

    // Single Guided Next-Node Algorithm (strictly 1 green node + ordered trail to winning goal!)
    const adj = !liveTreeData
      ? {}
      : (useAsc ? (treeState.ascAdjByName[ascBucket] || {}) : (treeState.mainAdj || {}));
    const guided = computeGuidedNextPath({
      mode: forMode,
      ownedSet: curAlloc,
      remainingSet,
      activeStartKeys: getActiveModeStartKeys(forMode),
      adj,
      orderedGuideNodes: null
    });
    const nextKeys = guided.guidedNextKey ? new Set([guided.guidedNextKey]) : new Set();
    return { matched, refunds, remaining, remainingSet, nextKeys, guided, curAlloc, targetSet, startKeys, validKeySet };
  }

  function getActiveTreeClassContext() {
    const baseCls = String(
      (pobImportState && pobImportState.className) ||
      (pobSheet && pobSheet.className) ||
      (activeGuidePack && activeGuidePack.class && activeGuidePack.class.baseClass) ||
      (targetBuildState && targetBuildState.className) || ""
    ).trim();
    const ascCls = String(
      (pobImportState && pobImportState.ascendClassName) ||
      (pobSheet && pobSheet.ascendancyName) ||
      (activeGuidePack && activeGuidePack.class && activeGuidePack.class.ascendancy) ||
      (targetBuildState && targetBuildState.ascendClassName) ||
      (liveServerState && liveServerState.character && liveServerState.character.class) || ""
    ).trim();
    return { baseCls, ascCls };
  }

  // v7.0.7: Resolve class/ascendancy switchable passive node variants (Witch vs Sorceress,
  // Duelist vs Mercenary, Huntress vs Ranger, Warrior vs Marauder, Shadow vs Monk, Druid vs Templar,
  // Abyssal Lich vs Lich) + imported Attribute (+5 Str/Dex/Int) overrides!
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
    const tgtIntelAttr = getActiveTargetIntel().attributeOverrides;
    const attrChoice = normalizeAttrOverrideName(
      (pobImportState && pobImportState.attributeOverrides && pobImportState.attributeOverrides[nk]) ||
      (tgtIntelAttr && tgtIntelAttr[nk]) || ""
    );
    if (attrChoice && (/^attribute$/i.test(name) || stats.some(s => /\+5 to any Attribute/i.test(s)))) {
      name = attrChoice;
      stats = stats.length
        ? stats.map(s => s.replace(/(\+\d+\s+to\s+)any Attribute/i, `$1${attrChoice}`))
        : [`+5 to ${attrChoice}`];
    }
    return { name, stats, glyph };
  }

  function hasAnyWeaponSetPassives() {
    if (pobImportState && pobImportState.passiveWeaponSets && Object.keys(pobImportState.passiveWeaponSets).length > 0) return true;
    const tWs = getActiveTargetIntel().passiveWeaponSets;
    if (tWs && Object.keys(tWs).length > 0) return true;
    if (hasActiveTreeGuide() && treeState.mainNodes && treeState.mainNodes.some(n => n.build && (n.build.weaponSet === 1 || n.build.weaponSet === 2))) return true;
    return false;
  }

  function syncWeaponSetsUi(autoEnableIfPresent = false) {
    const hasWs = hasAnyWeaponSetPassives();
    if (autoEnableIfPresent) {
      treeState.showWeaponSets = hasWs;
    }
    const wsBtn = document.getElementById("toggleWsBtn");
    if (wsBtn) {
      wsBtn.classList.toggle("btn-blue", treeState.showWeaponSets);
      wsBtn.classList.toggle("btn-ghost", !treeState.showWeaponSets);
    }
    const wsLeg = document.getElementById("wsLegendSpan");
    if (wsLeg) wsLeg.style.display = (treeState.showWeaponSets && hasWs) ? "inline" : "none";
  }

  // Gate #4 CRITICAL-2 + v8.0 Guided Next-Node Single-Path Context (built ONCE per frame)
  function buildNodeStateFrameCtx() {
    const attrMismatches = computeTargetAttrMismatches(treeState.mode);
    const attrMismatchMap = new Map();
    for (const am of attrMismatches) attrMismatchMap.set(am.key, am);
    const activeStartKeys = getActiveModeStartKeys(treeState.mode);
    const activeStartKeySet = new Set(activeStartKeys);
    const hasTarget = hasCustomTargetBuild();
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
        hasPob: !!(pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0),
        pobNodes: (pobImportState && pobImportState.nodes) ? pobImportState.nodes : null,
        pobWs: (pobImportState && pobImportState.passiveWeaponSets) ? pobImportState.passiveWeaponSets : null,
        targetWs: getActiveTargetIntel().passiveWeaponSets || null,
        pobMatchesGuide: false,
        guideDiff: null,
        guideSpecNodeSet: null,
        showGuide: false,
        freeformSet: null,
        allocOrderSet: null,
        nextMainOrder: null,
        ascDone: state.ascAllocatedCount || 0,
        showWs: !!treeState.showWeaponSets,
        attrMismatchMap,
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
    const hasPob = !!(pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0);
    const pobMatchesGuide = hasPob && isPobImportMatchingActiveGuide();
    const showGuide = !hasPob && hasActiveTreeGuide();
    const guideDiff = pobMatchesGuide ? computeGuidePackDiff(treeState.mode) : null;
    const guideSpecNodeSet = getGuideSpecOverrideSet();
    const allocOrderSet = showGuide ? getAllocatedOrderSet() : null;
    let nextMainOrder = null;
    if (showGuide && allocOrderSet) {
      const cap = getMainTargetCount();
      for (let o = 1; o <= cap; o++) {
        if (!allocOrderSet.has(o)) { nextMainOrder = o; break; }
      }
    }

    let guided = (guideDiff && guideDiff.guided) ? guideDiff.guided : null;
    if (!guided && showGuide && liveTreeData) {
      const isAsc = treeState.mode === "asc";
      const ascBucket = isAsc ? resolveAscBucketName(getActiveGuideAscName() || getEffectiveSelectedAscName()) : "";
      const activeNodes = isAsc
        ? (treeState.ascNodesByName[ascBucket] || getActiveTreeNodes())
        : treeState.mainNodes;
      const owned = new Set();
      const remSet = new Set();
      const remNodes = [];
      const ascDone = state.ascAllocatedCount || 0;
      for (const n of activeNodes) {
        if (!n || !n.key || n.kind === "classStart" || n.kind === "ascStart") continue;
        if (guideSpecNodeSet) {
          if (guideSpecNodeSet.has(n.key)) {
            remSet.add(n.key);
            remNodes.push(n);
          }
        } else if (n.build && (isAsc ? n.build.isAsc : (!n.build.isAsc && n.build.weaponSet === 0))) {
          const isAlloc = isAsc ? (n.build.order <= ascDone) : Boolean(allocOrderSet && allocOrderSet.has(n.build.order));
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
      pobNodes: hasPob ? pobImportState.nodes : null,
      pobWs: (hasPob && pobImportState.passiveWeaponSets) ? pobImportState.passiveWeaponSets : null,
      targetWs: getActiveTargetIntel().passiveWeaponSets || null,
      pobMatchesGuide,
      guideDiff,
      guideSpecNodeSet,
      showGuide,
      freeformSet: (!hasPob && !showGuide) ? getFreeformNodeSet() : null,
      allocOrderSet,
      nextMainOrder,
      ascDone: state.ascAllocatedCount || 0,
      showWs: !!treeState.showWeaponSets,
      attrMismatchMap,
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
    if (node.kind === "classStart" || node.kind === "ascStart") return "start";
    const ctxObj = fctx || buildNodeStateFrameCtx();
    const isSingleGuidedNext = Boolean(ctxObj.guidedNextKey && node.key === ctxObj.guidedNextKey);
    if (ctxObj.hasTarget && ctxObj.targetDiff) {
      const td = ctxObj.targetDiff;
      const inCur = td.curAlloc.has(node.key);
      const inTgt = td.targetSet.has(node.key);
      const curWs = ctxObj.pobWs ? Number(ctxObj.pobWs[node.key] || 0) : 0;
      const tgtWs = ctxObj.targetWs ? Number(ctxObj.targetWs[node.key] || 0) : 0;
      if (inCur && inTgt) {
        if (ctxObj.showWs && (curWs === 1 || (!curWs && tgtWs === 1))) return "ws1";
        if (ctxObj.showWs && (curWs === 2 || (!curWs && tgtWs === 2))) return "ws2";
        return "allocated";
      }
      if (inCur && !inTgt) return "refund";
      if (isSingleGuidedNext) return "next";
      if (inTgt) {
        if (ctxObj.showWs && tgtWs === 1) return "ws1";
        if (ctxObj.showWs && tgtWs === 2) return "ws2";
        return "planned";
      }
      return "bg";
    }
    if (ctxObj.hasPob) {
      const hasInPob = ctxObj.pobNodes.has(node.key);
      const impWs = ctxObj.pobWs ? Number(ctxObj.pobWs[node.key] || 0) : 0;
      // Imported builds without a matching guide pack render allocated nodes in Gold (or Cyan/Violet for Set I/II)!
      if (!ctxObj.pobMatchesGuide) {
        if (!hasInPob) return "bg";
        if (ctxObj.showWs && impWs === 1) return "ws1";
        if (ctxObj.showWs && impWs === 2) return "ws2";
        return "allocated";
      }
      if (ctxObj.guideSpecNodeSet) {
        const inSpec = ctxObj.guideSpecNodeSet.has(node.key);
        const tgtWs = ctxObj.targetWs ? Number(ctxObj.targetWs[node.key] || 0) : 0;
        if (hasInPob && inSpec) {
          if (ctxObj.showWs && (impWs === 1 || (!impWs && tgtWs === 1))) return "ws1";
          if (ctxObj.showWs && (impWs === 2 || (!impWs && tgtWs === 2))) return "ws2";
          return "allocated";
        }
        if (hasInPob && !inSpec) return "refund";
        if (isSingleGuidedNext) return "next";
        if (inSpec) {
          if (ctxObj.showWs && tgtWs === 1) return "ws1";
          if (ctxObj.showWs && tgtWs === 2) return "ws2";
          return "planned";
        }
        return "bg";
      }
      if (!node.build) return hasInPob ? "refund" : (isSingleGuidedNext ? "next" : "bg");
      if (node.build.isAsc) {
        if (hasInPob) return "allocated";
        return isSingleGuidedNext ? "next" : "planned";
      }
      if (hasInPob) {
        const effWs = impWs || Number(node.build.weaponSet || 0);
        if (ctxObj.showWs && effWs === 1) return "ws1";
        if (ctxObj.showWs && effWs === 2) return "ws2";
        return "allocated";
      }
      if (node.build.weaponSet === 1) return ctxObj.showWs ? "ws1" : "bg";
      if (node.build.weaponSet === 2) return ctxObj.showWs ? "ws2" : "bg";
      return isSingleGuidedNext ? "next" : "planned";
    }
    if (!ctxObj.showGuide) {
      return (ctxObj.freeformSet && ctxObj.freeformSet.has(String(node.key))) ? "allocated" : "bg";
    }
    if (ctxObj.guideSpecNodeSet) {
      if (isSingleGuidedNext) return "next";
      if (!ctxObj.guideSpecNodeSet.has(node.key)) return "bg";
      const tgtWs = ctxObj.targetWs ? Number(ctxObj.targetWs[node.key] || 0) : 0;
      if (ctxObj.showWs && tgtWs === 1) return "ws1";
      if (ctxObj.showWs && tgtWs === 2) return "ws2";
      return "planned";
    }
    if (isSingleGuidedNext) return "next";
    if (!node.build) return "bg";
    if (node.build.isAsc) {
      if (node.build.order <= ctxObj.ascDone) return "allocated";
      return isSingleGuidedNext ? "next" : "planned";
    }
    if (node.build.weaponSet === 1) return ctxObj.showWs ? "ws1" : "bg";
    if (node.build.weaponSet === 2) return ctxObj.showWs ? "ws2" : "bg";
    if (ctxObj.allocOrderSet && ctxObj.allocOrderSet.has(node.build.order)) return "allocated";
    return isSingleGuidedNext ? "next" : "planned";
  }

  function isNodeInStep(node, step) {
    if (!step || !node || !node.build) return false;
    if (treeState.mode === "asc" && !node.build.isAsc) return false;
    if (treeState.mode === "main" && (node.build.isAsc || node.build.weaponSet !== 0)) return false;
    return node.build.order >= step.start && node.build.order <= step.end;
  }

  function isNodeInFocusedStep(node) {
    if (!treeState.focusedStepIdx || !node || !node.build) return false;
    if (!isPobImportMatchingActiveGuide() && !hasActiveTreeGuide()) return false;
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
    if (!liveTreeData) {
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
      if (hnState !== "allocated" && hnState !== "refund" && hnState !== "start") {
        if (!pobImportState && hasActiveTreeGuide() && treeState.mode === "main" && treeState.hoverNode.build &&
            !treeState.hoverNode.build.isAsc && treeState.hoverNode.build.weaponSet === 0) {
          for (const pn of computePathToAllocateNode(treeState.hoverNode)) hoverPathKeys.add(pn.key);
        } else if (pobImportState || !hasActiveTreeGuide()) {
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
    const edgeLayers = { bg: [], planned: [], guidedTrail: [], ws1: [], ws2: [], power: [], refund: [], next: [], allocated: [] };
    const powerOn = !!treeState.showNodePower;
    const guidedNextEdgeKey = frameCtx.guidedNextEdgeKey || null;
    const guidedTrailEdgeSet = frameCtx.guidedTrailEdgeSet || null;

    for (const item of activeEdges) {
      const { na, nb } = item;
      if ((na.x < viewMinX && nb.x < viewMinX) || (na.x > viewMaxX && nb.x > viewMaxX) ||
          (na.y < viewMinY && nb.y < viewMinY) || (na.y > viewMaxY && nb.y > viewMaxY)) {
        continue;
      }
      const sa = getNodeState(na, frameCtx), sb = getNodeState(nb, frameCtx);
      const ek = canonEdgeKey(na.key, nb.key);
      let layer = "bg";
      if ((sa === "refund" && (sb === "refund" || sb === "start" || sb === "allocated" || sb === "ws1" || sb === "ws2")) ||
          (sb === "refund" && (sa === "refund" || sa === "start" || sa === "allocated" || sa === "ws1" || sa === "ws2"))) {
        layer = "refund";
      } else if ((sa === "allocated" || sa === "start") && (sb === "allocated" || sb === "start")) {
        layer = "allocated";
      } else if (guidedNextEdgeKey && ek === guidedNextEdgeKey) {
        layer = "next";
      } else if (guidedTrailEdgeSet && guidedTrailEdgeSet.has(ek)) {
        layer = "guidedTrail";
      } else if ((sa === "ws1" || sb === "ws1") && sa !== "bg" && sb !== "bg" && sa !== "ws2" && sb !== "ws2") {
        layer = "ws1";
      } else if ((sa === "ws2" || sb === "ws2") && sa !== "bg" && sb !== "bg" && sa !== "ws1" && sb !== "ws1") {
        layer = "ws2";
      } else if (powerOn) {
        const npA = (sa !== "allocated" && sa !== "start") ? getNodePowerForNode(na) : null;
        const npB = (sb !== "allocated" && sb !== "start") ? getNodePowerForNode(nb) : null;
        const pwA = npA ? Number(npA.normalizedPower || 0) : 0;
        const pwB = npB ? Number(npB.normalizedPower || 0) : 0;
        if (pwA >= 0.25 || pwB >= 0.25) {
          layer = "power";
        } else if (sa !== "bg" && sb !== "bg" && sa !== "refund" && sb !== "refund") {
          layer = "planned";
        }
      } else if (sa !== "bg" && sb !== "bg" && sa !== "refund" && sb !== "refund") {
        layer = "planned";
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
        { key: "planned",     color: "rgba(212, 106, 156, 0.70)", w: coreW * 0.92, dash: [4, 3.5] },
        { key: "guidedTrail", color: "rgba(201, 149, 130, 0.82)", w: coreW * 1.02, dash: [4, 3] },
        { key: "ws1",         color: "rgba(34, 211, 238, 0.80)",  w: coreW * 0.96, dash: null },
        { key: "ws2",         color: "rgba(167, 139, 250, 0.80)", w: coreW * 0.96, dash: null },
        { key: "power",       color: "rgba(143, 168, 255, 0.82)", w: coreW * 1.04, dash: null },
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
        { key: "planned",     kind: "guide",     widthScale: zoomLineMul * 0.90, dashed: [6, 5],   alpha: 0.82, haloScale: detailFade * 0.72 },
        { key: "guidedTrail", kind: "trail",     widthScale: zoomLineMul * 0.98, dashed: [5, 4],   alpha: 0.90, haloScale: detailFade * 0.65 },
        { key: "ws1",         kind: "weapon1",   widthScale: zoomLineMul * 1.02, dashed: false,    alpha: 0.92, haloScale: detailFade },
        { key: "ws2",         kind: "weapon2",   widthScale: zoomLineMul * 1.02, dashed: false,    alpha: 0.92, haloScale: detailFade },
        { key: "power",       kind: "power",     widthScale: zoomLineMul * 1.04, dashed: false,    alpha: 0.92, haloScale: detailFade },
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
            (aIn && (getNodeState(nb, frameCtx) === "allocated" || getNodeState(nb, frameCtx) === "start")) ||
            (bIn && (getNodeState(na, frameCtx) === "allocated" || getNodeState(na, frameCtx) === "start"))) {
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
      const np = (powerOn && st !== "allocated" && st !== "start") ? getNodePowerForNode(n) : null;
      const npNorm = np ? Number(np.normalizedPower || 0) : 0;
      const hasPower = Boolean(np && npNorm > 0.05);

      if (isGuidedNext) calloutTargetNode = n;

      // Inactive small nodes: ALWAYS single-path batch (1 beginPath + fill!)
      if (st === "bg" && n.kind === "small" && !hasPower && !isHover && !isSearchTarget) {
        bgSmallPts.push(p);
        continue;
      }
      // Inactive notables/jewels/keystones at Tier 0 Macro: crisp 1-fill + 0.75px hairline ONLY!
      if (tier0Macro && st === "bg" && !hasPower && !isHover && !isSearchTarget) {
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
      const nodeScale = isBeacon ? beaconScale : (st === "bg" && !hasPower ? bgScale : activeScale);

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
      else if ((st === "allocated" || st === "ws1" || st === "ws2" || st === "planned") && (n.kind === "notable" || n.kind === "jewel") && z >= 0.13) labelPrio = 240;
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
            : (st === "ws1" ? "#a5f3fc"
            : (st === "ws2" ? "#ddd6fe"
            : (hasPower && st === "bg" ? "#d8e2ff"
            : (st === "bg" ? "#8d99ae" : "#f0dbb0"))))));
          labelCandidates.push({ text: lblText, x: p.x, y: p.y + rad + 6, color: lblColor, prio: labelPrio });
        }
      }

      if (useAstNode) {
        const astKind = isStart
          ? "start"
          : (n.kind === "keystone" || n.kind === "notable" || n.kind === "jewel" ? n.kind : "small");
        const baseAstState = (st === "allocated" || st === "start") ? "allocated"
          : (st === "next" ? "next"
          : (st === "refund" ? "refund"
          : (st === "ws1" ? "weapon1"
          : (st === "ws2" ? "weapon2"
          : (st === "planned" ? "guide"
          : (hasPower ? "power" : "inactive"))))));
        const astState = isHover ? "hovered" : baseAstState;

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
          powerPct: hasPower ? Math.max(0.22, npNorm) : 0,
          glyph: mapTreeGlyphToAstrolabe(effMeta.glyph || n.glyph),
          pulse,
          selected: isSearchTarget,
          auraScale: isBeacon ? 1 : (st === "bg" && !hasPower ? 0 : auraFade),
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
          const swapTag = `${shortAttrCode(attrSwap.myAttr)[0]}→${shortAttrCode(attrSwap.targetAttr)[0]}`;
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
        const hNp = (powerOn && hState !== "allocated" && hState !== "start") ? getNodePowerForNode(hn) : null;
        if (hNp && (Math.abs(Number(hNp.clearDpsPct || 0)) >= 0.05 || Math.abs(Number(hNp.ehpPct || 0)) >= 0.05)) {
          const hp = worldToScreen(hn.x, hn.y);
          const dDps = Number(hNp.clearDpsPct || 0);
          const dEhp = Number(hNp.ehpPct || 0);
          const hops = Math.max(1, Number(hNp.hops || 1));
          const dpsLbl = pobNodePowerIsMinion ? "Minion DPS" : "DPS";
          const leadStr = Math.abs(dDps) >= Math.abs(dEhp) ? `${fmtPobPct(dDps)} ${dpsLbl}` : `${fmtPobPct(dEhp)} eHP`;
          const subParts = [];
          subParts.push(`${hops} pt${hops > 1 ? "s" : ""}${hops > 1 && Math.abs(dDps) >= 0.05 ? ` (${fmtPobPct(hNp.dpsPerPoint || (dDps / hops))}/pt)` : ""}`);
          if (Math.abs(dEhp) >= 0.05 && Math.abs(dDps) >= 0.05) subParts.push(`${fmtPobPct(dEhp)} eHP`);
          else if (hn.stats && hn.stats[0]) subParts.push(hn.stats[0].slice(0, 44));
          ast.drawFloatingCallout(ctx, hp.x, hp.y, `${leadStr} · ${hn.name}`, subParts.slice(0, 2).join("\n"), "#8fa8ff", r.width, r.height);
          calloutDrawn = true;
        }
      }

      // Priority 2: When Tree Heatmap is explicitly toggled ON, pin callout beside #1 visible notable
      if (!calloutDrawn && powerOn && Array.isArray(pobNodePowerNodes) && pobNodePowerNodes.length) {
        let bestTop = null;
        let bestNodeObj = null;
        for (const cand of pobNodePowerNodes.slice(0, 24)) {
          const nObj = treeState.nodeByKey[String(cand.nodeId)] ||
            (cand.stringId ? treeState.nodeByKey[String(cand.stringId)] : null) ||
            nodes.find(x => (x.name || "").toLowerCase() === (cand.name || "").toLowerCase());
          if (!nObj) continue;
          const cp = worldToScreen(nObj.x, nObj.y);
          if (cp.x < 36 || cp.x > r.width - 36 || cp.y < 36 || cp.y > r.height - 36) continue;
          bestTop = cand;
          bestNodeObj = nObj;
          if (nObj.kind === "notable" || nObj.kind === "keystone") break;
        }
        if (bestTop && bestNodeObj) {
          const cp = worldToScreen(bestNodeObj.x, bestNodeObj.y);
          const dDps = Number(bestTop.clearDpsPct || 0);
          const dEhp = Number(bestTop.ehpPct || 0);
          const hops = Math.max(1, Number(bestTop.hops || 1));
          const dpsLbl = pobNodePowerIsMinion ? "Minion DPS" : "DPS";
          const leadStr = Math.abs(dDps) >= Math.abs(dEhp) && Math.abs(dDps) >= 0.05
            ? `${fmtPobPct(dDps)} ${dpsLbl}`
            : `${fmtPobPct(dEhp)} eHP`;
          const subLine = `${hops} pt${hops > 1 ? "s" : ""}${hops > 1 && Math.abs(dDps) >= 0.05 ? ` · ${fmtPobPct(bestTop.dpsPerPoint || (dDps / hops))}/pt` : ""}`;
          ast.drawFloatingCallout(ctx, cp.x, cp.y, `${leadStr} · ${bestNodeObj.name || bestTop.name}`, subLine, "#8fa8ff", r.width, r.height);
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
    if (treeState.mode === "main" && isArcMercBuild() && liveTreeData.mercStartKey && treeState.nodeByKey[liveTreeData.mercStartKey] && z >= 0.14) {
      const ms = treeState.nodeByKey[liveTreeData.mercStartKey];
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
    if (!guided || !guided.guidedNextKey || !liveTreeData) return null;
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
    return `<button type="button" class="guided-next-hero-btn" data-fly-guided-next="${escHtml(gSum.nextNode.key)}" title="${escHtml(gSum.titleText)} — Click to fly here (C)">
      <span class="guided-next-sonar-dot" aria-hidden="true"></span>
      <span class="guided-next-hero-text">
        <span class="guided-next-hero-title">${escHtml(gSum.titleText)}</span>
        <span class="guided-next-hero-sub">${escHtml(gSum.subText)}</span>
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

    const { lvlPts, qPts, total, wsPts } = getTotalEarnedPoints();
    const isAsc = treeState.mode === "asc";
    const alloc = isAsc ? (state.ascAllocatedCount || 0) : getAllocatedCount();
    const maxPts = isAsc ? 8 : total;
    const unspent = Math.max(0, maxPts - alloc);
    const activeAscName = getEffectiveSelectedAscName();
    const viewingAscGuide = isViewingGemlingAscGuide();
    const hasPobImport = Boolean(pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0);
    const pobMatchesGuide = hasPobImport && isPobImportMatchingActiveGuide();
    const hasGuideTree = hasActiveTreeGuide();
    const isArcMerc = isArcMercBuild();
    const detectedCls = String(
      (pobImportState && (pobImportState.ascendClassName || pobImportState.className)) ||
      (pobSheet && (pobSheet.ascendancyName || pobSheet.className)) ||
      (liveServerState && liveServerState.character && liveServerState.character.class) || ""
    );
    const targetIntel = getActiveTargetIntel();
    const attrMismatches = computeTargetAttrMismatches(treeState.mode);
    const frameCtxForDir = liveTreeData ? buildNodeStateFrameCtx() : null;

    const dirSig = JSON.stringify([
      treeState.mode, activeAscName, viewingAscGuide, state.level || 1,
      total, qPts, wsPts, state.ascAllocatedCount || 0,
      Array.isArray(state.allocatedOrders) ? state.allocatedOrders.join(",") : String(state.allocatedCount || 0),
      Array.isArray(state.freeformNodeIds) ? state.freeformNodeIds.length : 0,
      treeState.focusedStepIdx || 0,
      hasPobImport ? pobImportState.nodes.size : 0, pobMatchesGuide, hasGuideTree, detectedCls,
      hasPobImport && Array.isArray(pobImportState.specs) ? pobImportState.specs.length : 0,
      hasPobImport ? (pobImportState.activeSpecIndex ?? "") : "",
      hasCustomTargetBuild() ? targetBuildState.nodes.size : 0,
      hasCustomTargetBuild() ? (targetBuildState.specTitle || targetBuildState.ascendClassName || targetBuildState.className || "") : "",
      targetIntel.specs.length, targetIntel.activeSpecIndex, attrMismatches.length,
      targetIntel.targetAnoint || "", (targetIntel.notes || "").length,
      targetBuildInputOpen, targetBuildBusy, targetBuildError,
      liveTreeData ? (liveTreeData.nodes ? liveTreeData.nodes.length : 0) : 0,
      activeGuidePack ? activeGuidePack.id : "",
      pobAnointAdvisor && pobAnointAdvisor.recommendations && pobAnointAdvisor.recommendations[0] ? pobAnointAdvisor.recommendations[0].name : "",
      frameCtxForDir ? (frameCtxForDir.guidedNextKey || "") : "",
      frameCtxForDir ? (frameCtxForDir.guidedGoalKey || "") : ""
    ]);
    if (!force && dirSig === lastTreeDirectiveSig) return;
    lastTreeDirectiveSig = dirSig;

    // Top of #routeListDrawer: My Character Multi-Stage Switcher (zero clutter when single-stage)
    const charStageSlot = document.getElementById("treeCharStageSlot");
    if (charStageSlot) {
      const charStageHtml = stageSwitcherMod
        ? stageSwitcherMod.renderCharacterHtml(omenCtx, { kind: "spec", fallbackAny: true, label: "My Stage", compact: true })
        : "";
      if (charStageHtml) {
        charStageSlot.style.display = "flex";
        charStageSlot.innerHTML = charStageHtml;
        stageSwitcherMod.wire(charStageSlot, omenCtx);
      } else {
        charStageSlot.style.display = "none";
        charStageSlot.innerHTML = "";
      }
    }

    const renderTreeStageRowHtml = () => {
      const stageCtrlHtml = stageSwitcherMod
        ? stageSwitcherMod.renderTargetHtml(omenCtx, { kind: "spec", fallbackAny: true, label: "Stage", compact: true })
        : "";
      const hasNotes = Boolean(targetIntel.notes && targetIntel.notes.trim().length > 0);
      if (!stageCtrlHtml && !hasNotes) return "";
      const notesBtnHtml = hasNotes
        ? `<button type="button" class="btn btn-sm btn-ghost open-build-notes-btn" title="Read target build notes &amp; progression tips">Build Notes</button>`
        : "";
      return `<div class="target-stage-row">${stageCtrlHtml}${notesBtnHtml}</div>`;
    };

    const renderAttrSwapBlockHtml = () => {
      if (!attrMismatches.length) return "";
      return `<div style="margin-top:6px;font-size:11px;color:#fde0a8;"><b>Attribute Travel Swaps (${attrMismatches.length}):</b></div>
        <div class="refund-list" style="margin-top:4px;">${attrMismatches.slice(0, 18).map(am =>
          `<button type="button" class="attr-swap-chip" data-attr-swap-key="${escHtml(am.key)}" title="Click to fly to travel node #${escHtml(am.key)}: swap ${escHtml(am.myAttr)} to ${escHtml(am.targetAttr)}">${escHtml(shortAttrCode(am.myAttr))} → ${escHtml(shortAttrCode(am.targetAttr))}</button>`
        ).join("")}${attrMismatches.length > 18 ? `<span class="dim" style="font-size:10px;">+${attrMismatches.length - 18} more</span>` : ""}</div>`;
    };

    const wireTreeTargetIntelControls = (rootEl) => {
      if (!rootEl) return;
      if (stageSwitcherMod) stageSwitcherMod.wire(rootEl, omenCtx);
      rootEl.querySelectorAll(".open-build-notes-btn").forEach(btn => {
        btn.onclick = () => openBuildNotesModal();
      });
      rootEl.querySelectorAll(".attr-swap-cycle-btn").forEach(btn => {
        btn.onclick = () => jumpToNextAttrSwap(attrMismatches);
      });
      rootEl.querySelectorAll("[data-attr-swap-key]").forEach(btn => {
        btn.onclick = () => {
          const nd = treeState.nodeByKey[btn.dataset.attrSwapKey];
          if (nd) flyToNode(nd);
          else showToast(`Attribute travel node #${btn.dataset.attrSwapKey}`);
        };
      });
    };

    // Populate Omen Astrolabe 132px Hero Ring Gauge (matching Image #3 right rail! Single Sync CTA sits directly below!)
    const ringSlot = document.getElementById("treeRingGaugeSlot");
    if (ringSlot) {
      const startKeysRing = new Set(treeState.allStartKeys);
      let ringAlloc = alloc;
      let ringMax = Math.max(1, maxPts);
      if (hasPobImport) {
        if (isAsc) {
          const ascValid = new Set(getActiveTreeNodes().filter(n => n.kind !== "ascStart").map(n => n.key));
          let cnt = 0;
          for (const nk of pobImportState.nodes) { if (!startKeysRing.has(nk) && ascValid.has(nk)) cnt++; }
          ringAlloc = cnt;
          ringMax = 8;
        } else {
          const mainValid = new Set(treeState.mainNodes.filter(n => n.kind !== "classStart").map(n => n.key));
          let cnt = 0;
          for (const nk of pobImportState.nodes) { if (!startKeysRing.has(nk) && mainValid.has(nk)) cnt++; }
          ringAlloc = cnt;
          ringMax = Math.max(cnt, total, 1);
        }
      } else if (!isAsc && !hasGuideTree) {
        ringAlloc = (state.freeformNodeIds || []).length;
        ringMax = Math.max(ringAlloc, total, 1);
      }
      const ringPct = ringMax > 0 ? Math.min(100, Math.round((ringAlloc / ringMax) * 100)) : 0;
      const showFreeformClear = !isAsc && !hasPobImport && !hasGuideTree && ringAlloc > 0;
      ringSlot.innerHTML = `
        ${renderRingGaugeHtml({
          pct: ringPct,
          valueText: `${ringAlloc} / ${ringMax} pts`,
          subText: isAsc ? "Ascendancy Pts" : "Allocated Passives",
          size: 132,
          large: true,
          idSuffix: "treePts"
        })}
        ${showFreeformClear ? `<button id="ringClearFreeformBtn" class="btn btn-sm btn-ghost" type="button" style="margin-top:6px;">Reset Freeform (${ringAlloc})</button>` : ""}
      `;
      const rcb = document.getElementById("ringClearFreeformBtn");
      if (rcb) rcb.onclick = (ev) => confirmTwice(ev.currentTarget, "Reset Freeform", () => {
        state.freeformNodeIds = [];
        lastTreeDirectiveSig = "";
        saveState(); updateTreeDirective(true); drawTree(); renderOverview(); syncHud(); schedulePobResync(220);
        showToast("Cleared freeform passive nodes");
      });
    }

    const routeTabBtnEl = document.getElementById("toggleRouteTabBtn");
    const syncToLvlBtn = document.getElementById("syncTreeToLvlBtn");
    if (syncToLvlBtn) {
      const showSyncLvl = !isAsc && !hasPobImport && hasGuideTree && total > alloc;
      syncToLvlBtn.style.display = showSyncLvl ? "inline-flex" : "none";
      if (showSyncLvl && syncToLvlBtn.dataset.confirming !== "1") {
        syncToLvlBtn.textContent = `Sync to Lv ${state.level}`;
      }
    }

    const showAllocBar = !hasCustomTargetBuild() && (isAsc ? (viewingAscGuide && !hasPobImport) : (!hasPobImport && hasGuideTree));
    if (allocBarEl) allocBarEl.style.display = showAllocBar ? "flex" : "none";

    // v7.4.0 Universal Target Build Diff (works for ANY class AND both Passive Tree & Ascendancy!)
    if (hasCustomTargetBuild()) {
      if (!liveTreeData || !getActiveTreeNodes().length) {
        dirEl.innerHTML = `<div class="muted">Loading PoE 2 tree...</div>`;
        return;
      }
      const td = computeUniversalTargetDiff();
      const tTitle = targetBuildState.specTitle || targetBuildState.ascendClassName || targetBuildState.className || "Target Build";
      const tLvl = targetBuildState.level || 0;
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

      const refundChipsHtml = td.refunds.length
        ? `<div style="margin-top:7px;font-size:11px;color:#fecaca;"><b>Refund at The Hooded One (${td.refunds.length}):</b></div>
           <div class="refund-list" style="margin-top:4px;">${td.refunds.slice(0, 24).map(nk => {
             const nObj = treeState.nodeByKey[nk];
             const nm = (nObj && nObj.name) || (pobImportState && pobImportState.nodeNames && pobImportState.nodeNames[nk]) || `Node #${nk}`;
             return `<button type="button" class="refund-chip" data-td-key="${escHtml(nk)}" title="Click to locate on tree">${escHtml(nm)}</button>`;
           }).join("")}${td.refunds.length > 24 ? `<span class="dim" style="font-size:10px;">+${td.refunds.length - 24} more</span>` : ""}</div>`
        : `<div style="margin-top:6px;font-size:11px;color:var(--sage-bright);">${ico("check")} Zero off-target ${isAsc ? "ascendancy " : ""}nodes to refund!</div>`;

      dirEl.innerHTML = `
        <div class="step-meta-row">
          <span class="step-kicker">${isAsc ? "Ascendancy Target Diff" : "Target Build Diff"}</span>
          <span class="pill pill-pink num">${pctDone}% Match</span>
        </div>
        <div class="step-title">${escHtml(tTitle)}</div>
        ${renderTreeStageRowHtml()}
        <div style="display:flex;gap:5px;flex-wrap:wrap;margin:5px 0 2px;">
          <span class="pill pill-amber pill-xs num">${td.matched.length} Matched</span>
          <span class="pill ${td.refunds.length ? "pill-red" : "pill-green"} pill-xs num">${td.refunds.length} Refund</span>
          <span class="pill pill-pink pill-xs num">${td.remaining.length} Remaining</span>
          ${attrMismatches.length ? `<button type="button" class="pill pill-attr-swap pill-xs num attr-swap-cycle-btn" title="Click to fly to each mismatched Attribute travel node">${attrMismatches.length} Attr Swap${attrMismatches.length === 1 ? "" : "s"}</button>` : ""}
        </div>
        ${renderGuidedNextHeroBtnHtml(td.guided)}
        ${refundChipsHtml}
        ${renderAttrSwapBlockHtml()}
        <div class="step-actions" style="margin-top:8px;">
          <button id="heroFitTargetBtn" class="btn btn-primary" style="flex:1;" type="button">Fit Tree</button>
          <button id="heroToggleTargetBoxBtn" class="btn" type="button">${targetBuildInputOpen ? "Cancel" : "Change"}</button>
          <button id="heroClearTargetBtn" class="btn btn-ghost" type="button" title="Clear target build comparison">Clear</button>
        </div>
        ${renderInlineTargetBuildHtml()}
      `;
      const fitT = document.getElementById("heroFitTargetBtn");
      if (fitT) fitT.onclick = () => fitBuildNodes(true);
      const clrT = document.getElementById("heroClearTargetBtn");
      if (clrT) clrT.onclick = () => clearTargetBuild();
      dirEl.querySelectorAll("[data-td-key]").forEach(btn => {
        btn.onclick = () => {
          const nd = treeState.nodeByKey[btn.dataset.tdKey];
          if (nd) flyToNode(nd);
          else showToast(`"${btn.textContent}" — search in PoE 2's passive tree.`);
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
        rows.push(`<div class="opt-section-hdr"><span>Guided Next Path (${trailList.length})</span><span style="color:var(--sage-bright);">${escHtml(goalTag)}</span></div>`);
        rows.push(...trailList.map((n, idx) => {
          const effN = getEffectiveNodeMeta(n);
          const preview = (effN.stats && effN.stats[0]) ? effN.stats[0].replace(/\n/g, " ") : (n.kind === "keystone" ? "Keystone" : (n.kind === "notable" ? "Notable" : "Passive"));
          const isFirst = idx === 0;
          const isGoal = Boolean(guidedGoalKey && n.key === guidedGoalKey && !isFirst);
          const rowCls = isFirst ? "active" : (isGoal ? "guided-goal-step" : "guided-trail-step");
          const badgeStyle = isFirst ? `style="background:rgba(82,196,128,0.22);border-color:rgba(82,196,128,0.6);color:#b7eed0;"` : "";
          return `<div class="road-row ${rowCls}" tabindex="0" role="button" data-pob-node-key="${escHtml(n.key)}">
            <span class="road-badge num" ${badgeStyle}>${idx + 1}</span>
            <div class="road-info">
              <div class="road-name">${escHtml(effN.name || n.name)}</div>
              <div class="road-dir" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${escHtml(preview)}</div>
            </div>
          </div>`;
        }));
      }
      if (remMajors.length) {
        rows.push(`<div class="opt-section-hdr"><span>Remaining Target Notables (${remMajors.length})</span><span style="color:#ecc4d7;">Target</span></div>`);
        rows.push(...remMajors.slice(0, 24).map(n => {
          const preview = (n.stats && n.stats[0]) ? n.stats[0].replace(/\n/g, " ") : (n.kind === "keystone" ? "Keystone" : "Notable");
          return `<div class="road-row" tabindex="0" role="button" data-pob-node-key="${escHtml(n.key)}">
            <span class="road-badge num" style="background:rgba(212,106,156,0.16);border-color:rgba(212,106,156,0.46);color:#ecc4d7;">${ico("star")}</span>
            <div class="road-info">
              <div class="road-name">${escHtml(n.name)}</div>
              <div class="road-dir" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${escHtml(preview)}</div>
            </div>
          </div>`;
        }));
      } else if (!trailList.length && td.remaining.length) {
        const remSmalls = td.remaining.map(k => treeState.nodeByKey[k]).filter(Boolean);
        rows.push(`<div class="opt-section-hdr"><span>Remaining Target Nodes (${remSmalls.length})</span><span style="color:#ecc4d7;">Target</span></div>`);
        rows.push(...remSmalls.slice(0, 20).map((n, idx) => {
          const preview = (n.stats && n.stats[0]) ? n.stats[0].replace(/\n/g, " ") : "Passive";
          return `<div class="road-row" tabindex="0" role="button" data-pob-node-key="${escHtml(n.key)}">
            <span class="road-badge num" style="background:rgba(212,106,156,0.16);border-color:rgba(212,106,156,0.46);color:#ecc4d7;">${idx + 1}</span>
            <div class="road-info">
              <div class="road-name">${escHtml(n.name || `Node #${n.key}`)}</div>
              <div class="road-dir" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${escHtml(preview)}</div>
            </div>
          </div>`;
        }));
      }
      listEl.innerHTML = rows.length
        ? rows.join("")
        : (totTarget === 0
          ? `<div class="muted" style="font-size:11.5px;padding:6px 2px;">${isAsc ? "Target build has no allocated nodes in this Ascendancy." : "Target build has no allocated nodes on this tree."}</div>`
          : (td.remaining.length === 0
            ? `<div class="muted" style="font-size:11.5px;padding:6px 2px;">${ico("check")} All target nodes on this tree are matched!</div>`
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
      if (!liveTreeData || !treeState.mainNodes.length) {
        dirEl.innerHTML = `<div class="muted">Loading PoE 2 tree...</div>`;
        return;
      }
      if (hasPobImport && !pobMatchesGuide) {
        const startKeys = new Set(treeState.allStartKeys);
        const allocNodes = liveTreeData.nodes.filter(n => pobImportState.nodes.has(n.key) && !startKeys.has(n.key));
        const majors = allocNodes
          .filter(n => n.kind === "keystone" || n.kind === "notable")
          .sort((a, b) => (a.kind === "keystone" ? -1 : 0) - (b.kind === "keystone" ? -1 : 0) || (a.name || "").localeCompare(b.name || ""));
        const clsTitle = pobImportState.ascendClassName || pobImportState.className || "Imported PoB2 Build";
        const impLvl = pobImportState.level || state.level || 1;
        earnedEl.textContent = `${allocNodes.length} Allocated`;
        budgetEl.textContent = `${clsTitle} · Lvl ${impLvl} · Full PoE 2 Atlas`;
        pillEl.className = "pill pill-amber num";
        pillEl.textContent = `PoB2 Active`;
        if (routeTabBtnEl) routeTabBtnEl.textContent = `Notables (${majors.length})`;
        if (progLbl) progLbl.textContent = `${clsTitle} · ${allocNodes.length} passives`;
        if (progPct) progPct.textContent = "PoB2";
        if (progFill) progFill.style.transform = "scaleX(1)";
        if (routeHintEl) routeHintEl.textContent = `Your allocated ${clsTitle} Keystones & Notables — set a Target Build above to see Red refunds & Pink next path, or check Optimize.`;
        latestStepPct = 100;
        latestStepLabel = `${clsTitle} · ${allocNodes.length} pts`;
        latestPassiveHint = `${clsTitle} · ${allocNodes.length} passives (PoB2)`;

        dirEl.innerHTML = `
          <div class="step-meta-row">
            <span class="step-kicker">Your Current Tree</span>
            <span class="pill pill-amber">Lvl ${impLvl}</span>
          </div>
          <div class="step-title">${escHtml(clsTitle)}</div>
          <div class="step-benefit"><b>${allocNodes.length}</b> allocated nodes in Gold. Paste any guide/build below as a <b>Target Build</b> to highlight <b style="color:#f87171;">Red refunds</b> &amp; <b style="color:#ecc4d7;">Rose target path</b>.</div>
          <div class="step-actions">
            <button id="heroToggleTargetBoxBtn" class="btn btn-gold-cta" style="flex:1;justify-content:center;" type="button">${targetBuildInputOpen ? "Cancel" : "Set Target Build"}</button>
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
        if (brwB) brwB.onclick = () => openStarterBrowser({ className: clsTitle });
        wireInlineTargetBuildUi(dirEl);

        listEl.innerHTML = majors.length ? majors.map((n, idx) => {
          const preview = (n.stats && n.stats[0]) ? n.stats[0].replace(/\n/g, " ") : (n.kind === "keystone" ? "Keystone" : "Notable");
          return `<div class="road-row done" tabindex="0" role="button" data-pob-node-key="${escHtml(n.key)}">
            <span class="road-badge num">${n.kind === "keystone" ? ico("star") : idx + 1}</span>
            <div class="road-info">
              <div class="road-name">${escHtml(n.name)}</div>
              <div class="road-dir" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${escHtml(preview)}</div>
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
      const clsLbl = detectedCls || "PoE 2 Character";
      const ffSet = getFreeformNodeSet();
      const ffNodes = liveTreeData.nodes.filter(n => ffSet.has(String(n.key)));
      const ffMajors = ffNodes
        .filter(n => n.kind === "keystone" || n.kind === "notable")
        .sort((a, b) => (a.kind === "keystone" ? -1 : 0) - (b.kind === "keystone" ? -1 : 0) || (a.name || "").localeCompare(b.name || ""));
      earnedEl.textContent = `${ffNodes.length} / ${total} pts`;
      budgetEl.textContent = `${lvlPts} lvl + ${qPts} quest${wsPts ? ` · ${wsPts} wep set` : ""}`;
      pillEl.className = ffNodes.length > 0 ? "pill pill-green num" : "pill pill-blue num";
      pillEl.textContent = ffNodes.length > 0 ? `${ffNodes.length} allocated` : clsLbl;
      if (routeTabBtnEl) routeTabBtnEl.textContent = ffMajors.length ? `Notables (${ffMajors.length})` : "Atlas";
      if (progLbl) progLbl.textContent = `${clsLbl} · ${ffNodes.length} / ${total} passives`;
      if (progPct) progPct.textContent = total > 0 ? `${Math.min(100, Math.round((ffNodes.length / total) * 100))}%` : "Atlas";
      if (progFill) progFill.style.transform = `scaleX(${total > 0 ? Math.min(1, ffNodes.length / total).toFixed(4) : 0})`;
      if (routeHintEl) routeHintEl.textContent = "Click ANY node on the 5,009-node atlas to allocate/unallocate — syncs live to PoB2!";
      latestStepPct = total > 0 ? Math.min(100, Math.round((ffNodes.length / total) * 100)) : 0;
      latestStepLabel = `${clsLbl} · ${ffNodes.length}/${total} pts`;
      latestPassiveHint = ffNodes.length > 0 ? `${clsLbl} · ${ffNodes.length} freeform passives active` : `${clsLbl} — click any passive node or import PoB2`;

      dirEl.innerHTML = `
        <div class="step-meta-row">
          <span class="step-kicker">Interactive Multi-Class Atlas</span>
          <span class="pill pill-blue">${escHtml(clsLbl)}</span>
        </div>
        <div class="step-title">${escHtml(clsLbl)} · ${ffNodes.length} Allocated</div>
        <div class="step-benefit">Click <b>any passive node</b> to toggle allocation, import your current build, or paste a <b>Target Build</b> link for Red refunds &amp; Pink target path.</div>
        <div class="step-actions">
          <button id="heroToggleTargetBoxBtn" class="btn btn-gold-cta" style="flex:1;justify-content:center;" type="button">${targetBuildInputOpen ? "Cancel" : "Set Target Build"}</button>
          <button id="heroOpenPobImportBtn" class="btn" type="button">Import Mine</button>
        </div>
        <div style="margin-top:6px;">
          <button id="heroBrowseStartersBtn" class="btn btn-sm btn-ghost" style="width:100%;justify-content:center;" type="button" title="Browse curated PoE 2 1.0 starter builds across all 10 classes">Browse 10-Class Starters</button>
        </div>
        ${renderInlineTargetBuildHtml()}
      `;
      const impB = document.getElementById("heroOpenPobImportBtn");
      if (impB) impB.onclick = () => openSyncCenter(true, true);
      const brwFf = document.getElementById("heroBrowseStartersBtn");
      if (brwFf) brwFf.onclick = () => openStarterBrowser({ className: clsLbl });
      wireInlineTargetBuildUi(dirEl);
      listEl.innerHTML = ffMajors.length ? ffMajors.map((n, idx) => {
        const preview = (n.stats && n.stats[0]) ? n.stats[0].replace(/\n/g, " ") : (n.kind === "keystone" ? "Keystone" : "Notable");
        return `<div class="road-row done" tabindex="0" role="button" data-ff-node-key="${escHtml(n.key)}">
          <span class="road-badge num">${n.kind === "keystone" ? ico("star") : idx + 1}</span>
          <div class="road-info">
            <div class="road-name">${escHtml(n.name)}</div>
            <div class="road-dir" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${escHtml(preview)}</div>
          </div>
        </div>`;
      }).join("") : `<div class="muted" style="font-size:11.5px;padding:6px 2px;">Use search (<code>/</code>) or click any of the ${liveTreeData.nodes.length.toLocaleString()} PoE 2 passives to allocate them live in PoB2.</div>`;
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

    const guideDiffNow = pobMatchesGuide ? computeGuidePackDiff(treeState.mode) : null;
    const guideNameShort = (activeGuidePack && activeGuidePack.name) ? activeGuidePack.name : (liveTreeData && liveTreeData.buildName) || "Build Guide";

    if (isAsc) {
      earnedEl.textContent = `${activeAscName} Ascendancy`;
      budgetEl.textContent = viewingAscGuide ? `${ASC_TREE_STEPS.length} Trials · 8 Ascendancy Points` : "Full PoE 2 Atlas · 26 Ascendancies";
      badgeEl.textContent = `${guideDiffNow ? guideDiffNow.matched.length : alloc} / 8`;
      pillEl.className = (guideDiffNow && guideDiffNow.refunds.length) ? "pill pill-red num" : "pill pill-blue num";
      pillEl.textContent = (guideDiffNow && viewingAscGuide)
        ? (guideDiffNow.refunds.length ? `${guideDiffNow.refunds.length} to refund` : `${guideDiffNow.remaining.length} left`)
        : (viewingAscGuide ? `${Math.max(0, 8 - alloc)} left` : `${getActiveTreeNodes().length} nodes`);
      if (routeTabBtnEl) routeTabBtnEl.textContent = viewingAscGuide ? `Trials (${ASC_TREE_STEPS.length})` : "Notables";
      if (routeHintEl) {
        routeHintEl.innerHTML = viewingAscGuide
          ? (pobMatchesGuide
            ? `<b>Gold</b> = Matched · <b style="color:#f87171;">Red</b> = Refund · <b style="color:#52c480;">Green</b> = Next · <b style="color:#ecc4d7;">Rose</b> = Guide Trial.`
            : `Click a trial badge (<b>1–${ASC_TREE_STEPS.length}</b>) to check/uncheck it, or click any ${escHtml(activeAscName)} node on the tree.`)
          : `Browse all <b>${escHtml(activeAscName)}</b> notables — click any row to jump to it on the tree.`;
      }
    } else if (guideDiffNow) {
      const gTot = Math.max(1, guideDiffNow.totalTarget || (guideDiffNow.matched.length + guideDiffNow.remaining.length));
      const gPct = Math.min(100, Math.round((guideDiffNow.matched.length / gTot) * 100));
      earnedEl.textContent = `${guideDiffNow.matched.length} / ${gTot} Matched`;
      budgetEl.textContent = `${guideNameShort} · ${gPct}% Match`;
      badgeEl.textContent = `${guideDiffNow.matched.length} / ${gTot}`;
      pillEl.className = guideDiffNow.refunds.length ? "pill pill-red num" : "pill pill-pink num";
      pillEl.textContent = guideDiffNow.refunds.length ? `${guideDiffNow.refunds.length} to refund` : `${guideDiffNow.remaining.length} left`;
      if (routeTabBtnEl) routeTabBtnEl.textContent = guideDiffNow.refunds.length ? `Guide (${guideDiffNow.refunds.length} ref)` : (MAIN_TREE_STEPS.length ? `Route (${MAIN_TREE_STEPS.length})` : "Guide");
      if (routeHintEl) {
        routeHintEl.innerHTML = `<b>Gold</b> = Matched · <b style="color:#f87171;">Red</b> = Refund · <b style="color:#52c480;">Green</b> = Next · <b style="color:#ecc4d7;">Rose</b> = Guide Path.`;
      }
    } else {
      earnedEl.textContent = `${total} Earned`;
      budgetEl.textContent = `${lvlPts} lvl + ${qPts} quest${wsPts ? ` · ${wsPts} wep set` : ""}`;
      badgeEl.textContent = `${alloc} / ${total}`;
      pillEl.className = unspent > 0 ? "pill pill-green num" : "pill num";
      pillEl.textContent = unspent > 0 ? `${unspent} ready` : "All spent";
      if (routeTabBtnEl) routeTabBtnEl.textContent = MAIN_TREE_STEPS.length ? `Route (${MAIN_TREE_STEPS.length})` : "Route";
      if (routeHintEl) {
        routeHintEl.innerHTML = MAIN_TREE_STEPS.length
          ? `Click a step badge (<b>1–${MAIN_TREE_STEPS.length}</b>) to check/uncheck it, or click any node on the tree.`
          : `Click any highlighted node on the tree to track allocation.`;
      }
      if (lastEarnedRendered !== null && lastEarnedRendered !== total) pulseElement(earnedEl);
      if (lastAllocRendered !== null && lastAllocRendered !== alloc) pulseElement(badgeEl);
      lastEarnedRendered = total;
      lastAllocRendered = alloc;
    }

    // Compute Main Tree step progress for HUD overlay even while browsing Ascendancy (any active guide!)
    const useGuideSteps = (!hasPobImport && hasGuideTree) || pobMatchesGuide;
    const mainGuideDiff = pobMatchesGuide ? computeGuidePackDiff("main") : null;
    const mainTargetCnt = getMainTargetCount();
    const mainAlloc = mainGuideDiff ? mainGuideDiff.matched.length : getAllocatedCount();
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
            ? `${mainGuideDiff.refunds.length} refund · Step ${mainCurStep.idx}/${MAIN_TREE_STEPS.length}`
            : `Step ${mainCurStep.idx}/${MAIN_TREE_STEPS.length} · ${mainComp.done}/${mainComp.total}`)
          : (mainGuideDiff && mainGuideDiff.refunds.length
            ? `${mainGuideDiff.refunds.length} refund · ${mainAlloc}/${mainTargetCnt} pts`
            : `${mainAlloc}/${mainTargetCnt} guide pts`));
    } else if (hasPobImport) {
      const clsLbl = detectedCls || activeAscName || "PoB2 Build";
      const startKeys = new Set(treeState.allStartKeys);
      let allocCnt = 0;
      for (const nk of pobImportState.nodes) { if (!startKeys.has(nk)) allocCnt++; }
      latestStepPct = 100;
      latestStepLabel = `${clsLbl} · ${allocCnt} pts`;
      latestPassiveHint = `${clsLbl} · ${allocCnt} passives (PoB2)`;
    } else {
      const clsLbl = detectedCls || activeAscName || "PoE 2 Character";
      latestStepPct = 0;
      latestStepLabel = `${clsLbl} · Lvl ${state.level || 1}`;
      latestPassiveHint = `${clsLbl} — import a PoB2 code to track passives`;
    }

    const steps = getOrderedSteps();
    const curStep = getCurrentActiveStep();
    const allComplete = guideDiffNow
      ? (guideDiffNow.remaining.length === 0 && guideDiffNow.totalTarget > 0)
      : (isAsc ? alloc >= 8 : (alloc >= mainTargetCnt && mainTargetCnt > 0));
    const curComp = getStepCompletion(curStep, treeState.mode);
    const curPct = guideDiffNow
      ? Math.min(100, Math.round((guideDiffNow.matched.length / Math.max(1, guideDiffNow.totalTarget)) * 100))
      : (allComplete ? 100 : (curStep ? Math.round((curComp.done / curComp.total) * 100) : Math.min(100, Math.round((alloc / Math.max(1, isAsc ? 8 : mainTargetCnt)) * 100))));

    if (progLbl) {
      progLbl.textContent = (isAsc && !viewingAscGuide)
        ? `${activeAscName} · Full PoE 2 Atlas`
        : (guideDiffNow
          ? `${guideDiffNow.matched.length} / ${guideDiffNow.totalTarget} guide nodes${curStep ? ` · Step ${curStep.idx}/${steps.length}` : ""}`
          : (allComplete
            ? (isAsc ? `All ${ASC_TREE_STEPS.length || 4} Trials Complete (8/8)` : `Build Route Complete (${mainTargetCnt}/${mainTargetCnt})`)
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

    if (!liveTreeData || !treeState.mainNodes.length) {
      dirEl.innerHTML = `<div class="muted">Loading PoE 2 tree...</div>`;
      return;
    }

    // Gate #4 CRITICAL-1: Non-guide ascendancies display their own real notables & fit button
    if (isAsc && !viewingAscGuide) {
      const ascNodesNow = getActiveTreeNodes();
      const majors = ascNodesNow
        .filter(n => n.kind === "notable" || n.kind === "keystone")
        .sort((a, b) => (a.name || "").localeCompare(b.name || ""));
      const pobSet = (pobImportState && pobImportState.nodes) ? pobImportState.nodes : null;
      const pobAllocAscCount = pobSet ? ascNodesNow.filter(n => pobSet.has(n.key) && n.kind !== "ascStart").length : 0;
      dirEl.innerHTML = `
        <div class="step-meta-row">
          <span class="step-kicker">PoE 2 Ascendancy Atlas</span>
          <span class="pill pill-blue">${majors.length} Major Nodes</span>
        </div>
        <div class="step-title">${escHtml(activeAscName)}</div>
        <div class="step-benefit">${pobAllocAscCount ? `<b>${pobAllocAscCount}</b> allocated nodes imported from your PoB2 build.` : `Browse all ${ascNodesNow.length} ${escHtml(activeAscName)} passives. Hover any node for exact PoE 2 stats, or click a notable below to jump to it.`}</div>
        <div class="step-actions">
          <button id="heroShowStepBtn" class="btn btn-primary" style="flex:1;" type="button">Fit ${escHtml(activeAscName)} Tree</button>
        </div>
      `;
      const hs = document.getElementById("heroShowStepBtn");
      if (hs) hs.onclick = () => fitNodesInView(getActiveTreeNodes(), 100, true);

      listEl.innerHTML = majors.map((n, idx) => {
        const isAlloc = !!(pobSet && pobSet.has(n.key));
        const preview = (n.stats && n.stats[0]) ? n.stats[0].replace(/\n/g, " ") : "Ascendancy Notable";
        return `<div class="road-row ${isAlloc ? "done" : ""}" tabindex="0" role="button" data-asc-node-key="${escHtml(n.key)}">
          <span class="road-badge num">${isAlloc ? ico("check") : idx + 1}</span>
          <div class="road-info">
            <div class="road-name">${escHtml(n.name)}</div>
            <div class="road-dir" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${escHtml(preview)}</div>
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
      const refundChipsHtml = guideDiffNow.refunds.length
        ? `<div style="margin-top:6px;font-size:11px;color:#fecaca;"><b>Refund at The Hooded One (${guideDiffNow.refunds.length}):</b></div>
           <div class="refund-list" style="margin-top:4px;">${guideDiffNow.refunds.slice(0, 24).map(nk => {
             const nObj = treeState.nodeByKey[nk];
             const nm = (nObj && nObj.name) || (pobImportState && pobImportState.nodeNames && pobImportState.nodeNames[nk]) || `Node #${nk}`;
             return `<button type="button" class="refund-chip" data-gd-key="${escHtml(nk)}" title="Click to locate off-guide node on tree">${escHtml(nm)}</button>`;
           }).join("")}${guideDiffNow.refunds.length > 24 ? `<span class="dim" style="font-size:10px;">+${guideDiffNow.refunds.length - 24} more</span>` : ""}</div>`
        : `<div style="margin-top:5px;font-size:11px;color:var(--sage-bright);">${ico("check")} Zero off-guide nodes to refund on this tree!</div>`;
      const otherModeHint = guideDiffNow.otherRefundCount > 0
        ? `<div style="margin-top:4px;font-size:10.5px;color:#fca5a5;">Also ${guideDiffNow.otherRefundCount} off-guide node${guideDiffNow.otherRefundCount > 1 ? "s" : ""} on <b>${isAsc ? "Passive Tree" : "Ascendancy"}</b> tab.</div>`
        : "";

      dirEl.innerHTML = `
        <div class="step-meta-row">
          <span class="step-kicker">Guide Diff · ${isAsc ? "Ascendancy" : (curStep ? `Step ${curStep.idx}/${steps.length}` : "Passives")}</span>
          <span class="pill pill-pink num">${gPct}% Match</span>
        </div>
        <div class="step-title">${curStep && curStep.dir ? `<span class="dir-tag">${escHtml(curStep.dir)}</span>` : ""}${escHtml(allComplete ? `${guideNameShort} Complete` : (curStep ? curStep.title : guideNameShort))}</div>
        ${renderTreeStageRowHtml()}
        <div style="display:flex;gap:5px;flex-wrap:wrap;margin:5px 0 3px;">
          <span class="pill pill-amber pill-xs num">${guideDiffNow.matched.length} Matched</span>
          <span class="pill ${guideDiffNow.refunds.length ? "pill-red" : "pill-green"} pill-xs num">${guideDiffNow.refunds.length} Refund</span>
          <span class="pill pill-pink pill-xs num">${guideDiffNow.remaining.length} Remaining</span>
          ${attrMismatches.length ? `<button type="button" class="pill pill-attr-swap pill-xs num attr-swap-cycle-btn" title="Click to fly to each mismatched Attribute travel node">${attrMismatches.length} Attr Swap${attrMismatches.length === 1 ? "" : "s"}</button>` : ""}
        </div>
        ${renderGuidedNextHeroBtnHtml(guideDiffNow.guided)}
        ${!allComplete && curStep && curStep.benefit ? `<div class="step-benefit">${escHtml(curStep.benefit)}</div>` : ""}
        ${!allComplete && curStep && curStep.hint ? `<div class="step-hint">${escHtml(curStep.hint)}</div>` : ""}
        ${refundChipsHtml}
        ${renderAttrSwapBlockHtml()}
        ${otherModeHint}
        <div class="step-actions" style="margin-top:8px;">
          <button id="heroShowStepBtn" class="btn btn-primary" style="flex:1;" type="button">${(allComplete || !curStep) ? "Fit Tree" : `Focus Step ${curStep.idx}`}</button>
          <button id="heroFitGuideBtn" class="btn" type="button">Fit All</button>
          <button id="heroToggleTargetBoxBtn" class="btn btn-ghost" type="button" title="Compare against a different PoB2 URL or import another .guide.json">${targetBuildInputOpen ? "Cancel" : "Compare"}</button>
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
          else showToast(`"${btn.textContent}" — search in PoE 2's passive tree.`);
        };
      });
      wireGuidedNextButtons(dirEl);
      wireTreeTargetIntelControls(dirEl);
      wireInlineTargetBuildUi(dirEl);
    } else if (curStep) {
      dirEl.innerHTML = `
        <div class="step-meta-row">
          <span class="step-kicker">Step ${curStep.idx} of ${steps.length} · Points ${curStep.start}–${curStep.end}</span>
          <span class="pill ${allComplete ? "pill-green" : "pill-blue"}">${allComplete ? "Complete" : escHtml(curStep.lvl)}</span>
        </div>
        <div class="step-title"><span class="dir-tag">${escHtml(curStep.dir)}</span>${escHtml(curStep.title)}</div>
        ${renderTreeStageRowHtml()}
        ${renderGuidedNextHeroBtnHtml(frameCtxForDir && frameCtxForDir.guided)}
        <div class="step-benefit">${escHtml(curStep.benefit)}</div>
        <div class="step-hint">${escHtml(curStep.hint)}</div>
        ${(curStep.hasAttr && attrHintText) ? `<div class="step-attr">${escHtml(attrHintText)}</div>` : ""}
        <div class="step-actions">
          <button id="heroMarkStepBtn" class="btn btn-primary" style="flex:1;" type="button" ${allComplete ? "disabled" : ""}>${allComplete ? "All Steps Complete" : `Mark Step ${curStep.idx} Done (${ptsLeftInStep} pt${ptsLeftInStep === 1 ? "" : "s"})`}</button>
          <button id="heroShowStepBtn" class="btn" type="button">Focus</button>
        </div>
      `;

      const hs = document.getElementById("heroShowStepBtn");
      if (hs) hs.onclick = () => focusStep(curStep, true);
      const hm = document.getElementById("heroMarkStepBtn");
      if (hm && !allComplete) hm.onclick = () => markStepDone(curStep);
      wireGuidedNextButtons(dirEl);
      wireTreeTargetIntelControls(dirEl);
    } else {
      dirEl.innerHTML = `
        <div class="step-meta-row">
          <span class="step-kicker">${escHtml(guideNameShort)}</span>
          <span class="pill pill-blue num">${alloc} / ${isAsc ? 8 : mainTargetCnt} pts</span>
        </div>
        <div class="step-title">${escHtml(allComplete ? "Guide Tree Complete" : "Guide Passive Overlay")}</div>
        ${renderTreeStageRowHtml()}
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
          <button class="road-badge road-toggle num" type="button" data-toggle-step="${s.idx}" title="${escHtml(badgeTitle)}">${done ? ico("check") : s.idx}</button>
          <div class="road-info">
            <div class="road-name">${escHtml(s.title)}</div>
            <div class="road-dir">${escHtml(s.dir)} · ${escHtml(s.lvl)}${partial ? ` · ${comp.done}/${comp.total}` : ""}</div>
          </div>
          <div class="road-pts">${s.start}–${s.end}</div>
        </div>`;
      }).join("");
    } else {
      const guideMajors = getActiveTreeNodes()
        .filter(n => n.build && (isAsc ? n.build.isAsc : !n.build.isAsc) && (n.kind === "notable" || n.kind === "keystone"))
        .sort((a, b) => (a.build.order || 999) - (b.build.order || 999));
      const pobSet = (pobImportState && pobImportState.nodes) ? pobImportState.nodes : null;
      listEl.innerHTML = guideMajors.length ? guideMajors.map((n, idx) => {
        const isDone = pobSet ? pobSet.has(n.key) : getAllocatedOrderSet().has(n.build.order);
        const preview = (n.stats && n.stats[0]) ? n.stats[0].replace(/\n/g, " ") : (n.kind === "keystone" ? "Keystone" : "Notable");
        return `<div class="road-row ${isDone ? "done" : ""}" tabindex="0" role="button" data-guide-node-key="${escHtml(n.key)}">
          <span class="road-badge num">${isDone ? ico("check") : idx + 1}</span>
          <div class="road-info">
            <div class="road-name">${escHtml(n.name)}</div>
            <div class="road-dir" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${escHtml(preview)}</div>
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
        if (guideDiffNow) focusStep(st, true);
        else toggleStepAllocated(st);
      };
    });

    listEl.querySelectorAll(".road-row").forEach(row => {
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
    const t = {
      attackSpeed: 0, castSpeed: 0, skillSpeed: 0, reloadSpeed: 0, crossbowDmg: 0,
      spellDmg: 0, genericDmg: 0, critChance: 0, critBonus: 0,
      elePen: 0, moveSpeed: 0, movePenaltyRed: 0, armourEva: 0, energyShield: 0,
      maxLifePct: 0, flatLife: 0, eleRes: 0, blockChance: 0,
      boltSpeed: 0, attrPoints: 0, instantReload: 0, freeAmmo: 0
    };
    for (const n of nodeList) {
      const effStats = getEffectiveNodeMeta(n).stats;
      for (const s of effStats) {
        let m;
        if ((m = s.match(/(\d+)%\s+increased Attack Speed/i))) t.attackSpeed += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased Cast Speed/i))) t.castSpeed += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased Skill Speed/i))) t.skillSpeed += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased Crossbow Reload speed/i))) t.reloadSpeed += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased (?:Damage with Crossbows|Projectile Damage|Elemental Damage with Attacks|Attack Damage|Physical Damage)/i))) t.crossbowDmg += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased (?:Spell|Elemental|Lightning|Cold|Fire|Chaos|Minion) Damage/i))) t.spellDmg += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased Damage\b/i))) t.genericDmg += Number(m[1]);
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

  function getAllocatedNodeList() {
    if (!liveTreeData) return [];
    if (pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0) {
      return liveTreeData.nodes.filter(n => pobImportState.nodes.has(n.key));
    }
    if (!hasActiveTreeGuide()) {
      const fSet = getFreeformNodeSet();
      return fSet.size ? liveTreeData.nodes.filter(n => fSet.has(String(n.key))) : [];
    }
    const allocSet = getAllocatedOrderSet();
    const ascAlloc = state.ascAllocatedCount || 0;
    return liveTreeData.nodes.filter(n =>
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
    if (!grid || !liveTreeData) return;

    const base = computeCurrentTreeStats();
    let delta = null;
    if (hoveredRoadmapStepIdx && treeState.mode === "main") {
      const step = MAIN_TREE_STEPS.find(s => s.idx === hoveredRoadmapStepIdx);
      const allocSet = getAllocatedOrderSet();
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

    if (!isArcMercBuild()) {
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
      const effLvl = Number((pobSheet && pobSheet.level) || state.level || 1);
      const tIntel = getActiveTargetIntel();
      const tgtAnointName = tIntel.targetAnoint || "";
      if (effLvl < 40 && !tgtAnointName) {
        bisEl.style.display = "none";
      } else {
        bisEl.style.display = "block";
        const icons = window.ICONS || window.ARC_ICONS || {};
        const amuletIco = icons.amulet || "";
        const sig = getPobSyncSig();
        if (state.activeTab === "tree" && isLocalBridge && pobEngineStatus && pobEngineStatus.ready) {
          ensureTreeTopAnoint(false);
        }

        const cachedTreeRecs = (treeTopAnointCache && treeTopAnointCache.sig === sig && treeTopAnointCache.advisor && Array.isArray(treeTopAnointCache.advisor.recommendations) && treeTopAnointCache.advisor.recommendations.length)
          ? treeTopAnointCache.advisor.recommendations : null;
        const advRecs = (!cachedTreeRecs && pobAnointAdvisor && pobAnointAdvisorKey.startsWith(`${(pobEngineStatus && pobEngineStatus.stateHash) || "init"}|`) && Array.isArray(pobAnointAdvisor.recommendations) && pobAnointAdvisor.recommendations.length)
          ? pobAnointAdvisor.recommendations : null;
        const liveRecs = cachedTreeRecs || advRecs;
        const liveTop = liveRecs && liveRecs[0] && liveRecs[0].name ? liveRecs[0] : null;

        let targetAnointBlockHtml = "";
        const tgtAnointInfo = tgtAnointName ? lookupAnointNodeByName(tgtAnointName) : null;
        if (tgtAnointName) {
          const packFallbackOils = (activeGuidePack && activeGuidePack.tree && activeGuidePack.tree.bisAnoint && activeGuidePack.tree.bisAnoint.name && activeGuidePack.tree.bisAnoint.name.toLowerCase() === tgtAnointName.toLowerCase() && Array.isArray(activeGuidePack.tree.bisAnoint.oils))
            ? activeGuidePack.tree.bisAnoint.oils : [];
          const tgtOils = (tgtAnointInfo && tgtAnointInfo.recipe.length) ? tgtAnointInfo.recipe : packFallbackOils;
          const eqAnoint = getEquippedAmuletAnoint();
          const isMatchedAnoint = Boolean(eqAnoint && eqAnoint.toLowerCase() === tgtAnointName.toLowerCase());
          const tgtChips = tgtOils.slice(0, 3).map(renderEmotionChipHtml).join("");
          const tgtStatLine = (tgtAnointInfo && tgtAnointInfo.stats.length) ? tgtAnointInfo.stats.slice(0, 2).join(" · ") : "";
          targetAnointBlockHtml = `
            <div class="target-anoint-mini">
              <div class="omen-anoint-hdr">
                <span class="omen-anoint-title-row" style="min-width:0;">${amuletIco}<span class="anoint-name" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">Target Anoint: ${escHtml(tgtAnointName)}</span></span>
                <span class="pill ${isMatchedAnoint ? "pill-green" : "pill-pink"} pill-xs" style="flex-shrink:0;">${isMatchedAnoint ? `${ico("check")} Matched` : "Target"}</span>
              </div>
              ${tgtStatLine ? `<div class="omen-anoint-stats" title="${escHtml(tgtStatLine)}">${escHtml(tgtStatLine)}</div>` : ""}
              ${tgtChips ? `<div class="omen-emotion-chips">${tgtChips}</div>` : ""}
              ${tgtAnointInfo && tgtAnointInfo.node ? `<div style="display:flex;justify-content:flex-end;"><button type="button" class="btn btn-sm btn-ghost locate-target-anoint-btn" data-anoint-key="${escHtml(tgtAnointInfo.key)}" style="font-size:10px;padding:1px 6px;">Locate on Tree ↗</button></div>` : ""}
            </div>
          `;
        }

        if (liveTop) {
          const dpsPct = Number(liveTop.clearDpsPct || 0);
          const ehpPct = Number(liveTop.ehpPct || 0);
          const gainParts = [];
          if (Math.abs(dpsPct) >= 0.05) gainParts.push(`${fmtPobPct(dpsPct)} DPS`);
          if (Math.abs(ehpPct) >= 0.1) gainParts.push(`${fmtPobPct(ehpPct)} eHP`);
          const gainBadge = gainParts.length ? gainParts.join(" · ") : "PoB2 #1";
          const statLine = Array.isArray(liveTop.stats) ? liveTop.stats.filter(Boolean).join(" · ") : "";
          const warnTxt = isAnointManaWarning(liveTop);
          const chipsHtml = (liveTop.recipe || []).slice(0, 3).map(renderEmotionChipHtml).join("");
          bisEl.innerHTML = `
            <div class="omen-anoint-inner" title="${escHtml((statLine || liveTop.name) + (warnTxt ? " · " + warnTxt : "") + " — Click to compare all PoB2 Amulet Anoints")}">
              ${targetAnointBlockHtml}
              <div class="omen-anoint-hdr">
                <span class="omen-anoint-title-row" style="min-width:0;">${amuletIco}<span class="anoint-name" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${escHtml(liveTop.name)}</span></span>
                <span class="omen-anoint-gain num">${escHtml(gainBadge)}</span>
              </div>
              ${statLine ? `<div class="omen-anoint-stats" title="${escHtml(statLine)}">${escHtml(statLine)}</div>` : ""}
              ${chipsHtml ? `<div class="omen-emotion-chips">${chipsHtml}</div>` : ""}
              <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;margin-top:2px;font-size:10px;">
                <span class="dim" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${warnTxt ? `<span style="color:#dfa04b;">${ico("warn")} Mana note</span>` : "Live PoB2 #1 Anoint"}</span>
                <span class="omen-anoint-compare">Compare All ↗</span>
              </div>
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
                <span class="dim">From ${escHtml(tIntel.sourceLabel || "Target Amulet")}</span>
                <span class="omen-anoint-compare">Compare All ↗</span>
              </div>
            </div>
          `;
        } else {
          const packAnoint = activeGuidePack && activeGuidePack.tree && activeGuidePack.tree.bisAnoint && activeGuidePack.tree.bisAnoint.name
            ? activeGuidePack.tree.bisAnoint : null;
          if (packAnoint || isArcMercBuild()) {
            const bis = packAnoint
              ? { name: packAnoint.name, recipe: packAnoint.oils || [], stats: packAnoint.stats || (packAnoint.note ? [packAnoint.note] : []) }
              : ((liveTreeData && liveTreeData.bisAnoint && liveTreeData.bisAnoint.name)
                ? liveTreeData.bisAnoint
                : { name: "Grace of the Ancestors", recipe: ["Melancholy", "Envy", "Fear"], stats: ["10% increased Attack Speed", "Every Rage also grants 1% increased Evasion Rating"] });
            const statLine = Array.isArray(bis.stats) ? bis.stats.filter(Boolean).join(" · ") : "";
            const chipsHtml = (bis.recipe || []).slice(0, 3).map(renderEmotionChipHtml).join("");
            bisEl.innerHTML = `
              <div class="omen-anoint-inner" title="${escHtml((statLine || bis.name) + " — Click to rank live PoB2 Amulet Anoints")}">
                <div class="omen-anoint-hdr">
                  <span class="omen-anoint-title-row" style="min-width:0;">${amuletIco}<span class="anoint-name" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${escHtml(bis.name)}</span></span>
                  <span class="omen-anoint-kicker" style="padding:2px 7px;border-radius:99px;border:1px solid rgba(200,158,79,0.34);background:rgba(200,158,79,0.12);white-space:nowrap;flex-shrink:0;">Guide Anoint</span>
                </div>
                ${statLine ? `<div class="omen-anoint-stats" title="${escHtml(statLine)}">${escHtml(statLine)}</div>` : ""}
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

  function applyPobImportData(data) {
    pobImportedGear = {};
    pobImportDirty = false;
    lastAppliedPobImportHash = computePobImportHash(data);
    lastSyncCompletedAt = Date.now();
    if (!data || !Array.isArray(data.nodes) || !data.nodes.length) {
      pobImportState = null;
    } else {
      const cleanWs = cleanWeaponSetMap(data.passiveWeaponSets);
      const cleanAttr = cleanAttrOverrideMap(data.attributeOverrides);
      const charBundle = normalizeTargetBundle(data) || {};
      pobImportState = {
        nodes: new Set(data.nodes.map(String)),
        nodeNames: data.nodeNames || {},
        passiveWeaponSets: cleanWs,
        attributeOverrides: cleanAttr,
        specs: Array.isArray(charBundle.specs) ? charBundle.specs : [],
        activeSpecIndex: charBundle.activeSpecIndex != null ? charBundle.activeSpecIndex : 0,
        skillSets: Array.isArray(charBundle.skillSets) ? charBundle.skillSets : [],
        activeSkillSetId: charBundle.activeSkillSetId || "",
        itemSets: Array.isArray(charBundle.itemSets) ? charBundle.itemSets : [],
        activeItemSetId: charBundle.activeItemSetId || "",
        customMods: typeof data.customMods === "string" ? data.customMods : "",
        importedConfigInputs: (data.importedConfigInputs && typeof data.importedConfigInputs === "object") ? { ...data.importedConfigInputs } : null,
        level: Number(data.level) || 0,
        className: data.className || "",
        ascendClassName: data.ascendClassName || "",
        specTitle: data.specTitle || "",
        treeVersion: data.treeVersion || "",
        convertedFromTreeVersion: data.convertedFromTreeVersion || ""
      };
      // Clear stale freeform nodes so previous clicks never bleed into a freshly imported character
      if (Array.isArray(state.freeformNodeIds) && state.freeformNodeIds.length) {
        state.freeformNodeIds = [];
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
    }
    invalidatePobCaches();
    pobSkillsDirty = false;
    // Gate #4 M3 & Gate #5 C2: Reset manual ascendancy override, refresh tree/skills/HUD & frame imported build!
    treeState.selectedAscName = "";
    lastTreeDirectiveSig = "";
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
    attrSwapCycleIdx = 0;
    canvasDiffDismissed = false;
    lastTreeDirectiveSig = "";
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

  function renderInlineTargetBuildHtml() {
    if (!targetBuildInputOpen) return "";
    return `
      <div class="target-build-box">
        <div style="font-size:11px;color:#ecc4d7;font-weight:600;">Compare your tree against a Guide Pack or Target Build</div>
        <input id="inlineTargetBuildInput" class="target-build-input" type="text" placeholder="Paste pobb.in, poe.ninja, maxroll.gg, PoB2 code, or .guide.json…" autocomplete="off" spellcheck="false" ${targetBuildBusy ? "disabled" : ""} />
        ${targetBuildError ? `<div style="font-size:10.5px;color:#fca5a5;">${escHtml(targetBuildError)}</div>` : ""}
        <div style="display:flex;gap:6px;flex-wrap:wrap;">
          <button id="inlineTargetApplyBtn" class="btn btn-sm btn-brass" style="flex:1;justify-content:center;" type="button" ${targetBuildBusy ? "disabled" : ""}>${targetBuildBusy ? "Loading…" : "Apply Target"}</button>
          <button id="inlineTargetBrowseStartersBtn" class="btn btn-sm" type="button" title="Browse curated PoE 2 1.0 starter builds across all 10 classes" ${targetBuildBusy ? "disabled" : ""}>Starters</button>
          <button id="inlineTargetImportGuideBtn" class="btn btn-sm" type="button" title="Load a *.guide.json build guide pack" ${targetBuildBusy ? "disabled" : ""}>.guide.json</button>
          <button id="inlineTargetCancelBtn" class="btn btn-sm btn-ghost" type="button" ${targetBuildBusy ? "disabled" : ""}>Close</button>
        </div>
      </div>
    `;
  }

  function wireInlineTargetBuildUi(rootEl) {
    if (!rootEl) return;
    const tog = rootEl.querySelector("#heroToggleTargetBoxBtn");
    if (tog) {
      tog.onclick = () => {
        targetBuildInputOpen = !targetBuildInputOpen;
        targetBuildError = "";
        lastTreeDirectiveSig = "";
        updateTreeDirective(true);
        if (targetBuildInputOpen) {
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
        targetBuildInputOpen = false;
        targetBuildError = "";
        lastTreeDirectiveSig = "";
        updateTreeDirective(true);
      };
    }
    const impGuideInline = rootEl.querySelector("#inlineTargetImportGuideBtn");
    if (impGuideInline) {
      impGuideInline.onclick = () => {
        const gpFile = document.getElementById("guidePackFileInput");
        if (gpFile) {
          targetBuildInputOpen = false;
          gpFile.value = "";
          gpFile.click();
        }
      };
    }
    const brwStInline = rootEl.querySelector("#inlineTargetBrowseStartersBtn");
    if (brwStInline) {
      brwStInline.onclick = () => {
        targetBuildInputOpen = false;
        openStarterBrowser({ className: getActiveClassLabel() });
      };
    }
    const inp = rootEl.querySelector("#inlineTargetBuildInput");
    const applyBtn = rootEl.querySelector("#inlineTargetApplyBtn");
    const runApply = () => {
      const val = inp ? inp.value.trim() : "";
      if (!val) {
        targetBuildError = "Paste a PoB2 code, build URL, or .guide.json first.";
        lastTreeDirectiveSig = "";
        updateTreeDirective(true);
        return;
      }
      submitTargetBuild(val);
    };
    if (applyBtn) applyBtn.onclick = runApply;
    if (inp) {
      inp.onkeydown = (ev) => {
        if (ev.key === "Enter") { ev.preventDefault(); runApply(); }
        else if (ev.key === "Escape") {
          targetBuildInputOpen = false;
          targetBuildError = "";
          lastTreeDirectiveSig = "";
          updateTreeDirective(true);
        }
      };
    }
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
    lastTreeDirectiveSig = "";
    updateTreeDirective(true);
    try {
      const res = await (await apiFetch("/api/pob-target", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ code: rawCode })
      })).json();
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
      lastTreeDirectiveSig = "";
      updateTreeDirective(true);
    }
  }

  async function clearTargetBuild() {
    targetBuildInputOpen = false;
    targetBuildError = "";
    if (isLocalBridge) {
      try {
        await apiFetch("/api/pob-target", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ clear: true })
        });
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
    saveState();
    applyPobImportData(null);
    showToast("Cleared imported character build.");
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
          else showToast(`${ch.textContent} is outside the visible sector — search it in PoE 2's passive search bar.`);
        };
      });
      container.querySelectorAll(".attr-swap-chip").forEach(ch => {
        ch.onclick = () => {
          const target = treeState.nodeByKey[ch.dataset.attrSwapKey];
          if (target) flyToNode(target);
          else showToast(`Attribute travel node #${ch.dataset.attrSwapKey}`);
        };
      });
    };
    const attrSwapChipsHtml = attrMismatches.map(am =>
      `<button type="button" class="attr-swap-chip" data-attr-swap-key="${escHtml(am.key)}" title="Swap ${escHtml(am.myAttr)} to ${escHtml(am.targetAttr)}">${escHtml(shortAttrCode(am.myAttr))} → ${escHtml(shortAttrCode(am.targetAttr))}</button>`
    ).join("");

    // v7.0.2 Universal Target Build Diff pill & legend (works for EVERY class!)
    if (hasCustomTargetBuild()) {
      const td = computeUniversalTargetDiff();
      if (refLeg) refLeg.style.display = td.refunds.length ? "inline" : "none";
      const refundChips = td.refunds.map(nk => {
        const nObj = treeState.nodeByKey[nk];
        const nm = (nObj && getEffectiveNodeMeta(nObj).name) || (pobImportState && pobImportState.nodeNames && pobImportState.nodeNames[nk]) || `Node #${nk}`;
        return `<button type="button" class="refund-chip" data-refund-key="${escHtml(nk)}" title="${nObj ? "Click to locate on tree" : "Off-sector node"}">${escHtml(nm)}</button>`;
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
            ${tdGuidedSum ? `<div style="margin-top:5px;"><button type="button" id="canvasDiffNextFlyBtn" class="canvas-next-fly-btn" title="${escHtml(tdGuidedSum.titleText)} — Click to fly straight here (C)"><span class="guided-next-sonar-dot" style="width:7px;height:7px;border-width:1.5px;flex-shrink:0;" aria-hidden="true"></span><span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${escHtml(tdGuidedSum.titleText)}</span></button></div>` : ""}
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
      if (clrBtn) clrBtn.style.display = (pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0) ? "inline-flex" : "none";
      return;
    }

    if (!pobImportState || !pobImportState.nodes || pobImportState.nodes.size === 0) {
      if (clrBtn) clrBtn.style.display = "none";
      if (refLeg) refLeg.style.display = "none";
      if (sumEl) sumEl.innerHTML = "";
      const guideOnlyCtx = (hasActiveTreeGuide() && liveTreeData) ? buildNodeStateFrameCtx() : null;
      const guideOnlySum = guideOnlyCtx ? getGuidedNextSummary(guideOnlyCtx.guided) : null;
      if (canvasPill) {
        if (guideOnlySum && !canvasDiffDismissed) {
          canvasPill.style.display = "block";
          canvasPill.innerHTML = `
            <div style="display:flex;align-items:center;gap:6px;flex-wrap:nowrap;white-space:nowrap;">
              <button type="button" id="canvasDiffNextFlyBtn" class="canvas-next-fly-btn" title="${escHtml(guideOnlySum.titleText)} — Click to fly straight here (C)">
                <span class="guided-next-sonar-dot" style="width:7px;height:7px;border-width:1.5px;" aria-hidden="true"></span>
                <span style="overflow:hidden;text-overflow:ellipsis;">${escHtml(guideOnlySum.titleText)}</span>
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
    if (liveTreeData && liveTreeData.mercStartKey) startKeys.add(liveTreeData.mercStartKey);
    if (liveTreeData && liveTreeData.gemlingStartKey) startKeys.add(liveTreeData.gemlingStartKey);

    const liveLvlNow = Number((liveServerState && liveServerState.character && liveServerState.character.level) || state.level || 0);
    const impLvlNow = Number(pobImportState.level || 0);
    const staleLvlsBehind = (impLvlNow > 0 && liveLvlNow > impLvlNow) ? (liveLvlNow - impLvlNow) : 0;
    const staleSnapPill = staleLvlsBehind > 0
      ? `<span class="pill pill-amber pill-xs" title="The imported PoB2/JSON snapshot is Level ${impLvlNow}, while your live PoE 2 character is Level ${liveLvlNow}. Re-export fresh character JSON or PoB2 code to sync recent respecs &amp; level-ups.">Snapshot Lv ${impLvlNow} (Live Lv ${liveLvlNow})</span>`
      : "";
    const staleSnapNote = staleLvlsBehind > 0
      ? `<div class="pob-warn-box" style="margin-top:6px;padding:5px 8px;font-size:11px;">${ico("warn")} Imported snapshot is <b>Lv ${impLvlNow}</b> (${staleLvlsBehind} lvl${staleLvlsBehind === 1 ? "" : "s"} behind your live <b>Lv ${liveLvlNow}</b> character) — re-import fresh GGG Character JSON or PoB2 export to sync recent respecs!</div>`
      : "";

    // Non-matching imported builds (no guide pack for this class) show their active Gold build summary cleanly!
    if (!isPobImportMatchingActiveGuide()) {
      const validKeys = new Set(getActiveTreeNodes().filter(n => n.kind !== "classStart" && n.kind !== "ascStart").map(n => n.key));
      let allocatedCnt = 0;
      for (const nk of pobImportState.nodes) {
        if (!startKeys.has(nk) && validKeys.has(nk)) allocatedCnt++;
      }
      if (refLeg) refLeg.style.display = "none";
      const clsTxt = pobImportState.ascendClassName || pobImportState.className || "PoB2 Build";
      if (sumEl) {
        sumEl.innerHTML = `
          <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;">
            <span class="pill pill-amber pill-xs num">${allocatedCnt} Allocated</span>
            ${pobImportState.level ? `<span class="dim" style="font-size:11px;">Lvl ${pobImportState.level} ${escHtml(clsTxt)}</span>` : ""}
            ${staleSnapPill}
          </div>
          ${staleSnapNote}
          <div style="margin-top:5px;font-size:11px;color:var(--gold-bright);">Full PoE 2 atlas active — your ${escHtml(clsTxt)} tree is highlighted in Gold.</div>
        `;
      }
      if (canvasPill) {
        if (canvasDiffDismissed) {
          canvasPill.style.display = "none";
        } else {
          canvasPill.style.display = "block";
          canvasPill.innerHTML = `
            <div style="display:flex;align-items:center;gap:6px;flex-wrap:nowrap;white-space:nowrap;">
              <span class="pill pill-amber pill-xs">PoB2 Import</span>
              <span style="color:var(--text);font-weight:600;">${escHtml(clsTxt)} · ${allocatedCnt} pts</span>
              ${staleSnapPill}
              <button type="button" id="canvasDiffDismissBtn" class="btn btn-icon btn-ghost" style="width:20px;height:20px;font-size:12px;flex-shrink:0;" title="Dismiss pill">×</button>
            </div>
          `;
          const db = document.getElementById("canvasDiffDismissBtn");
          if (db) db.onclick = () => { canvasDiffDismissed = true; canvasPill.style.display = "none"; };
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
      const nm = (nObj && getEffectiveNodeMeta(nObj).name) || pobImportState.nodeNames[nk] || `Node #${nk}`;
      return `<button type="button" class="refund-chip" data-refund-key="${escHtml(nk)}" title="${nObj ? "Click to locate on tree" : "Off-sector node"}">${escHtml(nm)}</button>`;
    }).join("");

    if (sumEl) {
      sumEl.innerHTML = `
        <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;">
          <span class="pill pill-amber pill-xs num">${matched.length} Matched</span>
          <span class="pill ${refunds.length ? "pill-red" : "pill-green"} pill-xs num">${refunds.length} To Refund</span>
          <span class="pill pill-pink pill-xs num">${remaining.length} Left</span>
          ${pobImportState.level ? `<span class="dim" style="font-size:11px;">Lvl ${pobImportState.level} ${escHtml(pobImportState.ascendClassName || pobImportState.className)}</span>` : ""}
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
          <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
            <span class="pill pill-pink pill-xs">Guide Diff</span>
            <span class="num" style="color:var(--gold-bright);">${matched.length} matched</span>
            <span class="pill ${refunds.length ? "pill-red" : "pill-green"} pill-xs num">${refunds.length} refund</span>
            ${attrMismatches.length ? `<button type="button" id="canvasDiffAttrSwapBtn" class="pill pill-attr-swap pill-xs num" title="Click to fly to each mismatched Attribute travel node">${attrMismatches.length} Attr Swap${attrMismatches.length === 1 ? "" : "s"}</button>` : ""}
            <span class="num" style="color:#ecc4d7;">${remaining.length} left</span>
            ${staleSnapPill}
            ${hasExpGuide ? `<button type="button" id="canvasDiffToggleBtn" class="btn btn-sm btn-ghost" style="padding:1px 5px;font-size:10px;">${canvasDiffExpanded ? "Hide" : "List"}</button>` : ""}
            <button type="button" id="canvasDiffClearBtn" class="btn btn-sm btn-ghost" style="padding:1px 5px;font-size:10px;">Clear</button>
            <button type="button" id="canvasDiffDismissBtn" class="btn btn-icon btn-ghost" style="width:20px;height:20px;font-size:12px;flex-shrink:0;margin-left:auto;" title="Hide banner">×</button>
          </div>
          ${gdGuidedSum ? `<div style="margin-top:5px;"><button type="button" id="canvasDiffNextFlyBtn" class="canvas-next-fly-btn" title="${escHtml(gdGuidedSum.titleText)} — Click to fly straight here (C)"><span class="guided-next-sonar-dot" style="width:7px;height:7px;border-width:1.5px;flex-shrink:0;" aria-hidden="true"></span><span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${escHtml(gdGuidedSum.titleText)}</span></button></div>` : ""}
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
        if (cb) cb.onclick = (ev) => confirmTwice(ev.currentTarget, "Clear", () => clearMyPobImport());
        const db = document.getElementById("canvasDiffDismissBtn");
        if (db) db.onclick = () => { canvasDiffDismissed = true; canvasPill.style.display = "none"; };
      }
    }
  }

  function toggleStepAllocated(step) {
    if (treeState.mode === "asc") {
      const comp = getStepCompletion(step, "asc");
      state.ascAllocatedCount = comp.complete ? Math.max(0, step.start - 1) : Math.min(8, step.end);
      saveState(); updateTreeDirective(); drawTree(); renderGear(); syncHud(); schedulePobResync(220);
      showToast(`Ascendancy synced to ${state.ascAllocatedCount}/8`);
      return;
    }
    const s = getAllocatedOrderSet();
    const comp = getStepCompletion(step, "main");
    for (let o = step.start; o <= step.end; o++) {
      if (comp.complete) s.delete(o);
      else s.add(o);
    }
    setAllocatedOrderSet(s);
    const stepNodes = getStepNodes(step);
    const lastNode = stepNodes.length ? stepNodes[stepNodes.length - 1] : null;
    if (lastNode) spawnRipple(lastNode, comp.complete ? "#38bdf8" : "#f5b942");
    saveState(); updateTreeDirective(); drawTree(); renderGear(); syncHud(); schedulePobResync(220);
    showToast(comp.complete
      ? `Unchecked Step ${step.idx} (${step.title}) · ${state.allocatedCount} spent`
      : `Marked Step ${step.idx} (${step.title}) done · ${state.allocatedCount} spent`);
  }

  function markStepDone(step) {
    const endOrder = step.end;
    const stepNodes = getStepNodes(step);
    const lastNode = stepNodes.length ? stepNodes[stepNodes.length - 1] : null;
    if (lastNode) spawnRipple(lastNode, "#f5b942");

    if (treeState.mode === "asc") {
      state.ascAllocatedCount = Math.max(0, Math.min(8, endOrder));
      saveState(); updateTreeDirective(); drawTree(); renderGear(); syncHud(); schedulePobResync(220);
      showToast(`Ascendancy synced to ${state.ascAllocatedCount}/8`);
    } else {
      const s = getAllocatedOrderSet();
      for (let o = step.start; o <= step.end; o++) s.add(o);
      setAllocatedOrderSet(s);
      saveState();
      const nextSt = getCurrentActiveStep("main");
      if (nextSt) focusStep(nextSt, true);
      else { updateTreeDirective(); drawTree(); }
      renderGear();
      syncHud();
      schedulePobResync(220);
      showToast(`Marked Step ${step.idx} (${step.title}) done · ${state.allocatedCount} spent`);
    }
  }

  // =========================================================================
  // LIVE TREE NODE SEARCH
  // =========================================================================
  const searchInput = document.getElementById("treeSearchInput");
  const searchResultsEl = document.getElementById("treeSearchResults");
  const searchClearBtn = document.getElementById("treeSearchClear");
  const searchKbd = document.getElementById("treeSearchKbd");
  let searchMatches = [];
  let searchSelIdx = -1;

  function searchTreeNodes(query) {
    if (!liveTreeData || !liveTreeData.nodes) return [];
    const q = query.trim().toLowerCase();
    if (!q) return [];
    const tokens = q.split(/\s+/).filter(Boolean);
    const scored = [];
    for (const n of liveTreeData.nodes) {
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
    const q = searchInput.value.trim();
    searchClearBtn.style.display = q ? "inline-block" : "none";
    searchKbd.style.display = q ? "none" : "inline-block";
    if (!q) {
      searchResultsEl.style.display = "none";
      searchMatches = [];
      searchSelIdx = -1;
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
        else badge = `<span class="pill pill-blue pill-xs">Build #${n.build.order}</span>`;
      } else if (n.asc) badge = `<span class="pill pill-blue pill-xs">${escHtml(normalizeAscName(n.asc))}</span>`;
      else if (n.kind === "keystone") badge = `<span class="pill pill-amber pill-xs">Keystone</span>`;
      else if (n.kind === "notable") badge = `<span class="pill pill-xs">Notable</span>`;
      else if (n.kind === "jewel") badge = `<span class="pill pill-xs">Jewel</span>`;
      const statPreview = (eff.stats && eff.stats.length) ? eff.stats[0].replace(/\n/g, " ") : (n.build && n.build.note ? n.build.note : "Passive Node");
      return `<div class="search-item ${i === searchSelIdx ? "selected" : ""}" data-sidx="${i}" role="option">
        <div class="search-item-top">
          <span class="search-item-name">${escHtml(eff.name)}</span>
          ${badge}
        </div>
        <div class="search-item-stat">${escHtml(statPreview)}</div>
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
    searchInput.value = "";
    searchResultsEl.style.display = "none";
    searchClearBtn.style.display = "none";
    searchKbd.style.display = "inline-block";
    searchMatches = [];
    searchSelIdx = -1;
    treeState.searchHighlight = null;
    drawTree();
  }

  searchInput.addEventListener("input", () => { searchSelIdx = 0; renderSearchDropdown(); });
  searchInput.addEventListener("focus", () => { if (searchInput.value.trim()) renderSearchDropdown(); });
  searchInput.addEventListener("blur", () => { setTimeout(() => { searchResultsEl.style.display = "none"; }, 120); });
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
          flyToNode(target);
          searchResultsEl.style.display = "none";
          searchInput.blur();
        }
      }
    } else if (e.key === "Escape") {
      e.preventDefault();
      clearTreeSearch();
      searchInput.blur();
    }
  });
  searchClearBtn.onclick = () => { clearTreeSearch(); searchInput.focus(); };

  // =========================================================================
  // CANVAS POINTER INTERACTION & SPRING ANIMATION LOOP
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
      const isActive = st !== "bg";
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
    if (!node) { tt.style.display = "none"; return; }
    const eff = getEffectiveNodeMeta(node);
    const hdrTitle = node.kind === "classStart"
      ? ((Array.isArray(node.classesStart) && node.classesStart.length) ? `${node.classesStart.join(" / ")} Start` : (eff.name || "Class Start"))
      : (node.kind === "ascStart" ? (node.asc ? `${normalizeAscName(node.asc)} Start` : (eff.name || "Ascendancy Start")) : eff.name);
    document.getElementById("ttHdr").textContent = hdrTitle;
    const statsHtml = (eff.stats || []).map(s => `<div class="tt-stat">${escHtml(s)}</div>`).join("");
    let meta = "";
    const nState = getNodeState(node);
    const impWs = (pobImportState && pobImportState.passiveWeaponSets && pobImportState.passiveWeaponSets[node.key]) || 0;
    const activeIntel = getActiveTargetIntel();
    const tgtWs = (activeIntel.passiveWeaponSets && activeIntel.passiveWeaponSets[node.key]) || 0;
    if (impWs === 1 || (!impWs && tgtWs === 1)) {
      meta += `<div class="tt-note" style="border-color:rgba(34,211,238,0.45);color:#a5f3fc;"><b>Weapon Set I</b>${impWs === 1 ? " (Allocated on Set I)" : " (Target Set I)"}</div>`;
    } else if (impWs === 2 || (!impWs && tgtWs === 2)) {
      meta += `<div class="tt-note" style="border-color:rgba(167,139,250,0.45);color:#ddd6fe;"><b>Weapon Set II</b>${impWs === 2 ? " (Allocated on Set II)" : " (Target Set II)"}</div>`;
    }
    const attrSwapHit = computeTargetAttrMismatches(treeState.mode).find(a => a.key === String(node.key));
    if (attrSwapHit) {
      meta += `<div class="tt-attr-swap"><b>Attribute Swap:</b> ${escHtml(attrSwapHit.myAttr)} → ${escHtml(attrSwapHit.targetAttr)}</div>`;
    }
    if (node.kind === "jewel" && activeIntel.targetJewels && activeIntel.targetJewels[String(node.key)]) {
      const tj = activeIntel.targetJewels[String(node.key)];
      meta += `<div class="tt-target-jewel"><b>Target Jewel:</b> ${escHtml(tj.title)}${tj.keyMods && tj.keyMods.length ? `<div style="margin-top:2px;color:#b7cef0;">${tj.keyMods.slice(0, 2).map(m => escHtml(m)).join("<br>")}</div>` : ""}</div>`;
    }
    if (nState === "refund") {
      meta += `<div class="tt-refund">OFF-TARGET — Refund at The Hooded One</div>`;
    }
    const npEntry = (nState !== "allocated" && nState !== "start")
      ? getNodePowerForNode(node) : null;
    if (npEntry && (treeState.showNodePower || (treeState.previewPathKeys && treeState.previewPathKeys.has(node.key)))) {
      const pBits = [];
      const dpsLbl = pobNodePowerIsMinion ? "Minion DPS" : "DPS";
      const hops = Math.max(1, Number(npEntry.hops || 1));
      if (Math.abs(npEntry.clearDpsPct || 0) >= 0.05) pBits.push(`${fmtPobPct(npEntry.clearDpsPct)} ${dpsLbl}`);
      if (Math.abs(npEntry.ehpPct || 0) >= 0.05) pBits.push(`${fmtPobPct(npEntry.ehpPct)} eHP`);
      if (Math.abs(npEntry.worstMaxHitDelta || 0) >= 1) pBits.push(`${fmtPobInt(npEntry.worstMaxHitDelta)} Max Hit`);
      const perPtStr = hops > 1 && Math.abs(npEntry.dpsPerPoint || 0) >= 0.05 ? ` · ${fmtPobPct(npEntry.dpsPerPoint)}/pt` : "";
      meta += `<div class="tt-power"><b>Next Passive (${hops} pt${hops > 1 ? "s" : ""}${perPtStr}):</b> ${escHtml(pBits.length ? pBits.join(" · ") : "Utility")}</div>`;
    }
    if (treeState.showNodePower && nState === "allocated" && Array.isArray(pobNodePowerRefunds) && pobNodePowerRefunds.length) {
      const refHit = pobNodePowerRefunds.find(rc => String(rc.nodeId) === String(node.key));
      if (refHit) {
        const dpsLbl = pobNodePowerIsMinion ? "Minion DPS" : "DPS";
        meta += `<div class="tt-refund">Low-Impact Node: refunding frees ${refHit.pointsFreed || 1} pt${(refHit.pointsFreed || 1) > 1 ? "s" : ""} (${fmtPobPct(refHit.clearDpsPct || 0)} ${dpsLbl})</div>`;
      }
    }
    if (node.recipe && node.recipe.length) {
      meta += `<div class="tt-anoint"><b>Amulet Anoint:</b> ${escHtml(node.recipe.join(" + "))}</div>`;
    }
    const showGuideBuildMeta = pobImportState ? isPobImportMatchingActiveGuide() : hasActiveTreeGuide();
    if (node.build && showGuideBuildMeta) {
      const ascLbl = getActiveGuideAscName() || "Ascendancy";
      const tag = node.build.isAsc ? `${ascLbl} Ascendancy #${node.build.order}`
        : (node.build.weaponSet === 1 ? (isArcMercBuild() ? `Weapon Set I (Rapid Shot) #${node.build.order}` : `Weapon Set I #${node.build.order}`)
        : (node.build.weaponSet === 2 ? (isArcMercBuild() ? `Weapon Set II (Shockburst) #${node.build.order}` : `Weapon Set II #${node.build.order}`)
        : `Point #${node.build.order} · Level ${node.build.minLevel}+`));
      meta += `<div class="tt-note"><b>${escHtml(tag)}</b>${node.build.note ? `<div style="color:var(--text-2);margin-top:2px;">${escHtml(node.build.note)}</div>` : ""}</div>`;
      if (!pobImportState && hasActiveTreeGuide()) {
        if (!node.build.isAsc && node.build.weaponSet === 0) {
          const isAlloc = getAllocatedOrderSet().has(node.build.order);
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
      } else if (pobImportState) {
        const isAllocPob = pobImportState.nodes.has(node.key);
        if (isAllocPob) {
          meta += `<div class="tt-hint">Click to unallocate (auto-prunes disconnected branch · syncs to PoB2)</div>`;
        } else {
          const uPath = computeUniversalShortestPath(node, pobImportState.nodes);
          const extra = Math.max(0, uPath.length - 1);
          meta += `<div class="tt-hint">Click to allocate${extra > 0 ? ` (+${extra} path node${extra > 1 ? "s" : ""} automatically)` : ""} · syncs to PoB2</div>`;
        }
      }
    } else if (node.kind !== "classStart" && node.kind !== "ascStart") {
      const curSet = (pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0)
        ? pobImportState.nodes
        : (!hasActiveTreeGuide() ? getFreeformNodeSet() : null);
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
    document.getElementById("ttBody").innerHTML = (statsHtml || `<div class="dim">Passive Node</div>`) + meta;
    tt.style.display = "block";
    const pad = 16;
    let left = clientX + pad, top = clientY + pad;
    if (left + tt.offsetWidth > window.innerWidth - 10) left = clientX - tt.offsetWidth - pad;
    if (top + tt.offsetHeight > window.innerHeight - 10) top = clientY - tt.offsetHeight - pad;
    tt.style.left = Math.max(8, left) + "px";
    tt.style.top = Math.max(8, top) + "px";
  }

  treeWrap.addEventListener("mousedown", (e) => {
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
    if (e.target === canvas) {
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
    treeWrap.classList.remove("dragging");
    if (!treeState.dragMoved && e.target === canvas) {
      const r = canvas.getBoundingClientRect();
      const hit = findNodeAtScreen(e.clientX - r.left, e.clientY - r.top);
      if (hit && hit.kind !== "classStart" && hit.kind !== "ascStart") {
        if (pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0) {
          // v7.0.6: Full shortest-path auto-fill on allocate & auto-prune disconnected branch on unallocate!
          const keyStr = String(hit.key);
          const hitMode = hit.asc ? "asc" : "main";
          const removing = pobImportState.nodes.has(keyStr);
          if (removing) {
            pobImportState.nodes.delete(keyStr);
            const pruned = pruneDisconnectedUniversal(pobImportState.nodes, hitMode);
            if (pobImportState.passiveWeaponSets) {
              for (const k of Object.keys(pobImportState.passiveWeaponSets)) {
                if (!pobImportState.nodes.has(k)) delete pobImportState.passiveWeaponSets[k];
              }
            }
            if (pobImportState.attributeOverrides) {
              for (const k of Object.keys(pobImportState.attributeOverrides)) {
                if (!pobImportState.nodes.has(k)) delete pobImportState.attributeOverrides[k];
              }
            }
            pobImportDirty = true;
            lastTreeDirectiveSig = "";
            spawnRipple(hit, "#5b9ee6");
            syncWeaponSetsUi(false);
            saveState(); updateTreeDirective(true); drawTree(); renderPobDiff(); renderOverview(); syncHud(); schedulePobResync(220);
            const effNm = getEffectiveNodeMeta(hit).name || `Node #${keyStr}`;
            showToast(`Removed ${effNm}${pruned > 0 ? ` (+${pruned} disconnected)` : ""} · ${pobImportState.nodes.size} pts`);
          } else {
            const path = computeUniversalShortestPath(hit, pobImportState.nodes);
            let added = 0;
            for (const pn of path) {
              const pk = String(pn.key);
              if (!pobImportState.nodes.has(pk)) { pobImportState.nodes.add(pk); added++; }
            }
            if (!added) { pobImportState.nodes.add(keyStr); added = 1; }
            pobImportDirty = true;
            lastTreeDirectiveSig = "";
            spawnRipple(hit, "#e8c57b");
            saveState(); updateTreeDirective(true); drawTree(); renderPobDiff(); renderOverview(); syncHud(); schedulePobResync(220);
            const effNm = getEffectiveNodeMeta(hit).name || `Node #${keyStr}`;
            showToast(`Allocated ${effNm}${added > 1 ? ` (+${added - 1} path node${added - 1 > 1 ? "s" : ""})` : ""} · ${pobImportState.nodes.size} pts`);
          }
        } else if (!hasActiveTreeGuide()) {
          // v7.0.6: Universal Freeform shortest-path auto-fill & disconnect auto-prune on all 5,009 PoE 2 passives!
          const keyStr = String(hit.key);
          const hitMode = hit.asc ? "asc" : "main";
          const fSet = getFreeformNodeSet();
          const removing = fSet.has(keyStr);
          if (removing) {
            fSet.delete(keyStr);
            const pruned = pruneDisconnectedUniversal(fSet, hitMode);
            state.freeformNodeIds = [...fSet];
            lastTreeDirectiveSig = "";
            spawnRipple(hit, "#5b9ee6");
            saveState(); updateTreeDirective(true); drawTree(); renderOverview(); syncHud(); schedulePobResync(220);
            showToast(`Removed ${hit.name || `Node #${keyStr}`}${pruned > 0 ? ` (+${pruned} disconnected)` : ""} · ${state.freeformNodeIds.length} pts`);
          } else {
            const path = computeUniversalShortestPath(hit, fSet);
            let added = 0;
            for (const pn of path) {
              const pk = String(pn.key);
              if (!fSet.has(pk)) { fSet.add(pk); added++; }
            }
            if (!added) { fSet.add(keyStr); added = 1; }
            state.freeformNodeIds = [...fSet];
            lastTreeDirectiveSig = "";
            spawnRipple(hit, "#e8c57b");
            saveState(); updateTreeDirective(true); drawTree(); renderOverview(); syncHud(); schedulePobResync(220);
            showToast(`Allocated ${hit.name || `Node #${keyStr}`}${added > 1 ? ` (+${added - 1} path node${added - 1 > 1 ? "s" : ""})` : ""} · ${state.freeformNodeIds.length} pts`);
          }
        } else if (hit.build) {
          if (hit.build.isAsc) {
            const togglingOff = state.ascAllocatedCount === hit.build.order;
            state.ascAllocatedCount = togglingOff ? Math.max(0, hit.build.order - 1) : hit.build.order;
            spawnRipple(hit, togglingOff ? "#38bdf8" : "#f5b942");
            saveState(); updateTreeDirective(true); drawTree(); renderGear(); syncHud(); schedulePobResync(220);
            showToast(`Ascendancy synced to ${state.ascAllocatedCount}/8`);
          } else if (hit.build.weaponSet === 0) {
            const s = getAllocatedOrderSet();
            const togglingOff = s.has(hit.build.order);
            if (togglingOff) {
              const beforeCount = s.size;
              s.delete(hit.build.order);
              const pruned = pruneDisconnectedAllocatedOrders(s);
              const removedCount = beforeCount - pruned.size;
              setAllocatedOrderSet(pruned);
              spawnRipple(hit, "#38bdf8");
              saveState(); updateTreeDirective(true); drawTree(); renderGear(); syncHud(); schedulePobResync(220);
              showToast(`Removed ${hit.name}${removedCount > 1 ? ` (+${removedCount - 1} disconnected)` : ""} · ${state.allocatedCount} spent`);
            } else {
              const path = computePathToAllocateNode(hit);
              for (const pn of path) {
                if (pn.build) s.add(pn.build.order);
              }
              setAllocatedOrderSet(s);
              spawnRipple(hit, "#f5b942");
              saveState(); updateTreeDirective(true); drawTree(); renderGear(); syncHud(); schedulePobResync(220);
              showToast(`Allocated ${hit.name}${path.length > 1 ? ` (+${path.length - 1} path nodes)` : ""} · ${state.allocatedCount} spent`);
            }
          }
        }
      }
    }
  });

  treeWrap.addEventListener("wheel", (e) => {
    e.preventDefault();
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

  let animRafId = 0;
  let inAnimLoop = false;
  let lastBeaconDrawTs = 0;
  function prefersReducedMotionNow() {
    return typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  }
  function needsActiveAnimation() {
    if (document.hidden || state.activeTab !== "tree" || !liveTreeData) return false;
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

      if (state.activeTab === "tree" && liveTreeData) drawTree();
      if (!animRafId && needsActiveAnimation()) {
        animRafId = requestAnimationFrame(animLoop);
      }
    } finally {
      inAnimLoop = false;
    }
  }
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden && state.activeTab === "tree" && liveTreeData) {
      drawTree();
      ensureAnimLoop();
    }
  });
  window.addEventListener("focus", () => {
    if (!document.hidden && state.activeTab === "tree" && liveTreeData) {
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
    Charm4: "Charm 4", Charm5: "Charm 5", Charm6: "Charm 6"
  };
  const UI_SLOT_FROM_POB = {
    "Weapon 1": "Weapon", "Weapon 2": "Weapon2", "Helmet": "Helm", "Body Armour": "BodyArmour",
    "Gloves": "Gloves", "Boots": "Boots", "Amulet": "Amulet",
    "Ring 1": "Ring1", "Ring 2": "Ring2", "Ring 3": "Ring3", "Belt": "Belt",
    "Flask 1": "Flask1", "Flask 2": "Flask2",
    "Charm 1": "Charms", "Charm1": "Charms", "Charm 2": "Charm2", "Charm 3": "Charm3",
    "Charm 4": "Charm4", "Charm 5": "Charm5", "Charm 6": "Charm6"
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
  let pobSlotAdvisor = null;
  let pobSlotAdvisorKey = "";
  let pobSlotAdvisorLoadingKey = "";
  let pobSlotAdvisorError = "";
  let pobUniqueAdvisor = null;
  let pobUniqueAdvisorKey = "";
  let pobUniqueAdvisorLoadingKey = "";
  let pobUniqueAdvisorError = "";
  let pobRuneAdvisor = null;
  let pobRuneAdvisorKey = "";
  let pobRuneAdvisorLoadingKey = "";
  let pobRuneAdvisorError = "";
  let pobAnointAdvisor = null;
  let pobAnointAdvisorKey = "";
  let pobAnointAdvisorLoadingKey = "";
  let pobAnointAdvisorError = "";
  // v7.1.0: Conversational Smart Item Shopper state (strictly user-triggered!)
  let marketScanSlot = "";
  let marketScanPrompt = "";
  let marketScanLevelMode = "now";   // "now" | "plus3" | "plus5" | "any" (Equip Now default!)
  let marketScanBudget = "15ex";     // "5ex" | "15ex" | "50ex" | "1div" | "2div" | "any"
  let marketScanMinGain = 1;         // 1 | 3 | 5 | 10 | 20
  let marketScanSort = "gain";       // "gain" | "value"
  let marketScanRequireFit = true;
  let marketScanFairSockets = false;
  let marketScanNonUnique = true;
  let marketScanInstantOnly = true;  // Instant Buyout Only ("securable") default!
  let marketScanExcludeCorrupted = false;
  let marketScanLoading = false;
  let marketScanResult = null;
  let marketScanError = "";
  let marketScanLastSig = "";
  let marketScanSeq = 0;
  let pobNodePowerMap = new Map();
  let pobNodePowerNodes = [];
  let pobNodePowerRefunds = [];
  let pobNodePowerIsMinion = false;
  let pobNodePowerKey = "";
  let pobNodePowerLoadingKey = "";
  let pobSkillsDraft = null;
  let pobSkillsCustomActive = false;
  let pobSkillsFreshScan = false;
  let pobSkillsLastGroup = null;
  let pobSkillsDirty = false;
  let pobSkillsLoading = false;
  let pobGemCatalog = [];
  let pobGemCatalogReloadGen = -1;
  let pobGemCatalogLoading = false;

  async function fetchPobGemCatalog(force = false) {
    if (!isLocalBridge || !pobEngineStatus.ready || pobGemCatalogLoading) return;
    const gen = Number(pobEngineStatus.reloadGen || 0);
    if (!force && pobGemCatalog.length > 0 && pobGemCatalogReloadGen === gen) return;
    pobGemCatalogLoading = true;
    try {
      const res = await (await apiFetch("/api/calc/gems", { cache: "no-store" })).json();
      if (res && res.ok && Array.isArray(res.gems) && res.gems.length) {
        pobGemCatalog = res.gems;
        pobGemCatalogReloadGen = gen;
        renderPobSkillsManager();
      }
    } catch (_) {
    } finally {
      pobGemCatalogLoading = false;
    }
  }

  function lookupGemMeta(name) {
    const lo = String(name || "").trim().toLowerCase();
    if (!lo) return null;
    const exact = pobGemCatalog.find(g => g.name.toLowerCase() === lo);
    if (exact) return exact;
    if (lo.startsWith("spectre:") || lo === "bind spectre" || lo === "raise spectre") {
      return pobGemCatalog.find(g => g.name.toLowerCase().startsWith("spectre:") || g.name.toLowerCase() === "bind spectre") || null;
    }
    return null;
  }

  function gemColorOrbClass(nameOrGem, explicitColor = "") {
    const rawCol = String(
      explicitColor || (nameOrGem && typeof nameOrGem === "object" ? nameOrGem.color : "") || ""
    ).trim().toUpperCase();
    if (rawCol === "R" || rawCol === "RED") return "orb-r";
    if (rawCol === "G" || rawCol === "GREEN") return "orb-g";
    if (rawCol === "B" || rawCol === "BLUE") return "orb-b";
    const name = (nameOrGem && typeof nameOrGem === "object") ? nameOrGem.name : nameOrGem;
    const lo = String(name || "").toLowerCase();
    const hit = lookupGemMeta(lo);
    if (hit && hit.color) return `orb-${hit.color}`;
    if (/fresh clip|rapid clip|elemental armament|elemental confluence|primal|cannibalism|herbalism|vitality|efficiency|lifetap|double barrel|fire attunement|prolonged duration|persistence|stoicism|brutal|heavy|heft|rage|inspiration|meat shield|elemental army|loyalty|armour break|splinter|last gasp|flame wall|raging spirits|muster|\bexecute\b|\bstun\b|knockback|overpower|bludgeon/.test(lo)) return "orb-r";
    if (/clarity|magnified|concentrated|elemental penetration|elemental focus|mark of siphoning|prolonged electrocution|potent exposure|eternal mark|reprieve|mana leech|oisin|arcane|energy|frost bomb|spectre|skeletal|demon magus|pain offering|elemental weakness|despair|cursed ground|heightened curse|contagion|essence drain|dark effigy|convalescence|withering|feeding frenzy|controlled destruction|unleash|orb of storms/.test(lo)) return "orb-b";
    return "orb-g";
  }
  let showGuideTargetsInGPanel = true;
  const pobSlotWeightsCache = {};
  let pobInspectorRangeMode = "relaxed"; // "exact" | "relaxed" | "any"
  let pobInspectorSlotIdx = 0;
  let pobInspectorUseFair = false;
  let pobInspectorModItemKey = "";
  let pobInspectorCheckedMap = new Map();
  let pobInspectorEqCheckedMap = new Map();
  let pobInspectorPseudoCheckedMap = new Map();
  let pobInspectorExactBase = false;
  let pobInspectorLiveListings = null;
  let pobInspectorListingsLoading = false;
  let pobInspectorListingsSeq = 0;
  let pobPasteGemDraft = "";
  let pobResyncTimer = null;

  function invalidatePobCaches() {
    pobSlotAdvisorKey = "";
    pobSlotAdvisorError = "";
    pobUniqueAdvisorKey = "";
    pobUniqueAdvisorError = "";
    pobRuneAdvisorKey = "";
    pobRuneAdvisorError = "";
    pobAnointAdvisorKey = "";
    pobAnointAdvisorError = "";
    pobNodePowerKey = "";
    pobNodePowerMap.clear();
    pobNodePowerNodes = [];
    pobNodePowerRefunds = [];
    pobNodePowerIsMinion = false;
    if (treeState.previewPathKeys) treeState.previewPathKeys.clear();
    treeTopAnointFailedSig = "";
    Object.keys(pobSlotWeightsCache).forEach(k => delete pobSlotWeightsCache[k]);
    if (state.activeTab === "tree" && treeState.showNodePower) drawTree();
  }

  function getNodePowerForNode(node) {
    if (!node || !pobNodePowerMap.size) return null;
    return pobNodePowerMap.get(String(node.key)) || (node.id ? pobNodePowerMap.get(String(node.id)) : null) || null;
  }

  function renderNodePowerList() {
    const el = document.getElementById("nodePowerListDrawer");
    if (!el) return;
    const mode = state.advisorMode || "balanced";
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
          <button id="npRefreshBtn" class="btn btn-sm btn-ghost" type="button" ${loading ? "disabled" : ""} aria-label="Refresh Tree Optimizer">${loading ? "…" : ico("refresh")}</button>
        </div>
      </div>
    `;
    let body = "";
    if (!pobEngineStatus.ready) {
      body = `<div class="dim" style="font-size:11px;">Waiting for embedded PoB2 engine to boot…</div>`;
    } else if (loading && !pobNodePowerNodes.length) {
      body = renderSkeletonRows(4, "omen-skeleton-row");
    } else if (!pobNodePowerNodes.length) {
      body = `<div class="dim" style="font-size:11px;">Click <b>Refresh</b> to calculate your highest-value next passives (DPS per point) and lowest-impact nodes to refund.</div>`;
    } else {
      const icons = window.ICONS || window.ARC_ICONS || {};
      const tipHtml = (!hasCustomTargetBuild() && !hasActiveTreeGuide())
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
          ? `${fmtPobPct(dDps)} ${pobNodePowerIsMinion ? "Minion" : "DPS"}`
          : (Math.abs(dEhp) >= 0.05 ? `${fmtPobPct(dEhp)} eHP` : "Utility");
        const badgeCls = isDpsLead && dDps > 0 ? "is-pink" : (dEhp > 0 ? "is-cyan" : "is-gold");
        const subParts = [`${hops} pt${hops > 1 ? "s" : ""}`];
        if (isDpsLead && Math.abs(perPtDps) >= 0.05) subParts.push(`${fmtPobPct(perPtDps)}/pt`);
        else if (!isDpsLead && Math.abs(perPtEhp) >= 0.05) subParts.push(`${fmtPobPct(perPtEhp)}/pt`);
        if (Math.abs(dDps) >= 0.05 && Math.abs(dEhp) >= 0.05) subParts.push(isDpsLead ? `${fmtPobPct(dEhp)} eHP` : `${fmtPobPct(dDps)} ${dpsLbl}`);
        const emblemSvg = typeof icons.skillEmblem === "function"
          ? icons.skillEmblem(nd.name || nd.nodeType || "default")
          : `<span class="np-rank num">#${i + 1}</span>`;
        const pathAttr = Array.isArray(nd.pathNodeIds) ? nd.pathNodeIds.join(",") : "";
        return `<div class="np-list-item omen-notable-card" tabindex="0" role="button" data-np-id="${escHtml(String(nd.nodeId || ""))}" data-np-name="${escHtml(nd.name || "")}" data-np-path="${escHtml(pathAttr)}" title="Hover to preview shortest path · Click to fly to node">
          <span class="omen-notable-icon ${badgeCls === "is-pink" ? "is-violet" : badgeCls}">${emblemSvg}</span>
          <div class="omen-notable-info">
            <div class="omen-notable-name np-name">${escHtml(nd.name || `Node ${nd.nodeId}`)}</div>
            <div class="omen-notable-sub">${escHtml(subParts.join(" · "))}</div>
          </div>
          <span class="omen-dps-badge ${badgeCls} num">${escHtml(badgeTxt)}</span>
        </div>`;
      }).join("");

      let refundHtml = "";
      if (Array.isArray(pobNodePowerRefunds) && pobNodePowerRefunds.length) {
        const refCards = pobNodePowerRefunds.slice(0, 6).map(rc => {
          const pts = Math.max(1, Number(rc.pointsFreed || 1));
          const dDps = Number(rc.clearDpsPct || 0);
          const dEhp = Number(rc.ehpPct || 0);
          const impactTxt = Math.abs(dDps) >= Math.abs(dEhp)
            ? `${fmtPobPct(dDps)} ${pobNodePowerIsMinion ? "Minion" : "DPS"}`
            : `${fmtPobPct(dEhp)} eHP`;
          const isLowImpact = Number(rc.lossPerPoint || 0) <= 0.75;
          return `<div class="np-list-item omen-notable-card" tabindex="0" role="button" data-np-id="${escHtml(String(rc.nodeId || ""))}" data-np-name="${escHtml(rc.name || "")}" title="Click to locate allocated node on tree">
            <span class="omen-notable-icon ${isLowImpact ? "is-red" : "is-gold"}">${ico("warn")}</span>
            <div class="omen-notable-info">
              <div class="omen-notable-name np-name">${escHtml(rc.name || `Node ${rc.nodeId}`)}</div>
              <div class="omen-notable-sub">Frees ${pts} pt${pts > 1 ? "s" : ""} · ${escHtml(rc.nodeType || "Passive")}</div>
            </div>
            <span class="omen-dps-badge ${isLowImpact ? "is-red" : "is-gold"} num">${escHtml(impactTxt)}</span>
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
        state.advisorMode = ms.value;
        saveState();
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
        const found = (liveTreeData && liveTreeData.nodes)
          ? (treeState.nodeByKey[nid] || liveTreeData.nodes.find(n => (n.name || "").toLowerCase() === nm.toLowerCase()))
          : null;
        setPreview(true);
        if (found) {
          flyToNode(found);
          showToast(`Located ${found.name}`);
        } else if (nm) {
          copyText(nm, `Copied "${nm}" — Ctrl+F in PoE 2's passive tree!`);
        }
      };
      row.onmouseenter = () => setPreview(true);
      row.onmouseleave = () => setPreview(false);
      row.onclick = go;
      row.onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); go(); } };
    });
  }

  async function ensurePobNodePower(force = false) {
    if (!isLocalBridge || !pobEngineStatus.ready) return;
    const mode = state.advisorMode || "balanced";
    const reqKey = `${pobEngineStatus.stateHash || "init"}|${mode}`;
    if (!force && (pobNodePowerKey === reqKey || pobNodePowerLoadingKey === reqKey)) return;
    pobNodePowerLoadingKey = reqKey;
    const npBtn = document.getElementById("toggleNodePowerBtn");
    if (npBtn) npBtn.disabled = true;
    renderNodePowerList();
    try {
      const res = await (await apiFetch(`/api/calc/tree/node-power?mode=${encodeURIComponent(mode)}&limit=150`, { cache: "no-store" })).json();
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
        if (state.activeTab === "overview") renderOverview();
      }
    } catch (_) {
    } finally {
      if (pobNodePowerLoadingKey === reqKey) pobNodePowerLoadingKey = "";
      if (npBtn) npBtn.disabled = false;
      renderNodePowerList();
    }
  }

  async function ensurePobRuneAdvisor(force = false) {
    if (!isLocalBridge || !pobEngineStatus.ready) return;
    const mode = state.advisorMode || "balanced";
    const reqKey = `${pobEngineStatus.stateHash || "init"}|${mode}`;
    if (!force && (pobRuneAdvisorKey === reqKey || pobRuneAdvisorLoadingKey === reqKey)) return;
    pobRuneAdvisorLoadingKey = reqKey;
    pobRuneAdvisorError = "";
    renderUpgradeAdvisor(computeGearSummary());
    try {
      const res = await (await apiFetch(`/api/calc/advisor/runes?mode=${encodeURIComponent(mode)}&limit=18`, { cache: "no-store" })).json();
      if (pobRuneAdvisorLoadingKey !== reqKey) return;
      if (res && res.ok && res.advisor) {
        pobRuneAdvisor = res.advisor;
        pobRuneAdvisorKey = reqKey;
        pobRuneAdvisorError = "";
      } else {
        pobRuneAdvisorError = (res && res.error) || "Rune advisor unavailable";
      }
    } catch (e) {
      if (pobRuneAdvisorLoadingKey !== reqKey) return;
      pobRuneAdvisorError = String(e || "Rune advisor failed");
    } finally {
      if (pobRuneAdvisorLoadingKey === reqKey) pobRuneAdvisorLoadingKey = "";
      renderUpgradeAdvisor(computeGearSummary());
    }
  }

  async function ensurePobAnointAdvisor(force = false) {
    if (!isLocalBridge || !pobEngineStatus.ready) return;
    const mode = state.advisorMode || "balanced";
    const reqKey = `${pobEngineStatus.stateHash || "init"}|${mode}`;
    if (!force && (pobAnointAdvisorKey === reqKey || pobAnointAdvisorLoadingKey === reqKey)) return;
    pobAnointAdvisorLoadingKey = reqKey;
    pobAnointAdvisorError = "";
    renderUpgradeAdvisor(computeGearSummary());
    try {
      const res = await (await apiFetch(`/api/calc/advisor/anoints?mode=${encodeURIComponent(mode)}&limit=18`, { cache: "no-store" })).json();
      if (pobAnointAdvisorLoadingKey !== reqKey) return;
      if (res && res.ok && res.advisor) {
        pobAnointAdvisor = res.advisor;
        pobAnointAdvisorKey = reqKey;
        pobAnointAdvisorError = "";
      } else {
        pobAnointAdvisorError = (res && res.error) || "Anoint ranker unavailable";
      }
    } catch (e) {
      if (pobAnointAdvisorLoadingKey !== reqKey) return;
      pobAnointAdvisorError = String(e || "Anoint ranker failed");
    } finally {
      if (pobAnointAdvisorLoadingKey === reqKey) pobAnointAdvisorLoadingKey = "";
      renderUpgradeAdvisor(computeGearSummary());
      renderTreeStats();
    }
  }

  async function ensureTreeTopAnoint(force = false) {
    if (!isLocalBridge || !pobEngineStatus || !pobEngineStatus.ready) return;
    const effLvl = Number((pobSheet && pobSheet.level) || state.level || 1);
    if (effLvl < 40) return;
    const mode = state.advisorMode || "balanced";
    const sig = `${getPobSyncSig()}|${mode}`;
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
      const res = await (await apiFetch(`/api/calc/advisor/anoints?mode=${encodeURIComponent(mode)}&limit=3`, { cache: "no-store" })).json();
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

  async function fetchPobSkills(force = false) {
    if (!isLocalBridge || (pobSkillsDirty && !force)) return;
    try {
      const res = await (await apiFetch("/api/calc/skills", { cache: "no-store" })).json();
      if (res && res.ok && Array.isArray(res.skills)) {
        pobSkillsDraft = JSON.parse(JSON.stringify(res.skills));
        pobSkillsCustomActive = !!res.customActive;
        pobSkillsFreshScan = !!res.freshScan;
        pobSkillsLastGroup = (typeof res.lastScannedGroup === "number") ? res.lastScannedGroup : null;
        pobSkillsDirty = false;
        if (!pobGemCatalog.length && pobEngineStatus.ready) fetchPobGemCatalog(false);
        renderPobSkillsManager();
      }
    } catch (_) {}
  }

  async function postPobSkills(payload, toastLabel) {
    if (!isLocalBridge) return false;
    pobSkillsLoading = true;
    renderPobSkillsManager(true);
    let ok = false;
    try {
      const res = await (await apiFetch("/api/calc/skills", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload)
      })).json();
      if (res && res.ok) {
        ok = true;
        if (payload && payload.parseGemRaw) pobPasteGemDraft = "";
        if (Array.isArray(res.skills)) pobSkillsDraft = JSON.parse(JSON.stringify(res.skills));
        pobSkillsCustomActive = !!res.customActive;
        pobSkillsFreshScan = !!res.freshScan;
        pobSkillsLastGroup = (typeof res.lastScannedGroup === "number") ? res.lastScannedGroup : null;
        pobSkillsDirty = false;
        if (res.sheet) pobSheet = res.sheet;
        if (typeof res.weaknessNote === "string") pobWeaknessNote = res.weaknessNote;
        const st = await (await apiFetch("/api/calc/status", { cache: "no-store" })).json().catch(() => null);
        if (st && st.ok) pobEngineStatus = st;
        invalidatePobCaches();
        renderGear();
        renderOverview();
        renderSyncCenter();
        if (treeState.showNodePower) ensurePobNodePower(true);
        const dpsTxt = (res.sheet && res.sheet.metrics) ? ` · ${fmtPobNum(res.sheet.metrics.combinedDps)} DPS` : "";
        let msg = toastLabel || "Updated PoB2 skills";
        if (res.parsedGem) {
          const pg = res.parsedGem;
          if (pg.isSupport) {
            msg = `Linked ${pg.name} → ${pg.targetGroupName || "Skill"} (${pg.groupGemCount || 2} gems)`;
          } else if (pg.socketCount > 0) {
            msg = `Scanned ${pg.name} Lv${pg.level || 1} (${pg.socketCount} sockets) — Ctrl+C its supports!`;
          } else {
            msg = `Scanned ${pg.name} Lv${pg.level || 1}`;
          }
        }
        showToast(msg + dpsTxt);
      } else {
        showToast((res && res.error) || "Could not update PoB2 skills");
      }
    } catch (e) {
      showToast(`Skill update failed: ${e}`);
    } finally {
      pobSkillsLoading = false;
      renderPobSkillsManager(true);
    }
    return ok;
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

  function parseBudgetSpec(budgetKey) {
    const raw = String(budgetKey || "").trim().toLowerCase();
    if (!raw || raw === "any") return { any: true, key: "any", amount: 0, currency: "exalted", maxPriceEx: null, label: "Any" };
    const m = raw.match(/^(\d+(?:\.\d+)?)\s*(ex|exalt|exalted|div|divine)s?$/i);
    if (!m) return { any: true, key: "any", amount: 0, currency: "exalted", maxPriceEx: null, label: "Any" };
    const isDiv = m[2].startsWith("div");
    const cap = isDiv ? 500 : 50000;
    const amt = Math.max(1, Math.min(cap, Math.round(Number(m[1]) || 1)));
    const divRate = (Number.isFinite(liveDivinePrice) && liveDivinePrice > 0) ? liveDivinePrice : 300;
    const maxPriceEx = isDiv ? Math.max(50, Math.round(amt * divRate)) : amt;
    return {
      any: false,
      key: `${amt}${isDiv ? "div" : "ex"}`,
      amount: amt,
      currency: isDiv ? "divine" : "exalted",
      maxPriceEx,
      label: isDiv ? `≤ ${amt} Div` : `≤ ${amt} Ex`
    };
  }

  function budgetToMaxPriceEx(budgetKey) {
    return parseBudgetSpec(budgetKey).maxPriceEx;
  }

  function formatExDivPrice(costEx, costDiv, fallbackDisplay = "") {
    const divRate = (Number.isFinite(liveDivinePrice) && liveDivinePrice > 0) ? liveDivinePrice : 300;
    const exNum = (costEx != null && Number.isFinite(Number(costEx)) && Number(costEx) > 0) ? Number(costEx) : null;
    const divNum = (costDiv != null && Number.isFinite(Number(costDiv)) && Number(costDiv) > 0)
      ? Number(costDiv)
      : (exNum != null && exNum >= divRate ? (exNum / divRate) : null);
    if (divNum != null && (divNum >= 1 || (exNum != null && exNum >= divRate))) {
      const divStr = divNum >= 10 ? divNum.toFixed(1).replace(/\.0$/, "") : divNum.toFixed(2).replace(/\.?0+$/, "");
      return {
        short: `${divStr} Div`,
        full: exNum != null ? `${divStr} Div (${Math.round(exNum).toLocaleString()} Ex)` : `${divStr} Div`,
        costEx: exNum != null ? exNum : Math.round(divNum * divRate)
      };
    }
    if (exNum != null) {
      const exStr = exNum >= 10 ? `${Math.round(exNum).toLocaleString()} Ex` : `${exNum.toFixed(1).replace(/\.0$/, "")} Ex`;
      return { short: exStr, full: exStr, costEx: exNum };
    }
    return { short: fallbackDisplay || "", full: fallbackDisplay || "", costEx: null };
  }

  function getAdvisorBudgetCapEx(key) {
    const divRate = (Number.isFinite(liveDivinePrice) && liveDivinePrice > 0) ? liveDivinePrice : 300;
    if (key === "10ex") return 10;
    if (key === "50ex") return 50;
    if (key === "1div") return divRate;
    if (key === "5div") return divRate * 5;
    return null;
  }

  function matchesAdvisorBudget(costEx) {
    const cap = getAdvisorBudgetCapEx(advisorMaxBudgetKey);
    if (cap == null) return true;
    if (costEx == null || !Number.isFinite(Number(costEx))) return true;
    return Number(costEx) <= cap;
  }

  function schedulePobResync(delayMs = 220) {
    if (!isLocalBridge) return;
    clearTimeout(pobResyncTimer);
    pobResyncTimer = setTimeout(async () => {
      try {
        const res = await (await apiFetch("/api/calc/sync", { method: "POST" })).json();
        if (res && res.ok && res.sheet) {
          pobSheet = res.sheet;
          pobWeaknessNote = res.weaknessNote || "";
          const st = await (await apiFetch("/api/calc/status", { cache: "no-store" })).json().catch(() => null);
          if (st && st.ok) pobEngineStatus = st;
          invalidatePobCaches();
          renderGear();
          if (treeState.showNodePower) ensurePobNodePower(true);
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
        }
        renderGear();
        renderOverview();
        renderSyncCenter();
        updateBrandProfileBadge();
        if (pobEngineStatus.ready && (state.activeTab === "overview" || state.activeTab === "gear")) {
          ensurePobSlotAdvisor(false);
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

  async function updatePobCombatConfig(patch) {
    if (!isLocalBridge) return;
    const mySeq = ++pobCfgReqSeq;
    const bar = document.getElementById("pobConfigPopover") || document.getElementById("gearVitalsStrip");
    if (bar) bar.style.opacity = "0.72";
    try {
      const res = await (await apiFetch("/api/calc/config", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(patch)
      })).json();
      if (mySeq !== pobCfgReqSeq) return;
      if (res && res.ok) {
        if (res.sheet) pobSheet = res.sheet;
        if (typeof res.weaknessNote === "string") pobWeaknessNote = res.weaknessNote;
        const st = await (await apiFetch("/api/calc/status", { cache: "no-store" })).json().catch(() => null);
        if (mySeq !== pobCfgReqSeq) return;
        if (st && st.ok) pobEngineStatus = st;
        invalidatePobCaches();
        renderGear();
        renderOverview();
        if (treeState.showNodePower) ensurePobNodePower(true);
        if (state.lastEvaluated && state.lastEvaluated.raw) {
          fetchPobCompareAsync(state.lastEvaluated, false);
        }
        showToast(patch.reset ? "PoB2 combat config reset to smart Act defaults" : "Updated PoB2 combat configuration");
      } else if (res && res.error) {
        showToast(`PoB2 config error: ${res.error}`);
      }
    } catch (e) {
      if (mySeq === pobCfgReqSeq) showToast(`PoB2 config error: ${e}`);
    } finally {
      if (mySeq === pobCfgReqSeq && bar) bar.style.opacity = "";
    }
  }

  async function ensurePobSlotAdvisor(force = false) {
    if (!isLocalBridge || !pobEngineStatus.ready) return;
    const mode = state.advisorMode || "balanced";
    const budgetKey = state.tradeBudget || "15ex";
    const reqKey = `${pobEngineStatus.stateHash || "init"}|${mode}|${budgetKey}`;
    if (!force && (pobSlotAdvisorKey === reqKey || pobSlotAdvisorLoadingKey === reqKey)) return;
    pobSlotAdvisorLoadingKey = reqKey;
    pobSlotAdvisorError = "";
    renderUpgradeAdvisor(computeGearSummary());
    try {
      const qs = new URLSearchParams({ mode });
      const mp = budgetToMaxPriceEx(budgetKey);
      if (mp != null) qs.set("maxPrice", String(mp));
      const res = await (await apiFetch(`/api/calc/advisor/slots?${qs}`, { cache: "no-store" })).json();
      if (pobSlotAdvisorLoadingKey !== reqKey) return;
      if (res && res.ok && res.advisor) {
        pobSlotAdvisor = res.advisor;
        pobSlotAdvisorKey = reqKey;
        pobSlotAdvisorError = "";
      } else {
        pobSlotAdvisorError = (res && res.error) || "Slot advisor unavailable";
      }
    } catch (e) {
      if (pobSlotAdvisorLoadingKey !== reqKey) return;
      pobSlotAdvisorError = String(e || "Slot advisor failed");
    } finally {
      if (pobSlotAdvisorLoadingKey === reqKey) pobSlotAdvisorLoadingKey = "";
      renderGear();
      renderOverview();
    }
  }

  async function ensurePobUniqueAdvisor(force = false) {
    if (!isLocalBridge || !pobEngineStatus.ready) return;
    const effLvl = Number((pobSheet && pobSheet.level) || state.level || 1);
    const reqKey = `${pobEngineStatus.stateHash || "init"}|${effLvl}`;
    if (!force && (pobUniqueAdvisorKey === reqKey || pobUniqueAdvisorLoadingKey === reqKey)) return;
    pobUniqueAdvisorLoadingKey = reqKey;
    pobUniqueAdvisorError = "";
    renderUpgradeAdvisor(computeGearSummary());
    try {
      const res = await (await apiFetch(`/api/calc/advisor/uniques?limit=18`, { cache: "no-store" })).json();
      if (pobUniqueAdvisorLoadingKey !== reqKey) return;
      if (res && res.ok && res.advisor) {
        pobUniqueAdvisor = res.advisor;
        pobUniqueAdvisorKey = reqKey;
        pobUniqueAdvisorError = "";
      } else {
        pobUniqueAdvisorError = (res && res.error) || "Unique advisor unavailable";
      }
    } catch (e) {
      if (pobUniqueAdvisorLoadingKey !== reqKey) return;
      pobUniqueAdvisorError = String(e || "Unique advisor failed");
    } finally {
      if (pobUniqueAdvisorLoadingKey === reqKey) pobUniqueAdvisorLoadingKey = "";
      renderUpgradeAdvisor(computeGearSummary());
    }
  }

  async function fetchSlotWeightsForInspector(uiSlotKey) {
    const pobSlot = toPobSlotName(uiSlotKey);
    if (!isLocalBridge || !pobEngineStatus.ready || !pobSlot || isUtilitySlot(uiSlotKey)) return;
    const mode = state.advisorMode || "balanced";
    const budgetKey = state.tradeBudget || "15ex";
    const cacheKey = `${pobEngineStatus.stateHash || "init"}|${pobSlot}|${mode}|${budgetKey}`;
    if (pobSlotWeightsCache[cacheKey]) return;
    pobSlotWeightsCache[cacheKey] = { loading: true };
    try {
      const qs = new URLSearchParams({ slot: pobSlot, mode });
      const mp = budgetToMaxPriceEx(budgetKey);
      if (mp != null) qs.set("maxPrice", String(mp));
      const res = await (await apiFetch(`/api/calc/slot-weights?${qs}`, { cache: "no-store" })).json();
      if (res && res.ok) {
        pobSlotWeightsCache[cacheKey] = res;
        renderGear();
        if (state.activeTab === "overview") renderOverview();
      } else {
        delete pobSlotWeightsCache[cacheKey];
      }
    } catch (_) {
      delete pobSlotWeightsCache[cacheKey];
    }
  }

  function itemManaLeechPct(it) {
    if (!it || !it.raw) return 0;
    const m = it.raw.match(/(?:Leeche?s?\s+([\d.]+)(?:\([^)]*\))?%\s+of Physical(?:\s+Attack)? Damage as Mana|([\d.]+)(?:\([^)]*\))?%\s+of Physical(?:\s+Attack)? Damage Leeched as Mana)/i);
    return m ? parseFloat(m[1] || m[2]) : (/leeched as mana|leech.*as mana/i.test(it.raw) ? 4 : 0);
  }
  function itemHasManaLeech(it) { return itemManaLeechPct(it) > 0; }
  function itemHasLifeLeech(it) {
    if (!it || !it.raw) return false;
    return /leeche?s?\s+[\d.]+(?:\([^)]*\))?%\s+of Physical(?:\s+Attack)? Damage as Life|leeched as life/i.test(it.raw);
  }
  function itemHasManaOnHit(it) {
    if (!it || !it.raw) return false;
    return /gain\s+\d+(?:\([^)]*\))?\s+mana per enemy hit/i.test(it.raw);
  }
  function itemHasManaOnKill(it) {
    if (!it || !it.raw) return false;
    return /gain\s+\d+(?:\([^)]*\))?\s+mana per enemy killed/i.test(it.raw);
  }
  function itemIsRandomMs(it) {
    if (!it) return false;
    return !!(it.isRandomMoveSpeed || (it.raw && /0%\s+to\s+\d+%\s+increased Movement Speed\s+at random/i.test(it.raw)));
  }
  function itemEffectiveMs(it) {
    if (!it) return 0;
    if (it.raw) {
      const rm = it.raw.match(/0%\s+to\s+(\d+)%\s+increased Movement Speed\s+at random/i);
      if (rm) return Math.round(Number(rm[1]) / 2);
    }
    return it.moveSpeed || 0;
  }
  function getTargetEleRes(lvl) {
    const l = lvl || 1;
    if (l >= 68) return 75;
    if (l >= 48) return 60;
    if (l >= 30) return 45;
    if (l >= 18) return 35;
    return 25;
  }
  function getNextSpiritTier(spirit) {
    if (isArcMercBuild()) {
      if (spirit < 30) return { tier: 30, buff: "Herald of Thunder" };
      if (spirit < 60) return { tier: 60, buff: "Wind Dancer" };
      if (spirit < 95) return { tier: 95, buff: "Clarity II + Cannibalism I" };
      if (spirit < 120) return { tier: 120, buff: "Combat Frenzy + Charge Reg (Lvl 58)" };
      return { tier: 120, buff: "Full Overdrive" };
    }
    if (spirit < 30) return { tier: 30, buff: "30 Spirit Buff" };
    if (spirit < 60) return { tier: 60, buff: "60 Spirit" };
    if (spirit < 100) return { tier: 100, buff: "100 Spirit (Campaign Cap)" };
    if (spirit < 120) return { tier: 120, buff: "120 Spirit" };
    return { tier: spirit, buff: `${spirit} Spirit` };
  }

  function computeGearSummary() {
    let fireRes = 0, coldRes = 0, lightRes = 0, chaosRes = 0, spirit = 0, moveSpeed = 0, totalGearLife = 0, equippedCount = 0;
    const charmRes = { fire: 0, cold: 0, light: 0, chaos: 0 };
    let hasRandomMoveSpeed = false;
    const manaLeechSlots = [], lifeLeechSlots = [], manaOnKillSlots = [];
    let hasManaOnHit = false;

    if (state.checked.a1_beira) coldRes += 10;
    if (state.checked.a2_spires) lightRes += 10;
    if (state.checked.a3_blackjaw) fireRes += 10;
    if (state.checked.a4_kin) lightRes += 10;
    if (state.checked.a1_freythorn) spirit += 30;
    if (state.checked.a3_ignagduk) spirit += 30;
    if (state.checked.a5_skull) spirit += 40;

    const effGear = getEffectiveGearMap();
    for (const k of Object.keys(effGear)) {
      const it = effGear[k];
      if (!it) continue;
      equippedCount++;
      if (/^Charms?$/i.test(k) || /^Charm[1-6]$/i.test(k)) {
        charmRes.fire += it.fireRes || 0;
        charmRes.cold += it.coldRes || 0;
        charmRes.light += it.lightRes || 0;
        charmRes.chaos += it.chaosRes || 0;
        continue;
      }
      if (k === "Flask1" || k === "Flask2") {
        continue;
      }
      fireRes += it.fireRes || 0; coldRes += it.coldRes || 0; lightRes += it.lightRes || 0;
      chaosRes += it.chaosRes || 0; spirit += it.spirit || 0;
      totalGearLife += it.life || 0;
      moveSpeed += itemEffectiveMs(it);
      if (itemIsRandomMs(it)) hasRandomMoveSpeed = true;
      if (itemHasManaLeech(it)) manaLeechSlots.push(k);
      if (itemHasLifeLeech(it)) lifeLeechSlots.push(k);
      if (itemHasManaOnHit(it)) hasManaOnHit = true;
      if (itemHasManaOnKill(it)) manaOnKillSlots.push(k);
    }

    // Prefer literal Act-penalized Path of Building 2 totals whenever the engine is synced!
    const pm = pobSheet && pobSheet.metrics ? pobSheet.metrics : null;
    if (pm) {
      fireRes = pm.fireRes;
      coldRes = pm.coldRes;
      lightRes = pm.lightRes;
      chaosRes = pm.chaosRes;
      spirit = pm.spirit;
      moveSpeed = Math.round(pm.moveSpeedPct || 0);
    }

    const hasManaLeech = manaLeechSlots.length > 0 || (pm && pm.manaLeechRate > 0);
    const hasLifeLeech = lifeLeechSlots.length > 0 || (pm && pm.lifeLeechRate > 0);
    const nextSp = getNextSpiritTier(spirit);
    const warnings = [];
    const lvl = state.level || 1;
    const targetRes = getTargetEleRes(lvl);

    if (pobWeaknessNote) {
      warnings.push(pobWeaknessNote);
    } else if (equippedCount > 0) {
      if (coldRes < Math.min(25, targetRes - 15)) warnings.push(`Cold Res is ${coldRes}% — upgrade Helmet or Ring for Cold Res.`);
      if (effGear.Boots && !moveSpeed) warnings.push(`Equipped Boots have 0% Move Speed — grab 15–25% MS boots.`);
    }
    if (equippedCount > 0 && isArcMercBuild() && lvl >= 14 && !hasManaLeech && !hasManaOnHit) {
      warnings.push(`No Physical Mana Leech on Ring/Gloves yet — 1 line solves attack mana sustain!`);
    }

    return {
      equippedCount, fireRes, coldRes, lightRes, chaosRes, charmRes, spirit, moveSpeed, hasRandomMoveSpeed,
      totalGearLife, hasManaLeech, hasLifeLeech, hasManaOnHit, manaLeechSlots, lifeLeechSlots, manaOnKillSlots,
      nextSpiritTier: nextSp.tier, nextSpiritBuff: nextSp.buff, spiritNeeded: Math.max(0, nextSp.tier - spirit),
      targetRes,
      xbowDps: pm ? pm.combinedDps : (effGear.Weapon ? effGear.Weapon.totalDps : 0),
      warnings, weaknessNote: pobWeaknessNote || warnings[0] || ""
    };
  }

  const TRADE_BUDGETS = {
    any: { key: "any", label: "Any" },
    "5ex": { key: "5ex", label: "≤ 5 Ex" },
    "15ex": { key: "15ex", label: "≤ 15 Ex" },
    "50ex": { key: "50ex", label: "≤ 50 Ex" },
    "1div": { key: "1div", label: "≤ 1 Div" },
    "5div": { key: "5div", label: "≤ 5 Div" },
    "25div": { key: "25div", label: "≤ 25 Div" },
    "100div": { key: "100div", label: "≤ 100 Div" }
  };

  function getAdvisorSlotEntry(uiSlotKey) {
    const pobSlot = toPobSlotName(uiSlotKey);
    if (!pobSlot || !pobSlotAdvisor || !Array.isArray(pobSlotAdvisor.slots)) return null;
    return pobSlotAdvisor.slots.find(s => s.slotName === pobSlot) || null;
  }

  function renderPobConfigBar() {
    const strip = document.getElementById("gearVitalsStrip");
    const pop = document.getElementById("pobConfigPopover");
    const toggleBtn = document.getElementById("pobConfigToggleBtn");
    const countBadge = document.getElementById("pobConfigCountBadge");
    const impCfgPill = document.getElementById("pobImportedCfgPill");
    const icons = window.ARC_ICONS || {};
    const sum = computeGearSummary();
    const pm = pobSheet && pobSheet.metrics ? pobSheet.metrics : null;
    const impCfgObj = (pobImportState && pobImportState.importedConfigInputs && typeof pobImportState.importedConfigInputs === "object")
      ? pobImportState.importedConfigInputs : null;
    const impCfgEntries = impCfgObj
      ? Object.entries(impCfgObj).filter(([, v]) => v !== false && v !== null && v !== undefined && v !== "")
      : [];
    const customModsRaw = (pobImportState && typeof pobImportState.customMods === "string") ? pobImportState.customMods.trim() : "";
    const hasImportedPobCfg = impCfgEntries.length > 0 || customModsRaw.length > 0;
    if (impCfgPill) {
      if (hasImportedPobCfg) {
        impCfgPill.style.display = "inline-flex";
        impCfgPill.textContent = impCfgEntries.length > 0
          ? `Imported PoB2 Config (${impCfgEntries.length}${customModsRaw ? " + Mods" : ""})`
          : "Imported Custom Mods Active";
        impCfgPill.style.cursor = "pointer";
        impCfgPill.onclick = () => { pobConfigOpen = !pobConfigOpen; renderPobConfigBar(); };
      } else {
        impCfgPill.style.display = "none";
      }
    }

    if (strip) {
      if (!pobEngineStatus.ready && pobEngineStatus.booting) {
        strip.innerHTML = `<span class="pill pill-amber pill-xs">PoB2 Booting…</span><span class="dim">Warming up embedded Path of Building 2 LuaJIT VM (~3s)</span>`;
      } else if (!pobEngineStatus.ready && pobEngineStatus.error) {
        strip.innerHTML = `<span class="pill pill-red pill-xs">PoB2 Error</span><span class="dim">${escHtml(pobEngineStatus.error)}</span>`;
      } else if (pm) {
        const bossInfo = getBossDpsInfo(pobSheet);
        const manaInfo = getManaSustainInfo(pobSheet);
        const spInfo = getStrictSpiritInfo(pobSheet);
        const rColor = (v, maxR = 75) => v >= maxR ? "var(--sage-bright)" : v >= 35 ? "var(--gold-bright)" : "var(--crimson-bright)";
        const manaColor = manaInfo && manaInfo.burn > 0 ? (manaInfo.sustainable ? "var(--sage-bright)" : "var(--crimson-bright)") : "var(--text-2)";
        const manaTxt = manaInfo && manaInfo.burn > 0
          ? `${manaInfo.net >= 0 ? "+" : ""}${Math.round(manaInfo.net)}/s`
          : `+${Math.round(pm.manaRegen || 0)}/s`;
        const manaTip = manaInfo
          ? `Mana Burn ${manaInfo.burn.toFixed(1)}/s vs Boss Recovery ${manaInfo.rec.toFixed(1)}/s (Regen ${manaInfo.regen.toFixed(1)} + Leech ${manaInfo.leech.toFixed(1)})`
          : "Mana Regen";
        const spColor = spInfo.overcap ? "var(--crimson-bright)" : (spInfo.zeroHeadroom ? "var(--amber)" : "var(--gold-bright)");
        const attrDef = (c, r) => (r > 0 && c < r) ? "color:var(--crimson-bright);font-weight:700;" : "";
        strip.innerHTML = `
          <span class="gv-item num" title="${escHtml(pobSheet.clearSkillName || "Clear")} (${pm.speed.toFixed(2)} APS · ${Math.round(pm.hitChance)}% hit)">
            <span class="dps-inline-lbl">${escHtml((pobSheet.clearSkillName || "CLEAR").toUpperCase())}:</span>
            <b style="color:var(--gold-bright);">${fmtPobNum(pm.combinedDps)}</b>
          </span>
          ${bossInfo ? `<span class="gv-sep"></span><span class="gv-item num" title="${escHtml(bossInfo.tip)}"><span class="dps-inline-lbl">BOSS:</span><b style="color:#f0a473;">${fmtPobNum(bossInfo.dps)}</b>${bossInfo.sub ? `<span class="dim" style="font-size:10px;">(${escHtml(bossInfo.sub)})</span>` : ""}</span>` : ""}
          <span class="gv-sep"></span>
          <span class="gv-item num" title="Life ${pm.life}${pm.energyShield ? ` · ES ${pm.energyShield}` : ""} · Evade ${pm.evadeChance}% · Worst Max Hit ${pm.worstMaxHitType} ${pm.worstMaxHit}">
            <span class="dim">eHP</span> <b>${fmtPobNum(pm.totalEhp)}</b>
            <span class="dim">·</span>
            <span style="color:${pm.worstMaxHit < 1000 ? "var(--crimson-bright)" : "var(--text)"};">${escHtml(pm.worstMaxHitType)} ${pm.worstMaxHit}</span>
          </span>
          <span class="gv-sep"></span>
          <span class="gv-item num" title="Act-Penalized Resistances (Fire / Cold / Light / Chaos)">
            <span style="color:${rColor(pm.fireRes, pm.fireResMax || 75)}">F${pm.fireRes}</span>
            <span style="color:${rColor(pm.coldRes, pm.coldResMax || 75)}">C${pm.coldRes}</span>
            <span style="color:${rColor(pm.lightRes, pm.lightResMax || 75)}">L${pm.lightRes}</span>
            <span style="color:${pm.chaosRes >= 20 ? "var(--sage-bright)" : "var(--text-2)"}">Ch${pm.chaosRes}</span>
          </span>
          <span class="gv-sep"></span>
          <span class="gv-item num" title="${escHtml(manaTip)}"><span class="dim">Mana</span> <b style="color:${manaColor};">${escHtml(manaTxt)}</b></span>
          <span class="gv-sep"></span>
          <span class="gv-item num" title="${escHtml(spInfo.warning || `Strict Spirit Free: ${spInfo.free}/${spInfo.total}`)}">${icons.spirit || ""}<b style="color:${spColor};">${spInfo.free}/${spInfo.total}</b></span>
          <span class="gv-sep"></span>
          <span class="gv-item num" style="font-size:10.5px;color:var(--text-2);" title="Attributes vs Requirements (STR / DEX / INT)">
            <span style="${attrDef(pm.str, pm.reqStr)}">S${pm.str}</span>/<span style="${attrDef(pm.dex, pm.reqDex)}">D${pm.dex}</span>/<span style="${attrDef(pm.intel, pm.reqInt)}">I${pm.intel}</span>
          </span>
        `;
      } else {
        strip.innerHTML = `<span class="dps-inline-lbl">POB2 LIVE</span><span class="dim">Scan gear with F6 + Ctrl+C or import a PoB2 build in Sync Center</span>`;
      }
    }

    const cfg = (pobSheet && pobSheet.config) || {
      autoResistancePenalty: true, resistancePenalty: 0, enemyIsBoss: "None", enemyDistance: 40,
      fullMana: false, onslaught: false, leeching: true, enemyShocked: false, enemyBlinded: false, moving: false,
      useFrenzyCharges: false, frenzyCharges: null, usePowerCharges: false, powerCharges: null,
      useEnduranceCharges: false, enduranceCharges: null, rage: null, shockEffect: null,
      enemyFireExposure: false, enemyColdExposure: false, enemyLightningExposure: false,
      enemyArmourBroken: false, tailwindStacks: null, arcaneSurge: false
    };
    const activeOverridesCount = [
      !cfg.autoResistancePenalty,
      cfg.enemyIsBoss && cfg.enemyIsBoss !== "None",
      cfg.fullMana, cfg.onslaught, cfg.enemyShocked,
      cfg.useFrenzyCharges, cfg.usePowerCharges, cfg.useEnduranceCharges,
      (cfg.rage || 0) > 0, (cfg.shockEffect || 0) > 0, cfg.enemyArmourBroken,
      cfg.enemyFireExposure, cfg.enemyColdExposure, cfg.enemyLightningExposure,
      (cfg.tailwindStacks || 0) > 0, cfg.arcaneSurge, cfg.enemyBlinded, cfg.moving,
      cfg.enemyDistance != null && Math.round(cfg.enemyDistance) !== 40
    ].filter(Boolean).length;

    if (countBadge) {
      countBadge.style.display = activeOverridesCount > 0 ? "inline-flex" : "none";
      countBadge.textContent = String(activeOverridesCount);
    }
    if (toggleBtn) {
      toggleBtn.classList.toggle("btn-brass", pobConfigOpen || activeOverridesCount > 0);
      toggleBtn.setAttribute("aria-expanded", String(pobConfigOpen));
    }
    if (!pop) return;
    if (!pobConfigOpen) {
      pop.style.display = "none";
      return;
    }
    pop.style.display = "flex";
    const ae = document.activeElement;
    if (ae && pop.contains(ae) && (ae.tagName === "INPUT" || ae.tagName === "SELECT")) return;

    const rpVal = cfg.autoResistancePenalty ? "auto" : String(cfg.resistancePenalty || 0);
    const distMetres = ((cfg.enemyDistance != null ? Number(cfg.enemyDistance) : 40) / 10).toFixed(1);
    const primaryToggles = [
      { k: "fullMana", lbl: "Full Mana", on: !!cfg.fullMana },
      { k: "onslaught", lbl: "Onslaught", on: !!cfg.onslaught },
      { k: "leeching", lbl: "Leeching", on: !!cfg.leeching },
      { k: "enemyShocked", lbl: "Shocked", on: !!cfg.enemyShocked },
      { k: "moving", lbl: "Moving", on: !!cfg.moving },
      { k: "enemyBlinded", lbl: "Blinded", on: !!cfg.enemyBlinded },
      { k: "enemyArmourBroken", lbl: "Armour Broken", on: !!cfg.enemyArmourBroken },
      { k: "enemyFireExposure", lbl: "Fire Exp", on: !!cfg.enemyFireExposure },
      { k: "enemyColdExposure", lbl: "Cold Exp", on: !!cfg.enemyColdExposure },
      { k: "enemyLightningExposure", lbl: "Light Exp", on: !!cfg.enemyLightningExposure },
      { k: "arcaneSurge", lbl: "Arcane Surge", on: !!cfg.arcaneSurge }
    ];

    const importedCfgBannerHtml = hasImportedPobCfg
      ? `<div class="pob-imported-cfg-banner">
          <div class="pob-imported-cfg-top">
            <span class="pill pill-green pill-xs">Imported PoB2 Config Active (${impCfgEntries.length} condition${impCfgEntries.length === 1 ? "" : "s"}${customModsRaw ? " + Custom Mods" : ""})</span>
            <span class="dim" style="font-size:10.5px;">Preserved in live PoB2 engine</span>
          </div>
          ${impCfgEntries.length ? `<div class="pob-imported-cfg-chips">${impCfgEntries.slice(0, 8).map(([k, v]) => `<span class="pob-imp-chip">${escHtml(formatPobConfigKey(k))}${typeof v === "boolean" ? "" : `: ${escHtml(String(v))}`}</span>`).join("")}${impCfgEntries.length > 8 ? `<span class="dim">+${impCfgEntries.length - 8} more</span>` : ""}</div>` : ""}
          ${customModsRaw ? `<details class="pob-custom-mods-preview"><summary>Imported Custom Modifiers (${customModsRaw.split(/\r?\n/).filter(Boolean).length} line${customModsRaw.split(/\r?\n/).filter(Boolean).length === 1 ? "" : "s"})</summary><pre class="pob-custom-mods-pre">${escHtml(customModsRaw)}</pre></details>` : ""}
        </div>`
      : "";

    pop.innerHTML = `
      <div class="pob-cfg-pop-hdr">
        <span class="card-title" style="font-size:12px;">PoB2 Combat Configuration</span>
        <div style="display:flex;gap:6px;align-items:center;">
          <button id="pobResetCfgBtn" class="btn btn-sm btn-ghost" type="button" title="Reset combat config to smart Act defaults">Reset Defaults</button>
          <button id="pobCloseCfgBtn" class="btn btn-icon btn-ghost" style="width:24px;height:24px;" type="button" aria-label="Close config">×</button>
        </div>
      </div>
      ${importedCfgBannerHtml}
      <div class="pob-cfg-grid">
        <label class="pob-cfg-inline">
          <span>Enemy:</span>
          <select id="pobEnemySel" class="pob-cfg-select">
            ${["None", "Boss", "Pinnacle", "Uber"].map(v => `<option value="${v}" ${cfg.enemyIsBoss === v ? "selected" : ""}>${v === "None" ? "Normal" : v}</option>`).join("")}
          </select>
        </label>
        <label class="pob-cfg-inline">
          <span>Res Pen:</span>
          <select id="pobResPenSel" class="pob-cfg-select">
            <option value="auto" ${rpVal === "auto" ? "selected" : ""}>Auto (${cfg.resistancePenalty || 0}%)</option>
            <option value="0" ${rpVal === "0" ? "selected" : ""}>Act 1 (0%)</option>
            <option value="-10" ${rpVal === "-10" ? "selected" : ""}>Act 2 (-10%)</option>
            <option value="-20" ${rpVal === "-20" ? "selected" : ""}>Act 3 (-20%)</option>
            <option value="-30" ${rpVal === "-30" ? "selected" : ""}>Act 4 (-30%)</option>
            <option value="-40" ${rpVal === "-40" ? "selected" : ""}>Act 5 (-40%)</option>
            <option value="-50" ${rpVal === "-50" ? "selected" : ""}>Act 6 (-50%)</option>
            <option value="-60" ${rpVal === "-60" ? "selected" : ""}>Endgame (-60%)</option>
          </select>
        </label>
        <label class="pob-cfg-inline" title="Real metres (converted ×10 to PoB2 decimetres internally — Clear defaults to 4.0 m, close-range Boss skills evaluate point-blank)">
          <span>Distance (m):</span>
          <input type="number" min="0" max="20" step="0.5" class="pob-cfg-num" style="width:54px;" data-pob-metres="enemyDistance" value="${distMetres}" />
        </label>
      </div>
      <div class="pob-cfg-grid">
        ${primaryToggles.map(t => `<label class="pob-cfg-pill ${t.on ? "on" : ""}"><input type="checkbox" data-pob-toggle="${t.k}" ${t.on ? "checked" : ""} />${t.lbl}</label>`).join("")}
      </div>
      <div class="pob-cfg-grid">
        <span class="pob-cfg-inline">
          <label class="pob-cfg-pill ${cfg.useFrenzyCharges ? "on" : ""}"><input type="checkbox" data-pob-toggle="useFrenzyCharges" ${cfg.useFrenzyCharges ? "checked" : ""} />Frenzy</label>
          <input type="number" min="0" max="15" class="pob-cfg-num" data-pob-num="frenzyCharges" value="${cfg.frenzyCharges ?? ""}" placeholder="max" />
        </span>
        <span class="pob-cfg-inline">
          <label class="pob-cfg-pill ${cfg.usePowerCharges ? "on" : ""}"><input type="checkbox" data-pob-toggle="usePowerCharges" ${cfg.usePowerCharges ? "checked" : ""} />Power</label>
          <input type="number" min="0" max="15" class="pob-cfg-num" data-pob-num="powerCharges" value="${cfg.powerCharges ?? ""}" placeholder="max" />
        </span>
        <span class="pob-cfg-inline">
          <label class="pob-cfg-pill ${cfg.useEnduranceCharges ? "on" : ""}"><input type="checkbox" data-pob-toggle="useEnduranceCharges" ${cfg.useEnduranceCharges ? "checked" : ""} />Endur</label>
          <input type="number" min="0" max="15" class="pob-cfg-num" data-pob-num="enduranceCharges" value="${cfg.enduranceCharges ?? ""}" placeholder="max" />
        </span>
        <span class="pob-cfg-inline">
          <span>Rage</span>
          <input type="number" min="0" max="100" class="pob-cfg-num" data-pob-num="rage" value="${cfg.rage ?? ""}" placeholder="0" />
        </span>
        <span class="pob-cfg-inline">
          <span>Shock%</span>
          <input type="number" min="0" max="100" class="pob-cfg-num" data-pob-num="shockEffect" value="${cfg.shockEffect ?? ""}" placeholder="20" />
        </span>
        <span class="pob-cfg-inline">
          <span>Tailwind</span>
          <input type="number" min="0" max="10" class="pob-cfg-num" data-pob-num="tailwindStacks" value="${cfg.tailwindStacks ?? ""}" placeholder="0" />
        </span>
      </div>
    `;

    const enemySel = document.getElementById("pobEnemySel");
    if (enemySel) enemySel.onchange = () => updatePobCombatConfig({ enemyIsBoss: enemySel.value });
    const rpSel = document.getElementById("pobResPenSel");
    if (rpSel) {
      rpSel.onchange = () => {
        if (rpSel.value === "auto") updatePobCombatConfig({ autoResistancePenalty: true });
        else updatePobCombatConfig({ autoResistancePenalty: false, resistancePenalty: Number(rpSel.value) });
      };
    }
    pop.querySelectorAll("[data-pob-toggle]").forEach(cb => {
      cb.onchange = () => {
        const k = cb.dataset.pobToggle;
        const patch = { [k]: cb.checked };
        if (!cb.checked) {
          if (k === "enemyShocked") patch.shockEffect = null;
          if (k === "useFrenzyCharges") patch.frenzyCharges = null;
          if (k === "usePowerCharges") patch.powerCharges = null;
          if (k === "useEnduranceCharges") patch.enduranceCharges = null;
        }
        updatePobCombatConfig(patch);
      };
    });
    pop.querySelectorAll("[data-pob-metres]").forEach(inp => {
      inp.onchange = () => {
        const rawV = parseFloat(inp.value);
        const metres = Number.isFinite(rawV) ? Math.max(0, Math.min(20, rawV)) : 4.0;
        const decimetres = Math.round(metres * 10);
        updatePobCombatConfig({ enemyDistance: decimetres });
      };
    });
    pop.querySelectorAll("[data-pob-num]").forEach(inp => {
      inp.onchange = () => {
        const key = inp.dataset.pobNum;
        const rawV = inp.value.trim();
        const numVal = rawV === "" ? null : Math.max(0, Math.round(Number(rawV) || 0));
        const patch = { [key]: numVal };
        if (key === "shockEffect" && numVal && numVal > 0) patch.enemyShocked = true;
        if (key === "frenzyCharges" && numVal && numVal > 0) patch.useFrenzyCharges = true;
        if (key === "powerCharges" && numVal && numVal > 0) patch.usePowerCharges = true;
        if (key === "enduranceCharges" && numVal && numVal > 0) patch.useEnduranceCharges = true;
        updatePobCombatConfig(patch);
      };
    });
    const resetBtn = document.getElementById("pobResetCfgBtn");
    if (resetBtn) resetBtn.onclick = () => updatePobCombatConfig({ reset: true });
    const closeBtn = document.getElementById("pobCloseCfgBtn");
    if (closeBtn) closeBtn.onclick = () => { pobConfigOpen = false; renderPobConfigBar(); };
  }

  function currentMarketScanSig(slotOverride) {
    return JSON.stringify({
      prompt: (marketScanPrompt || "").trim(),
      slot: slotOverride || marketScanSlot || "",
      mode: state.advisorMode || "balanced",
      levelMode: marketScanLevelMode,
      budget: marketScanBudget,
      minGain: Number(marketScanMinGain) || 0,
      sort: marketScanSort || "gain",
      requireFit: !!marketScanRequireFit,
      fairSockets: !!marketScanFairSockets,
      nonUnique: !!marketScanNonUnique,
      instantOnly: !!marketScanInstantOnly,
      excludeCorrupted: !!marketScanExcludeCorrupted,
      stateHash: (pobEngineStatus && pobEngineStatus.stateHash) || ""
    });
  }

  function computeLiveShopperChips() {
    const chips = [];
    const m = (pobSheet && pobSheet.metrics) ? pobSheet.metrics : null;
    const budgetLabel = marketScanBudget === "any" ? "15ex" : marketScanBudget;
    const advSlots = (pobSlotAdvisor && Array.isArray(pobSlotAdvisor.slots)) ? pobSlotAdvisor.slots : [];

    // Pick a good armour/jewellery slot for resistance fixes (prefer weakest non-weapon slot from PoB2 advisor)
    const defSlotEntry = advSlots.find(s => !/^Weapon\s*[12]$/i.test(s.slotName || ""));
    const defSlotWord = defSlotEntry ? (defSlotEntry.slotName === "Body Armour" ? "chest" : defSlotEntry.slotName.toLowerCase()) : "helmet";

    if (m) {
      const eleGaps = [
        { key: "cold", name: "Cold", cur: Number(m.coldRes || 0), cap: Number(m.coldResMax || 75) },
        { key: "fire", name: "Fire", cur: Number(m.fireRes || 0), cap: Number(m.fireResMax || 75) },
        { key: "lightning", name: "Light", cur: Number(m.lightRes || 0), cap: Number(m.lightResMax || 75) }
      ].filter(r => r.cur < r.cap - 5).sort((a, b) => (a.cur - a.cap) - (b.cur - b.cap));

      const chaosCur = Number(m.chaosRes || 0);
      if (eleGaps.length >= 1 && chaosCur < 25) {
        const g0 = eleGaps[0];
        chips.push({
          tone: "warn",
          label: `Fix ${g0.name} (${g0.cur}%) + Chaos (${chaosCur}%)`,
          prompt: `${defSlotWord} with ${g0.key} and chaos res and life under ${budgetLabel}`
        });
      } else if (eleGaps.length >= 2) {
        chips.push({
          tone: "warn",
          label: `Fix ${eleGaps[0].name} (${eleGaps[0].cur}%) + ${eleGaps[1].name} (${eleGaps[1].cur}%)`,
          prompt: `${defSlotWord} with ${eleGaps[0].key} and ${eleGaps[1].key} res and life under ${budgetLabel}`
        });
      } else if (eleGaps.length === 1) {
        const g0 = eleGaps[0];
        chips.push({
          tone: "warn",
          label: `Cap ${g0.name} Res (${g0.cur}%)`,
          prompt: `${defSlotWord} with ${g0.key} res and life under ${budgetLabel}`
        });
      } else if (chaosCur < 25) {
        chips.push({
          tone: "warn",
          label: `Boost Chaos Res (${chaosCur}%)`,
          prompt: `${defSlotWord} with chaos res and life under ${budgetLabel}`
        });
      }

      if (Number(m.moveSpeedPct || 0) < 20) {
        chips.push({
          tone: "util",
          label: `Boots 25%+ MS`,
          prompt: `boots with 25% move speed and life under ${budgetLabel}`
        });
      }
      if (Number(m.spiritUnreserved || 0) <= 10) {
        chips.push({
          tone: "util",
          label: `+Spirit Chest`,
          prompt: `chest with spirit and life under ${budgetLabel}`
        });
      }
      const manaNetVal = m.manaSustainNet != null
        ? Number(m.manaSustainNet)
        : (getManaSustainInfo(pobSheet) ? getManaSustainInfo(pobSheet).net : 0);
      if (manaNetVal < -10) {
        chips.push({
          tone: "util",
          label: `Mana Sustain Ring`,
          prompt: `ring with mana regen and life under ${budgetLabel}`
        });
      }
    }

    const topSlot = advSlots[0] ? advSlots[0].slotName : (marketScanSlot || "Weapon 1");
    chips.push({
      tone: "dps",
      label: `Best ${topSlot} Upgrade`,
      slot: topSlot,
      prompt: ""
    });
    const secondSlot = advSlots[1] && advSlots[1].slotName !== topSlot ? advSlots[1].slotName : null;
    if (secondSlot) {
      chips.push({
        tone: "util",
        label: `Upgrade ${secondSlot}`,
        slot: secondSlot,
        prompt: ""
      });
    } else {
      const arch = detectVendorArchetype();
      const archChip = arch === "minion"
        ? { label: `Minion Sceptre`, prompt: `sceptre with minion skills and spirit under ${budgetLabel}` }
        : (arch === "caster"
          ? { label: `+Skill Spell Weapon`, prompt: `wand with spell skills and cast speed under ${budgetLabel}` }
          : { label: `Life + Res Amulet`, prompt: `amulet with life and elemental resistance under ${budgetLabel}` });
      chips.push({ tone: "util", ...archChip });
    }

    return chips.slice(0, 6);
  }

  function openShopperItemInCraftLab(it) {
    if (!it || !it.itemRaw) return;
    const parsed = parsePoE2Item(it.itemRaw);
    if (!parsed) {
      showToast("Could not parse listing text for Craft Lab");
      return;
    }
    parsed.raw = it.itemRaw;
    parsed.headline = `Market Pick: ${it.itemName || parsed.displayName}`;
    parsed.verdictColor = "var(--sage-bright)";
    state.lastEvaluated = parsed;
    state.inspectorTab = "craft";
    craftLabMod.resetCache(true);
    saveState();
    renderGear();
    ensureCraftAnalysis(true);
    const pane = document.getElementById("inspTabBar") || document.getElementById("inspCraftPane");
    if (pane && typeof pane.scrollIntoView === "function") {
      pane.scrollIntoView({ behavior: "smooth", block: "nearest" });
    }
    showToast(`Loaded "${it.itemName || "listing"}" into Craft Lab`);
  }

  async function runMarketUpgradeScan(promptOverride) {
    if (!isLocalBridge || !pobEngineStatus.ready || marketScanLoading) return;
    if (typeof promptOverride === "string") {
      marketScanPrompt = promptOverride;
    }
    const seq = ++marketScanSeq;
    const charLvl = Number((pobSheet && pobSheet.level) || state.level || 1);
    const defaultSlot = (pobSlotAdvisor && Array.isArray(pobSlotAdvisor.slots) && pobSlotAdvisor.slots[0])
      ? pobSlotAdvisor.slots[0].slotName
      : "Weapon 1";
    const slot = marketScanSlot || defaultSlot;
    marketScanSlot = slot;
    const scanSig = currentMarketScanSig(slot);

    let maxReqLevel = null;
    if (marketScanLevelMode === "now") maxReqLevel = charLvl;
    else if (marketScanLevelMode === "plus3") maxReqLevel = Math.min(100, charLvl + 3);
    else if (marketScanLevelMode === "plus5") maxReqLevel = Math.min(100, charLvl + 5);

    const payload = {
      slot,
      mode: state.advisorMode || "balanced",
      minGainPct: Number(marketScanMinGain) || 0,
      requireFit: !!marketScanRequireFit,
      fairSockets: !!marketScanFairSockets,
      nonUniqueOnly: !!marketScanNonUnique,
      instantBuyoutOnly: !!marketScanInstantOnly,
      excludeCorrupted: !!marketScanExcludeCorrupted,
      sortBy: marketScanSort || "gain",
      maxCandidates: 10
    };
    const trimmedPrompt = (marketScanPrompt || "").trim();
    if (trimmedPrompt) payload.prompt = trimmedPrompt;
    if (maxReqLevel != null) payload.maxReqLevel = maxReqLevel;
    const mktBudgetSpec = parseBudgetSpec(marketScanBudget);
    if (!mktBudgetSpec.any) {
      if (mktBudgetSpec.currency === "divine") {
        payload.maxPrice = mktBudgetSpec.amount;
        payload.maxPriceCurrency = "divine";
      } else {
        payload.maxPriceEx = mktBudgetSpec.amount;
      }
    }

    marketScanLoading = true;
    marketScanError = "";
    renderUpgradeAdvisor(computeGearSummary());
    try {
      const res = await (await apiFetch("/api/calc/market-upgrades", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload)
      })).json();
      if (seq !== marketScanSeq) return;
      marketScanResult = res;
      if (res && res.ok && res.slot && !res.partyMode) {
        marketScanSlot = res.slot;
      }
      marketScanLastSig = currentMarketScanSig(marketScanSlot);
      if (!res || !res.ok) {
        marketScanError = (res && res.error) || "Item Shopper scan failed";
      } else {
        marketScanError = "";
      }
    } catch (e) {
      if (seq !== marketScanSeq) return;
      marketScanError = String(e || "Item Shopper scan failed");
    } finally {
      if (seq === marketScanSeq) {
        marketScanLoading = false;
        renderUpgradeAdvisor(computeGearSummary());
      }
    }
  }

  // PoB2 Runtime, Trade 2 Data & Signed App Auto-Updater extracted to ui/assets/modules/updaters.js

  function renderUpgradeAdvisor(sum) {
    const card = document.getElementById("upgradeAdvisorCard");
    if (!card) return;
    const icons = window.ARC_ICONS || {};

    const viewMode = ["slots", "market", "uniques", "augments"].includes(state.advisorView) ? state.advisorView : "slots";
    const advMode = state.advisorMode || "balanced";
    const budgetKey = state.tradeBudget || "15ex";

    // Consolidated 4-tab Upgrade Advisor: Slot Upgrades · Item Shopper · Uniques · Runes & Anoints
    const viewPills = [
      { k: "slots", lbl: "Slot Upgrades" },
      { k: "market", lbl: "Item Shopper" },
      { k: "uniques", lbl: "Uniques" },
      { k: "augments", lbl: "Runes & Anoints" }
    ].map(v => `<button type="button" class="seg-btn ${viewMode === v.k ? "active" : ""}" data-adv-view="${v.k}">${escHtml(v.lbl)}</button>`).join("");

    // Kick off lazy local PoB2 advisor computation ONLY for local views (NEVER auto-fires Market Scanner!)
    if ((state.activeTab === "gear" || state.activeTab === "overview") && pobEngineStatus.ready && viewMode !== "market") {
      if (state.activeTab === "gear" && viewMode === "uniques") {
        const effLvl = Number((pobSheet && pobSheet.level) || state.level || 1);
        const uKey = `${pobEngineStatus.stateHash || "init"}|${effLvl}`;
        if (pobUniqueAdvisorKey !== uKey && pobUniqueAdvisorLoadingKey !== uKey && !pobUniqueAdvisorError) {
          ensurePobUniqueAdvisor(false);
        }
      } else if (state.activeTab === "gear" && viewMode === "augments") {
        const rKey = `${pobEngineStatus.stateHash || "init"}|${advMode}`;
        if (pobRuneAdvisorKey !== rKey && pobRuneAdvisorLoadingKey !== rKey && !pobRuneAdvisorError) {
          ensurePobRuneAdvisor(false);
        }
        if (pobAnointAdvisorKey !== rKey && pobAnointAdvisorLoadingKey !== rKey && !pobAnointAdvisorError) {
          ensurePobAnointAdvisor(false);
        }
      } else {
        const sKey = `${pobEngineStatus.stateHash || "init"}|${advMode}|${budgetKey}`;
        if (pobSlotAdvisorKey !== sKey && pobSlotAdvisorLoadingKey !== sKey && !pobSlotAdvisorError) {
          ensurePobSlotAdvisor(false);
        }
      }
    }

    let bodyHtml = "";
    const activeErr = viewMode === "market" ? marketScanError
      : (viewMode === "uniques" ? pobUniqueAdvisorError
        : (viewMode === "augments" ? (pobRuneAdvisorError || pobAnointAdvisorError) : pobSlotAdvisorError));
    const errBannerHtml = activeErr
      ? `<div class="pob-warn-box" style="margin-bottom:6px;">${ico("warn")} ${escHtml(activeErr)}</div>`
      : "";
    if (!pobEngineStatus.ready) {
      bodyHtml = `<div class="subbox muted" style="text-align:center;">Waiting for embedded Path of Building 2 engine to finish booting…</div>`;
    } else if (viewMode === "market") {
      const charLvl = Number((pobSheet && pobSheet.level) || state.level || 1);
      const activeSlotsList = (pobSheet && Array.isArray(pobSheet.activeSlots)) ? pobSheet.activeSlots : [];
      const slotChoices = ["Weapon 1"];
      if (!(pobSheet && pobSheet.weapon2Locked)) slotChoices.push("Weapon 2");
      slotChoices.push("Weapon 1 Swap", "Weapon 2 Swap", "Helmet", "Body Armour", "Gloves", "Boots", "Amulet", "Ring 1", "Ring 2");
      if (activeSlotsList.includes("Ring 3")) slotChoices.push("Ring 3");
      slotChoices.push("Belt", "Jewel", "Flask 1", "Flask 2", "Charm 1", "Charm 2", "Charm 3");
      if (!marketScanSlot || !slotChoices.includes(marketScanSlot)) {
        const prioSlot = (pobSlotAdvisor && Array.isArray(pobSlotAdvisor.slots) && pobSlotAdvisor.slots[0])
          ? pobSlotAdvisor.slots[0].slotName : "Weapon 1";
        marketScanSlot = slotChoices.includes(prioSlot) ? prioSlot : "Weapon 1";
      }
      const mktScopeStale = Boolean(marketScanResult && marketScanLastSig && currentMarketScanSig(marketScanSlot) !== marketScanLastSig);
      const advFiltersSummary = `Min +${marketScanMinGain}% · ${marketScanSort === "value" ? "%/Exalt" : "Best %"} · ${marketScanRequireFit ? "Fit" : "Any Fit"}${marketScanFairSockets ? " · Fair Runes" : ""}${!marketScanNonUnique ? " · +Uniques" : ""}`;
      const quickChips = computeLiveShopperChips();

      const scopeHtml = `
        <div class="shopper-prompt-wrap">
          <div class="shopper-prompt-bar">
            <span class="shopper-prompt-ico">${ico("search")}</span>
            <input id="mktPromptInput" type="text" class="shopper-prompt-input" value="${escHtml(marketScanPrompt)}" placeholder='Ask Omen: e.g. "chest with cold res, life and spirit under 10ex" or "+3 minion rattling sceptre under 5ex for ally"' autocomplete="off" spellcheck="false" />
            ${marketScanPrompt ? `<button id="mktPromptClearBtn" type="button" class="btn btn-sm btn-ghost shopper-clear-btn" title="Clear request">Clear</button>` : ""}
            <button id="runMarketScanBtn" type="button" class="btn btn-sm btn-brass" ${marketScanLoading ? "disabled" : ""}>${marketScanLoading ? "Shopping Trade 2…" : "Shop Now"}</button>
          </div>
          <div class="shopper-gap-chips" aria-label="Quick build-gap shopping shortcuts">
            <span class="shopper-chips-lbl">Quick Shop:</span>
            ${quickChips.map((ch, ci) => `<button type="button" class="shopper-gap-chip tone-${ch.tone || "util"}" data-shopper-chip="${ci}">${escHtml(ch.label)}</button>`).join("")}
          </div>
        </div>
        <div class="market-scope-bar">
          <label class="market-scope-check shopper-instant-toggle ${marketScanInstantOnly ? "on" : ""}" title="Only show Instant Buyout listings (status: securable) — uncheck to include whisper / in-person trades">
            <input id="mktInstantOnlyCb" type="checkbox" ${marketScanInstantOnly ? "checked" : ""} />Instant Buy Only
          </label>
          <label class="market-scope-check ${marketScanExcludeCorrupted ? "on" : ""}" title="Exclude corrupted items so you can craft/exalt/socket them">
            <input id="mktNoCorruptCb" type="checkbox" ${marketScanExcludeCorrupted ? "checked" : ""} />No Corrupt
          </label>
          <label class="market-scope-field">
            <span>Slot</span>
            <select id="mktSlotSel" class="pob-cfg-select">
              ${slotChoices.map(sl => `<option value="${escHtml(sl)}" ${marketScanSlot === sl ? "selected" : ""}>${escHtml(sl)}</option>`).join("")}
            </select>
          </label>
          <label class="market-scope-field">
            <span>Level</span>
            <select id="mktLvlSel" class="pob-cfg-select">
              <option value="now" ${marketScanLevelMode === "now" ? "selected" : ""}>Now (≤ Lv ${charLvl})</option>
              <option value="plus3" ${marketScanLevelMode === "plus3" ? "selected" : ""}>Up to +3 (≤ Lv ${Math.min(100, charLvl + 3)})</option>
              <option value="plus5" ${marketScanLevelMode === "plus5" ? "selected" : ""}>Up to +5 (≤ Lv ${Math.min(100, charLvl + 5)})</option>
              <option value="any" ${marketScanLevelMode === "any" ? "selected" : ""}>Any Level</option>
            </select>
          </label>
          <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;margin-left:auto;">
            <div class="seg-group" role="group" aria-label="Shopper budget presets">
              ${[["5ex", "≤5 Ex"], ["15ex", "≤15 Ex"], ["50ex", "≤50 Ex"], ["1div", "≤1 Div"], ["5div", "≤5 Div"], ["any", "Any"]].map(([bk, bl]) =>
                `<button type="button" class="seg-btn ${marketScanBudget === bk ? "active" : ""}" data-mkt-budget="${bk}">${bl}</button>`
              ).join("")}
            </div>
            ${(() => {
              const bSpec = parseBudgetSpec(marketScanBudget);
              const isCustomB = !bSpec.any && !["5ex", "15ex", "50ex", "1div", "5div"].includes(bSpec.key);
              const curVal = bSpec.any ? "" : String(bSpec.amount);
              const curUnit = bSpec.any ? "div" : (bSpec.currency === "divine" ? "div" : "ex");
              return `<div class="budget-custom-group ${isCustomB ? "is-custom" : ""}" title="Custom max budget (up to 500 Div)">
                <span class="dim" style="font-size:10px;">Max</span>
                <input id="mktBudgetNum" type="number" min="1" max="${curUnit === "div" ? 500 : 50000}" step="1" class="budget-num-input" value="${escHtml(curVal)}" placeholder="10" aria-label="Custom budget amount" />
                <select id="mktBudgetUnit" class="pob-cfg-select" style="padding:1px 4px;font-size:10.5px;" aria-label="Custom budget currency">
                  <option value="ex" ${curUnit === "ex" ? "selected" : ""}>Ex</option>
                  <option value="div" ${curUnit === "div" ? "selected" : ""}>Div</option>
                </select>
              </div>`;
            })()}
          </div>
        </div>
        <details class="market-adv-details">
          <summary>
            <span>Advanced Filters</span>
            <span class="dim num" style="font-size:10.5px;">${escHtml(advFiltersSummary)} ▾</span>
          </summary>
          <div class="pob-cfg-grid mt-8">
            <label class="market-scope-field">
              <span>Min Gain</span>
              <select id="mktMinGainSel" class="pob-cfg-select">
                <option value="0" ${Number(marketScanMinGain) === 0 ? "selected" : ""}>Any Gain</option>
                <option value="1" ${Number(marketScanMinGain) === 1 ? "selected" : ""}>≥ +1%</option>
                <option value="3" ${Number(marketScanMinGain) === 3 ? "selected" : ""}>≥ +3%</option>
                <option value="5" ${Number(marketScanMinGain) === 5 ? "selected" : ""}>≥ +5%</option>
                <option value="10" ${Number(marketScanMinGain) === 10 ? "selected" : ""}>≥ +10%</option>
                <option value="20" ${Number(marketScanMinGain) === 20 ? "selected" : ""}>≥ +20%</option>
              </select>
            </label>
            <label class="market-scope-field">
              <span>Sort</span>
              <select id="mktSortSel" class="pob-cfg-select">
                <option value="gain" ${marketScanSort === "gain" ? "selected" : ""}>Best % Gain</option>
                <option value="value" ${marketScanSort === "value" ? "selected" : ""}>Best % / Exalt</option>
              </select>
            </label>
            <label class="market-scope-check ${marketScanRequireFit ? "on" : ""}" title="Require zero Str/Dex/Int, Spirit, or offhand-unequip shortfalls">
              <input id="mktRequireFitCb" type="checkbox" ${marketScanRequireFit ? "checked" : ""} />Fit Build
            </label>
            <label class="market-scope-check ${marketScanFairSockets ? "on" : ""}" title="Simulate filling empty rune sockets with best PoB2 runes">
              <input id="mktFairSocketsCb" type="checkbox" ${marketScanFairSockets ? "checked" : ""} />Fair Runes
            </label>
            <label class="market-scope-check ${!marketScanNonUnique ? "on" : ""}" title="Include Unique items in Trade 2 market scan">
              <input id="mktIncludeUniquesCb" type="checkbox" ${!marketScanNonUnique ? "checked" : ""} />Include Uniques
            </label>
          </div>
        </details>
        <div class="market-tos-note">
          <span>100% GGG ToS-Safe: on-demand public Trade 2 lookup (max 10 listings) · PoE 2 1.0 mod-verified · simulated locally in PoB2.</span>
          ${marketScanResult && marketScanResult.tradeUrl ? `<a href="${escHtml(marketScanResult.tradeUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-ghost">Open Trade 2 Search ↗</a>` : ""}
        </div>
        ${mktScopeStale ? `<div class="subbox" style="padding:6px 10px;border-color:var(--border-brass);color:var(--gold-bright);font-size:11.5px;">Request or filters changed since last shop — press <b>Enter</b> or click <b>Shop Now</b> to refresh.</div>` : ""}
      `;

      let mktContent = "";
      if (marketScanLoading) {
        const shopDesc = (marketScanPrompt || "").trim()
          ? `"${escHtml(marketScanPrompt.trim())}"`
          : `<b>${escHtml(marketScanSlot)}</b>`;
        mktContent = `<div class="subbox muted" style="text-align:center;padding:18px;">Shopping public PoE 2 Trade 2 (${marketScanInstantOnly ? "Instant Buyout Only" : "Instant + Whisper"}) for ${shopDesc} and verifying candidates locally…</div>`;
      } else if (marketScanResult) {
        const mr = marketScanResult;
        const items = Array.isArray(mr.results) ? mr.results : [];
        const pills = Array.isArray(mr.filterPills) ? mr.filterPills : [];
        const pillsHtml = pills.length
          ? `<div class="shopper-parsed-pills">${pills.map(p => `<span class="shopper-pill">${escHtml(p)}</span>`).join("")}</div>`
          : "";
        const isDirectShopResp = Boolean(mr.partyMode || mr.directShop);
        const partyBannerHtml = mr.partyMode
          ? `<div class="shopper-info-banner party">${ico("spark")} <b>Ally / Custom Shop:</b> ${escHtml(mr.partyReason || "Ranked by requested PoE 2 1.0 mods and Instant Buyout price.")}</div>`
          : (mr.directShop
            ? `<div class="shopper-info-banner party">${ico("spark")} <b>Direct Trade 2 Shop:</b> ${escHtml(mr.partyReason || "Ranked directly by requested PoE 2 1.0 mods and Instant Buyout price.")}</div>`
            : "");
        const relaxBannerHtml = mr.relaxedNote
          ? `<div class="shopper-info-banner relax">${ico("info")} ${escHtml(mr.relaxedNote)}</div>`
          : "";
        const summaryLine = mr.ok
          ? `<div class="dim" style="font-size:11px;margin-bottom:6px;">
              <b>${escHtml(mr.slot || marketScanSlot)}</b>${mr.partyMode ? " (Ally / Custom)" : (mr.directShop ? " (Direct Shop)" : ` (${escHtml(mr.mode || advMode)})`)} · Found <b>${Number(mr.totalMatches || 0).toLocaleString()}</b> listings in <b>${escHtml(mr.league || "")}</b> · Checked <b>${mr.evaluatedCount || 0}</b>${!isDirectShopResp ? ` in <b>${mr.calcMs || 0}ms</b>` : ""}${mr.cached ? " (45s cache)" : ""} · <b>${items.length}</b> shown
            </div>`
          : "";
        if (mr.rateLimited) {
          mktContent = `${pillsHtml}<div class="pob-warn-box">${ico("clock")} GGG Trade 2 rate-limit cooldown (${mr.retryAfterSec || 5}s) — click <b>Open Trade 2 Search ↗</b> or retry shortly.</div>`;
        } else if (!mr.ok) {
          mktContent = `${pillsHtml}${errBannerHtml}`;
        } else if (!items.length) {
          mktContent = `${errBannerHtml}${pillsHtml}${partyBannerHtml}${relaxBannerHtml}${summaryLine}<div class="subbox muted" style="text-align:center;padding:16px;">
            No listings in the top ${mr.fetchedCount || 0} Trade 2 matches met your ${mr.instantBuyoutOnly ? "<b>Instant Buyout</b> / " : ""}level / budget${isDirectShopResp ? "" : " / fit"} criteria for <b>${escHtml(mr.slot || marketScanSlot)}</b>.<br/>
            Try raising <b>Budget</b>, loosening one mod roll, toggling off <b>Instant Buy Only</b>, or opening the search directly on Trade 2.
          </div>`;
        } else {
          mktContent = `${errBannerHtml}${pillsHtml}${partyBannerHtml}${relaxBannerHtml}${summaryLine}
            <div class="market-results-grid">
              ${items.map((it, idx) => {
                const isDirectRank = Boolean(mr.partyMode || mr.directShop || (it && it.verdict === "CUSTOM"));
                const rarCls = it.rarity === "Unique" ? "rar-unique" : (it.rarity === "Magic" ? "rar-magic" : "");
                const buyBadge = it.instantBuyout
                  ? `<span class="pill pill-green pill-xs">Instant Buy</span>`
                  : `<span class="pill pill-amber pill-xs">Whisper</span>`;
                const lvlBadge = isDirectRank
                  ? (it.reqLevel ? `<span class="pill pill-xs num">Req Lv ${it.reqLevel}</span>` : "")
                  : (it.levelsAway > 0
                    ? `<span class="pill pill-amber pill-xs num">Req Lv ${it.reqLevel} (+${it.levelsAway} lvl${it.levelsAway === 1 ? "" : "s"})</span>`
                    : `<span class="pill pill-green pill-xs">Equip Now${it.reqLevel ? ` (Lv ${it.reqLevel})` : ""}</span>`);
                const chips = [];
                if (!isDirectRank) {
                  if (Math.abs(it.clearDpsPct || 0) >= 0.05) chips.push({ txt: `${fmtPobPct(it.clearDpsPct)} Clear DPS`, good: it.clearDpsPct > 0 });
                  if (it.bossDpsPct != null && Math.abs(it.bossDpsPct) >= 0.05) chips.push({ txt: `${fmtPobPct(it.bossDpsPct)} Boss DPS`, good: it.bossDpsPct > 0 });
                  if (Math.abs(it.ehpPct || 0) >= 0.05) chips.push({ txt: `${fmtPobPct(it.ehpPct)} eHP`, good: it.ehpPct > 0 });
                  if (Math.abs(it.worstMaxHitDelta || 0) >= 1) chips.push({ txt: `${fmtPobInt(it.worstMaxHitDelta)} Max Hit`, good: it.worstMaxHitDelta > 0 });
                  if (it.lifeDelta) chips.push({ txt: `${fmtPobInt(it.lifeDelta)} Life`, good: it.lifeDelta > 0 });
                  if (it.esDelta) chips.push({ txt: `${fmtPobInt(it.esDelta)} ES`, good: it.esDelta > 0 });
                  if (it.spiritDelta) chips.push({ txt: `${fmtPobInt(it.spiritDelta)} Spirit`, good: it.spiritDelta > 0 });
                  if (it.fireResDelta) chips.push({ txt: `${fmtPobInt(it.fireResDelta)}% Fire`, good: it.fireResDelta > 0 });
                  if (it.coldResDelta) chips.push({ txt: `${fmtPobInt(it.coldResDelta)}% Cold`, good: it.coldResDelta > 0 });
                  if (it.lightResDelta) chips.push({ txt: `${fmtPobInt(it.lightResDelta)}% Light`, good: it.lightResDelta > 0 });
                  if (it.chaosResDelta) chips.push({ txt: `${fmtPobInt(it.chaosResDelta)}% Chaos`, good: it.chaosResDelta > 0 });
                } else if (Array.isArray(it.matchedWantedLabels) && it.matchedWantedLabels.length) {
                  it.matchedWantedLabels.forEach(lbl => chips.push({ txt: lbl, good: true }));
                }
                const nonLvlWarns = (it.warnings || []).filter(w => !/^Requires Level /i.test(w));
                const mktModeLbl = (mr.mode || advMode) === "dps" ? "Max DPS" : ((mr.mode || advMode) === "survival" ? "Survival" : "Balanced");
                const heroHtml = isDirectRank
                  ? `<div class="market-gain-hero">
                      <span class="market-gain-pct">${escHtml(it.priceDisplay || "—")}</span>
                      <span class="dim" style="font-size:9.5px;">${it.totalWantedCount > 0 ? `${it.matchedWantedCount}/${it.totalWantedCount} Mods` : "Matched"}</span>
                    </div>`
                  : `<div class="market-gain-hero">
                      <span class="market-gain-pct" style="${(it.modeGainPct || 0) < 0 ? "color:var(--amber);" : ""}">${fmtPobPct(it.modeGainPct)}</span>
                      <span class="dim" style="font-size:9.5px;">${escHtml(mktModeLbl)}</span>
                      ${it.gainPerExalt != null ? `<span class="dim num" style="font-size:10px;">${Number(it.gainPerExalt) >= 0 ? "+" : ""}${Number(it.gainPerExalt).toFixed(2)}% / ex</span>` : ""}
                    </div>`;
                const mktArtUrl = resolveRealItemArtUrl(it.itemName, it.baseName || it.baseType || "", it.iconUrl || it.icon || "");
                return `<div class="market-item-card ${idx === 0 ? "top-pick" : ""}">
                  ${it.shopperVerdict ? `<div class="shopper-verdict-line">${escHtml(it.shopperVerdict)}</div>` : ""}
                  <div class="market-item-top">
                    ${renderArtThumbFrame(mktArtUrl, "is-md")}
                    <div style="min-width:0;flex:1;">
                      <div class="market-item-name ${rarCls}">#${idx + 1} ${escHtml(it.itemName)}</div>
                      <div class="market-meta-row" style="margin-top:3px;">
                        ${buyBadge}
                        <span class="pill pill-brass pill-xs num">${escHtml(it.priceDisplay || "—")}</span>
                        ${lvlBadge}
                        ${!isDirectRank && it.fitOk ? `<span class="pill pill-green pill-xs">${ico("check")} Fits Build</span>` : ""}
                        ${it.corrupted ? `<span class="pill pill-red pill-xs">Corrupted</span>` : ""}
                        ${it.ageLabel ? `<span class="dim">${escHtml(it.ageLabel)}</span>` : ""}
                        ${it.ilvl ? `<span class="dim num">iLvl ${it.ilvl}</span>` : ""}
                      </div>
                    </div>
                    ${heroHtml}
                  </div>
                  ${chips.length ? `<div class="advisor-weights">${chips.slice(0, 7).map(c => `<span class="adv-chip ${c.good ? "chip-good" : "chip-bad"}">${escHtml(c.txt)}</span>`).join("")}</div>` : ""}
                  ${Array.isArray(it.fairSocketsAdded) && it.fairSocketsAdded.length ? `<div class="dim" style="font-size:10.5px;color:var(--sage-bright);">Fair Runes simulated: +${escHtml(it.fairSocketsAdded.join(", "))}</div>` : ""}
                  ${nonLvlWarns.length ? `<div class="pob-warn-box" style="padding:4px 7px;font-size:10.5px;">${ico("warn")} ${nonLvlWarns.map(w => escHtml(w)).join(" · ")}</div>` : ""}
                  ${Array.isArray(it.keyMods) && it.keyMods.length ? `<div class="market-mods-list">${it.keyMods.slice(0, 6).map(m => `<div>${escHtml(m)}</div>`).join("")}</div>` : ""}
                  <div class="shopper-card-actions">
                    ${mr.tradeUrl ? `<a href="${escHtml(mr.tradeUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass">Open on Trade 2${it.seller ? ` (${escHtml(it.seller)})` : ""} ↗</a>` : ""}
                    ${it.itemRaw ? `<button type="button" class="btn btn-sm btn-ghost shopper-craft-btn" data-shopper-craft-idx="${idx}">Test in Craft Lab</button>` : ""}
                    ${it.itemRaw ? `<button type="button" class="btn btn-sm btn-ghost shopper-copy-btn" data-shopper-copy-idx="${idx}">Copy Item</button>` : ""}
                    ${!it.instantBuyout && it.whisper ? `<button type="button" class="btn btn-sm btn-ghost shopper-whisper-btn" data-shopper-whisper-idx="${idx}">Copy Whisper</button>` : ""}
                  </div>
                </div>`;
              }).join("")}
            </div>
          `;
        }
      } else {
        mktContent = `${errBannerHtml}<div class="subbox muted" style="text-align:center;padding:18px;line-height:1.55;">
          Type what you need above (like <b style="color:var(--gold-bright);">"chest with cold res, life and spirit under 10ex"</b> or <b style="color:var(--gold-bright);">"+3 minion rattling sceptre under 5ex for ally"</b>), or click a <b style="color:var(--gold-bright);">Quick Shop</b> chip.<br/>
          Defaults to <b>Instant Buyout Only</b> and <b>Equippable Now (≤ Lv ${charLvl})</b> — simulated directly in Path of Building 2!
        </div>`;
      }

      bodyHtml = `${scopeHtml}${mktContent}`;
    } else if (viewMode === "augments") {
      // Merged Runes & Soul Cores + Amulet Anoints tab with live Ex/Div pricing, Score/Ex, Trade 2 links & Max Budget filter
      const renderAdvBudgetBar = () => `
        <div class="adv-budget-bar">
          <span class="dim" style="font-size:11px;font-weight:600;">Max Budget Filter:</span>
          <div class="seg-group" role="group" aria-label="Advisor max budget">
            ${[["all", "All"], ["10ex", "≤10 Ex"], ["50ex", "≤50 Ex"], ["1div", "≤1 Div"], ["5div", "≤5 Div"]].map(([bk, bl]) =>
              `<button type="button" class="seg-btn ${advisorMaxBudgetKey === bk ? "active" : ""}" data-adv-max-budget="${bk}">${bl}</button>`
            ).join("")}
          </div>
        </div>
      `;

      let runesHtml = "";
      if (pobRuneAdvisorLoadingKey && !pobRuneAdvisor) {
        runesHtml = `<div class="subbox muted" style="text-align:center;">Simulating PoE 2 Runes &amp; Soul Cores across your equipped gear…</div>`;
      } else if (pobRuneAdvisor && Array.isArray(pobRuneAdvisor.recommendations) && pobRuneAdvisor.recommendations.length) {
        const filteredRunes = pobRuneAdvisor.recommendations.filter(r => {
          const px = formatExDivPrice(r.costEx, r.costDiv);
          return matchesAdvisorBudget(px.costEx);
        });
        runesHtml = filteredRunes.length ? `
          <div class="advisor-list">
            ${filteredRunes.slice(0, 10).map((r, i) => {
              const chips = [];
              if (Math.abs(r.clearDpsPct || 0) >= 0.05) chips.push({ txt: `${fmtPobPct(r.clearDpsPct)} Clear DPS`, good: r.clearDpsPct > 0 });
              if (r.bossDpsPct != null && Math.abs(r.bossDpsPct) >= 0.05) chips.push({ txt: `${fmtPobPct(r.bossDpsPct)} Boss DPS`, good: r.bossDpsPct > 0 });
              if (Math.abs(r.ehpPct || 0) >= 0.05) chips.push({ txt: `${fmtPobPct(r.ehpPct)} eHP`, good: r.ehpPct > 0 });
              if (Math.abs(r.worstMaxHitDelta || 0) >= 1) chips.push({ txt: `${fmtPobInt(r.worstMaxHitDelta)} Max Hit`, good: r.worstMaxHitDelta > 0 });
              const sockBadge = r.needsArtificerOrb
                ? `<span class="pill pill-amber pill-xs">Needs Artificer's Orb</span>`
                : (r.isEmptySocket ? `<span class="pill pill-green pill-xs">Empty Socket</span>` : "");
              const px = formatExDivPrice(r.costEx, r.costDiv);
              const gpe = r.gainPerExalt != null && Number.isFinite(Number(r.gainPerExalt))
                ? Number(r.gainPerExalt)
                : (px.costEx && px.costEx > 0 ? Number(r.compositeScore || 0) / px.costEx : null);
              const runeArtUrl = resolveRealItemArtUrl(r.runeName, "", r.iconUrl || "");
              return `<div class="advisor-row">
                <div class="adv-row-main">
                  <div class="adv-row-head">
                    <span class="num muted" style="width:20px;">#${i + 1}</span>
                    ${renderArtThumbFrame(runeArtUrl, "is-sm")}
                    <b style="color:var(--gold-bright);">${escHtml(r.runeName)}</b>
                    <span class="pill pill-xs">${escHtml(r.augmentType || "Rune")}</span>
                    ${sockBadge}
                    ${px.short ? `<span class="pill pill-brass pill-xs num" title="${escHtml(px.full)}">${escHtml(px.short)}</span>` : ""}
                    ${gpe != null ? `<span class="dim num" style="font-size:10.5px;" title="Composite score gain per Exalted Orb">+${gpe.toFixed(2)} Score/Ex</span>` : ""}
                    <span class="dim" style="font-size:11.5px;">→ <b>${escHtml(r.slotName)}</b> (${escHtml(r.equippedName)}${r.replacesRune ? `, replacing ${escHtml(r.replacesRune)}` : ""})</span>
                  </div>
                  ${r.modSummary ? `<div class="adv-row-sub">${escHtml(r.modSummary)}</div>` : ""}
                  ${r.manaWarning ? `<div class="mana-warn-badge mt-8">${ico("warn")} ${escHtml(r.manaWarning)}</div>` : ""}
                  <div class="advisor-weights" style="margin-top:4px;">${chips.map(c => `<span class="adv-chip ${c.good ? "chip-good" : "chip-bad"}">${escHtml(c.txt)}</span>`).join("")}</div>
                </div>
                <div class="adv-row-btns" style="align-items:center;">
                  <span class="pill pill-green pill-xs num">+${Number(r.compositeScore || 0).toFixed(1)}</span>
                  ${r.tradeUrl ? `<a href="${escHtml(r.tradeUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass">Trade 2 ↗</a>` : ""}
                </div>
              </div>`;
            }).join("")}
          </div>
        ` : `<div class="subbox muted" style="text-align:center;">No Runes / Soul Cores within your current Max Budget filter — switch budget to <b>All</b> to see all recommendations.</div>`;
      } else {
        runesHtml = `<div class="subbox muted" style="text-align:center;">Equip gear with sockets (or scan with F6 + Ctrl+C) to see PoB2 Rune &amp; Soul Core swaps.</div>`;
      }

      const eqAmuletForAdv = getEffectiveGearSlot("Amulet");
      const anointAmuletArtUrl = resolveRealItemArtUrl(
        (eqAmuletForAdv && (eqAmuletForAdv.name || eqAmuletForAdv.displayName)) || "",
        (eqAmuletForAdv && eqAmuletForAdv.base) || "Stellar Amulet",
        (eqAmuletForAdv && (eqAmuletForAdv.iconUrl || (eqAmuletForAdv.price && eqAmuletForAdv.price.iconUrl))) || ""
      );
      let anointsHtml = "";
      if (pobAnointAdvisorLoadingKey && !pobAnointAdvisor) {
        anointsHtml = `<div class="subbox muted" style="text-align:center;">Ranking ~960 PoE 2 Liquid Emotion Amulet Anoints in Path of Building 2…</div>`;
      } else if (pobAnointAdvisor && Array.isArray(pobAnointAdvisor.recommendations) && pobAnointAdvisor.recommendations.length) {
        const filteredAnoints = pobAnointAdvisor.recommendations.filter(a => {
          const px = formatExDivPrice(a.costEx, a.costDiv);
          return matchesAdvisorBudget(px.costEx);
        });
        anointsHtml = filteredAnoints.length ? `
          <div class="anoint-adv-grid">
            ${filteredAnoints.slice(0, 9).map((a, i) => {
              const chips = [];
              if (Math.abs(a.clearDpsPct || 0) >= 0.05) chips.push({ txt: `${fmtPobPct(a.clearDpsPct)} Clear DPS`, good: a.clearDpsPct > 0 });
              if (a.bossDpsPct != null && Math.abs(a.bossDpsPct) >= 0.05) chips.push({ txt: `${fmtPobPct(a.bossDpsPct)} Boss DPS`, good: a.bossDpsPct > 0 });
              if (Math.abs(a.ehpPct || 0) >= 0.05) chips.push({ txt: `${fmtPobPct(a.ehpPct)} eHP`, good: a.ehpPct > 0 });
              if (Math.abs(a.worstMaxHitDelta || 0) >= 1) chips.push({ txt: `${fmtPobInt(a.worstMaxHitDelta)} Max Hit`, good: a.worstMaxHitDelta > 0 });
              const emotionChips = (a.recipe || []).map(renderEmotionChipHtml).join("");
              const manaWarn = isAnointManaWarning(a);
              const px = formatExDivPrice(a.costEx, a.costDiv);
              const gpe = a.gainPerExalt != null && Number.isFinite(Number(a.gainPerExalt))
                ? Number(a.gainPerExalt)
                : (px.costEx && px.costEx > 0 ? Number(a.compositeScore || 0) / px.costEx : null);
              return `<div class="anoint-adv-card" ${manaWarn ? 'style="border-color:var(--border-brass);"' : ""}>
                <div class="advisor-slot-top">
                  <span style="display:inline-flex;align-items:center;gap:7px;min-width:0;">${renderArtThumbFrame(anointAmuletArtUrl, "is-sm")}<span class="advisor-rank">#${i + 1} ${escHtml(a.name)}</span></span>
                  <div style="display:flex;gap:4px;align-items:center;">
                    ${a.tradeUrl ? `<a href="${escHtml(a.tradeUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass" style="padding:2px 7px;font-size:10.5px;">Trade 2 ↗</a>` : ""}
                    <button type="button" class="btn btn-sm btn-ghost locate-anoint-btn" data-anoint-id="${escHtml(String(a.nodeId || ""))}" data-anoint-name="${escHtml(a.name)}" title="Jump to notable on Passive Tree">Tree ↗</button>
                  </div>
                </div>
                <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;flex-wrap:wrap;">
                  <div class="omen-emotion-chips" style="display:flex;flex-wrap:wrap;gap:4px;">${emotionChips}</div>
                  ${(px.short || gpe != null) ? `<div style="display:flex;gap:5px;align-items:center;" class="num">
                    ${px.short ? `<span class="pill pill-brass pill-xs" title="${escHtml(px.full)}">${escHtml(px.short)}</span>` : ""}
                    ${gpe != null ? `<span class="dim" style="font-size:10px;" title="Composite score gain per Exalted Orb">+${gpe.toFixed(2)} Score/Ex</span>` : ""}
                  </div>` : ""}
                </div>
                ${manaWarn ? `<div class="mana-warn-badge" title="${escHtml(manaWarn)}">${ico("warn")} ${escHtml(manaWarn)}</div>` : ""}
                <div class="advisor-weights">${chips.map(c => `<span class="adv-chip ${c.good ? "chip-good" : "chip-bad"}">${escHtml(c.txt)}</span>`).join("")}</div>
                ${a.stats && a.stats.length ? `<div class="dim" style="font-size:10.5px;line-height:1.35;">${a.stats.slice(0, 3).map(s => escHtml(s)).join("<br>")}</div>` : ""}
              </div>`;
            }).join("")}
          </div>
        ` : `<div class="subbox muted" style="text-align:center;">No Amulet Anoints within your current Max Budget filter — switch budget to <b>All</b> to see all recommendations.</div>`;
      } else {
        anointsHtml = `<div class="subbox muted" style="text-align:center;">Click <b>Refresh</b> to rank PoE 2 Amulet Anoints for your live character.</div>`;
      }

      let targetAnointBannerHtml = "";
      const advTargetIntel = getActiveTargetIntel();
      if (advTargetIntel.targetAnoint) {
        const taName = advTargetIntel.targetAnoint;
        const taNodeInfo = lookupAnointNodeByName(taName);
        const packOils = (activeGuidePack && activeGuidePack.tree && activeGuidePack.tree.bisAnoint && activeGuidePack.tree.bisAnoint.name && activeGuidePack.tree.bisAnoint.name.toLowerCase() === taName.toLowerCase() && Array.isArray(activeGuidePack.tree.bisAnoint.oils))
          ? activeGuidePack.tree.bisAnoint.oils : [];
        const taOils = (taNodeInfo && taNodeInfo.recipe.length) ? taNodeInfo.recipe : packOils;
        const eqAnointNow = getEquippedAmuletAnoint();
        const taMatched = Boolean(eqAnointNow && eqAnointNow.toLowerCase() === taName.toLowerCase());
        const taAdvHit = (pobAnointAdvisor && Array.isArray(pobAnointAdvisor.recommendations))
          ? pobAnointAdvisor.recommendations.find(a => a && String(a.name || "").toLowerCase() === taName.toLowerCase())
          : null;
        const taChips = [];
        if (taAdvHit && Math.abs(taAdvHit.clearDpsPct || 0) >= 0.05) taChips.push({ txt: `${fmtPobPct(taAdvHit.clearDpsPct)} Clear DPS`, good: taAdvHit.clearDpsPct > 0 });
        if (taAdvHit && taAdvHit.bossDpsPct != null && Math.abs(taAdvHit.bossDpsPct) >= 0.05) taChips.push({ txt: `${fmtPobPct(taAdvHit.bossDpsPct)} Boss DPS`, good: taAdvHit.bossDpsPct > 0 });
        if (taAdvHit && Math.abs(taAdvHit.ehpPct || 0) >= 0.05) taChips.push({ txt: `${fmtPobPct(taAdvHit.ehpPct)} eHP`, good: taAdvHit.ehpPct > 0 });
        const taOilsHtml = taOils.slice(0, 3).map(renderEmotionChipHtml).join("");
        const taStats = (taNodeInfo && taNodeInfo.stats.length) ? taNodeInfo.stats : ((taAdvHit && Array.isArray(taAdvHit.stats)) ? taAdvHit.stats : []);
        targetAnointBannerHtml = `
          <div class="target-anoint-banner">
            <div class="target-anoint-banner-top">
              <div style="display:flex;align-items:center;gap:7px;flex-wrap:wrap;">
                ${renderArtThumbFrame(anointAmuletArtUrl, "is-sm")}
                <span class="pill pill-pink pill-xs">Target Anoint</span>
                <b style="color:var(--gold-bright);font-size:13px;">${escHtml(taName)}</b>
                <span class="pill ${taMatched ? "pill-green" : "pill-amber"} pill-xs">${taMatched ? `${ico("check")} Equipped on Amulet` : "Need Anoint"}</span>
                ${advTargetIntel.sourceLabel ? `<span class="dim" style="font-size:11px;">(${escHtml(advTargetIntel.sourceLabel)})</span>` : ""}
              </div>
              <button type="button" class="btn btn-sm btn-ghost locate-anoint-btn" data-anoint-id="${escHtml(taNodeInfo ? taNodeInfo.key : "")}" data-anoint-name="${escHtml(taName)}" title="Jump to target anoint notable on Passive Tree">Tree ↗</button>
            </div>
            ${taOilsHtml ? `<div class="omen-emotion-chips" style="display:flex;flex-wrap:wrap;gap:5px;">${taOilsHtml}</div>` : `<div class="dim" style="font-size:11px;">Distilled Emotion recipe resolves automatically once Passive Tree atlas is loaded.</div>`}
            ${taChips.length ? `<div class="advisor-weights">${taChips.map(c => `<span class="adv-chip ${c.good ? "chip-good" : "chip-bad"}">${escHtml(c.txt)}</span>`).join("")}</div>` : ""}
            ${taStats.length ? `<div class="dim" style="font-size:11px;line-height:1.35;">${taStats.slice(0, 3).map(s => escHtml(s)).join(" · ")}</div>` : ""}
          </div>
        `;
      }

      bodyHtml = `${errBannerHtml}
        ${renderAdvBudgetBar()}
        <div class="augments-sections">
          <div>
            <div class="aug-sub-hdr">
              <span class="section-kicker" style="font-size:12px;">Runes &amp; Soul Cores</span>
              <span class="dim" style="font-size:11px;">${pobRuneAdvisor ? `${pobRuneAdvisor.evaluatedCount} swaps evaluated in ${pobRuneAdvisor.calcMs}ms` : ""}</span>
            </div>
            ${runesHtml}
          </div>
          <div>
            <div class="aug-sub-hdr">
              <span class="section-kicker" style="font-size:12px;">Amulet Anoints (Liquid Emotions)</span>
              <span class="dim" style="font-size:11px;">${advTargetIntel.targetAnoint
                ? `Target Anoint: ${escHtml(advTargetIntel.targetAnoint)}${pobAnointAdvisor ? ` · ${pobAnointAdvisor.evaluatedCount} notables ranked in ${pobAnointAdvisor.calcMs}ms` : ""}`
                : ((activeGuidePack && activeGuidePack.tree && activeGuidePack.tree.bisAnoint && activeGuidePack.tree.bisAnoint.name)
                  ? `Guide BIS: ${escHtml(activeGuidePack.tree.bisAnoint.name)}${(activeGuidePack.tree.budgetAnoint && activeGuidePack.tree.budgetAnoint.name) ? ` (Budget: ${escHtml(activeGuidePack.tree.budgetAnoint.name)})` : ""}`
                  : (isArcMercBuild() ? "ARC v2.1 BIS: Grace of the Ancestors (Budget: All Natural)" : (pobAnointAdvisor ? `${pobAnointAdvisor.evaluatedCount} notables ranked in ${pobAnointAdvisor.calcMs}ms` : "")))}</span>
            </div>
            ${targetAnointBannerHtml}
            ${anointsHtml}
          </div>
        </div>
      `;
    } else if (viewMode === "uniques") {
      const uniqBudgetBar = `
        <div class="adv-budget-bar">
          <span class="dim" style="font-size:11px;font-weight:600;">Max Budget Filter:</span>
          <div class="seg-group" role="group" aria-label="Unique advisor max budget">
            ${[["all", "All"], ["10ex", "≤10 Ex"], ["50ex", "≤50 Ex"], ["1div", "≤1 Div"], ["5div", "≤5 Div"]].map(([bk, bl]) =>
              `<button type="button" class="seg-btn ${advisorMaxBudgetKey === bk ? "active" : ""}" data-adv-max-budget="${bk}">${bl}</button>`
            ).join("")}
          </div>
        </div>
      `;
      if (pobUniqueAdvisorLoadingKey && !pobUniqueAdvisor) {
        bodyHtml = `<div class="subbox muted" style="text-align:center;">Simulating PoE 2 uniques inside Path of Building 2 &amp; fetching live Exalted/Divine prices…</div>`;
      } else if (pobUniqueAdvisorError && !pobUniqueAdvisor) {
        bodyHtml = `<div class="subbox muted" style="text-align:center;">${escHtml(pobUniqueAdvisorError)}</div>`;
      } else if (pobUniqueAdvisor && pobUniqueAdvisor.recommendations && pobUniqueAdvisor.recommendations.length) {
        const filteredUniques = pobUniqueAdvisor.recommendations.filter(u => {
          const px = formatExDivPrice(u.costEx ?? u.priceExalted, u.costDiv ?? u.priceDivine, u.priceDisplay);
          return matchesAdvisorBudget(px.costEx);
        });
        bodyHtml = `${errBannerHtml}${uniqBudgetBar}
          <div class="dim" style="font-size:11px;margin-bottom:6px;">Evaluated <b>${pobUniqueAdvisor.evaluatedCount}</b> PoE 2 uniques in <b>${pobUniqueAdvisor.calcMs}ms</b> · <b>${filteredUniques.length}</b> shown (${pobUniqueAdvisor.upgradeCount} upgrades)</div>
          ${filteredUniques.length ? `<div class="advisor-unique-grid">
            ${filteredUniques.slice(0, 12).map(u => {
              const deltas = [];
              if (Math.abs(u.clearDpsPct || 0) >= 0.1) deltas.push({ txt: `${fmtPobPct(u.clearDpsPct)} Clear DPS`, good: u.clearDpsPct > 0 });
              if (u.bossDpsPct != null && Math.abs(u.bossDpsPct) >= 0.1) deltas.push({ txt: `${fmtPobPct(u.bossDpsPct)} Boss DPS`, good: u.bossDpsPct > 0 });
              if (Math.abs(u.ehpPct || 0) >= 0.1) deltas.push({ txt: `${fmtPobPct(u.ehpPct)} eHP`, good: u.ehpPct > 0 });
              if (Math.abs(u.worstMaxHitPct || 0) >= 0.5) deltas.push({ txt: `${fmtPobPct(u.worstMaxHitPct)} Max Hit`, good: u.worstMaxHitPct > 0 });
              if (u.coldResDelta) deltas.push({ txt: `${fmtPobInt(u.coldResDelta)}% Cold`, good: u.coldResDelta > 0 });
              if (u.fireResDelta) deltas.push({ txt: `${fmtPobInt(u.fireResDelta)}% Fire`, good: u.fireResDelta > 0 });
              if (u.lightResDelta) deltas.push({ txt: `${fmtPobInt(u.lightResDelta)}% Light`, good: u.lightResDelta > 0 });
              if (u.lifeDelta) deltas.push({ txt: `${fmtPobInt(u.lifeDelta)} Life`, good: u.lifeDelta > 0 });
              if (Math.abs(u.moveSpeedDeltaPct || 0) >= 1) deltas.push({ txt: `${fmtPobInt(u.moveSpeedDeltaPct)}% MS`, good: u.moveSpeedDeltaPct > 0 });
              const px = formatExDivPrice(u.costEx ?? u.priceExalted, u.costDiv ?? u.priceDivine, u.priceDisplay || "Check Trade");
              const gpe = u.gainPerExalt != null && Number.isFinite(Number(u.gainPerExalt))
                ? Number(u.gainPerExalt)
                : (px.costEx && px.costEx > 0 && u.compositeScore != null ? Number(u.compositeScore) / px.costEx : null);
              const uniqArtUrl = resolveRealItemArtUrl(u.name, u.baseName || "", u.iconUrl || "");
              return `<div class="advisor-unique-card">
                <div class="adv-u-top">
                  ${renderArtThumbFrame(uniqArtUrl, "is-md")}
                  <div style="min-width:0;flex:1;">
                    <div class="adv-u-title">
                      <span class="adv-u-name">${escHtml(u.name)}</span>
                      <span class="pill ${px.costEx ? "pill-green" : ""} pill-xs num" title="${escHtml(px.full)}">${escHtml(px.short || u.priceDisplay || "Check Trade")}</span>
                    </div>
                    <div class="dim" style="font-size:11px;">${escHtml(u.baseName)} → <b>${escHtml(u.slotName)}</b>${u.reqLevel ? ` · Req Lv ${u.reqLevel}` : ""}${gpe != null ? ` · <span class="num">+${gpe.toFixed(2)} Score/Ex</span>` : ""}</div>
                  </div>
                </div>
                <div class="adv-u-gain" style="color:${pobVerdictColor(u.verdict)};">${escHtml(String(u.verdict || "UPGRADE").replace(/_/g, " "))}</div>
                <div class="advisor-weights">${deltas.slice(0, 6).map(d => `<span class="adv-chip ${d.good ? "chip-good" : "chip-bad"}">${escHtml(d.txt)}</span>`).join("")}</div>
                <div class="advisor-actions">
                  ${u.tradeUrl ? `<a href="${escHtml(u.tradeUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass advisor-cta">Trade 2 ↗</a>` : ""}
                </div>
              </div>`;
            }).join("")}
          </div>` : `<div class="subbox muted" style="text-align:center;">No Uniques within your current Max Budget filter — switch budget to <b>All</b> to see all recommendations.</div>`}
        `;
      } else {
        const effLvl = Number((pobSheet && pobSheet.level) || state.level || 1);
        bodyHtml = `${errBannerHtml}${uniqBudgetBar}<div class="subbox muted" style="text-align:center;">No Unique upgrades beat your current gear at Level ${effLvl} — focus on Weighted Rare upgrades!</div>`;
      }
    } else {
      // Slot Upgrades (Top 3 cards by default + Show All Slots toggle!)
      if (pobSlotAdvisorLoadingKey && !pobSlotAdvisor) {
        bodyHtml = `<div class="subbox muted" style="text-align:center;">Computing real Path of Building 2 marginal stat weights across every gear slot…</div>`;
      } else if (pobSlotAdvisorError && !pobSlotAdvisor) {
        bodyHtml = `<div class="subbox muted" style="text-align:center;">${escHtml(pobSlotAdvisorError)}</div>`;
      } else if (pobSlotAdvisor && pobSlotAdvisor.slots && pobSlotAdvisor.slots.length) {
        const slots = pobSlotAdvisor.slots;
        const badgeForHeadroom = (h) => h >= 25
          ? { lbl: "PRIORITY", cls: "pill-red", cardCls: "adv-tier-crit" }
          : (h >= 12 ? { lbl: "HIGH", cls: "pill-amber", cardCls: "adv-tier-high" }
            : (h >= 5 ? { lbl: "UPGRADE", cls: "pill-blue", cardCls: "adv-tier-med" }
              : { lbl: "SOLID", cls: "pill-green", cardCls: "adv-tier-low" }));
        const showAll = !!state.advisorShowAllSlots;
        const barHdr = `<div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;margin-bottom:8px;">
          <div class="dim" style="font-size:11px;">Bottleneck: <b style="color:var(--gold-bright);">${escHtml(pobSlotAdvisor.worstBottleneck)}</b> · Computed in ${pobSlotAdvisor.calcMs}ms (${escHtml(pobSlotAdvisor.mode)})</div>
          <button id="toggleAllSlotsBtn" type="button" class="btn btn-sm ${showAll ? "btn-brass" : ""}">${showAll ? `Showing All ${slots.length} Slots (Switch to Top 3)` : `Show All ${slots.length} Slots`}</button>
        </div>`;

        if (!showAll) {
          bodyHtml = `${errBannerHtml}${barHdr}
            <div class="advisor-grid">
              ${slots.slice(0, 3).map(s => {
                const b = badgeForHeadroom(s.headroomScore);
                const slotUiK = UI_SLOT_FROM_POB[s.slotName] || s.slotName;
                const slotEqIt = getEffectiveGearSlot(slotUiK);
                const slotArtUrl = resolveRealItemArtUrl(s.equippedName, (slotEqIt && slotEqIt.base) || "", (slotEqIt && (slotEqIt.iconUrl || (slotEqIt.price && slotEqIt.price.iconUrl))) || "");
                const modChips = (s.topMods || []).slice(0, 5).map(w => {
                  const short = String(w.text || "").replace("#% increased ", "+% ").replace("#% to ", "+% ").replace("Adds # to # ", "+Flat ").replace("# to maximum ", "+");
                  return `<span class="adv-chip" title="${escHtml(w.text)} (${fmtPobPct(w.dpsPct)} DPS / ${fmtPobPct(w.ehpPct)} eHP)">${escHtml(short)} (${fmtPobPct(w.totalGainPct)})</span>`;
                }).join("");
                return `<div class="advisor-slot-card ${b.cardCls}">
                  <div class="advisor-slot-top">
                    <span style="display:inline-flex;align-items:center;gap:7px;min-width:0;">${renderArtThumbFrame(slotArtUrl, "is-sm")}<span class="advisor-rank">#${s.rank} ${escHtml(s.slotName)}</span></span>
                    <span class="pill pill-xs ${b.cls}">${b.lbl} · +${s.headroomScore.toFixed(1)}%</span>
                  </div>
                  <div class="advisor-cur" title="${escHtml(s.equippedName)}">${escHtml(s.equippedName)} · <span class="dim">${escHtml(s.itemCategory)}</span></div>
                  <div class="advisor-why">${escHtml(s.reason)}</div>
                  <div class="advisor-weights">${modChips}</div>
                  <div class="advisor-actions">
                    <a href="${escHtml(s.tradeUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass advisor-cta">Trade 2 (${escHtml(parseBudgetSpec(budgetKey).label)}) ↗</a>
                    <button type="button" class="btn btn-sm open-market-slot-btn" data-mkt-slot="${escHtml(s.slotName)}" title="Open On-Demand PoB2 Market Scan for ${escHtml(s.slotName)}">Scan Market</button>
                  </div>
                </div>`;
              }).join("")}
            </div>
          `;
        } else {
          bodyHtml = `${errBannerHtml}${barHdr}
            <div class="advisor-list">
              ${slots.map(s => {
                const b = badgeForHeadroom(s.headroomScore);
                const slotUiK = UI_SLOT_FROM_POB[s.slotName] || s.slotName;
                const slotEqIt = getEffectiveGearSlot(slotUiK);
                const slotArtUrl = resolveRealItemArtUrl(s.equippedName, (slotEqIt && slotEqIt.base) || "", (slotEqIt && (slotEqIt.iconUrl || (slotEqIt.price && slotEqIt.price.iconUrl))) || "");
                const modChips = (s.topMods || []).slice(0, 4).map(w => {
                  const short = String(w.text || "").replace("#% increased ", "+% ").replace("#% to ", "+% ").replace("Adds # to # ", "+Flat ").replace("# to maximum ", "+");
                  return `<span class="adv-chip">${escHtml(short)} (${fmtPobPct(w.totalGainPct)})</span>`;
                }).join("");
                return `<div class="advisor-row">
                  <div class="adv-row-main">
                    <div class="adv-row-head">
                      <span class="num muted" style="width:20px;">#${s.rank}</span>
                      ${renderArtThumbFrame(slotArtUrl, "is-sm")}
                      <b style="color:var(--text);">${escHtml(s.slotName)}</b>
                      <span class="dim" style="font-size:11.5px;">${escHtml(s.equippedName)}</span>
                      <span class="pill pill-xs ${b.cls}">${b.lbl} (+${s.headroomScore.toFixed(1)}%)</span>
                    </div>
                    <div class="adv-row-sub">${escHtml(s.reason)}</div>
                    <div class="advisor-weights" style="margin-top:4px;">${modChips}</div>
                  </div>
                  <div class="adv-row-btns">
                    <button type="button" class="btn btn-sm open-market-slot-btn" data-mkt-slot="${escHtml(s.slotName)}">Scan</button>
                    <a href="${escHtml(s.tradeUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass">Trade 2 ↗</a>
                  </div>
                </div>`;
              }).join("")}
            </div>
          `;
        }
      } else {
        bodyHtml = `${errBannerHtml}<div class="subbox muted" style="text-align:center;">Click <b>Refresh</b> to compute real PoB2 marginal stat weights across all slots.</div>`;
      }
    }

    const isAdvLoading = !!(pobSlotAdvisorLoadingKey || pobUniqueAdvisorLoadingKey || pobRuneAdvisorLoadingKey || pobAnointAdvisorLoadingKey || marketScanLoading);
    const loadingSpinner = isAdvLoading ? " (Calculating…)" : "";
    const showModeSel = viewMode !== "uniques";
    const showBudgetSel = viewMode === "slots";
    const showRefreshBtn = viewMode !== "market";
    card.innerHTML = `
      <div class="advisor-hdr">
        <div>
          <div class="card-title">PoB2 Upgrade Advisor${loadingSpinner}</div>
          <div class="card-subtitle">Marginal stat weights · Smart Item Shopper · Uniques · Runes &amp; Anoints</div>
        </div>
        <div class="advisor-controls">
          <div class="seg-group" role="group" aria-label="Advisor view">${viewPills}</div>
          ${showModeSel ? `<select id="advModeSel" class="pob-cfg-select" aria-label="Scoring mode">
            <option value="balanced" ${advMode === "balanced" ? "selected" : ""}>Mode: Balanced</option>
            <option value="dps" ${advMode === "dps" ? "selected" : ""}>Mode: Max DPS</option>
            <option value="survival" ${advMode === "survival" ? "selected" : ""}>Mode: Survival</option>
          </select>` : ""}
          ${showBudgetSel ? (() => {
            const bSpec = parseBudgetSpec(budgetKey);
            const isPreset = Object.prototype.hasOwnProperty.call(TRADE_BUDGETS, budgetKey);
            const curVal = bSpec.any ? "" : String(bSpec.amount);
            const curUnit = bSpec.any ? "div" : (bSpec.currency === "divine" ? "div" : "ex");
            return `<select id="advBudgetSel" class="pob-cfg-select" aria-label="Trade budget preset">
              ${Object.values(TRADE_BUDGETS).map(b => `<option value="${b.key}" ${budgetKey === b.key ? "selected" : ""}>Budget: ${escHtml(b.label)}</option>`).join("")}
              ${!isPreset ? `<option value="${escHtml(bSpec.key)}" selected>Budget: ${escHtml(bSpec.label)}</option>` : ""}
            </select>
            <div class="budget-custom-group ${!isPreset ? "is-custom" : ""}" title="Custom endgame budget (up to 500 Div)">
              <input id="advBudgetNum" type="number" min="1" max="${curUnit === "div" ? 500 : 50000}" step="1" class="budget-num-input" value="${escHtml(curVal)}" placeholder="10" aria-label="Custom slot upgrade budget amount" />
              <select id="advBudgetUnit" class="pob-cfg-select" style="padding:1px 4px;font-size:10.5px;" aria-label="Custom slot upgrade budget currency">
                <option value="ex" ${curUnit === "ex" ? "selected" : ""}>Ex</option>
                <option value="div" ${curUnit === "div" ? "selected" : ""}>Div</option>
              </select>
            </div>`;
          })() : ""}
          ${showRefreshBtn ? `<button id="refreshPobAdvisorBtn" type="button" class="btn btn-sm" ${isAdvLoading ? "disabled" : ""}>${isAdvLoading ? "Calculating…" : "Refresh"}</button>` : ""}
        </div>
      </div>
      ${bodyHtml}
    `;

    card.querySelectorAll("[data-adv-view]").forEach(btn => {
      btn.onclick = () => {
        state.advisorView = btn.dataset.advView;
        saveState();
        renderUpgradeAdvisor(computeGearSummary());
      };
    });
    const toggleAllBtn = document.getElementById("toggleAllSlotsBtn");
    if (toggleAllBtn) {
      toggleAllBtn.onclick = () => {
        state.advisorShowAllSlots = !state.advisorShowAllSlots;
        saveState();
        renderUpgradeAdvisor(computeGearSummary());
      };
    }
    card.querySelectorAll(".open-market-slot-btn").forEach(btn => {
      btn.onclick = () => {
        marketScanSlot = btn.dataset.mktSlot || "Weapon 1";
        marketScanPrompt = "";
        marketScanBudget = state.tradeBudget || "15ex";
        state.advisorView = "market";
        saveState();
        renderUpgradeAdvisor(computeGearSummary());
      };
    });
    card.querySelectorAll("[data-mkt-budget]").forEach(btn => {
      btn.onclick = () => {
        marketScanBudget = btn.dataset.mktBudget;
        renderUpgradeAdvisor(computeGearSummary());
      };
    });
    const applyCustomMktBudget = () => {
      const nEl = document.getElementById("mktBudgetNum");
      const uEl = document.getElementById("mktBudgetUnit");
      if (!nEl || !uEl) return;
      const rawN = parseInt(nEl.value, 10);
      const unit = uEl.value === "div" ? "div" : "ex";
      if (!Number.isFinite(rawN) || rawN <= 0) {
        marketScanBudget = "any";
      } else {
        const clamped = Math.max(1, Math.min(unit === "div" ? 500 : 50000, rawN));
        marketScanBudget = `${clamped}${unit}`;
      }
      renderUpgradeAdvisor(computeGearSummary());
    };
    const mktBudgetNumEl = document.getElementById("mktBudgetNum");
    const mktBudgetUnitEl = document.getElementById("mktBudgetUnit");
    if (mktBudgetNumEl) {
      mktBudgetNumEl.onchange = applyCustomMktBudget;
      mktBudgetNumEl.onkeydown = (ev) => { if (ev.key === "Enter") { ev.preventDefault(); applyCustomMktBudget(); } };
    }
    if (mktBudgetUnitEl) {
      mktBudgetUnitEl.onchange = () => {
        if (mktBudgetNumEl) {
          mktBudgetNumEl.max = mktBudgetUnitEl.value === "div" ? "500" : "50000";
          if (parseInt(mktBudgetNumEl.value, 10) > 0) applyCustomMktBudget();
        }
      };
    }
    card.querySelectorAll("[data-adv-max-budget]").forEach(btn => {
      btn.onclick = () => {
        advisorMaxBudgetKey = btn.dataset.advMaxBudget || "all";
        renderUpgradeAdvisor(computeGearSummary());
      };
    });
    const rerenderMktScope = () => renderUpgradeAdvisor(computeGearSummary());
    const mktPromptInput = document.getElementById("mktPromptInput");
    if (mktPromptInput) {
      mktPromptInput.oninput = () => { marketScanPrompt = mktPromptInput.value; };
      mktPromptInput.onkeydown = (ev) => {
        if (ev.key === "Enter") {
          ev.preventDefault();
          marketScanPrompt = mktPromptInput.value;
          runMarketUpgradeScan();
        }
      };
    }
    const mktPromptClearBtn = document.getElementById("mktPromptClearBtn");
    if (mktPromptClearBtn) {
      mktPromptClearBtn.onclick = () => {
        marketScanPrompt = "";
        rerenderMktScope();
        const inp = document.getElementById("mktPromptInput");
        if (inp) inp.focus();
      };
    }
    const quickChipsNow = viewMode === "market" ? computeLiveShopperChips() : [];
    card.querySelectorAll("[data-shopper-chip]").forEach(btn => {
      btn.onclick = () => {
        const idx = Number(btn.dataset.shopperChip);
        const ch = quickChipsNow[idx];
        if (!ch) return;
        if (ch.slot) marketScanSlot = ch.slot;
        marketScanPrompt = ch.prompt || "";
        runMarketUpgradeScan(marketScanPrompt);
      };
    });
    const mktInstantCb = document.getElementById("mktInstantOnlyCb");
    if (mktInstantCb) mktInstantCb.onchange = () => { marketScanInstantOnly = mktInstantCb.checked; rerenderMktScope(); };
    const mktNoCorruptCb = document.getElementById("mktNoCorruptCb");
    if (mktNoCorruptCb) mktNoCorruptCb.onchange = () => { marketScanExcludeCorrupted = mktNoCorruptCb.checked; rerenderMktScope(); };
    const mktSlotSel = document.getElementById("mktSlotSel");
    if (mktSlotSel) mktSlotSel.onchange = () => { marketScanSlot = mktSlotSel.value; rerenderMktScope(); };
    const mktLvlSel = document.getElementById("mktLvlSel");
    if (mktLvlSel) mktLvlSel.onchange = () => { marketScanLevelMode = mktLvlSel.value; rerenderMktScope(); };
    const mktMinGainSel = document.getElementById("mktMinGainSel");
    if (mktMinGainSel) mktMinGainSel.onchange = () => { marketScanMinGain = Number(mktMinGainSel.value) || 0; rerenderMktScope(); };
    const mktSortSel = document.getElementById("mktSortSel");
    if (mktSortSel) mktSortSel.onchange = () => { marketScanSort = mktSortSel.value; rerenderMktScope(); };
    const mktFitCb = document.getElementById("mktRequireFitCb");
    if (mktFitCb) mktFitCb.onchange = () => { marketScanRequireFit = mktFitCb.checked; rerenderMktScope(); };
    const mktFairCb = document.getElementById("mktFairSocketsCb");
    if (mktFairCb) mktFairCb.onchange = () => { marketScanFairSockets = mktFairCb.checked; rerenderMktScope(); };
    const mktUniqCb = document.getElementById("mktIncludeUniquesCb");
    if (mktUniqCb) mktUniqCb.onchange = () => { marketScanNonUnique = !mktUniqCb.checked; rerenderMktScope(); };
    const mktScanBtn = document.getElementById("runMarketScanBtn");
    if (mktScanBtn) mktScanBtn.onclick = () => {
      const inp = document.getElementById("mktPromptInput");
      if (inp) marketScanPrompt = inp.value;
      runMarketUpgradeScan();
    };
    const mktItemsNow = (marketScanResult && Array.isArray(marketScanResult.results)) ? marketScanResult.results : [];
    card.querySelectorAll("[data-shopper-craft-idx]").forEach(btn => {
      btn.onclick = () => {
        const it = mktItemsNow[Number(btn.dataset.shopperCraftIdx)];
        if (it) openShopperItemInCraftLab(it);
      };
    });
    card.querySelectorAll("[data-shopper-copy-idx]").forEach(btn => {
      btn.onclick = () => {
        const it = mktItemsNow[Number(btn.dataset.shopperCopyIdx)];
        if (it && it.itemRaw) copyText(it.itemRaw, `Copied "${it.itemName || "item"}" text!`);
      };
    });
    card.querySelectorAll("[data-shopper-whisper-idx]").forEach(btn => {
      btn.onclick = () => {
        const it = mktItemsNow[Number(btn.dataset.shopperWhisperIdx)];
        if (it && it.whisper) copyText(it.whisper, `Copied whisper for ${it.seller || "seller"} — paste in PoE 2 chat!`);
      };
    });

    const modeSel = document.getElementById("advModeSel");
    if (modeSel) {
      modeSel.onchange = () => {
        state.advisorMode = modeSel.value;
        saveState();
        treeTopAnointCache = null;
        if (viewMode === "market") { renderUpgradeAdvisor(computeGearSummary()); return; }
        if (viewMode === "augments") { ensurePobRuneAdvisor(true); ensurePobAnointAdvisor(true); }
        else ensurePobSlotAdvisor(true);
        if (treeState.showNodePower) ensurePobNodePower(true);
        if (selectedPaperdollSlot) fetchSlotWeightsForInspector(selectedPaperdollSlot);
      };
    }
    const budgetSel = document.getElementById("advBudgetSel");
    if (budgetSel) {
      budgetSel.onchange = () => {
        state.tradeBudget = budgetSel.value;
        saveState();
        ensurePobSlotAdvisor(true);
        if (selectedPaperdollSlot) fetchSlotWeightsForInspector(selectedPaperdollSlot);
      };
    }
    const applyCustomAdvBudget = () => {
      const nEl = document.getElementById("advBudgetNum");
      const uEl = document.getElementById("advBudgetUnit");
      if (!nEl || !uEl) return;
      const rawN = parseInt(nEl.value, 10);
      const unit = uEl.value === "div" ? "div" : "ex";
      state.tradeBudget = (!Number.isFinite(rawN) || rawN <= 0)
        ? "any"
        : `${Math.max(1, Math.min(unit === "div" ? 500 : 50000, rawN))}${unit}`;
      saveState();
      ensurePobSlotAdvisor(true);
      if (selectedPaperdollSlot) fetchSlotWeightsForInspector(selectedPaperdollSlot);
    };
    const advBudgetNumEl = document.getElementById("advBudgetNum");
    const advBudgetUnitEl = document.getElementById("advBudgetUnit");
    if (advBudgetNumEl) {
      advBudgetNumEl.onchange = applyCustomAdvBudget;
      advBudgetNumEl.onkeydown = (ev) => { if (ev.key === "Enter") { ev.preventDefault(); applyCustomAdvBudget(); } };
    }
    if (advBudgetUnitEl) {
      advBudgetUnitEl.onchange = () => {
        if (advBudgetNumEl) {
          advBudgetNumEl.max = advBudgetUnitEl.value === "div" ? "500" : "50000";
          if (parseInt(advBudgetNumEl.value, 10) > 0) applyCustomAdvBudget();
        }
      };
    }
    card.querySelectorAll(".locate-anoint-btn").forEach(btn => {
      btn.onclick = () => {
        const nid = btn.dataset.anointId;
        const rawName = btn.dataset.anointName || "";
        const nm = rawName.toLowerCase();
        const found = (liveTreeData && liveTreeData.nodes)
          ? (treeState.nodeByKey[nid] || liveTreeData.nodes.find(n => (n.name || "").toLowerCase() === nm))
          : null;
        if (found) {
          setTab("tree");
          flyToNode(found);
          showToast(`Located Amulet Anoint: ${found.name}`);
        } else if (rawName) {
          copyText(rawName, `Copied "${rawName}" (off-sector) — Ctrl+F in PoE 2's passive tree!`);
        } else {
          showToast("Notable not found on loaded passive tree");
        }
      };
    });
    const refBtn = document.getElementById("refreshPobAdvisorBtn");
    if (refBtn) {
      refBtn.onclick = () => {
        if (viewMode === "uniques") ensurePobUniqueAdvisor(true);
        else if (viewMode === "augments") { ensurePobRuneAdvisor(true); ensurePobAnointAdvisor(true); }
        else ensurePobSlotAdvisor(true);
      };
    }
    if (viewMode === "augments" && pobAnointAdvisor && pobAnointAdvisor.recommendations && pobAnointAdvisor.recommendations.length) {
      renderTreeStats();
    }
    if (state.activeTab === "overview") renderOverview();
  }

  let selectedPaperdollSlot = null;

  function renderGear() {
    const sum = computeGearSummary();
    const icons = window.ARC_ICONS || {};
    const effGear = getEffectiveGearMap();
    const hasPobImport = !!(pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0);
    const clrAllBtn = document.getElementById("clearAllGearBtn");
    if (clrAllBtn && clrAllBtn.dataset.confirming !== "1") {
      clrAllBtn.textContent = hasPobImport ? "Clear Scanned" : "Clear";
    }

    // Single slim Vitals row + PoB2 Config popover (replaces 5-banner vertical stack!)
    renderPobConfigBar();
    renderUpgradeAdvisor(sum);
    fetchPriceHistory(false);

    // Unified Multi-Stage Gear Set Switcher Bar (Target Build + optional My Character multi-stage)
    const gearIntel = getActiveTargetIntel();
    const gearSetBar = document.getElementById("gearTargetSetBar");
    if (gearSetBar) {
      const targetGearStageHtml = stageSwitcherMod
        ? stageSwitcherMod.renderTargetHtml(omenCtx, { kind: "itemSet", fallbackAny: true, compact: true })
        : "";
      const charGearStageHtml = stageSwitcherMod
        ? stageSwitcherMod.renderCharacterHtml(omenCtx, { kind: "itemSet", fallbackAny: true, label: "My Stage", compact: true })
        : "";
      const hasGearNotes = Boolean(gearIntel.notes && gearIntel.notes.trim().length > 0 && gearIntel.hasIntel);
      const showTargetPart = Boolean(targetGearStageHtml || (hasGearNotes && gearIntel.targetItems.length > 0));
      if (showTargetPart || charGearStageHtml) {
        gearSetBar.style.display = "flex";
        gearSetBar.innerHTML = `
          <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;min-width:0;">
            ${showTargetPart ? `
              <span class="pill pill-pink pill-xs">Target Gear</span>
              <b style="color:var(--text);">${escHtml(gearIntel.sourceLabel || "Target Build")}</b>
              ${targetGearStageHtml}
            ` : ""}
            ${charGearStageHtml}
          </div>
          ${hasGearNotes ? `<button id="gearTargetNotesBtn" type="button" class="btn btn-sm btn-ghost">Build Notes</button>` : ""}
        `;
        if (stageSwitcherMod) stageSwitcherMod.wire(gearSetBar, omenCtx);
        const gnBtn = document.getElementById("gearTargetNotesBtn");
        if (gnBtn) gnBtn.onclick = () => openBuildNotesModal();
      } else {
        gearSetBar.style.display = "none";
        gearSetBar.innerHTML = "";
      }
    }

    // v7.3.0 Target Jewels Card (shown whenever Target Build / Guide Pack defines targetJewels)
    const targetJewelsEl = document.getElementById("targetJewelsSection");
    if (targetJewelsEl) {
      const jewelEntries = Object.entries(gearIntel.targetJewels || {});
      if (jewelEntries.length > 0) {
        targetJewelsEl.style.display = "block";
        targetJewelsEl.innerHTML = `
          <div class="card-hdr">
            <div class="hdr-left">
              <span class="card-title">Target Jewels</span>
              <span class="pill pill-pink pill-xs num">${jewelEntries.length} Socket${jewelEntries.length === 1 ? "" : "s"}</span>
              <span class="dim" style="font-size:11px;">${escHtml(gearIntel.sourceLabel || "Target Build")}</span>
            </div>
          </div>
          <div class="target-jewels-grid">
            ${jewelEntries.map(([nodeId, jw], ji) => {
              const rarUp = String(jw.rarity || "RARE").toUpperCase();
              const rarPillCls = rarUp === "UNIQUE" || rarUp === "RELIC" ? "pill-rar-unique" : (rarUp === "MAGIC" ? "pill-rar-magic" : "pill-rar-rare");
              const rarTitleCls = rarUp === "UNIQUE" || rarUp === "RELIC" ? "rar-unique" : (rarUp === "MAGIC" ? "rar-magic" : "rar-rare");
              const socketNode = treeState.nodeByKey[String(nodeId)] || null;
              const jwArtUrl = resolveRealItemArtUrl(jw.title, jw.baseName || jw.itemType || "", jw.iconUrl || "");
              return `<div class="target-jewel-tile">
                <div class="target-jewel-top">
                  ${renderArtThumbFrame(jwArtUrl, "is-sm")}
                  <div style="min-width:0;flex:1;">
                    <div class="target-bp-title ${rarTitleCls}" style="font-size:12.5px;">${escHtml(jw.title)}</div>
                    <div class="target-bp-base">${escHtml(jw.baseName || jw.itemType || "Jewel")} · Socket #${escHtml(String(nodeId))}</div>
                  </div>
                  <span class="pill ${rarPillCls} pill-xs">${escHtml(rarUp)}</span>
                </div>
                ${jw.keyMods && jw.keyMods.length ? `<div class="target-jewel-mods">${jw.keyMods.slice(0, 4).map(m => `<div>${escHtml(m)}</div>`).join("")}</div>` : ""}
                <div class="target-jewel-actions">
                  <button type="button" class="btn btn-sm btn-ghost locate-target-jewel-btn" data-jewel-node="${escHtml(String(nodeId))}" title="${socketNode ? "Fly straight to this Jewel Socket on the Passive Tree" : "Open Passive Tree"}">Locate Socket ↗</button>
                  ${jw.raw ? `<button type="button" class="btn btn-sm btn-brass compare-target-jewel-btn" data-jewel-idx="${ji}">Compare Target</button>` : ""}
                </div>
              </div>`;
            }).join("")}
          </div>
        `;
        targetJewelsEl.querySelectorAll(".locate-target-jewel-btn").forEach(btn => {
          btn.onclick = () => {
            const nid = String(btn.dataset.jewelNode || "");
            const nd = treeState.nodeByKey[nid] || (liveTreeData && Array.isArray(liveTreeData.nodes) ? liveTreeData.nodes.find(n => String(n.key) === nid) : null);
            setTab("tree");
            if (nd) {
              flyToNode(nd);
              showToast(`Located Target Jewel Socket #${nid}`);
            } else {
              showToast(`Jewel Socket #${nid} not found on loaded passive tree`);
            }
          };
        });
        targetJewelsEl.querySelectorAll(".compare-target-jewel-btn").forEach(btn => {
          btn.onclick = () => {
            const entry = jewelEntries[Number(btn.dataset.jewelIdx)];
            if (!entry || !entry[1] || !entry[1].raw) return;
            state.inspectorTab = "compare";
            selectedPaperdollSlot = null;
            evaluateItemText(entry[1].raw);
            const insp = document.getElementById("gearEvalResult");
            if (insp) insp.scrollIntoView({ behavior: "smooth", block: "nearest" });
          };
        });
      } else {
        targetJewelsEl.style.display = "none";
        targetJewelsEl.innerHTML = "";
      }
    }

    // Top 3 weakest slot rank map for #1 (crimson) / #2 (amber) / #3 (brass) corner badges on Paperdoll
    const slotPriorityRank = new Map();
    if (pobSlotAdvisor && Array.isArray(pobSlotAdvisor.slots)) {
      pobSlotAdvisor.slots.slice(0, 3).forEach((s, idx) => {
        const uiKey = UI_SLOT_FROM_POB[s.slotName] || s.slotName;
        if (uiKey) slotPriorityRank.set(uiKey, { rank: idx + 1, reason: s.reason || "", headroom: s.headroomScore || 0 });
      });
    }

    // Dynamic Multi-Class PoE 2 Equipment Paperdoll (H1: renders scanned gear OR PoB2 imported fallback!)
    const activeSlotsList = (pobSheet && Array.isArray(pobSheet.activeSlots)) ? pobSheet.activeSlots : [];
    const hasRing3 = activeSlotsList.includes("Ring 3") || !!effGear.Ring3;
    const pobWep2Locked = !!(pobSheet && pobSheet.weapon2Locked);
    const isWeapon2Locked = pobWep2Locked && !effGear.Weapon2;
    const isWeapon2Conflict = pobWep2Locked && !!effGear.Weapon2;
    const jewelSlotKeys = [...new Set([
      ...activeSlotsList.filter(s => /^Jewel\s+/i.test(s)),
      ...Object.keys(effGear).filter(k => /^Jewel\s+/i.test(k))
    ])];
    const singularizeItemClass = (cls, fallback) => {
      if (!cls) return fallback;
      return String(cls)
        .replace(/Quarterstaves/i, "Quarterstaff")
        .replace(/Warstaves/i, "Warstaff")
        .replace(/Staves/i, "Staff")
        .replace(/Foci/i, "Focus")
        .replace(/Focuses/i, "Focus")
        .replace(/s$/i, "");
    };

    const slotMeta = Object.fromEntries(GEAR_SLOTS.map(s => [s.key, s]));
    function renderPdSlot(key, extraCls = "", customLabel = null) {
      const s = slotMeta[key] || { key, label: customLabel || key };
      const labelTxt = customLabel || s.label;
      const scannedIt = state.equippedGear && state.equippedGear[key];
      const importedIt = !scannedIt ? pobImportedGear[key] : null;
      const it = scannedIt || importedIt;
      const advEntry = !isUtilitySlot(key) ? getAdvisorSlotEntry(key) : null;
      const tradeUrl = advEntry ? advEntry.tradeUrl : "";
      const prioRank = slotPriorityRank.get(key) || null;
      const rankPillHtml = prioRank
        ? `<span class="pd-rank-pill rank-${prioRank.rank}" title="#${prioRank.rank} Upgrade Bottleneck (+${prioRank.headroom.toFixed(1)}% headroom): ${escHtml(prioRank.reason)}">#${prioRank.rank}</span>`
        : "";
      const iconKey = /^Jewel/i.test(key) ? "Jewel" : key;
      const artSvg = (icons.slots && icons.slots[iconKey]) ? icons.slots[iconKey] : "";
      const isSel = selectedPaperdollSlot === key;
      const targetForSlot = findTargetItemForUiSlot(key);
      if (!it) {
        return `<div class="pd-slot empty ${targetForSlot ? "has-target-item" : ""} ${isSel ? "selected" : ""} ${prioRank ? "has-rank-pill" : ""} ${extraCls}" tabindex="0" role="button" data-inspect-slot="${escHtml(key)}" title="${targetForSlot ? `Empty ${escHtml(labelTxt)} · Target: ${escHtml(targetForSlot.title)} — click to view Target Gear Blueprint` : `Empty ${escHtml(labelTxt)} — click to paste or press F6 + Ctrl+C in PoE 2`}">
          ${rankPillHtml}
          ${tradeUrl ? `<div class="pd-corner-actions"><a href="${escHtml(tradeUrl)}" target="_blank" rel="noopener" class="pd-micro-btn" title="Weighted PoB2 Trade 2 upgrade for ${escHtml(labelTxt)}" onclick="event.stopPropagation()">↗</a></div>` : ""}
          ${artSvg}
          <div class="pd-kicker">${escHtml(labelTxt)}</div>
          ${targetForSlot ? `<div class="pd-target-hint">${escHtml(targetForSlot.title)}</div>` : ""}
        </div>`;
      }
      const rarLow = (it.rarity || "normal").toLowerCase();
      const rarCls = (rarLow === "unique" || rarLow === "relic") ? "rarity-unique" : (rarLow === "rare" ? "rarity-rare" : (rarLow === "magic" ? "rarity-magic" : ""));
      const impCls = importedIt ? "pob-imported" : "";
      const msLbl = itemIsRandomMs(it) ? `0–${it.randMsMax || 40}% RNG MS` : (it.moveSpeed ? `+${it.moveSpeed}% MS` : "");
      const statLine = ((key === "Weapon" || key === "Weapon2") && it.isWeapon)
        ? `${it.totalDps} DPS · ${it.aps} APS`
        : [it.skillLvlTag || "", msLbl, it.life ? `+${it.life} Life` : "", (it.fireRes || it.coldRes || it.lightRes) ? `${it.totalEleRes >= 0 ? "+" : ""}${it.totalEleRes}% Res` : "", it.spirit ? `+${it.spirit} Sp` : ""].filter(Boolean).slice(0, 2).join(" · ") || (it.base || it.itemClass);
      const pdArtUrl = resolveRealItemArtUrl(it.name || it.displayName, it.base || "", it.iconUrl || (it.price && it.price.iconUrl) || "");
      const visual = renderItemArtImg(pdArtUrl, "slot-item-img", artSvg);
      const pobSlotKey = POB_SLOT_FROM_UI[key] || key;
      const pobSlotInfo = (pobSheet && pobSheet.equippedSlots && pobSheet.equippedSlots[pobSlotKey]) || null;
      const sockTotal = Math.max(Number(it.socketCount || 0), Number((pobSlotInfo && pobSlotInfo.sockets) || 0));
      const runeList = (Array.isArray(it.runes) && it.runes.length)
        ? it.runes
        : ((pobSlotInfo && Array.isArray(pobSlotInfo.runes)) ? pobSlotInfo.runes : []);
      const filledRunes = Math.min(sockTotal, runeList.length);
      const runePipsHtml = sockTotal > 0
        ? `<div class="pd-rune-pips" title="${escHtml(runeList.length ? `Socketed: ${runeList.join(", ")}` : `${sockTotal} empty rune socket${sockTotal > 1 ? "s" : ""}`)}">${Array.from({ length: Math.min(sockTotal, 4) }, (_, pi) => `<span class="pd-rune-pip ${pi < filledRunes ? "filled" : "empty"}"></span>`).join("")}</div>`
        : "";
      return `<div class="pd-slot ${rarCls} ${impCls} ${isSel ? "selected" : ""} ${prioRank ? "has-rank-pill" : ""} ${extraCls}" tabindex="0" role="button" data-inspect-slot="${escHtml(key)}" title="${escHtml(it.displayName)}${runeList.length ? ` · Runes: ${runeList.join(", ")}` : ""}${importedIt ? " (from imported PoB2 build)" : ""} — click to inspect">
        ${rankPillHtml}
        ${importedIt ? `<span class="pob-slot-tag" title="Loaded from imported PoB2 build — scan in-game with F6 to override">PoB2</span>` : ""}
        <div class="pd-corner-actions">
          ${tradeUrl ? `<a href="${escHtml(tradeUrl)}" target="_blank" rel="noopener" class="pd-micro-btn" title="Weighted PoB2 Trade 2 upgrade for ${escHtml(labelTxt)}" onclick="event.stopPropagation()">↗</a>` : ""}
          ${scannedIt ? `<button type="button" data-clear-slot="${escHtml(key)}" class="pd-micro-btn clear-slot-btn" title="Clear scanned ${escHtml(labelTxt)}" aria-label="Clear ${escHtml(labelTxt)}">×</button>` : ""}
        </div>
        ${visual}
        ${extraCls.includes("locked-conflict") ? `<div class="pill pill-red pill-xs" style="font-size:9px;padding:0 4px;margin-bottom:2px;">2H Locked</div>` : ""}
        <div class="pd-name">${escHtml(it.name || it.displayName)}</div>
        <div class="pd-stat num">${escHtml(statLine)}</div>
        ${runePipsHtml}
      </div>`;
    }

    const w1Label = effGear.Weapon ? singularizeItemClass(effGear.Weapon.itemClass, "Weapon 1") : "Weapon 1";
    const offhandHtml = isWeapon2Locked
      ? `<div class="pd-slot locked-offhand pd-offhand" title="Two-Handed weapon in Weapon 1 locks the Offhand slot (unlocks automatically with Bow, 1H, Wand, or Giant's Blood)">
          ${icons.lock || ""}
          <div class="pd-kicker" style="margin-top:6px;">Offhand</div>
          <div class="pd-stat">2H Locked</div>
        </div>`
      : renderPdSlot(
          "Weapon2",
          `pd-offhand${isWeapon2Conflict ? " locked-conflict" : ""}`,
          isWeapon2Conflict
            ? "2H Locked (Inactive)"
            : (effGear.Weapon2 ? singularizeItemClass(effGear.Weapon2.itemClass, "Offhand") : "Offhand")
        );

    const extraCharmSlots = ["Charm4", "Charm5", "Charm6"].filter(ck =>
      activeSlotsList.includes(POB_SLOT_FROM_UI[ck]) || !!effGear[ck] || ((effGear.Belt && effGear.Belt.charmSlots || 0) >= Number(ck.slice(5)))
    );
    const allCharmSlotKeys = ["Charms", "Charm2", "Charm3", ...extraCharmSlots];
    const grid = document.getElementById("paperdollGrid");
    if (!grid) return;
    grid.innerHTML = `
      ${renderPdSlot("Weapon", "pd-weapon", w1Label)}
      <div class="pd-helm-amulet">
        ${renderPdSlot("Helm")}
        ${renderPdSlot("Amulet")}
      </div>
      ${offhandHtml}
      ${renderPdSlot("BodyArmour", "pd-body")}
      ${renderPdSlot("Gloves", "pd-gloves")}
      <div class="pd-belt-rings ${hasRing3 ? "has-ring3" : ""}">
        ${renderPdSlot("Ring1")}
        ${renderPdSlot("Belt")}
        ${renderPdSlot("Ring2")}
        ${hasRing3 ? renderPdSlot("Ring3") : ""}
      </div>
      ${renderPdSlot("Boots", "pd-boots")}
      <div class="pd-utility-row ${extraCharmSlots.length ? "has-extra-charms" : ""}">
        ${renderPdSlot("Flask1")}
        ${renderPdSlot("Flask2")}
        ${renderPdSlot("Charms", "", "Charm 1")}
        ${renderPdSlot("Charm2")}
        ${renderPdSlot("Charm3")}
        ${extraCharmSlots.map(ck => renderPdSlot(ck)).join("")}
      </div>
      ${jewelSlotKeys.length ? `<div class="pd-jewels-row">${jewelSlotKeys.slice(0, 6).map((jk, ji) => renderPdSlot(jk, "", `Jewel ${ji + 1}`)).join("")}</div>` : ""}
    `;

    grid.querySelectorAll(".clear-slot-btn").forEach(b => {
      b.onclick = (e) => {
        e.stopPropagation();
        const clrKey = b.dataset.clearSlot;
        const clearedRaw = state.equippedGear[clrKey] && state.equippedGear[clrKey].raw;
        delete state.equippedGear[clrKey];
        if (clrKey === "Weapon") state.equippedXbow = null;
        if (selectedPaperdollSlot === clrKey) selectedPaperdollSlot = null;
        if (state.lastEvaluated && clearedRaw && state.lastEvaluated.raw === clearedRaw) state.lastEvaluated = null;
        if (isLocalBridge) {
          apiFetch("/api/gear/equip", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ slot: toPobSlotName(clrKey), raw: "" })
          }).then(r => r.json()).then(res => {
            if (res && typeof res.stateRev === "number" && advanceServerStateRev(res.stateRev)) {
              lastHudPostBody = "";
            }
          }).catch(() => {});
        }
        saveState(); renderGear(); syncHud(); schedulePobResync(180);
      };
    });
    const BUILD_SLOT_FOR_UI = {
      Weapon: "Weapon1", Weapon2: "Weapon2", Helm: "Helm", BodyArmour: "BodyArmour",
      Gloves: "Gloves", Boots: "Boots", Amulet: "Amulet",
      Ring1: "Ring1", Ring2: "Ring2", Ring3: "Ring2", Belt: "Belt"
    };
    grid.querySelectorAll("[data-inspect-slot]").forEach(el => {
      const activateSlot = () => {
        const k = el.dataset.inspectSlot;
        if (BUILD_SLOT_FOR_UI[k]) selectedBuildSlot = BUILD_SLOT_FOR_UI[k];
        const eqItem = getEffectiveGearSlot(k);
        if (!eqItem) {
          const tgtSlotItem = findTargetItemForUiSlot(k);
          if (tgtSlotItem) {
            selectedPaperdollSlot = k;
            state.lastEvaluated = null;
            renderCraftingNotesPane();
            renderGear();
            return;
          }
          const lbl = (slotMeta[k] && slotMeta[k].label) || k;
          const pasteDetails = document.getElementById("manualItemPaste") && document.getElementById("manualItemPaste").closest("details");
          if (pasteDetails) pasteDetails.open = true;
          const ta = document.getElementById("manualItemPaste");
          if (ta) ta.focus();
          showToast(`${lbl} is empty — press F6 + Ctrl+C in PoE 2 or paste item text below`);
          renderCraftingNotesPane();
          return;
        }
        selectedPaperdollSlot = k;
        pobInspectorSlotIdx = 0;
        pobInspectorUseFair = false;
        const clone = { ...eqItem, _equippedSlotKey: k };
        if (!clone.headline) clone.headline = `${eqItem._fromPobImport ? "PoB2 " : "Equipped "}${slotMeta[k] ? slotMeta[k].label : k}`;
        clone.verdictColor = "var(--gold-bright)";
        state.lastEvaluated = clone;
        fetchSlotWeightsForInspector(k);
        if (!clone.pobMatchedMods && clone.raw) fetchPobCompareAsync(clone, false);
        renderGear();
      };
      el.onclick = activateSlot;
      el.onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); activateSlot(); } };
    });

    // Split 3-Tab Item Inspector: Compare | Price Check | Crafting Notes
    const inspTab = ["compare", "price", "craft"].includes(state.inspectorTab) ? state.inspectorTab : "compare";
    const tabBar = document.getElementById("inspTabBar");
    if (tabBar) {
      tabBar.querySelectorAll("[data-insp-tab]").forEach(b => {
        const on = b.dataset.inspTab === inspTab;
        b.classList.toggle("active", on);
        b.setAttribute("aria-selected", String(on));
      });
    }
    const box = document.getElementById("gearEvalResult");
    const craftPane = document.getElementById("inspCraftPane");
    renderCraftingNotesPane();
    if (inspTab === "craft") {
      if (box) box.style.display = "none";
      if (craftPane) craftPane.style.display = "block";
      renderCraftLabPane();
      return;
    }
    if (craftPane) craftPane.style.display = "none";
    if (box) box.style.display = "block";

    const buildTargetBlueprintHtml = (slotKey) => {
      const tgtItem = slotKey ? findTargetItemForUiSlot(slotKey) : null;
      if (!tgtItem) return { html: "", tgtItem: null };
      const slotLbl = (slotMeta[slotKey] && slotMeta[slotKey].label) || toPobSlotName(slotKey) || slotKey;
      const rarUp = String(tgtItem.rarity || "RARE").toUpperCase();
      const rarPillCls = rarUp === "UNIQUE" || rarUp === "RELIC" ? "pill-rar-unique" : (rarUp === "MAGIC" ? "pill-rar-magic" : (rarUp === "NORMAL" ? "" : "pill-rar-rare"));
      const rarTitleCls = rarUp === "UNIQUE" || rarUp === "RELIC" ? "rar-unique" : (rarUp === "MAGIC" ? "rar-magic" : "rar-rare");
      const isAmuletSlot = /amulet/i.test(slotKey) || /amulet/i.test(tgtItem.slotName || "");
      const bpAnoint = isAmuletSlot ? (tgtItem.anoint || gearIntel.targetAnoint || "") : (tgtItem.anoint || "");
      const bpAnointNode = bpAnoint ? lookupAnointNodeByName(bpAnoint) : null;
      const bpOilsHtml = (bpAnointNode && bpAnointNode.recipe.length) ? bpAnointNode.recipe.slice(0, 3).map(renderEmotionChipHtml).join("") : "";
      const runesHtml = (Array.isArray(tgtItem.runes) && tgtItem.runes.length)
        ? `<div class="target-bp-submeta"><span class="dim">Runes:</span>${tgtItem.runes.map(r => `<span class="pill pill-amber pill-xs">${escHtml(r)}</span>`).join("")}</div>`
        : "";
      const anointRowHtml = bpAnoint
        ? `<div class="target-bp-submeta"><span class="dim">Target Anoint:</span><b style="color:var(--gold-bright);">${escHtml(bpAnoint)}</b>${bpOilsHtml ? `<span class="omen-emotion-chips" style="display:inline-flex;gap:4px;flex-wrap:wrap;">${bpOilsHtml}</span>` : ""}</div>`
        : "";
      const modsHtml = (Array.isArray(tgtItem.keyMods) && tgtItem.keyMods.length)
        ? `<div class="target-bp-mods">${tgtItem.keyMods.slice(0, 7).map(m => `<div>${escHtml(m)}</div>`).join("")}</div>`
        : "";
      const bpArtUrl = resolveRealItemArtUrl(tgtItem.title, tgtItem.baseName || "", tgtItem.iconUrl || "");
      const html = `
        <div class="target-blueprint-card">
          <div class="target-bp-hdr">
            <span class="target-bp-kicker">Target Gear Blueprint · ${escHtml(slotLbl)}</span>
            <div style="display:flex;align-items:center;gap:5px;">
              <span class="pill ${rarPillCls} pill-xs">${escHtml(rarUp)}</span>
              ${gearIntel.sourceLabel ? `<span class="dim" style="font-size:10.5px;">${escHtml(gearIntel.sourceLabel)}</span>` : ""}
            </div>
          </div>
          <div class="target-bp-head-row">
            ${renderArtThumbFrame(bpArtUrl, "is-md")}
            <div style="min-width:0;flex:1;">
              <div class="target-bp-title ${rarTitleCls}">${escHtml(tgtItem.title)}</div>
              ${tgtItem.baseName && tgtItem.baseName.toLowerCase() !== tgtItem.title.toLowerCase() ? `<div class="target-bp-base">${escHtml(tgtItem.baseName)}${tgtItem.itemType ? ` · ${escHtml(tgtItem.itemType)}` : ""}</div>` : (tgtItem.itemType ? `<div class="target-bp-base">${escHtml(tgtItem.itemType)}</div>` : "")}
            </div>
          </div>
          ${anointRowHtml}
          ${runesHtml}
          ${modsHtml}
          <div class="target-bp-actions">
            ${tgtItem.raw ? `<button id="compareTargetSlotBtn" type="button" class="btn btn-sm btn-brass">Compare Target vs Mine</button>` : ""}
            <button id="shopTargetSlotBtn" type="button" class="btn btn-sm btn-green">Shop Target Slot</button>
          </div>
        </div>
      `;
      return { html, tgtItem };
    };

    const wireTargetBlueprintButtons = (tgtItem, slotKey) => {
      if (!tgtItem) return;
      const cmpBtn = document.getElementById("compareTargetSlotBtn");
      if (cmpBtn && tgtItem.raw) {
        cmpBtn.onclick = () => {
          state.inspectorTab = "compare";
          evaluateItemText(tgtItem.raw, tgtItem.slotName || slotKey || null);
        };
      }
      const shopBtn = document.getElementById("shopTargetSlotBtn");
      if (shopBtn) {
        shopBtn.onclick = () => shopTargetItem(tgtItem, slotKey);
      }
    };

    // Empty Paperdoll slot selected that has a Target Gear Blueprint -> show Blueprint directly!
    if (selectedPaperdollSlot && !getEffectiveGearSlot(selectedPaperdollSlot) && !state.lastEvaluated) {
      const bpOnly = buildTargetBlueprintHtml(selectedPaperdollSlot);
      if (bpOnly.tgtItem) {
        const emptySlotLbl = (slotMeta[selectedPaperdollSlot] && slotMeta[selectedPaperdollSlot].label) || selectedPaperdollSlot;
        box.innerHTML = `
          <div class="subbox muted" style="font-size:11.5px;margin-bottom:8px;">
            <b>${escHtml(emptySlotLbl)}</b> is currently empty — press <b>F6 + Ctrl+C</b> in PoE 2 to scan your item, or compare / shop the Target Blueprint below.
          </div>
          ${bpOnly.html}
        `;
        wireTargetBlueprintButtons(bpOnly.tgtItem, selectedPaperdollSlot);
        return;
      }
    }

    const item = state.lastEvaluated || effGear.Weapon || Object.values(effGear)[0];
    if (!item) {
      box.innerHTML = `<div class="subbox muted" style="text-align:center;padding:24px 16px;">
        Hover any item, gem, or waystone in Path of Exile 2 and press <b style="color:var(--gold-bright);">Ctrl+D</b> (in-game popup) or <b style="color:var(--gold-bright);">Ctrl+Alt+C</b> for exact Prefix/Suffix tiers, PoB2 DPS %, live Exalted/Divine price, and Trade 2 search — or click any equipped slot on the left.
      </div>`;
      return;
    }
    const matchedEqEntry = Object.entries(effGear).find(([, eq]) => eq && eq.raw && item.raw && eq.raw === item.raw);
    const isAlreadyEq = !!matchedEqEntry;
    const eqSlotKey = item._equippedSlotKey || (matchedEqEntry ? matchedEqEntry[0] : null);
    const cmpAllowsOffhand = Boolean(item.pobCompare && Array.isArray(item.pobCompare.allSlots) && item.pobCompare.allSlots.some(s => s && s.slotName === "Weapon 2"));

    const rarLow = (item.rarity || "rare").toLowerCase();
    const rarCls = (rarLow === "unique" || rarLow === "relic") ? "rarity-unique" : (rarLow === "magic" ? "rarity-magic" : (rarLow === "normal" ? "rarity-normal" : "rarity-rare"));

    const itemModKey = item.raw || item.displayName || "";
    if (itemModKey !== pobInspectorModItemKey) {
      pobInspectorModItemKey = itemModKey;
      pobInspectorCheckedMap = new Map();
      pobInspectorEqCheckedMap = new Map();
      pobInspectorPseudoCheckedMap = new Map();
      pobInspectorExactBase = false;
      const initCmp = item.pobCompare;
      const initBest = initCmp && initCmp.best;
      const initFc = (initCmp && initCmp.fairCompare && initBest && initCmp.fairCompare.slotName === initBest.slotName && initCmp.fairCompare.delta)
        ? initCmp.fairCompare : null;
      const initFairIsWeapon = /^Weapon/i.test((initFc && initFc.slotName) || "");
      pobInspectorUseFair = Boolean(
        initFc &&
        /UPGRADE/i.test(initFc.delta.verdict || "") &&
        (initFc.delta.compositeScore || 0) >= 0 &&
        (!initFairIsWeapon || (initFc.delta.clearDpsPct || 0) >= 0) && (
          !/UPGRADE/i.test(initBest.verdict || "") ||
          (initFc.delta.clearDpsPct - (initBest.clearDpsPct || 0)) >= 5 ||
          (initFc.delta.ehpPct - (initBest.ehpPct || 0)) >= 5
        )
      );
      pobInspectorLiveListings = null;
      pobInspectorListingsLoading = false;
    }

    const buildDeltaWarnings = (deltaObj) => {
      if (!deltaObj) return [];
      const list = Array.isArray(deltaObj.warnings)
        ? deltaObj.warnings.filter(w => !/not simulated by pob2|unparsed mod/i.test(String(w || "")))
        : [];
      const hasLike = (re) => list.some(w => re.test(String(w || "")));
      if (deltaObj.hasLevelBlocker && !hasLike(/level|lvl/i)) list.push("Character level is too low to equip this item");
      if (deltaObj.hasAttrBlocker && !hasLike(/str|dex|int|attribute|requirement/i)) list.push("Insufficient Attributes (STR/DEX/INT) to equip");
      if (deltaObj.hasSpiritBlocker && !hasLike(/spirit/i)) list.push("Spirit overcap — persistent buff would be disabled");
      if (deltaObj.disablesMainSkill && !hasLike(/main skill|disable/i)) list.push("Weapon type incompatible with your active main skill");
      if (deltaObj.unequipsOffhand && !hasLike(/offhand|weapon 2|2h/i)) list.push("Two-handed weapon unequips your current Offhand");
      if (deltaObj.breaksResistCap && !hasLike(/resist|cap/i)) list.push("Swap drops an elemental resistance below cap");
      return list;
    };

    // Real PoB2 Delta Chips & Dynamic Verdict Headline (tracks active selectedSlotIdx + useFair!)
    let pobDeltaHtml = "";
    let displayedHeadline = item.headline || item.displayName;
    let displayedVerdictColor = item.verdictColor || "var(--gold-bright)";
    let displayedBlockedPill = "";
    let activeDeltaObj = null;
    let activeDeltaSlots = [];
    let activeDeltaIsBlocked = false;
    let activeBlockedReason = "";
    const cmp = item.pobCompare;
    if (cmp && (cmp.best || (cmp.allSlots && cmp.allSlots.length))) {
      const slots = cmp.allSlots && cmp.allSlots.length ? cmp.allSlots : [cmp.best];
      activeDeltaSlots = slots;
      if (pobInspectorSlotIdx >= slots.length) pobInspectorSlotIdx = 0;
      const rawDelta = slots[pobInspectorSlotIdx] || cmp.best;
      const fc = cmp.fairCompare && rawDelta && cmp.fairCompare.slotName === rawDelta.slotName ? cmp.fairCompare : null;
      const usingFair = Boolean(fc && pobInspectorUseFair && fc.delta);
      const d = usingFair ? fc.delta : rawDelta;
      activeDeltaObj = d || null;
      if (d) {
        const verdictUp = String(d.verdict || "").toUpperCase();
        const isBlocked = verdictUp === "BLOCKED";
        const isDowngrade = verdictUp === "DOWNGRADE";
        const isBuffItem = Boolean(d.isBuffItem) || verdictUp === "ACTIVE_BUFF" || verdictUp === "UTILITY";
        const warningsList = buildDeltaWarnings(d);
        activeDeltaIsBlocked = isBlocked;
        activeBlockedReason = warningsList.join(" · ") || "Equip blocked — check requirements or build warnings";

        // Dynamically compute headline & verdict color from active (selectedSlotIdx, useFair) evaluation!
        if (!isAlreadyEq) {
          if (isBlocked) {
            displayedHeadline = `BLOCKED → ${d.slotName}`;
            displayedVerdictColor = "#f87171";
            displayedBlockedPill = `<span class="pill pill-red pill-xs" style="margin-left:6px;vertical-align:middle;">BLOCKED</span>`;
          } else if (isBuffItem && !isDowngrade) {
            // Never overwrite Flask / Charm roll hints with 0.0% SIDEGRADE!
            const isFlaskCharmHint = /flask|charm/i.test(item.itemClass || "") && item.headline && !/calculating pob2|sidegrade|blocked|downgrade/i.test(item.headline);
            if (!isFlaskCharmHint) {
              displayedHeadline = `${verdictUp === "UTILITY" ? "UTILITY" : "ACTIVE BUFF"} → ${d.slotName}`;
              displayedVerdictColor = pobVerdictColor(verdictUp === "SIDEGRADE" ? "ACTIVE_BUFF" : d.verdict);
            }
          } else {
            const potPartsH = [];
            if (usingFair && fc.addedQuality > 0) potPartsH.push(`+${fc.simulatedQuality}% Q`);
            if (usingFair && Array.isArray(fc.addedRunes) && fc.addedRunes.length) potPartsH.push(`${fc.simulatedSockets}× Runes`);
            const vLbl = (usingFair && !/UPGRADE/i.test(rawDelta.verdict || "") && /UPGRADE/i.test(d.verdict || ""))
              ? "POTENTIAL UPGRADE"
              : String(d.verdict || "INSPECTED").replace(/_/g, " ");
            const bitsH = [];
            if (Math.abs(d.clearDpsPct || 0) >= 0.05) bitsH.push(`${fmtPobPct(d.clearDpsPct)} DPS`);
            if (Math.abs(d.ehpPct || 0) >= 0.05) bitsH.push(`${fmtPobPct(d.ehpPct)} eHP`);
            displayedHeadline = `${vLbl}${bitsH.length ? ` · ${bitsH.join(" · ")}` : ""}${potPartsH.length ? ` (${potPartsH.join(" + ")})` : ""} → ${d.slotName}`;
            displayedVerdictColor = pobVerdictColor(d.verdict);
          }
        }

        const chips = [];
        if (Math.abs(d.clearDpsPct || 0) >= 0.05) chips.push({ txt: `${fmtPobPct(d.clearDpsPct)} Clear DPS`, cls: d.clearDpsPct > 0 ? "pos" : "neg" });
        if (d.bossDpsPct != null && Math.abs(d.bossDpsPct) >= 0.05) chips.push({ txt: `${fmtPobPct(d.bossDpsPct)} Boss DPS`, cls: d.bossDpsPct > 0 ? "pos" : "neg" });
        if (Math.abs(d.ehpPct || 0) >= 0.05) chips.push({ txt: `${fmtPobPct(d.ehpPct)} eHP`, cls: d.ehpPct > 0 ? "pos" : "neg" });
        if (Math.abs(d.worstMaxHitDelta || 0) >= 1) chips.push({ txt: `${fmtPobInt(d.worstMaxHitDelta)} ${d.newWorstMaxHitType} Max Hit`, cls: d.worstMaxHitDelta > 0 ? "pos" : "neg" });
        if (d.lifeDelta) chips.push({ txt: `${fmtPobInt(d.lifeDelta)} Life`, cls: d.lifeDelta > 0 ? "pos" : "neg" });
        if (d.esDelta) chips.push({ txt: `${fmtPobInt(d.esDelta)} ES`, cls: d.esDelta > 0 ? "pos" : "neg" });
        if (d.manaDelta && Math.abs(d.manaDelta) >= 15) chips.push({ txt: `${fmtPobInt(d.manaDelta)} Mana`, cls: d.manaDelta > 0 ? "pos" : "neg" });
        if (d.manaSustainNetDelta && Math.abs(d.manaSustainNetDelta) >= 1.5) chips.push({ txt: `${d.manaSustainNetDelta >= 0 ? "+" : ""}${Number(d.manaSustainNetDelta).toFixed(1)}/s Mana`, cls: d.manaSustainNetDelta > 0 ? "pos" : "neg" });
        if (d.fireResDelta) chips.push({ txt: `${fmtPobInt(d.fireResDelta)}% Fire`, cls: d.fireResDelta > 0 ? "pos" : "neg" });
        if (d.coldResDelta) chips.push({ txt: `${fmtPobInt(d.coldResDelta)}% Cold`, cls: d.coldResDelta > 0 ? "pos" : "neg" });
        if (d.lightResDelta) chips.push({ txt: `${fmtPobInt(d.lightResDelta)}% Light`, cls: d.lightResDelta > 0 ? "pos" : "neg" });
        if (d.chaosResDelta) chips.push({ txt: `${fmtPobInt(d.chaosResDelta)}% Chaos`, cls: d.chaosResDelta > 0 ? "pos" : "neg" });
        if (d.spiritDelta) chips.push({ txt: `${fmtPobInt(d.spiritDelta)} Spirit`, cls: d.spiritDelta > 0 ? "pos" : "neg" });
        if (d.spiritUnreservedDelta && d.spiritUnreservedDelta !== d.spiritDelta) chips.push({ txt: `${fmtPobInt(d.spiritUnreservedDelta)} Free Spirit`, cls: d.spiritUnreservedDelta > 0 ? "pos" : "neg" });
        if (d.blockChanceDelta && Math.abs(d.blockChanceDelta) >= 0.5) chips.push({ txt: `${fmtPobInt(d.blockChanceDelta)}% Block`, cls: d.blockChanceDelta > 0 ? "pos" : "neg" });
        if (d.armourDelta && Math.abs(d.armourDelta) >= 25) chips.push({ txt: `${fmtPobInt(d.armourDelta)} Armour`, cls: d.armourDelta > 0 ? "pos" : "neg" });
        if (d.evasionDelta && Math.abs(d.evasionDelta) >= 25) chips.push({ txt: `${fmtPobInt(d.evasionDelta)} Evasion`, cls: d.evasionDelta > 0 ? "pos" : "neg" });
        if (d.deflectChanceDelta && Math.abs(d.deflectChanceDelta) >= 0.5) chips.push({ txt: `${fmtPobInt(d.deflectChanceDelta)}% Deflect`, cls: d.deflectChanceDelta > 0 ? "pos" : "neg" });
        if (Math.abs(d.moveSpeedDeltaPct || 0) >= 0.5) chips.push({ txt: `${fmtPobInt(d.moveSpeedDeltaPct)}% MS`, cls: d.moveSpeedDeltaPct > 0 ? "pos" : "neg" });
        if (d.hasAttrBlocker || Math.abs(d.strDelta || 0) >= 15) { if (d.strDelta) chips.push({ txt: `${fmtPobInt(d.strDelta)} STR`, cls: d.strDelta > 0 ? "pos" : "neg" }); }
        if (d.hasAttrBlocker || Math.abs(d.dexDelta || 0) >= 15) { if (d.dexDelta) chips.push({ txt: `${fmtPobInt(d.dexDelta)} DEX`, cls: d.dexDelta > 0 ? "pos" : "neg" }); }
        if (d.hasAttrBlocker || Math.abs(d.intDelta || 0) >= 15) { if (d.intDelta) chips.push({ txt: `${fmtPobInt(d.intDelta)} INT`, cls: d.intDelta > 0 ? "pos" : "neg" }); }
        if (!chips.length && !isAlreadyEq) {
          chips.push(isBuffItem ? { txt: "Active on Use (Flask / Charm)", cls: "cyan" } : { txt: "0.0% Exact Delta (Identical)", cls: "" });
        }

        const unparsedCnt = Math.max(Number(d.unparsedModCount || 0), Number((cmp.parsedItem && cmp.parsedItem.unparsedModCount) || 0));

        const warnHtml = warningsList.length
          ? `<div class="pob-warn-box">${warningsList.map(w => `<div>${ico("warn")} ${escHtml(w)}</div>`).join("")}</div>`
          : "";
        const unparsedNames = Array.isArray(cmp.parsedItem && cmp.parsedItem.modLines)
          ? cmp.parsedItem.modLines
              .filter(m => m && m.parsed === false && m.line && !/^\s*(Grants Skill:|Allocates\b|Corrupted|Mirrored|Unidentified)/i.test(m.line))
              .map(m => String(m.line).trim())
              .filter(Boolean)
          : [];
        const unparsedDetail = unparsedNames.length
          ? `Not simulated by PoB2: ${unparsedNames.slice(0, 2).map(s => `"${s}"`).join("; ")}${unparsedNames.length > 2 ? ` (+${unparsedNames.length - 2} more)` : ""} — verify manually`
          : `${unparsedCnt} unparsed mod${unparsedCnt === 1 ? "" : "s"} — verify manually`;
        const unparsedHtml = unparsedCnt > 0
          ? `<div class="pob-caution-box">${ico("warn")} <span>${escHtml(unparsedDetail)}</span></div>`
          : "";
        const fairPotParts = [];
        if (fc && fc.addedQuality > 0) fairPotParts.push(`+${fc.simulatedQuality}% Q`);
        if (fc && Array.isArray(fc.addedRunes) && fc.addedRunes.length) fairPotParts.push(`${fc.simulatedSockets}× Runes`);
        const fairPotLbl = fairPotParts.join(" + ") || "Upgraded";
        const fairRuneDesc = (fc && Array.isArray(fc.addedRunes) && fc.addedRunes.length) ? ` (${fc.addedRunes.join(" + ")})` : "";
        const fairHtml = fc && !isAlreadyEq && !isBuffItem
          ? `<div class="pob-fair-banner">
              <div>
                <b style="color:var(--sage-bright);">Fair Potential (${escHtml(fairPotLbl)}):</b>
                <span class="muted">Raw ${fmtPobPct(rawDelta.clearDpsPct)} DPS → Upgraded${escHtml(fairRuneDesc)}: <b style="color:${fc.delta.clearDpsPct >= 0 ? "var(--sage-bright)" : "var(--crimson-bright)"};">${fmtPobPct(fc.delta.clearDpsPct)} DPS</b> / ${fmtPobPct(fc.delta.ehpPct)} eHP</span>
              </div>
              <button id="toggleInspFairBtn" type="button" class="btn btn-sm ${pobInspectorUseFair ? "btn-green" : ""}">${pobInspectorUseFair ? "View Raw" : "View Potential"}</button>
            </div>`
          : "";

        const swHtml = !isAlreadyEq && slots.length > 1
          ? `<div class="pob-slot-switch">${slots.map((s, idx) => `<button type="button" class="btn btn-sm ${idx === pobInspectorSlotIdx ? "btn-brass" : "btn-ghost"}" data-insp-slot-idx="${idx}">${escHtml(s.slotName)}</button>`).join("")}</div>`
          : "";
        if (swHtml || warnHtml || unparsedHtml || fairHtml || chips.length) {
          pobDeltaHtml = `
            ${swHtml}
            ${warnHtml}
            ${unparsedHtml}
            ${fairHtml}
            ${chips.length ? `<div class="pob-delta-grid">${chips.map(c => `<span class="pob-delta-chip ${c.cls}">${escHtml(c.txt)}</span>`).join("")}</div>` : ""}
          `;
        }
      }
    }

    const getTargetBlockInfo = (targetKey) => {
      const pobSlotName = toPobSlotName(targetKey);
      let slotDelta = null;
      if (activeDeltaObj && activeDeltaObj.slotName === pobSlotName) {
        slotDelta = activeDeltaObj;
      } else if (activeDeltaSlots.length) {
        slotDelta = activeDeltaSlots.find(s => s && s.slotName === pobSlotName) || null;
      }
      if (slotDelta) {
        const blocked = String(slotDelta.verdict || "").toUpperCase() === "BLOCKED";
        if (!blocked) return { blocked: false, reason: "" };
        const w = buildDeltaWarnings(slotDelta);
        return { blocked: true, reason: w.join(" · ") || "Equip blocked — check requirements or build warnings" };
      }
      return {
        blocked: activeDeltaIsBlocked,
        reason: activeBlockedReason || "Equip blocked — check requirements or build warnings"
      };
    };
    const renderEqBtn = (targetKey, label, isPrimary = false, equipPrefix = true) => {
      const blk = getTargetBlockInfo(targetKey);
      if (blk.blocked) {
        return `<button class="btn btn-sm btn-red eq-target-btn" data-eq-target="${escHtml(targetKey)}" type="button" disabled style="opacity:0.78;" title="${escHtml(blk.reason)}">BLOCKED — ${escHtml(label)}</button>`;
      }
      return `<button class="btn btn-sm ${isPrimary ? "btn-green " : ""}eq-target-btn" data-eq-target="${escHtml(targetKey)}" type="button">${equipPrefix ? "Equip " : ""}${escHtml(label)}</button>`;
    };

    let eqBtns = "";
    if (!isAlreadyEq) {
      if (item.slot === "Ring") {
        eqBtns = `${renderEqBtn("Ring1", "Ring 1", true)} ${renderEqBtn("Ring2", "Ring 2", false)}${hasRing3 ? ` ${renderEqBtn("Ring3", "Ring 3", false)}` : ""}`;
      } else if (item.slot === "OneHandWeapon") {
        eqBtns = `${renderEqBtn("Weapon", "Main Hand", true)}${cmpAllowsOffhand ? ` ${renderEqBtn("Weapon2", "Offhand", false)}` : ""}`;
      } else if (item.slot === "Weapon" && cmpAllowsOffhand) {
        eqBtns = `${renderEqBtn("Weapon", "Main Hand", true)} ${renderEqBtn("Weapon2", "Offhand", false)}`;
      } else if (item.isCarvedGem) {
        eqBtns = `<button id="syncInspGemBtn" class="btn btn-sm btn-green" type="button">Sync to PoB2 Skills</button>`;
      } else if (item.slot === "Flask") {
        eqBtns = `${renderEqBtn("Flask1", "Flask 1", true)} ${renderEqBtn("Flask2", "Flask 2", false)}`;
      } else if (item.slot === "Charm" || item.slot === "Charms") {
        eqBtns = allCharmSlotKeys.map((ck, ci) => renderEqBtn(ck, `Charm ${ci + 1}`, ci === 0, false)).join(" ");
      } else if (item.slot === "Jewel") {
        if (jewelSlotKeys.length > 0 && jewelSlotKeys.length <= 3) {
          eqBtns = jewelSlotKeys.map((jk, ji) => renderEqBtn(jk, `Jewel ${ji + 1}`, ji === 0)).join(" ");
        } else if (jewelSlotKeys.length > 3) {
          const jBtnHtml = activeDeltaIsBlocked
            ? `<button id="equipJewelSelBtn" class="btn btn-sm btn-red" type="button" disabled style="opacity:0.78;" title="${escHtml(activeBlockedReason || "Equip blocked — check requirements or build warnings")}">BLOCKED — Jewel</button>`
            : `<button id="equipJewelSelBtn" class="btn btn-sm btn-green" type="button">Equip Jewel</button>`;
          eqBtns = `<select id="jewelTargetSel" class="pob-cfg-select" aria-label="Choose jewel socket">${jewelSlotKeys.map((jk, ji) => `<option value="${escHtml(jk)}">Jewel ${ji + 1}</option>`).join("")}</select> ${jBtnHtml}`;
        } else {
          eqBtns = `<span class="dim" style="font-size:11px;">Allocate a Jewel Socket on your Passive Tree to equip</span>`;
        }
      } else if (item.slot) {
        const lbl = (slotMeta[item.slot] && slotMeta[item.slot].label) || item.slot;
        eqBtns = renderEqBtn(item.slot, lbl, true);
      }
    } else {
      eqBtns = `<span class="pill ${matchedEqEntry[1] && matchedEqEntry[1]._fromPobImport && !state.equippedGear[matchedEqEntry[0]] ? "pill-blue" : "pill-green"} pill-xs">${matchedEqEntry[1] && matchedEqEntry[1]._fromPobImport && !state.equippedGear[matchedEqEntry[0]] ? "PoB2 Build" : "Equipped"}</span>`;
    }
    if (item.isShadowLoot) {
      eqBtns += ` <button id="copyCoopPingBtn" class="btn btn-sm" type="button">Party Ping</button>`;
    }

    // Real PoB2 Marginal Weights & Single Weighted Upgrade CTA (Compare tab only — zero duplicate CTAs!)
    let swapImpactBox = "";
    if (eqSlotKey && !isUtilitySlot(eqSlotKey)) {
      const pobSlot = toPobSlotName(eqSlotKey);
      const mode = state.advisorMode || "balanced";
      const budgetKey = state.tradeBudget || "15ex";
      const cacheKey = `${pobEngineStatus.stateHash || "init"}|${pobSlot}|${mode}|${budgetKey}`;
      const swData = pobSlotWeightsCache[cacheKey];
      const advEntry = getAdvisorSlotEntry(eqSlotKey);
      const slotLbl = (slotMeta[eqSlotKey] && slotMeta[eqSlotKey].label) || eqSlotKey;
      const weights = (swData && swData.weights && swData.weights.weights) || (advEntry && advEntry.topMods) || [];
      const tradeUrl = (swData && swData.tradeQuery && swData.tradeQuery.url) || (advEntry && advEntry.tradeUrl) || "";
      const contribTxt = (swData && swData.weights)
        ? `Slot adds +${Math.max(0, -swData.weights.blankDeltaDpsPct).toFixed(1)}% DPS / +${Math.max(0, -swData.weights.blankDeltaEhpPct).toFixed(1)}% eHP`
        : (advEntry ? `Slot adds +${advEntry.currentDpsContributionPct.toFixed(1)}% DPS / +${advEntry.currentEhpContributionPct.toFixed(1)}% eHP` : "Computing PoB2 slot weights…");
      const chips = weights.slice(0, 6).map(w => {
        const short = String(w.text || "").replace("#% increased ", "+% ").replace("#% to ", "+% ").replace("Adds # to # ", "+Flat ").replace("# to maximum ", "+");
        return `<span class="adv-chip">${escHtml(short)} (${fmtPobPct(w.totalGainPct)})</span>`;
      }).join("");
      swapImpactBox = `
        <div class="inspector-swap-box">
          <div class="inspector-swap-hdr">
            <span class="inspector-swap-lbl">POB2 MARGINAL WEIGHTS (${escHtml(slotLbl.toUpperCase())})</span>
            <span class="dim num" style="font-size:11px;">${escHtml(contribTxt)}</span>
          </div>
          ${chips ? `<div class="advisor-weights">${chips}</div>` : ""}
          ${tradeUrl ? `<a href="${escHtml(tradeUrl)}" target="_blank" rel="noopener" class="btn btn-brass poe-trade-cta" style="text-decoration:none;text-align:center;">FIND WEIGHTED ${escHtml(slotLbl.toUpperCase())} UPGRADE (${escHtml(parseBudgetSpec(budgetKey).label)}) ↗</a>` : ""}
        </div>
      `;
    }

    let advancedTiersHtml = "";
    if (item.hasAdvancedTiers && Array.isArray(item.parsedMods) && item.parsedMods.length) {
      const openParts = [];
      if (item.openPrefixes > 0) openParts.push(`${item.openPrefixes} Open Prefix${item.openPrefixes > 1 ? "es" : ""}`);
      if (item.openSuffixes > 0) openParts.push(`${item.openSuffixes} Open Suffix${item.openSuffixes > 1 ? "es" : ""}`);
      advancedTiersHtml = `
        <div class="affix-summary-row">
          <span class="pill pill-xs num">${item.prefixCount}P / ${item.suffixCount}S</span>
          ${openParts.length ? `<span class="pill pill-green pill-xs">${escHtml(openParts.join(" · "))}</span>` : `<span class="pill pill-xs">Full Affixes</span>`}
          ${item.parsedMods.map(pm => {
            const tCls = pm.tier === 1 ? "tier-t1" : (pm.tier === 2 ? "tier-t2" : "");
            return `<span class="tier-tag ${tCls}" title="${escHtml(pm.name)}: ${escHtml(pm.text)}">${pm.kind[0]}${pm.tier ? ` T${pm.tier}` : ""} ${escHtml(pm.name)}</span>`;
          }).join("")}
        </div>
      `;
    }

    // Price Check Tab content (cleanly isolated from Compare tab — zero duplicate Trade 2 CTA buttons!)
    let affixBlock = "";
    const matchedMods = Array.isArray(item.pobMatchedMods) ? item.pobMatchedMods : [];
    const pseudoMods = Array.isArray(item.pobPseudoMods) ? item.pobPseudoMods : [];
    const eqDefaults = Array.isArray(item.pobEquipmentDefaults) ? item.pobEquipmentDefaults : [];
    const hasAffixTradeBtn = matchedMods.length > 0 || eqDefaults.length > 0 || pseudoMods.length > 0;
    const priceRow = item.price ? `<div class="poe-price-bar">
      <span style="display:inline-flex;align-items:center;gap:6px;">${icons.coin || ""}<b>${escHtml(item.price.label)}</b> <span class="dim" style="font-size:11px;">(${escHtml(item.price.league)})</span></span>
      ${(inspTab === "price" && !hasAffixTradeBtn && (item.pobDefaultTradeUrl || item.price.tradeUrl)) ? `<a href="${escHtml(item.pobDefaultTradeUrl || item.price.tradeUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass" style="text-decoration:none;">Trade 2 ↗</a>` : ""}
    </div>` : "";
    if (inspTab === "price") {
      if (hasAffixTradeBtn) {
        const boundFor = (m) => {
          if (pobInspectorRangeMode === "any") return { min: null, max: null, lbl: "Any" };
          if (m.boundIsMax) {
            const mx = pobInspectorRangeMode === "exact" ? m.maxExact : (m.maxRelaxed != null ? m.maxRelaxed : m.maxExact);
            return { min: null, max: mx, lbl: mx != null ? `≤${mx}` : "" };
          }
          const mn = pobInspectorRangeMode === "exact" ? m.minExact : (m.minRelaxed != null ? m.minRelaxed : m.minExact);
          return { min: mn, max: null, lbl: mn != null ? `≥${mn}` : "" };
        };
        const eqBoundFor = (d) => pobInspectorRangeMode === "any" ? null : (pobInspectorRangeMode === "exact" ? d.minExact : d.minRelaxed);
        const isUnique = rarLow === "unique" || rarLow === "relic";

        const eqPillsHtml = eqDefaults.length ? `
          <div class="eq-filter-pills">
            ${eqDefaults.map((ed, idx) => {
              const isChk = pobInspectorEqCheckedMap.has(ed.key) ? pobInspectorEqCheckedMap.get(ed.key) : !!ed.defaultChecked;
              const bv = eqBoundFor(ed);
              return `<label class="eq-filter-pill ${isChk ? "checked" : ""}">
                <input type="checkbox" class="eq-filter-chk" data-eqkey="${escHtml(ed.key)}" data-eqidx="${idx}" ${isChk ? "checked" : ""} />
                <span>${escHtml(ed.label)}</span>
                ${bv != null ? `<span class="num" style="color:var(--gold);">≥${bv}</span>` : ""}
              </label>`;
            }).join("")}
          </div>
        ` : "";

        const pseudoRowsHtml = pseudoMods.map((pm, idx) => {
          const b = boundFor(pm);
          const isChk = pobInspectorPseudoCheckedMap.has(idx) ? pobInspectorPseudoCheckedMap.get(idx) : (!isUnique && !!pm.defaultChecked);
          return `<label class="mod-check-row pseudo-row">
            <input type="checkbox" class="pseudo-trade-chk" data-pidx="${idx}" ${isChk ? "checked" : ""} />
            <span class="affix-kind" style="color:#9ab9ee;">PSE</span>
            <span style="flex:1;min-width:0;color:var(--text);">${escHtml(pm.rawLine)}</span>
            ${b.lbl ? `<span class="dim num" style="font-size:10.5px;color:#9ab9ee;">${escHtml(b.lbl)}</span>` : ""}
          </label>`;
        }).join("");

        let listingsHtml = "";
        if (pobInspectorListingsLoading) {
          listingsHtml = `<div class="live-listings-box muted">Querying public PoE 2 Trade 2 listings (rate-limit safe)…</div>`;
        } else if (pobInspectorLiveListings) {
          const lr = pobInspectorLiveListings;
          if (!lr.ok) {
            listingsHtml = `<div class="live-listings-box" style="border-color:var(--crimson);color:var(--crimson-bright);">${escHtml(lr.error || "Live listings unavailable")}</div>`;
          } else if (!lr.listings || !lr.listings.length) {
            const emptyMsg = lr.error
              ? `<span style="color:var(--crimson-bright);">${ico("warn")} ${escHtml(lr.error)}</span>`
              : `0 exact matches (${lr.total} total) — relax filters or uncheck a mod.`;
            listingsHtml = `<div class="live-listings-box muted" ${lr.error ? 'style="border-color:var(--crimson);"' : ""}>${emptyMsg} ${lr.tradeUrl ? `<a href="${escHtml(lr.tradeUrl)}" target="_blank" rel="noopener" style="color:var(--gold-bright);">Open Trade 2 ↗</a>` : ""}</div>`;
          } else {
            listingsHtml = `<div class="live-listings-box">
              <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
                <span><b style="color:var(--gold-bright);">Floor ${escHtml(lr.minPriceDisplay || "—")}</b> · Median <b>${escHtml(lr.medianPriceDisplay || "—")}</b> <span class="dim">(${lr.total} matches${lr.cached ? ", cached" : ""})</span></span>
                ${lr.tradeUrl ? `<a href="${escHtml(lr.tradeUrl)}" target="_blank" rel="noopener" style="color:var(--gold-bright);text-decoration:none;">Open Search ↗</a>` : ""}
              </div>
              ${lr.listings.slice(0, 5).map(l => {
                const lArt = resolveRealItemArtUrl(l.itemName || item.name || "", item.base || "", l.iconUrl || l.icon || item.iconUrl || (item.price && item.price.iconUrl) || "");
                return `<div class="live-listing-row">
                ${lArt ? `<img class="live-listing-thumb" src="${escHtml(lArt)}" alt="" loading="lazy" onerror="this.style.display='none'" />` : ""}
                <span class="num" style="color:var(--gold-bright);font-weight:700;">${escHtml(l.display)}</span>
                <span class="dim" style="flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${escHtml(l.itemName || "")}${l.corrupted ? " · Corrupted" : ""}</span>
                <span class="dim num" style="font-size:10.5px;">${escHtml(l.ageLabel || "")}</span>
              </div>`;
              }).join("")}
            </div>`;
          }
        }

        affixBlock = `
          <div class="pob-mod-toolbar">
            <div class="seg-group">
              ${[["exact", "Exact"], ["relaxed", "-15%"], ["any", "Any"]].map(([k, lbl]) =>
                `<button type="button" class="seg-btn ${pobInspectorRangeMode === k ? "active" : ""}" data-insp-rmode="${k}">${lbl}</button>`
              ).join("")}
            </div>
            ${!isUnique ? `<label style="display:inline-flex;align-items:center;gap:4px;font-size:11px;color:var(--text-2);cursor:pointer;"><input type="checkbox" id="inspExactBaseChk" ${pobInspectorExactBase ? "checked" : ""} /> Exact Base</label>` : ""}
          </div>
          ${eqPillsHtml}
          <div class="mod-check-list">
            ${pseudoRowsHtml}
            ${matchedMods.map((m, idx) => {
              const b = boundFor(m);
              const catLbl = String(m.category || "exp").slice(0, 3).toUpperCase();
              const isChk = pobInspectorCheckedMap.has(idx) ? pobInspectorCheckedMap.get(idx) : (!isUnique && !!m.defaultChecked);
              return `<label class="mod-check-row">
                <input type="checkbox" class="mod-trade-chk" data-midx="${idx}" ${isChk ? "checked" : ""} />
                <span class="affix-kind">${escHtml(catLbl)}</span>
                <span style="flex:1;min-width:0;color:var(--text);">${escHtml(m.rawLine)}</span>
                ${b.lbl ? `<span class="dim num" style="font-size:10.5px;color:var(--gold);">${escHtml(b.lbl)}</span>` : ""}
              </label>`;
            }).join("")}
          </div>
          <div style="display:flex;gap:6px;flex-wrap:wrap;">
            <button id="searchCheckedModsBtn" class="btn btn-brass" style="flex:1 1 180px;" type="button">Price-Check on Trade 2 ↗</button>
            <button id="checkLiveListingsBtn" class="btn" style="flex:0 1 auto;" type="button" ${pobInspectorListingsLoading ? "disabled" : ""}>${pobInspectorListingsLoading ? "Checking…" : "Live Listings"}</button>
          </div>
          ${listingsHtml}
        `;
      } else {
        affixBlock = `<div class="subbox muted" style="text-align:center;font-size:11.5px;">No Trade 2 stat filters parsed for this item yet — hover in PoE 2 with <b>Ctrl+Alt+C</b> or wait for PoB2 engine sync.</div>`;
      }
    }

    const baseLine = [item.base || item.itemClass, item.ilvl ? `ilvl ${item.ilvl}` : "", item.isWeapon ? `${item.totalDps} Sheet DPS · ${item.aps} APS` : ""].filter(Boolean).join(" · ");
    const tabInnerBody = inspTab === "price"
      ? `${affixBlock}${priceRow}`
      : `
          <div class="poe-verdict-row">
            <div>
              <div class="poe-verdict-text" style="color:${displayedVerdictColor};">${escHtml(displayedHeadline)}${displayedBlockedPill}</div>
              ${item.advisorNote ? `<div class="muted" style="font-size:11.5px;margin-top:2px;">${escHtml(item.advisorNote)}</div>` : ""}
            </div>
            <div style="display:flex;gap:5px;flex-wrap:wrap;">${eqBtns}</div>
          </div>
          ${pobDeltaHtml}
          ${advancedTiersHtml}
          ${item.tags && item.tags.length ? `<div style="display:flex;flex-wrap:wrap;gap:5px;">${item.tags.map(t => `<span class="pill">${escHtml(t)}</span>`).join("")}</div>` : ""}
          ${swapImpactBox}
          ${priceRow}
      `;
    const bpSlotKey = selectedPaperdollSlot || eqSlotKey || (item && item.slot ? (UI_SLOT_FROM_POB[item.slot] || item.slot) : null);
    const slotBlueprint = (inspTab === "compare" && bpSlotKey) ? buildTargetBlueprintHtml(bpSlotKey) : { html: "", tgtItem: null };
    const isViewingTargetBlueprintRaw = Boolean(slotBlueprint.tgtItem && slotBlueprint.tgtItem.raw && item.raw && slotBlueprint.tgtItem.raw.trim() === item.raw.trim());

    const inspArtUrl = resolveRealItemArtUrl(item.name || item.displayName, item.base || "", item.iconUrl || (item.price && item.price.iconUrl) || "");
    const inspGemArtHtml = (!inspArtUrl && item.isCarvedGem)
      ? renderSkillGemArt(item.name || item.displayName, 36, /support/i.test(item.itemClass || ""))
      : "";
    const inspBannerVisualHtml = inspArtUrl
      ? renderArtThumbFrame(inspArtUrl, "is-lg")
      : (inspGemArtHtml ? `<span class="art-thumb-frame is-lg">${inspGemArtHtml}</span>` : "");

    box.innerHTML = `
      <div class="poe-tooltip-card ${rarCls}">
        <div class="poe-tt-banner ${inspBannerVisualHtml ? "poe-tt-banner-with-art" : ""}">
          ${inspBannerVisualHtml}
          <div class="poe-tt-titles">
            <div class="poe-tt-name">${escHtml(item.name || item.displayName)}</div>
            <div class="poe-tt-base">${escHtml(baseLine)}</div>
          </div>
        </div>
        <div class="poe-tt-body">
          ${tabInnerBody}
        </div>
      </div>
      ${(!isViewingTargetBlueprintRaw && slotBlueprint.html) ? slotBlueprint.html : (isViewingTargetBlueprintRaw && slotBlueprint.tgtItem ? `<div class="target-blueprint-card" style="padding:8px 11px;flex-direction:row;align-items:center;justify-content:space-between;"><span class="target-bp-kicker">Comparing Target Blueprint</span><button id="shopTargetSlotBtn" type="button" class="btn btn-sm btn-green">Shop Target Slot</button></div>` : "")}
    `;
    if (slotBlueprint.tgtItem) {
      wireTargetBlueprintButtons(slotBlueprint.tgtItem, bpSlotKey);
    }

    const buildInspTradePayload = () => {
      const selectedMods = [];
      box.querySelectorAll(".pseudo-trade-chk:checked").forEach(cb => {
        const pm = pseudoMods[Number(cb.dataset.pidx)];
        if (!pm) return;
        const mn = pobInspectorRangeMode === "any" ? null : (pobInspectorRangeMode === "exact" ? pm.minExact : (pm.minRelaxed ?? pm.minExact));
        selectedMods.push({ statId: pm.statId, min: mn, max: null });
      });
      box.querySelectorAll(".mod-trade-chk:checked").forEach(cb => {
        const m = matchedMods[Number(cb.dataset.midx)];
        if (!m) return;
        if (pobInspectorRangeMode === "any") {
          selectedMods.push({ statId: m.statId, min: null, max: null });
        } else if (m.boundIsMax) {
          const mx = pobInspectorRangeMode === "exact" ? m.maxExact : (m.maxRelaxed != null ? m.maxRelaxed : m.maxExact);
          selectedMods.push({ statId: m.statId, min: null, max: mx });
        } else {
          const mn = pobInspectorRangeMode === "exact" ? m.minExact : (m.minRelaxed != null ? m.minRelaxed : m.minExact);
          selectedMods.push({ statId: m.statId, min: mn, max: null });
        }
      });
      const equipmentFilters = {};
      let eqAny = false;
      box.querySelectorAll(".eq-filter-chk:checked").forEach(cb => {
        const ed = eqDefaults[Number(cb.dataset.eqidx)];
        if (!ed) return;
        const mn = pobInspectorRangeMode === "any" ? null : (pobInspectorRangeMode === "exact" ? ed.minExact : ed.minRelaxed);
        if (mn != null) {
          equipmentFilters[ed.key] = { min: mn };
          eqAny = true;
        }
      });
      const includeBaseType = !!(document.getElementById("inspExactBaseChk") && document.getElementById("inspExactBaseChk").checked);
      return {
        parsedItem: cmp.parsedItem,
        selectedMods,
        equipmentFilters: eqAny ? equipmentFilters : null,
        includeBaseType,
        league: item.pobLeague
      };
    };

    box.querySelectorAll(".mod-trade-chk").forEach(cb => {
      cb.onchange = () => {
        pobInspectorCheckedMap.set(Number(cb.dataset.midx), cb.checked);
        if (pobInspectorLiveListings) { pobInspectorLiveListings = null; renderGear(); }
      };
    });
    box.querySelectorAll(".pseudo-trade-chk").forEach(cb => {
      cb.onchange = () => {
        pobInspectorPseudoCheckedMap.set(Number(cb.dataset.pidx), cb.checked);
        if (pobInspectorLiveListings) { pobInspectorLiveListings = null; renderGear(); }
      };
    });
    box.querySelectorAll(".eq-filter-chk").forEach(cb => {
      cb.onchange = () => {
        pobInspectorEqCheckedMap.set(cb.dataset.eqkey, cb.checked);
        if (cb.parentElement) cb.parentElement.classList.toggle("checked", cb.checked);
        if (pobInspectorLiveListings) { pobInspectorLiveListings = null; renderGear(); }
      };
    });
    const baseChkEl = document.getElementById("inspExactBaseChk");
    if (baseChkEl) {
      baseChkEl.onchange = () => {
        pobInspectorExactBase = baseChkEl.checked;
        if (pobInspectorLiveListings) { pobInspectorLiveListings = null; renderGear(); }
      };
    }
    const fairBtn = document.getElementById("toggleInspFairBtn");
    if (fairBtn) fairBtn.onclick = () => { pobInspectorUseFair = !pobInspectorUseFair; renderGear(); };
    box.querySelectorAll("[data-insp-slot-idx]").forEach(b => {
      b.onclick = () => {
        pobInspectorSlotIdx = Number(b.dataset.inspSlotIdx);
        pobInspectorUseFair = false;
        renderGear();
      };
    });
    box.querySelectorAll("[data-insp-rmode]").forEach(b => {
      b.onclick = () => {
        pobInspectorRangeMode = b.dataset.inspRmode;
        pobInspectorLiveListings = null;
        renderGear();
      };
    });
    const scm = document.getElementById("searchCheckedModsBtn");
    if (scm && cmp && cmp.parsedItem) {
      scm.onclick = async () => {
        scm.disabled = true;
        const origTxt = scm.textContent;
        scm.textContent = "Opening Trade 2…";
        try {
          const r = await (await apiFetch("/api/calc/trade-url", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(buildInspTradePayload())
          })).json();
          if (r && r.ok && r.url) openExternalUrl(r.url);
          else showToast((r && r.error) || "Could not build Trade 2 search URL");
        } catch (e) {
          showToast(`Trade 2 error: ${e}`);
        } finally {
          scm.disabled = false;
          scm.textContent = origTxt;
        }
      };
    }
    const cll = document.getElementById("checkLiveListingsBtn");
    if (cll && cmp && cmp.parsedItem) {
      cll.onclick = async () => {
        const reqKey = pobInspectorModItemKey;
        const seq = ++pobInspectorListingsSeq;
        const payload = buildInspTradePayload();
        pobInspectorListingsLoading = true;
        renderGear();
        try {
          const r = await (await apiFetch("/api/calc/trade-listings", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(payload)
          })).json();
          if (pobInspectorModItemKey !== reqKey || seq !== pobInspectorListingsSeq) return;
          pobInspectorLiveListings = r;
        } catch (e) {
          if (pobInspectorModItemKey !== reqKey || seq !== pobInspectorListingsSeq) return;
          pobInspectorLiveListings = { ok: false, error: String(e || "Trade listings lookup failed") };
        } finally {
          if (pobInspectorModItemKey === reqKey && seq === pobInspectorListingsSeq) {
            pobInspectorListingsLoading = false;
            renderGear();
            fetchPriceHistory(true);
          }
        }
      };
    }
    const syncGemBtn = document.getElementById("syncInspGemBtn");
    if (syncGemBtn && item && item.raw) {
      syncGemBtn.onclick = () => postPobSkills({ parseGemRaw: item.raw }, `Synced ${item.name} to PoB2 Skills`);
    }
    box.querySelectorAll(".eq-target-btn").forEach(b => {
      b.onclick = () => { if (!b.disabled) equipToSlot(item, b.dataset.eqTarget); };
    });
    const eqJewelSelBtn = document.getElementById("equipJewelSelBtn");
    if (eqJewelSelBtn) {
      eqJewelSelBtn.onclick = () => {
        if (eqJewelSelBtn.disabled) return;
        const sel = document.getElementById("jewelTargetSel");
        if (sel && sel.value) equipToSlot(item, sel.value);
      };
    }
    const ccp = document.getElementById("copyCoopPingBtn");
    if (ccp) {
      ccp.onclick = () => {
        const summary = (item.tags || []).filter(t => !t.startsWith("Co-Op")).slice(0, 3).join(", ");
        copyText(`%Picked up a ${item.rarity} ${item.itemClass} for party: ${item.displayName}${summary ? " (" + summary + ")" : ""}`, "Copied party loot callout!");
      };
    }
  }

  // PoB2 Craft Lab & Build Crafting Notes extracted to ui/assets/modules/craft_lab.js

  function equipToSlot(item, slotKey, silent = false) {
    // LOW-1 fix: strip pre-equip comparison deltas/headline before storing on paperdoll slot
    const stored = { ...item, pobCompare: null, pobMatchedMods: null, pobPseudoMods: null, pobEquipmentDefaults: null, headline: "", detail: "" };
    delete stored._equippedSlotKey;
    state.equippedGear[slotKey] = stored;
    if (slotKey === "Weapon") state.equippedXbow = stored;
    saveState();
    if (!silent) {
      if (isLocalBridge && stored.raw) {
        apiFetch("/api/gear/equip", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ raw: stored.raw, slot: toPobSlotName(slotKey) })
        }).then(r => r.json()).then(res => {
          if (res && typeof res.stateRev === "number" && advanceServerStateRev(res.stateRev)) {
            lastHudPostBody = "";
          }
        }).catch(() => {});
      }
      renderGear();
      renderOverview();
      syncHud();
      schedulePobResync(180);
      showToast(`Equipped ${item.name} → ${slotKey}`);
    }
  }

  async function fetchPriceAsync(item) {
    if (!isLocalBridge || !item) return;
    try {
      const stackM = String(item.raw || "").match(/^Stack Size:\s*([\d,]+)/im);
      const rawStack = stackM ? Number(stackM[1].replace(/,/g, "")) : 1;
      const stackQty = (Number.isFinite(rawStack) && rawStack >= 1) ? Math.min(999999, Math.floor(rawStack)) : 1;
      const qs = new URLSearchParams({
        name: item.name || "",
        type: item.base || "",
        rarity: item.rarity || "",
        itemClass: item.itemClass || "",
        stack: String(stackQty)
      });
      const p = await (await apiFetch(`/api/price?${qs}`, { cache: "no-store" })).json();
      if (state.lastEvaluated && state.lastEvaluated.raw === item.raw) {
        state.lastEvaluated.price = p;
        saveState(); renderGear(); syncHud();
      }
    } catch (_) {}
  }

  async function fetchPobCompareAsync(item, notifyToast = true, slotNameOverride = null) {
    if (!isLocalBridge || !item || !item.raw) return;
    const reqSlotName = slotNameOverride ? (toPobSlotName(slotNameOverride) || String(slotNameOverride).trim()) : null;
    try {
      const res = await (await apiFetch("/api/calc/compare", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(reqSlotName ? { rawText: item.raw, slotName: reqSlotName } : { rawText: item.raw })
      })).json();
      // CRITICAL-3 fix: accept structured responses with parsedItem even when cmp.error is set (e.g. Shield vs 2H Crossbow or Jewel!)
      if (!res || res.booting) return;
      if (!res.ok && !(res.compare && res.compare.parsedItem)) {
        if (state.lastEvaluated && state.lastEvaluated.raw === item.raw && res.error) {
          state.lastEvaluated.headline = `${item.displayName}`;
          state.lastEvaluated.advisorNote = res.error;
          state.lastEvaluated.verdictColor = "#f5b942";
          renderGear();
        }
        return;
      }
      if (!state.lastEvaluated || state.lastEvaluated.raw !== item.raw) return;

      const cmp = res.compare || {};
      state.lastEvaluated.pobCompare = cmp;
      state.lastEvaluated.pobMatchedMods = res.matchedMods || [];
      state.lastEvaluated.pobPseudoMods = res.pseudoMods || [];
      state.lastEvaluated.pobEquipmentDefaults = res.equipmentDefaults || [];
      state.lastEvaluated.pobDefaultTradeUrl = res.defaultTradeUrl || "";
      state.lastEvaluated.pobLeague = res.league || null;
      if (res.price) state.lastEvaluated.price = res.price;

      const best = cmp.best;
      // Align active slot tab to explicit reqSlotName (e.g. Compare Target Ring 2 / Jewel) or cmp.best.slotName!
      if (!item._equippedSlotKey && Array.isArray(cmp.allSlots) && cmp.allSlots.length) {
        let targetIdx = -1;
        if (reqSlotName) {
          const wantNorm = normalizePobSlotKeyForMatch(reqSlotName);
          targetIdx = cmp.allSlots.findIndex(s => s && normalizePobSlotKeyForMatch(s.slotName) === wantNorm);
        }
        if (targetIdx < 0 && best) {
          targetIdx = cmp.allSlots.findIndex(s => s && s.slotName === best.slotName);
        }
        if (targetIdx >= 0) pobInspectorSlotIdx = targetIdx;
      }
      if (best && !item._equippedSlotKey) {
        const fc = (cmp.fairCompare && cmp.fairCompare.slotName === best.slotName && cmp.fairCompare.delta)
          ? cmp.fairCompare : null;
        const fairIsWeapon = /^Weapon/i.test((fc && fc.slotName) || "");
        const promoteFair = Boolean(
          fc &&
          /UPGRADE/i.test(fc.delta.verdict || "") &&
          (fc.delta.compositeScore || 0) >= 0 &&
          (!fairIsWeapon || (fc.delta.clearDpsPct || 0) >= 0) && (
            !/UPGRADE/i.test(best.verdict || "") ||
            (fc.delta.clearDpsPct - (best.clearDpsPct || 0)) >= 5 ||
            (fc.delta.ehpPct - (best.ehpPct || 0)) >= 5
          )
        );
        pobInspectorUseFair = promoteFair;
        const shown = promoteFair ? fc.delta : best;
        const shownVerdictUp = String(shown.verdict || "").toUpperCase();
        const shownIsBlocked = shownVerdictUp === "BLOCKED";
        const shownIsDowngrade = shownVerdictUp === "DOWNGRADE";
        const shownIsBuff = Boolean(shown.isBuffItem) || shownVerdictUp === "ACTIVE_BUFF" || shownVerdictUp === "UTILITY";
        const preserveBuffHint = !shownIsBlocked && !shownIsDowngrade && shownIsBuff && /flask|charm/i.test(item.itemClass || "") && state.lastEvaluated.headline && !/calculating pob2|sidegrade|blocked|downgrade/i.test(state.lastEvaluated.headline);
        if (!preserveBuffHint) {
          const potParts = [];
          if (promoteFair && fc.addedQuality > 0) potParts.push(`+${fc.simulatedQuality}% Q`);
          if (promoteFair && Array.isArray(fc.addedRunes) && fc.addedRunes.length) potParts.push(`${fc.simulatedSockets}× Runes`);
          const vLbl = shownIsBlocked
            ? "BLOCKED"
            : (shownIsDowngrade
              ? "DOWNGRADE"
              : (shownIsBuff
                ? (shownVerdictUp === "UTILITY" ? "UTILITY" : "ACTIVE BUFF")
                : ((promoteFair && !/UPGRADE/i.test(best.verdict || ""))
                  ? "POTENTIAL UPGRADE"
                  : String(shown.verdict || "INSPECTED").replace(/_/g, " "))));
          const bits = [];
          if (!shownIsBlocked) {
            if (Math.abs(shown.clearDpsPct || 0) >= 0.05) bits.push(`${fmtPobPct(shown.clearDpsPct)} DPS`);
            if (Math.abs(shown.ehpPct || 0) >= 0.05) bits.push(`${fmtPobPct(shown.ehpPct)} eHP`);
          }
          state.lastEvaluated.headline = `${vLbl}${bits.length ? ` · ${bits.join(" · ")}` : ""}${potParts.length ? ` (${potParts.join(" + ")})` : ""} → ${shown.slotName}`;
          state.lastEvaluated.verdictColor = shownIsBlocked
            ? "#f87171"
            : pobVerdictColor(!shownIsDowngrade && shownIsBuff && shownVerdictUp === "SIDEGRADE" ? "ACTIVE_BUFF" : shown.verdict);
        }
        const detBits = [];
        if (promoteFair) detBits.push(`Raw ${fmtPobPct(best.clearDpsPct)} DPS`);
        if (shown.bossDpsPct != null && Math.abs(shown.bossDpsPct) >= 0.1) detBits.push(`Boss ${fmtPobPct(shown.bossDpsPct)}`);
        if (Math.abs(shown.worstMaxHitDelta || 0) >= 1) detBits.push(`${shown.newWorstMaxHitType} Max Hit ${fmtPobInt(shown.worstMaxHitDelta)}`);
        if (shown.coldResDelta) detBits.push(`Cold ${fmtPobInt(shown.coldResDelta)}%`);
        if (shown.fireResDelta) detBits.push(`Fire ${fmtPobInt(shown.fireResDelta)}%`);
        if (shown.lightResDelta) detBits.push(`Light ${fmtPobInt(shown.lightResDelta)}%`);
        if (shown.lifeDelta) detBits.push(`Life ${fmtPobInt(shown.lifeDelta)}`);
        if (shown.spiritDelta) detBits.push(`Spirit ${fmtPobInt(shown.spiritDelta)}`);
        if (shown.manaDelta && Math.abs(shown.manaDelta) >= 20) detBits.push(`Mana ${fmtPobInt(shown.manaDelta)}`);
        if (shown.blockChanceDelta && Math.abs(shown.blockChanceDelta) >= 0.5) detBits.push(`Block ${fmtPobInt(shown.blockChanceDelta)}%`);
        if (!preserveBuffHint) {
          state.lastEvaluated.detail = detBits.length ? detBits.join(" · ") : `${item.displayName} (vs ${shown.equippedName})`;
        }
        if (notifyToast) showToast(state.lastEvaluated.headline);
      } else if (!best && cmp.error && !item._equippedSlotKey) {
        state.lastEvaluated.headline = `Cannot Equip · ${item.displayName}`;
        state.lastEvaluated.advisorNote = cmp.error;
        state.lastEvaluated.detail = cmp.error;
        state.lastEvaluated.verdictColor = "#f5b942";
        if (notifyToast) showToast(state.lastEvaluated.headline);
      }
      saveState();
      renderGear();
      fetchPriceHistory(true);
      syncHud();
    } catch (_) {}
  }

  function evaluateItemText(raw, targetSlotName = null) {
    return evaluateItem(raw, true, targetSlotName);
  }

  function evaluateItem(raw, fromClip = false, targetSlotName = null) {
    const item = parsePoE2Item(raw);
    if (!item) return;
    pobInspectorSlotIdx = 0;
    state.lastEvaluated = item;
    lastItemAlertUntil = Date.now() + 9500;
    let headline = item.displayName, detail = "", color = "#38bdf8";

    const icLow = (item.itemClass || "").toLowerCase();
    const lvl = state.level || 1;
    let isNonEquippableSpecial = false;

    // 1. Uncut Skill / Support / Spirit Gem Advisor (Guide Pack gemAdvice FIRST -> ARC -> Active PoB2 Skills!)
    if (/uncut.*gem/i.test(item.itemClass) || /uncut (skill|support|spirit) gem/i.test(item.name)) {
      isNonEquippableSpecial = true;
      const gemLvlM = raw.match(/Level:\s*(\d+)/i);
      const gTier = gemLvlM ? Number(gemLvlM[1]) : (item.ilvl || 1);
      const isSupport = /support/i.test(item.itemClass + " " + item.name);
      const isSpirit = /spirit/i.test(item.itemClass + " " + item.name);
      const gemKind = isSupport ? "support" : (isSpirit ? "spirit" : "skill");
      const curLvl = Number((pobSheet && pobSheet.level) || lvl || 1);
      const packGemRules = activeGuidePack && activeGuidePack.gemAdvice && Array.isArray(activeGuidePack.gemAdvice[gemKind])
        ? activeGuidePack.gemAdvice[gemKind]
        : null;
      const matchedPackRule = packGemRules && packGemRules.length
        ? (packGemRules.find(r => curLvl <= (Number(r.maxLevel) || 100)) || packGemRules[packGemRules.length - 1])
        : null;
      const spInfoNow = isSpirit ? getStrictSpiritInfo(pobSheet) : null;
      const spWarnSuffix = (spInfoNow && spInfoNow.total > 0 && spInfoNow.free < 30)
        ? ` [Spirit Headroom: ${spInfoNow.free}/${spInfoNow.total} free — verify before activating a new buff!]`
        : "";

      if (matchedPackRule && (matchedPackRule.text || matchedPackRule.warning)) {
        headline = isSupport
          ? `Uncut Support Gem (Tier ${gTier})`
          : (isSpirit ? `Uncut Spirit Gem (Lvl ${gTier})` : `Uncut Skill Gem (Lvl ${gTier})`);
        detail = String(matchedPackRule.text || matchedPackRule.warning || "").trim();
        const noteParts = [matchedPackRule.text, matchedPackRule.warning ? `Watch out: ${matchedPackRule.warning}` : ""].filter(Boolean);
        item.advisorNote = `${noteParts.join(" · ")}${spWarnSuffix}`;
        color = isSupport ? "#34d399" : (isSpirit ? "#38bdf8" : "#f5b942");
      } else if (isArcMercBuild()) {
        if (isSupport) {
          headline = `Uncut Support Gem (Tier ${gTier})`;
          if (curLvl < 20) {
            detail = "Cut #1: Rapid Attacks I (T1 G) · #2 Elemental Armament I (T1 R) · #3 Innervate (T1 G on Galvanic) · #4 Lightning Attunement (T1 G on Herald)";
          } else if (curLvl < 31) {
            detail = "Cut #1: Fresh Clip (T2 R on Rapid Shot!) · #2 Electrocute (T2 G on Galvanic) · #3 Mark of Siphoning I (T1 B on Voltaic Mark) · #4 Prolonged Duration I (T1 R)";
          } else {
            detail = "Cut #1: Elemental Armament II (T2 R) · #2 Fresh Clip (T2 R, Rapid Shot ONLY!) · #3 Close Combat I (T3 G, Shockburst ONLY!) · #4 Mobility (T3 G 5L Rapid) · T4: Rapid Attacks II / Lightning Exposure / Clarity II";
          }
          item.advisorNote = "TRAPS REMOVED: Never slot Streamlined Rounds (-50% Dmg), Momentum (0% on Rapid Shot!), Close Combat on Rapid Shot (0% >3.5m), or Fresh Clip on 1-bolt Shockburst!";
          color = "#34d399";
        } else if (isSpirit) {
          headline = `Uncut Spirit Gem (Lvl ${gTier})`;
          if (curLvl < 31) detail = "Priority #1: Herald of Thunder (30/30 Spirit — Act 1 Freythorn; toggle ON in G!). Do NOT add Clarity (+10 Sp) or Cannibalism (+15 Sp) at 0 headroom!";
          else if (curLvl < 58) detail = "Priority #1: Herald of Thunder (30) · #2: Wind Dancer (30 → 60/60 Spirit via Act 3 Azak Bog, link Pin 0 Sp — do NOT add Surprise Attack 110% [+3 Sp], Clarity, or Cannibalism at 0 headroom!). Wait until Lvl 58 (120+ Spirit) for Combat Frenzy + Charge Regulation!";
          else detail = "120-Spirit Exact Setup: Charge Regulation (30 bare) + Combat Frenzy (30) + Herald of Thunder (30) + Wind Dancer (30) = 120/120 Spirit! Do NOT add Charge Profusion (120%, +6 Sp), Surprise Attack (110%, +3 Sp), Clarity, or Cannibalism at 0 headroom — keep Virtuous Barrier BARE (0 Sp)!";
          item.advisorNote = `${detail}${spWarnSuffix}`;
          color = "#38bdf8";
        } else {
          headline = `Uncut Skill Gem (Lvl ${gTier})`;
          if (curLvl < 14) detail = "Pre-14: Permafrost Bolts + Fragmentation Rounds. Save a Level 5+ Uncut Gem for Rapid Shot at Level 14!";
          else if (curLvl < 31) detail = "Priority #1: Rapid Shot (keep 1–2 lvls behind if mana is tight!) · #2: Voltaic Mark (T7, Lv 22!) · #3: Galvanic Rounds";
          else if (curLvl < 41) detail = "Priority #1: Rapid Shot · #2: Shockburst Shards (20% Quality THIS FIRST!) · #3: Voltaic Mark · #4: Galvanic Rounds";
          else detail = "Priority #1: Rapid Shot (watch mana cost — save 20%Q until Trial 4!) · #2: Shockburst Shards (20%Q FIRST!) · #3: Voltaic Mark · #4: Galvanic Rounds · #5: Emergency Reload";
          item.advisorNote = detail;
          color = "#f5b942";
        }
      } else {
        const activeSkills = (pobSheet && Array.isArray(pobSheet.skills))
          ? pobSheet.skills
              .filter(s => s && s.enabled)
              .map(s => s.label || (Array.isArray(s.gems) && s.gems[0] && s.gems[0].name) || "")
              .filter(Boolean)
              .slice(0, 4)
          : [];
        if (isSupport) {
          headline = `Uncut Support Gem (Tier ${gTier})`;
          detail = activeSkills.length
            ? `Active PoB2 Skills: ${activeSkills.join(" · ")} — cut supports for your main Clear & Boss links.`
            : "Cut a support gem for your primary clearing or bossing skill (see Live PoB2 Skill Manager in Skills & Gems).";
          color = "#34d399";
        } else if (isSpirit) {
          headline = `Uncut Spirit Gem (Lvl ${gTier})`;
          detail = activeSkills.length
            ? `Check Spirit unreserved headroom in Overview Vitals before cutting/leveling persistent buffs (${activeSkills.join(" · ")}).`
            : "Check Spirit unreserved headroom in the Overview Vitals strip before activating new Spirit buffs.";
          color = "#38bdf8";
        } else {
          headline = `Uncut Skill Gem (Lvl ${gTier})`;
          detail = activeSkills.length
            ? `Active PoB2 Skills: ${activeSkills.join(" · ")} — upgrade your highest-DPS main skill first.`
            : "Cut or upgrade your primary clearing / bossing gem (see Live PoB2 Skill Manager in Skills & Gems).";
          color = "#f5b942";
        }
        item.advisorNote = `${detail}${spWarnSuffix}`;
      }
    }
    // 1b. Carved Skill / Support / Spirit Gem (CRITICAL-3 fix: never stall in /api/calc/compare!)
    else if (/^gem$/i.test(item.rarity) || (/\b(skill|support|spirit)\s+gems?\b/i.test(item.itemClass) && !/uncut/i.test(item.itemClass))) {
      isNonEquippableSpecial = true;
      item.isCarvedGem = true;
      const beforeReq = raw.split(/Requirements:/i)[0] || raw;
      const lvM = beforeReq.match(/Level:\s*(\d+)/i);
      const qM = beforeReq.match(/Quality:\s*\+?(\d+)%/i);
      const lvTxt = lvM ? `Lv ${lvM[1]}` : "Support";
      const qTxt = qM ? ` · +${qM[1]}% Q` : "";
      headline = `Gem · ${item.name} (${lvTxt}${qTxt})`;
      detail = "Click 'Sync to PoB2 Skills' (or copy with F6 Scan Mode ON) to update this gem in your live PoB2 calculation.";
      item.advisorNote = detail;
      color = "#60a5fa";
    }
    // 2. Endgame Waystone & Precursor Tablet PoB2-Aware Danger Scanner (/api/waystone/evaluate)
    else if (/\bwaystone\b|precursor tablet/i.test(icLow) || /\bprecursor tablet\b/i.test(item.displayName || "")) {
      isNonEquippableSpecial = true;
      const isTablet = /tablet/i.test(icLow) || /tablet/i.test(item.displayName || "");
      headline = isTablet ? `Analyzing Precursor Tablet… · ${item.displayName}` : `Evaluating Waystone vs PoB2… · ${item.displayName}`;
      detail = "Checking build-specific bricks & map yield…";
      color = "#e7c989";
      if (isLocalBridge) {
        apiFetch("/api/waystone/evaluate", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ rawText: raw, logInspect: true })
        }).then(r => r.json()).then(ev => {
          if (!ev || !ev.ok) return;
          if (!state.lastEvaluated || state.lastEvaluated.raw !== item.raw) return;
          const bricks = Array.isArray(ev.brickMods) ? ev.brickMods : [];
          const warns = Array.isArray(ev.warnMods) ? ev.warnMods : [];
          if (ev.isTablet) {
            state.lastEvaluated.headline = `${ev.tabletType || "Precursor"} Tablet · ${ev.tabletUses != null ? `${ev.tabletUses} uses` : "Ready"}`;
            state.lastEvaluated.detail = (ev.tabletHighlights && ev.tabletHighlights.length) ? ev.tabletHighlights.join(" · ") : (ev.suggestedAction || item.displayName);
            state.lastEvaluated.verdictColor = "#5b9ee6";
          } else if (ev.verdict === "BRICK") {
            state.lastEvaluated.headline = `BRICK WAYSTONE (T${ev.tier || "?"} · ${bricks.length} lethal mod${bricks.length === 1 ? "" : "s"})`;
            state.lastEvaluated.detail = bricks.map(m => `${m.label}: ${m.reason}`).join(" · ");
            state.lastEvaluated.verdictColor = "#f87171";
          } else if (ev.verdict === "CAUTION") {
            state.lastEvaluated.headline = `CAUTION WAYSTONE (T${ev.tier || "?"} · ${warns.length} dangerous)`;
            state.lastEvaluated.detail = warns.map(m => `${m.label}: ${m.reason}`).join(" · ");
            state.lastEvaluated.verdictColor = "#f5b942";
          } else {
            state.lastEvaluated.headline = `SAFE WAYSTONE (T${ev.tier || "?"} · +${ev.waystoneDropPct || 0}% Drop · +${ev.packSizePct || 0}% Pack)`;
            state.lastEvaluated.detail = ev.suggestedAction || "No PoB2 build-breaker mods detected.";
            state.lastEvaluated.verdictColor = "#34d399";
          }
          state.lastEvaluated.advisorNote = ev.suggestedAction || "";
          state.lastEvaluated.waystoneEval = ev;
          saveState(); renderGear(); syncHud();
          if (fromClip) showToast(state.lastEvaluated.headline);
        }).catch(() => {});
      }
    }
    // 3. Flask & Charm Roll Hints (zero ilvl penalties!)
    else if (/life flask|mana flask|charm/i.test(icLow)) {
      const tips = [];
      if (item.rarity === "Normal") tips.push("WHITE/UNROLLED — hit with Transmutation + Augmentation!");
      if (/mana flask/i.test(icLow)) {
        if (!/charges.*per second|reduced charges/i.test(raw)) tips.push("Roll Charges/sec or Reduced Charges Used");
        if (!/increased amount/i.test(raw)) tips.push("Roll Increased Amount Recovered");
        headline = tips.length ? `Mana Flask — Needs Roll` : `Solid Mana Flask`;
      } else if (/life flask/i.test(icLow)) {
        if (!/instant/i.test(raw)) tips.push("Roll Instant Recovery on Low Life");
        headline = tips.length ? `Life Flask — Roll for Instant Recovery` : `Solid Life Flask`;
      } else {
        const isTopCharm = /thawing|stone|amethyst|grounding/i.test(item.displayName);
        headline = isTopCharm ? `Great Build Charm · ${item.displayName}` : `Charm · ${item.displayName}`;
        if (!isTopCharm) tips.push("Priority Charms: Thawing (Freeze Immune) & Stone (Stun Immune)");
      }
      detail = tips.length ? tips.join(" · ") : (item.tags.slice(0, 2).join(" · ") || item.displayName);
      item.advisorNote = detail;
      color = tips.length ? "#f5b942" : "#34d399";
    }
    // 3b. Currency, Runes, Soul Cores, Augments, Omens, Distilled Emotions, Tablets, Fragments (instant live valuation!)
    else if (/^currency$/i.test(item.rarity) || /\b(stackable currency|currency|augment|socketable|rune|soul core|omen|distilled|essence|catalyst|tablet|fragment|map fragment|ultimatum|inscribed|barya|djinn|expedition|logbook|relic|splinter|breach|delirium|ritual)\b/i.test(icLow)) {
      isNonEquippableSpecial = true;
      const stackM = raw.match(/^Stack Size:\s*([^\r\n]+)/im);
      headline = item.name || item.displayName;
      detail = [item.itemClass || item.rarity, stackM ? `Stack ${stackM[1].trim()}` : "", "Checking live Exalted/Divine market price…"].filter(Boolean).join(" · ");
      color = "#e7c989";
    }
    // 4. All Equippable Weapons, Armour, Jewellery, Jewels -> Real Embedded PoB2 Compare!
    else {
      headline = pobEngineStatus.ready
        ? `Calculating PoB2 delta… · ${item.displayName}`
        : (item.isShadowLoot ? `Co-Op Partner Drop · ${item.itemClass}` : `${item.rarity} ${item.itemClass}`);
      detail = item.tags.slice(0, 3).join(" · ") || item.displayName;
      color = "#e7c989";
    }

    item.headline = headline; item.detail = detail; item.verdictColor = color;
    saveState(); renderGear(); syncHud();
    if (isNonEquippableSpecial) {
      if (fromClip) showToast(headline);
      fetchPriceAsync(item);
    } else if (isLocalBridge) {
      fetchPobCompareAsync(item, fromClip, targetSlotName);
    } else if (fromClip) {
      showToast(headline);
    }
  }

  function isTwoHandClass(itemClass) {
    return /crossbow|two hand|quarterstaff|warstaff|staff|staves|talisman|\btraps?\b|fishing rod/i.test(itemClass || "");
  }

  function pickMultiSlot(slots, item, sessionSeqMap) {
    if (!slots || !slots.length) return null;
    const mark = (slotKey) => {
      if (sessionSeqMap && slotKey) sessionSeqMap.set(slotKey, ++scanSessionCounter);
      return slotKey;
    };
    // 1. Exact match first so repeated Ctrl+C on the same item is idempotent
    //    and keeping an existing ring/charm/jewel in its slot leaves the other slot for the new one.
    const exact = slots.find(s => state.equippedGear[s] && state.equippedGear[s].raw === item.raw);
    if (exact) return mark(exact);
    // 2. First empty slot (or initial sample placeholder)
    const empty = slots.find(s => !state.equippedGear[s]);
    if (empty) return mark(empty);
    // 3. First slot not yet updated in the current F6 scan / import session
    if (sessionSeqMap) {
      const untouched = slots.find(s => !sessionSeqMap.has(s));
      if (untouched) return mark(untouched);
      // 4. All slots already touched in this session: evict the oldest-scanned slot (LRU)
      let oldest = slots[0];
      let oldestSeq = sessionSeqMap.get(oldest) ?? 0;
      for (const s of slots) {
        const seq = sessionSeqMap.get(s) ?? 0;
        if (seq < oldestSeq) { oldest = s; oldestSeq = seq; }
      }
      return mark(oldest);
    }
    return slots[0];
  }

  function resolveAutoSlotKey(item, sessionSeqMap = null) {
    if (!item || !item.slot) return null;
    const t = item.slot;
    const icLow = (item.itemClass || "").toLowerCase();
    const activeSlotsList = (pobSheet && Array.isArray(pobSheet.activeSlots)) ? pobSheet.activeSlots : [];
    const curW1 = getEffectiveGearSlot("Weapon");
    const curW2 = getEffectiveGearSlot("Weapon2");
    // M6 fix: respect Giant's Blood (pobSheet.weapon2Locked === false unlocks offhand even with 2H mace/sword/axe!)
    const pobAllowsOffhand = !!(pobSheet && pobSheet.weapon2Locked === false);
    const w1LocallyLocksOffhand = !!(curW1 && isTwoHandClass(curW1.itemClass) && !pobAllowsOffhand);
    const w2HasDedicatedOffhand = !!(curW2 && /shield|buckler|focus|foci|quiver/i.test(curW2.itemClass || ""));
    if (t === "Weapon" && pobAllowsOffhand && /two hand (mace|sword|axe)/i.test(icLow)) {
      if (w2HasDedicatedOffhand) return "Weapon";
      return pickMultiSlot(["Weapon", "Weapon2"], item, sessionSeqMap);
    }
    if (t === "OneHandWeapon") {
      if (/sceptre/.test(icLow)) {
        if (curW1 && curW1.raw !== item.raw && !w1LocallyLocksOffhand) return "Weapon2";
        return "Weapon";
      }
      if (/wand/.test(icLow)) {
        // Wands belong in Main Hand unless Weapon 1 is a Bow (Arcane Archery)
        if (curW1 && /bow/i.test(curW1.itemClass || "") && !/crossbow/i.test(curW1.itemClass || "")) return "Weapon2";
        return "Weapon";
      }
      if (w1LocallyLocksOffhand || w2HasDedicatedOffhand) return "Weapon";
      return pickMultiSlot(["Weapon", "Weapon2"], item, sessionSeqMap);
    }
    if (t === "Ring") {
      const ringSlots = activeSlotsList.includes("Ring 3") ? ["Ring1", "Ring2", "Ring3"] : ["Ring1", "Ring2"];
      return pickMultiSlot(ringSlots, item, sessionSeqMap);
    }
    if (t === "Flask") {
      const flaskHint = `${item.itemClass || ""} ${item.base || ""} ${item.name || ""}`;
      if (/life\s*flask/i.test(flaskHint)) return "Flask1";
      if (/mana\s*flask/i.test(flaskHint)) return "Flask2";
      return pickMultiSlot(["Flask1", "Flask2"], item, sessionSeqMap);
    }
    if (t === "Charm" || t === "Charms") {
      const charmPool = ["Charms", "Charm2", "Charm3"];
      for (const ck of ["Charm4", "Charm5", "Charm6"]) {
        if (activeSlotsList.includes(POB_SLOT_FROM_UI[ck]) || state.equippedGear[ck]) charmPool.push(ck);
      }
      return pickMultiSlot(charmPool, item, sessionSeqMap);
    }
    if (t === "Jewel") {
      const jSlots = activeSlotsList.filter(s => /^Jewel\s+/i.test(s));
      return pickMultiSlot(jSlots, item, sessionSeqMap);
    }
    return t;
  }

  function autoEquipFromScan(raw) {
    const item = parsePoE2Item(raw);
    if (!item) return;
    // CRITICAL-3 fix: F6 Scan Mode also auto-syncs carved Skill/Support/Spirit Gems directly into PoB2 Skills!
    if (/^gem$/i.test(item.rarity) && !/uncut/i.test(item.itemClass || "")) {
      postPobSkills({ parseGemRaw: raw }, `Scanned gem ${item.name}`);
      return;
    }
    const target = resolveAutoSlotKey(item, scanSessionSeq);
    if (!target) return;
    equipToSlot(item, target, true);
    const cnt = Object.keys(state.equippedGear).length;
    item.headline = `Equipped [${cnt} slots] → ${target}`;
    item.detail = `${item.displayName}${item.tags.length ? " · " + item.tags.slice(0, 2).join(" · ") : ""}`;
    item.verdictColor = "#34d399";
    state.lastEvaluated = item;
    lastItemAlertUntil = Date.now() + 7000;
    saveState(); renderGear(); syncHud(); schedulePobResync(250);
  }

  function importRecentLoadout(onlyMissing = false) {
    const recent = (liveServerState && liveServerState.recentClipboardItems) ? liveServerState.recentClipboardItems : [];
    if (!recent.length) {
      if (!onlyMissing) showToast("Press F6 in PoE 2 and hover equipped gear with Ctrl+C.");
      return;
    }
    const importSeq = onlyMissing ? null : new Map();
    let count = 0;
    for (const entry of [...recent].reverse()) {
      if (!entry || !entry.raw) continue;
      const item = parsePoE2Item(entry.raw);
      const target = resolveAutoSlotKey(item, importSeq);
      if (!item || !target) continue;
      const ex = state.equippedGear[target];
      const isSample = ex && ex.name === "Rust Fang" && ex.ilvl === 10;
      if (!onlyMissing || !ex || isSample) {
        state.equippedGear[target] = item;
        if (target === "Weapon") state.equippedXbow = item;
        count++;
      }
    }
    if (count > 0) {
      saveState(); renderGear(); syncHud(); schedulePobResync(250);
      if (!onlyMissing) showToast(`Imported ${count} equipped slots`);
    }
  }

  // =========================================================================
  // SKILLS, ZONE, LIVE BOSS BANNER, ACTS, TELEMETRY & HUD SYNC
  // =========================================================================
  // Phase 0 Fix #3: Auto-mark LEVEL_UPGRADE_ROADMAP items as done when gem is already present in pobSkillsDraft!
  function getEquippedGemNameSet() {
    const names = new Set();
    const src = (Array.isArray(pobSkillsDraft) && pobSkillsDraft.length)
      ? pobSkillsDraft
      : ((pobSheet && Array.isArray(pobSheet.skills)) ? pobSheet.skills : []);
    for (const grp of src) {
      if (!grp || grp.enabled === false) continue;
      for (const gm of (grp.gems || [])) {
        if (!gm || gm.enabled === false || !gm.name) continue;
        names.add(String(gm.name).trim().toLowerCase());
      }
    }
    return names;
  }

  const ROADMAP_GEM_MATCHERS = {
    up_14_rapid: ["rapid shot"],
    up_14_galv: ["galvanic rounds", "shockburst rounds"],
    up_14_hot: ["herald of thunder"],
    up_20_fc: ["fresh clip", "rapid clip"],
    up_22_vm: ["voltaic mark"],
    up_31_shockburst: ["shockburst shards", "galvanic shards"],
    up_31_wind: ["wind dancer"],
    up_41_reload: ["emergency reload"],
    up_45_t4: ["rapid attacks ii", "lightning exposure"],
    up_58_charge: ["charge regulation", "charge infusion"],
    up_65_t5: ["double barrel iii", "close combat ii", "elemental confluence"]
  };

  function isRoadmapItemAutoDone(it, equippedGemSet = null) {
    if (!it) return false;
    const set = equippedGemSet || getEquippedGemNameSet();
    if (!set.size) return false;
    const known = ROADMAP_GEM_MATCHERS[it.id];
    if (known && known.some(k => set.has(k))) return true;
    // Generic matcher for community guide packs (`Cut <Gem>` or exact gem names in `head`)
    if (it.kind === "skill" || it.kind === "support" || it.kind === "spirit") {
      const headLow = String(it.head || "").toLowerCase();
      for (const gName of set) {
        if (gName.length >= 5 && headLow.includes(gName)) return true;
      }
    }
    return false;
  }

  function renderLevelUpgradeRoadmap() {
    const listEl = document.getElementById("levelUpgradeList");
    const duePill = document.getElementById("upgradeDuePill");
    const tabPip = document.getElementById("skillsDueBadge");
    const mercRoadmapCard = document.getElementById("mercenaryRoadmapCard");
    if (!listEl) return;

    // Never show roadmap or due-badge count when non-ARC / no custom roadmap exists!
    if ((!isArcMercBuild() && !isCustomGuidePackActive()) || !Array.isArray(LEVEL_UPGRADE_ROADMAP) || !LEVEL_UPGRADE_ROADMAP.length) {
      if (tabPip) tabPip.style.display = "none";
      if (mercRoadmapCard) mercRoadmapCard.style.display = "none";
      return;
    }

    const lvl = state.level || 1;
    const filter = state.upgradeFilter || "due";
    const eqGemSet = getEquippedGemNameSet();
    const isItemDone = (it) => !!state.checkedUpgrades[it.id] || isRoadmapItemAutoDone(it, eqGemSet);
    const dueItems = [];
    const currentTierDue = [];
    for (const tier of LEVEL_UPGRADE_ROADMAP) {
      for (const it of tier.items) {
        if (lvl >= tier.minLvl && !isItemDone(it)) {
          dueItems.push(it);
          if (lvl <= tier.maxLvl) currentTierDue.push(it);
        }
      }
    }

    if (tabPip) {
      const pipCount = currentTierDue.length > 0 ? currentTierDue.length : dueItems.length;
      if (pipCount > 0) {
        tabPip.textContent = String(pipCount);
        tabPip.style.display = "inline-flex";
      } else {
        tabPip.style.display = "none";
      }
    }

    if (duePill) {
      if (currentTierDue.length > 0) {
        duePill.className = "pill pill-amber";
        duePill.textContent = `${currentTierDue.length} NEW at Lvl ${lvl}${dueItems.length > currentTierDue.length ? ` · ${dueItems.length} total due` : ""}`;
      } else if (dueItems.length > 0) {
        duePill.className = "pill pill-amber";
        duePill.textContent = `${dueItems.length} upgrade${dueItems.length > 1 ? "s" : ""} due`;
      } else {
        const nextTier = LEVEL_UPGRADE_ROADMAP.find(t => t.minLvl > lvl);
        duePill.className = "pill pill-green";
        duePill.textContent = nextTier ? `Caught up · Next at ${nextTier.label}` : "All Endgame Upgrades Done";
      }
    }

    // Sync filter button highlights
    const fg = document.getElementById("upgradeFilterGroup");
    if (fg) {
      fg.querySelectorAll("[data-upfilter]").forEach(b => b.classList.toggle("active", b.dataset.upfilter === filter));
    }
    const tickPastBtn = document.getElementById("tickPastUpgradesBtn");
    if (tickPastBtn) {
      const hasUntickedPast = LEVEL_UPGRADE_ROADMAP.some(t => t.maxLvl < lvl && t.items.some(it => !isItemDone(it)));
      tickPastBtn.style.display = hasUntickedPast ? "inline-flex" : "none";
    }

    let tiersToShow = LEVEL_UPGRADE_ROADMAP.filter(t => {
      if (filter === "upcoming") return t.minLvl > lvl;
      if (filter === "due") return lvl >= t.minLvl && t.items.some(it => !isItemDone(it));
      return true;
    });
    // In "Due Now", put the current active level bracket at the VERY TOP so the popup you just got is front-and-center!
    if (filter === "due") {
      tiersToShow = [...tiersToShow].sort((a, b) => {
        const aCur = (lvl >= a.minLvl && lvl <= a.maxLvl) ? 1 : 0;
        const bCur = (lvl >= b.minLvl && lvl <= b.maxLvl) ? 1 : 0;
        if (aCur !== bCur) return bCur - aCur;
        return b.minLvl - a.minLvl;
      });
    }

    if (!tiersToShow.length) {
      const nextTier = LEVEL_UPGRADE_ROADMAP.find(t => t.minLvl > lvl);
      listEl.innerHTML = `<div class="up-empty"><b>All caught up at Level ${lvl}!</b> ${nextTier ? `Next skill/build upgrade unlocks at <b>${escHtml(nextTier.label)} — ${escHtml(nextTier.title)}</b>.` : "Every build upgrade milestone is complete."}</div>`;
      return;
    }

    const TAG_LABEL = { skill: "Skill Gem", support: "Support", spirit: "Spirit Buff", gear: "Gear / Link", asc: "Ascendancy" };
    listEl.innerHTML = tiersToShow.map(tier => {
      const isCurrent = lvl >= tier.minLvl && lvl <= tier.maxLvl;
      const isUpcoming = lvl < tier.minLvl;
      const allDone = tier.items.every(it => isItemDone(it));
      const badgeHtml = isCurrent
        ? `<span class="pill pill-amber pill-xs">NEW AT YOUR LEVEL (Lvl ${lvl})</span>`
        : isUpcoming
          ? `<span class="pill pill-xs">Unlocks in ${tier.minLvl - lvl} lvl${tier.minLvl - lvl > 1 ? "s" : ""}</span>`
          : allDone
            ? `<span class="pill pill-green pill-xs">Done</span>`
            : `<span class="pill pill-blue pill-xs">Earlier Step</span>`;

      return `<div class="up-tier ${isCurrent ? "is-current" : ""} ${allDone ? "is-done" : ""}">
        <div class="up-tier-hdr">
          <div class="up-tier-left">
            <span class="up-lvl-badge">${escHtml(tier.label)}</span>
            <span class="up-tier-title">${escHtml(tier.title)}</span>
          </div>
          ${badgeHtml}
        </div>
        <div class="up-items">
          ${tier.items.map(it => {
            const autoDone = isRoadmapItemAutoDone(it, eqGemSet);
            const checked = !!state.checkedUpgrades[it.id] || autoDone;
            return `<label class="up-row ${checked ? "done" : ""}">
              <input type="checkbox" data-upid="${escHtml(it.id)}" ${checked ? "checked" : ""} />
              <div class="up-row-body">
                <div class="up-row-head">
                  <span class="up-tag ${escHtml(it.kind)}">${escHtml(TAG_LABEL[it.kind] || it.kind)}</span>
                  <span>${escHtml(it.head)}</span>
                  ${autoDone ? `<span class="pill pill-green pill-xs" title="Auto-detected in your live PoB2 Skills">${ico("check")} Auto</span>` : ""}
                </div>
                <div class="up-row-note">${formatSafeGuideText(it.note)}</div>
              </div>
            </label>`;
          }).join("")}
        </div>
      </div>`;
    }).join("");

    listEl.querySelectorAll("input[data-upid]").forEach(cb => {
      cb.onchange = () => {
        state.checkedUpgrades[cb.dataset.upid] = cb.checked;
        saveState();
        renderLevelUpgradeRoadmap();
      };
    });
  }

  function findPrimaryClearSkillGroupIndex(groups) {
    if (!Array.isArray(groups) || !groups.length) return -1;
    let idx = groups.findIndex(g => g && g.enabled !== false && g.role === "clear" && Array.isArray(g.gems) && g.gems[0]);
    if (idx >= 0) return idx;
    const sheetClear = String((pobSheet && pobSheet.clearSkillName) || "").trim().toLowerCase();
    if (sheetClear) {
      idx = groups.findIndex(g => g && g.enabled !== false && Array.isArray(g.gems) && g.gems[0] && String(g.gems[0].name || "").trim().toLowerCase() === sheetClear);
      if (idx >= 0) return idx;
    }
    idx = groups.findIndex(g => {
      if (!g || g.enabled === false || !Array.isArray(g.gems) || !g.gems[0]) return false;
      const nm = g.gems[0].name || "";
      const meta = lookupGemMeta(nm);
      return g.role !== "buff" && !(meta && meta.isSpirit) && getBaseSpiritCostForSkillName(nm) === 0;
    });
    if (idx >= 0) return idx;
    return groups.findIndex(g => g && Array.isArray(g.gems) && g.gems[0]);
  }

  function findSpiritBuffForClarity(groups) {
    if (!Array.isArray(groups) || !groups.length) return { idx: -1, hasClarityAnywhere: false, buffName: "" };
    let hasClarityAnywhere = false;
    let candidateIdx = -1;
    let candidateName = "";
    groups.forEach((g, gi) => {
      if (!g || g.enabled === false || !Array.isArray(g.gems) || !g.gems[0]) return;
      const leadName = g.gems[0].name || "";
      const meta = lookupGemMeta(leadName);
      const isSpBuff = g.role === "buff" || !!(meta && meta.isSpirit) || getBaseSpiritCostForSkillName(leadName) > 0;
      if (!isSpBuff) return;
      if (g.gems.some((gm, idx) => idx > 0 && gm && gm.enabled !== false && /\bclarity\b/i.test(gm.name || ""))) {
        hasClarityAnywhere = true;
      }
      if (candidateIdx < 0 && !/virtuous barrier/i.test(leadName) && g.gems.length < 6) {
        candidateIdx = gi;
        candidateName = leadName;
      }
    });
    return { idx: candidateIdx, hasClarityAnywhere, buffName: candidateName };
  }

  function swapEleArmamentToEfficiency(tierName = null) {
    const groups = Array.isArray(pobSkillsDraft) ? pobSkillsDraft : [];
    if (!groups.length) {
      showToast("Wait for PoB2 skills to load before swapping supports.");
      return;
    }
    const curLvl = Number((pobSheet && pobSheet.level) || state.level || 1);
    const targetEff = tierName || (curLvl >= 45 ? "Efficiency II" : "Efficiency I");
    const gi = findPrimaryClearSkillGroupIndex(groups);
    if (gi < 0) return;
    const grp = groups[gi];
    if (!grp || !Array.isArray(grp.gems) || !grp.gems.length) return;
    const leadName = grp.gems[0].name || grp.label || "Main Skill";
    const existingEffIdx = grp.gems.findIndex((gm, idx) => idx > 0 && /^efficiency\b/i.test(gm.name || ""));
    const eleIdx = grp.gems.findIndex((gm, idx) => idx > 0 && /elemental armament|elemental confluence|primal armament/i.test(gm.name || ""));
    let actionMsg = "";
    if (existingEffIdx > 0) {
      const oldName = grp.gems[existingEffIdx].name;
      if (oldName.toLowerCase() === targetEff.toLowerCase()) {
        showToast(`${targetEff} is already socketed on ${leadName}.`);
        return;
      }
      grp.gems[existingEffIdx].name = targetEff;
      actionMsg = `Upgraded ${oldName} → ${targetEff} on ${leadName}`;
    } else if (eleIdx > 0) {
      const oldName = grp.gems[eleIdx].name;
      grp.gems[eleIdx].name = targetEff;
      actionMsg = `Swapped ${oldName} → ${targetEff} on ${leadName}`;
    } else if (grp.gems.length < 6) {
      grp.gems.push({ name: targetEff, level: 1, quality: 0, enabled: true, count: 1 });
      actionMsg = `Linked ${targetEff} → ${leadName}`;
    } else {
      // Never silently overwrite the 6th support on a full 6-link skill when Elemental Armament isn't present!
      if (state.activeTab !== "skills") setTab("skills");
      skillsViewFilter = "all";
      renderPobSkillsManager(true);
      requestAnimationFrame(() => {
        const row = document.querySelector(`.poe2-skill-row[data-skill-gi="${gi}"]`);
        if (row) {
          row.scrollIntoView({ behavior: "smooth", block: "center" });
          row.style.borderColor = "var(--gold-bright, #e8c57b)";
          setTimeout(() => { row.style.borderColor = ""; }, 1800);
        }
      });
      showToast(`${leadName} already has 5 supports linked — remove one support to socket ${targetEff}.`);
      return;
    }
    const cleaned = sanitizeSkillDraftForSave(groups);
    postPobSkills({ skills: cleaned }, actionMsg);
  }

  const SKILL_NAME_ALIASES_GLOBAL = {
    "galvanic shards": "galvanic rounds",
    "shockburst rounds": "shockburst shards",
    "rapid clip": "fresh clip",
    "elemental confluence": "elemental armament",
    "primal armament": "elemental armament",
    "scattershot": "multishot",
    "concentrated effect": "concentrated area",
    "persistence": "prolonged duration",
    "splinter": "armour break",
    "fire infusion": "fire attunement",
    "cold infusion": "cold attunement",
    "lightning infusion": "lightning attunement",
    "summon demon magus": "demon magus",
    "summon raging spirits": "raging spirits",
    "bind spectre": "spectre",
    "raise spectre": "spectre",
    "spectre: {0}": "spectre",
  };

  function isSpectreSkillNameGlobal(nm) {
    const lo = String(nm || "").trim().toLowerCase();
    return lo.startsWith("spectre:") || lo === "bind spectre" || lo === "raise spectre";
  }

  function isActiveMinionSkillNameGlobal(nm, meta = null) {
    const lo = String(nm || "").trim().toLowerCase();
    if (!lo || /^cast on\b/.test(lo)) return false;
    if (isSpectreSkillNameGlobal(lo)) return true;
    if (/\b(skeleton|skeletal|spectre|zombie|raging spirits?|golem|companion|unearth|wolf pack|cackling companions?|demon magus)\b/i.test(lo)) return true;
    return Boolean(meta && /\bminion\b/i.test(meta.tags || "") && !/\bmeta\b|\btrigger\b/i.test(meta.tags || ""));
  }

  function isCountableSkillNameGlobal(nm, lead = null, meta = null) {
    const lo = String(nm || "").trim().toLowerCase();
    if (!lo || /^cast on\b/.test(lo)) return false;
    if (isActiveMinionSkillNameGlobal(lo, meta)) return true;
    if (lead && lead.skillMinion) return true;
    if (/\b(totem|ballista|dark effigy|mortar cannon)\b/i.test(lo)) return true;
    return Boolean(meta && /\b(minion|totem)\b/i.test(meta.tags || "") && !/\bmeta\b|\btrigger\b/i.test(meta.tags || ""));
  }

  function canonicalSkillKeyGlobal(nm) {
    const lo = String(nm || "").trim().toLowerCase().replace(/\s+/g, " ");
    if (!lo) return "";
    if (isSpectreSkillNameGlobal(lo)) return "spectre";
    return SKILL_NAME_ALIASES_GLOBAL[lo] || lo;
  }

  function gemBaseFamilyGlobal(nm) {
    const lo = String(nm || "").trim().toLowerCase().replace(/\s+/g, " ");
    if (!lo) return "";
    const stripped = lo.replace(/\s+(i|ii|iii|iv|v)$/i, "").trim();
    return SKILL_NAME_ALIASES_GLOBAL[lo] || SKILL_NAME_ALIASES_GLOBAL[stripped] || stripped;
  }

  function sanitizeGemForSave(gm) {
    const out = {
      ...gm,
      name: String((gm && gm.name) || "").trim(),
      level: Math.max(0, Math.min(40, Number((gm && gm.level) || 0))),
      quality: Math.max(0, Math.min(30, Number((gm && gm.quality) || 0))),
      enabled: gm && gm.enabled !== false,
      count: Math.max(1, Math.min(30, Math.round(Number((gm && gm.count) || 1))))
    };
    if (gm && typeof gm.skillMinion === "string" && gm.skillMinion.trim()) {
      out.skillMinion = gm.skillMinion.trim();
    }
    if (gm && gm.skillMinionSkill != null && gm.skillMinionSkill !== "" && Number.isFinite(Number(gm.skillMinionSkill))) {
      out.skillMinionSkill = Number(gm.skillMinionSkill);
    }
    return out;
  }

  function sanitizeSkillDraftForSave(rawDraft) {
    return (Array.isArray(rawDraft) ? rawDraft : [])
      .map(g => {
        const cleanGems = (Array.isArray(g && g.gems) ? g.gems : [])
          .filter(gm => (gm && gm.name ? String(gm.name).trim().length > 0 : false))
          .map(sanitizeGemForSave);
        return {
          ...g,
          label: (cleanGems[0] && cleanGems[0].name) || (g && g.label) || "",
          gems: cleanGems
        };
      })
      .filter(g => g.gems.length > 0);
  }

  function inferTargetSkillRoleGlobal(grp, leadName) {
    if (grp && grp.isMain) return "clear";
    if (grp && grp.isBoss) return "boss";
    const meta = lookupGemMeta(leadName);
    if ((meta && meta.isSpirit) || getBaseSpiritCostForSkillName(leadName) > 0) return "buff";
    return grp && grp.includeInFullDPS ? "clear" : "";
  }

  function convertRawTargetSkillsGlobal(rawList) {
    const out = [];
    const seen = new Set();
    for (const grp of (Array.isArray(rawList) ? rawList : [])) {
      if (!grp || grp.enabled === false || !Array.isArray(grp.gems) || !grp.gems.length) continue;
      const enabledGems = grp.gems.filter(g => g && g.enabled !== false && String(g.name || "").trim());
      if (!enabledGems.length) continue;
      const lead = enabledGems[0];
      const cname = String(lead.name || "").trim();
      const dedupKey = `${cname.toLowerCase()}|${enabledGems.slice(1).map(x => String(x.name || "").toLowerCase()).join(",")}`;
      if (seen.has(dedupKey)) continue;
      seen.add(dedupKey);
      const targetSups = enabledGems.slice(1).map(sp => ({
        name: String(sp.name || "").trim(),
        level: Number(sp.level || 1),
        quality: Number(sp.quality || 0),
        count: Math.max(1, Math.round(Number(sp.count || 1))),
        minLevel: 1,
        note: ""
      }));
      const role = inferTargetSkillRoleGlobal(grp, cname);
      const ws = Number(grp.weaponSet || 0);
      const lbl = String(grp.label || "").trim();
      const leadCount = Math.max(1, Math.min(30, Math.round(Number(lead.count || 1))));
      const leadMinion = (typeof lead.skillMinion === "string" && lead.skillMinion.trim())
        ? lead.skillMinion.trim()
        : ((typeof grp.skillMinion === "string" && grp.skillMinion.trim()) ? grp.skillMinion.trim() : "");
      const rawMinionSkill = lead.skillMinionSkill != null ? lead.skillMinionSkill : grp.skillMinionSkill;
      const leadMinionSkill = (rawMinionSkill != null && rawMinionSkill !== "" && Number.isFinite(Number(rawMinionSkill)))
        ? Number(rawMinionSkill) : null;
      out.push({
        name: cname,
        label: lbl && lbl.toLowerCase() !== cname.toLowerCase() ? lbl : "",
        canonicalKey: canonicalSkillKeyGlobal(cname),
        keyHint: ws === 1 ? "Set I" : (ws === 2 ? "Set II" : ""),
        role,
        weaponSet: ws,
        level: Number(lead.level || 0),
        quality: Number(lead.quality || 0),
        count: leadCount,
        skillMinion: leadMinion || undefined,
        skillMinionSkill: leadMinionSkill != null ? leadMinionSkill : undefined,
        rank: grp.isMain ? 1 : (grp.includeInFullDPS ? 2 : (role === "buff" ? 8 : 5)),
        supports: targetSups
      });
    }
    out.sort((a, b) => a.rank - b.rank);
    return out;
  }

  function computeTargetGemsOverviewStats() {
    const intel = getActiveTargetIntel();
    const rawTargetList = Array.isArray(intel.skills) ? intel.skills : [];
    if (!rawTargetList.length) return null;
    const targetEntries = convertRawTargetSkillsGlobal(rawTargetList);
    if (!targetEntries.length) return null;

    const byExact = new Map();
    const byKey = new Map();
    for (const entry of targetEntries) {
      const ex = entry.name.toLowerCase();
      if (!byExact.has(ex)) byExact.set(ex, entry);
      if (entry.canonicalKey && !byKey.has(entry.canonicalKey)) byKey.set(entry.canonicalKey, entry);
    }

    const groups = Array.isArray(pobSkillsDraft) && pobSkillsDraft.length
      ? pobSkillsDraft
      : ((pobSheet && Array.isArray(pobSheet.skills)) ? pobSheet.skills : []);
    const eqNames = new Set();
    const eqKeys = new Set();
    let matchedSkills = 0;
    let supportChanges = 0;
    let offTargetSkills = 0;

    for (const grp of groups) {
      const allGems = Array.isArray(grp && grp.gems) ? grp.gems : [];
      const leadName = (allGems[0] && allGems[0].name) ? String(allGems[0].name).trim() : "";
      if (!leadName) continue;
      eqNames.add(leadName.toLowerCase());
      const ck = canonicalSkillKeyGlobal(leadName);
      if (ck) eqKeys.add(ck);
      const gm = byExact.get(leadName.toLowerCase()) || (ck ? byKey.get(ck) : null) || null;
      if (!gm) {
        offTargetSkills++;
        continue;
      }
      matchedSkills++;
      const sups = allGems.slice(1);
      const targetSups = gm.supports || [];
      const targetSupNames = new Set(targetSups.map(s => s.name.toLowerCase()));
      const targetByFam = new Map(targetSups.map(s => [gemBaseFamilyGlobal(s.name), s]));
      const eqSupNames = new Set(sups.map(s => String(s.name || "").toLowerCase()));
      const eqFams = new Set(sups.map(s => gemBaseFamilyGlobal(s.name)));
      const missingSups = targetSups.filter(s => !eqSupNames.has(s.name.toLowerCase()) && !eqFams.has(gemBaseFamilyGlobal(s.name))).length;
      let wrongSups = 0, upgSups = 0;
      for (const s of sups) {
        const sLo = String(s.name || "").toLowerCase();
        const famT = targetByFam.get(gemBaseFamilyGlobal(s.name));
        const isEx = targetSupNames.has(sLo) || (famT && famT.name.toLowerCase() === sLo);
        if (!isEx) {
          if (famT) upgSups++;
          else wrongSups++;
        }
      }
      supportChanges += missingSups + wrongSups + upgSups;
    }

    const missingSkills = targetEntries.filter(g => !eqNames.has(g.name.toLowerCase()) && (!g.canonicalKey || !eqKeys.has(g.canonicalKey))).length;
    return {
      totalTargetSkills: targetEntries.length,
      matchedSkills: Math.min(targetEntries.length, targetEntries.length - missingSkills),
      missingSkills,
      supportChanges,
      offTargetSkills
    };
  }

  function renderPobSkillsManager(forceRender = false) {
    const body = document.getElementById("pobSkillsBody");
    const pill = document.getElementById("pobSkillsStatusPill");
    const pillTxt = document.getElementById("pobSkillsStatusText");
    const hint = document.getElementById("pobSkillsSummaryHint");
    if (!body) return;

    const groups = Array.isArray(pobSkillsDraft) ? pobSkillsDraft : [];
    const syncSkillsStatusPill = () => {
      if (pill) {
        const ready = !!(pobEngineStatus && pobEngineStatus.ready);
        pill.classList.toggle("is-on", ready && !pobSkillsLoading && !pobSkillsFreshScan);
        pill.classList.toggle("is-off", !ready);
        if (pillTxt) {
          if (!ready) pillTxt.textContent = "PoB2 Booting";
          else if (pobSkillsLoading) pillTxt.textContent = "Syncing…";
          else if (pobSkillsFreshScan) pillTxt.textContent = "Ready to Scan";
          else if (pobSkillsCustomActive) pillTxt.textContent = "Custom · PoB2 Live";
          else pillTxt.textContent = "PoB2 Live";
        }
      }
    };
    syncSkillsStatusPill();
    if (hint) {
      const clearGrp = groups.find(g => g.role === "clear") || groups[0];
      const leadGem = clearGrp && clearGrp.gems && clearGrp.gems[0];
      hint.textContent = leadGem
        ? `${leadGem.name} (Lv ${leadGem.level || "auto"}${leadGem.quality ? ` / ${leadGem.quality}%` : ""}) · ${groups.length} skill groups`
        : "Edit gem levels, quality, weapon sets, or paste Ctrl+C gems";
    }

    // MEDIUM-7 fix: do NOT tear down DOM / steal focus during background renderAll() while user is typing inside!
    const existingPaste = document.getElementById("pasteGemRawInput");
    if (existingPaste) pobPasteGemDraft = existingPaste.value;
    if (!forceRender && document.activeElement && body.contains(document.activeElement)) {
      return;
    }

    // Sync sleek glass header Clear All / Contextual Reset button
    const hdrClearBtn = document.getElementById("clearScanSkillsBtn");
    const hdrResetBtn = document.getElementById("resetPobSkillsBtn");
    const hasImpNow = Boolean(pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0);
    const hasGuideNow = hasActiveGuidePack() || isArcMercBuild();
    if (hdrClearBtn) {
      hdrClearBtn.disabled = !!pobSkillsLoading;
      hdrClearBtn.onclick = (e) => {
        const doClear = () => postPobSkills({ clearForScan: true }, "Cleared all skills — add your real gems using the picker below or F6 Ctrl+C!");
        if (groups.length > 0 && !pobSkillsFreshScan) {
          confirmTwice(e.currentTarget, "Clear All", doClear);
        } else {
          doClear();
        }
      };
    }
    if (hdrResetBtn) {
      const resetLbl = hasImpNow ? "Reset to Imported" : (hasGuideNow ? "Reset to Guide" : "Clear Skills");
      hdrResetBtn.style.display = (pobSkillsCustomActive || pobSkillsFreshScan) ? "inline-flex" : "none";
      if (hdrResetBtn.dataset.confirming !== "1") hdrResetBtn.textContent = resetLbl;
      hdrResetBtn.title = hasImpNow
        ? "Revert custom skill edits back to your imported character build"
        : (hasGuideNow ? "Revert custom skill edits back to the active Guide Pack" : "Clear custom skills");
      hdrResetBtn.disabled = !!pobSkillsLoading;
      hdrResetBtn.onclick = (e) => confirmTwice(e.currentTarget, resetLbl, () => {
        if (!hasImpNow && !hasGuideNow) {
          postPobSkills({ clearForScan: true }, "Cleared custom skills");
        } else {
          postPobSkills({ reset: true }, hasImpNow ? "Reset skills to imported build" : "Reset skills to guide build");
        }
      });
    }

    if (!pobEngineStatus.ready && !groups.length) {
      body.innerHTML = `<div class="muted" style="font-size:12px;">Waiting for embedded Path of Building 2 engine to load active skills…</div>`;
      renderSkillsInspectorRail({
        groups: [],
        spInfo: getStrictSpiritInfo(pobSheet),
        manaInfo: getManaSustainInfo(pobSheet),
        clearNameForMana: "Main Skill",
        curLvl: Number(state.level || 1),
        hasEff1: false,
        hasEff2: false,
        clarityTarget: { idx: -1, hasClarityAnywhere: false, buffName: "" }
      });
      return;
    }
    if (pobEngineStatus.ready && !pobGemCatalog.length && !pobGemCatalogLoading) {
      fetchPobGemCatalog(false);
    }

    const POE2_GEM_REQ_LEVELS = [0, 3, 6, 10, 14, 18, 22, 26, 31, 36, 41, 46, 52, 58, 64, 66, 72, 78, 84, 90];
    const maxGemLvlForChar = (cLvl) => {
      const lv = Math.max(1, Number(cLvl || 1));
      let best = 1;
      for (let idx = 0; idx < POE2_GEM_REQ_LEVELS.length; idx++) {
        if (lv >= POE2_GEM_REQ_LEVELS[idx]) best = idx + 1;
      }
      return best;
    };
    const isBuiltInGrantedSkill = (nm) => /^(crossbow shot|bow shot|quarterstaff strike|mace strike|spear stab|staff strike|wand shot|unarmed|default attack|empower medallion|virtuous barrier)\b/i.test(String(nm || "").trim());

    const activeCatalogCnt = pobGemCatalog.filter(g => !g.isSupport).length;
    const supportCatalogCnt = pobGemCatalog.filter(g => g.isSupport).length;
    const curLvl = Number((pobSheet && pobSheet.level) || state.level || 1);
    const defaultGemLvl = maxGemLvlForChar(curLvl);
    const arcMerc = isArcMercBuild();

    // Strict PoE 2 Spirit headroom (computed early so Herald 100-Sp vs 120-Sp target supports stay accurate!)
    const spInfo = getStrictSpiritInfo(pobSheet);
    const spiritTotal = spInfo.total;
    const spiritFree = spInfo.free;
    const spiritUsed = spInfo.used;
    const spiritPct = spiritTotal > 0 ? Math.min(100, Math.round((spiritUsed / spiritTotal) * 100)) : (spiritUsed > 0 ? 100 : 0);
    const spiritOver = spInfo.overcap;
    const liveAscName = String((pobSheet && pobSheet.ascendancyName) || state.charClass || "").toLowerCase();
    const isGemlingAsc = liveAscName.includes("gemling");

    const isSpectreSkillName = isSpectreSkillNameGlobal;
    const canonicalSkillKey = canonicalSkillKeyGlobal;
    const gemBaseFamily = gemBaseFamilyGlobal;
    const convertRawTargetSkills = convertRawTargetSkillsGlobal;

    // Build universal Target Skill map from Priority 1: Active Target Intel (Target Build or Guide Target Bundle), Priority 2: Bundled ARC Mercenary Guide
    const skillsIntel = getActiveTargetIntel();
    const guideTargetsByExact = new Map();
    const guideTargetsByKey = new Map();
    const guideOrderedSkills = [];
    let targetPlanSourceLabel = "";
    let isUniversalTargetPlan = false;

    const registerTargetEntries = (entries) => {
      for (const entry of entries) {
        const ex = entry.name.toLowerCase();
        if (!guideTargetsByExact.has(ex)) guideTargetsByExact.set(ex, entry);
        if (entry.canonicalKey && !guideTargetsByKey.has(entry.canonicalKey)) {
          guideTargetsByKey.set(entry.canonicalKey, entry);
        }
        guideOrderedSkills.push(entry);
      }
    };

    if (Array.isArray(skillsIntel.skills) && skillsIntel.skills.length > 0) {
      isUniversalTargetPlan = true;
      targetPlanSourceLabel = (skillsIntel.activeSkillSet && skillsIntel.activeSkillSet.title && skillsIntel.skillSets.length > 1)
        ? `${skillsIntel.sourceLabel} · ${skillsIntel.activeSkillSet.title}`
        : (skillsIntel.sourceLabel || "Target Build");
      registerTargetEntries(convertRawTargetSkills(skillsIntel.skills));
    } else if (arcMerc && liveBuildData && liveBuildData.ok && Array.isArray(liveBuildData.skills)) {
      targetPlanSourceLabel = (activeGuidePack && activeGuidePack.name) || "ARC Overdrive v2.1";
      const SK_PRIO = {
        SkillGemRapidShot: { rank: 1, keyHint: "RMB", role: "clear" },
        SkillGemGalvanicShards: { rank: 2, keyHint: "E", role: "boss" },
        SkillGemShockburstRounds: { rank: 3, keyHint: "Q", role: "" },
        SkillGemVoltaicMark: { rank: 4, keyHint: "W", role: "" },
        SkillGemEmergencyReload: { rank: 5, keyHint: "R", role: "" },
        SkillGemHeraldOfThunder: { rank: 6, keyHint: "30 Sp", role: "buff" },
        SkillGemWindDancer: { rank: 7, keyHint: "30 Sp", role: "buff" },
        SkillGemCombatFrenzy: { rank: 8, keyHint: "30 Sp", role: "buff" },
        SkillGemChargeInfusion: { rank: 9, keyHint: "30 Sp", role: "buff" },
        SkillGemAscendancyVirtuousBarrier: { rank: 10, keyHint: "0 Sp", role: "buff" },
      };
      const arcEntries = [];
      for (const sk of liveBuildData.skills) {
        if (curLvl < sk.minLevel || curLvl > sk.maxLevel) continue;
        const kid = String(sk.id || "").split("/").pop();
        if (curLvl >= 14 && /PermafrostBolts|FragmentationRounds|FrostBomb/.test(kid)) continue;
        const cname = prettyGemName(sk.id);
        const targetSups = (sk.supports || [])
          .filter(sp => curLvl >= sp.minLevel && curLvl <= sp.maxLevel)
          .map(sp => {
            let sname = prettyGemName(sp.id);
            let snote = stripBuildMarkup(sp.text);
            // At 120+ Spirit Overdrive on Herald of Thunder, swap <120-Sp Clarity II / Cannibalism I
            // targets to 0-Sp Blue Elemental Penetration & 0-Sp Red Execute II so 10R=10G=10B holds!
            if (kid === "SkillGemHeraldOfThunder" && curLvl >= 65 && spiritTotal >= 120) {
              if (/^clarity/i.test(sname)) {
                sname = "Elemental Penetration";
                snote = "BLUE (0 Sp · 120+ Sp swap for Clarity II — preserves exact 10B triple-tie!)";
              } else if (/^cannibalism/i.test(sname)) {
                sname = "Execute II";
                snote = "RED (0 Sp · 120+ Sp swap for Cannibalism I — preserves exact 10R triple-tie!)";
              }
            }
            return { name: sname, minLevel: sp.minLevel, note: snote };
          });
        const isOverdriveSpiritGated = (kid === "SkillGemCombatFrenzy" || kid === "SkillGemChargeInfusion") && spiritTotal < 120;
        arcEntries.push({
          name: cname,
          label: isOverdriveSpiritGated ? "Requires 120+ Spirit" : "",
          canonicalKey: canonicalSkillKey(cname),
          keyHint: (SK_PRIO[kid] && SK_PRIO[kid].keyHint) || "",
          role: (SK_PRIO[kid] && SK_PRIO[kid].role) || "",
          weaponSet: 0,
          level: 0,
          quality: kid === "SkillGemGalvanicShards" || kid === "SkillGemVoltaicMark" || kid === "SkillGemRapidShot" ? 20 : 0,
          spiritGated: isOverdriveSpiritGated ? 120 : 0,
          rank: (SK_PRIO[kid] && SK_PRIO[kid].rank) || 50,
          supports: targetSups
        });
      }
      arcEntries.sort((a, b) => a.rank - b.rank);
      registerTargetEntries(arcEntries);
    }

    const hasTargetSkills = guideOrderedSkills.length > 0;
    const findTargetForSkill = (leadName) => {
      if (!hasTargetSkills || !showGuideTargetsInGPanel) return null;
      const lo = String(leadName || "").trim().toLowerCase();
      if (!lo) return null;
      return guideTargetsByExact.get(lo) || guideTargetsByKey.get(canonicalSkillKey(lo)) || null;
    };

    // Tally live equipped support colors using authoritative PoB2 gem.color (for Gemling Gem Studded / Gem Enthusiast)
    let cntG = 0, cntR = 0, cntB = 0;
    const equippedLeadNames = new Set();
    const equippedLeadKeys = new Set();
    let hasCombatFrenzyOn = false;
    let hasChargeRegOn = false;
    let hasHeraldOn = false;
    let hasWindDancerOn = false;
    let hasClarityOn = false;
    let hasCannibalismOn = false;
    for (const grp of groups) {
      const gems = Array.isArray(grp.gems) ? grp.gems : [];
      const leadNm = (gems[0] && gems[0].name) || "";
      if (leadNm) {
        const leadLo = leadNm.toLowerCase();
        equippedLeadNames.add(leadLo);
        const ck = canonicalSkillKey(leadNm);
        if (ck) equippedLeadKeys.add(ck);
        if (grp.enabled !== false) {
          if (leadLo.includes("combat frenzy")) hasCombatFrenzyOn = true;
          if (leadLo.includes("charge regulation") || leadLo.includes("charge infusion")) hasChargeRegOn = true;
          if (leadLo.includes("herald of thunder")) hasHeraldOn = true;
          if (leadLo.includes("wind dancer")) hasWindDancerOn = true;
        }
      }
      if (grp.enabled === false) continue;
      for (const sp of gems.slice(1)) {
        if (!sp || !sp.name || sp.enabled === false) continue;
        const spLo = sp.name.toLowerCase();
        if (spLo.startsWith("clarity")) hasClarityOn = true;
        if (spLo.startsWith("cannibalism")) hasCannibalismOn = true;
        const oc = gemColorOrbClass(sp);
        if (oc === "orb-r") cntR++;
        else if (oc === "orb-b") cntB++;
        else cntG++;
      }
    }

    // Precompute full target gem diff across every equipped skill row for banner + right rail!
    let diffMatchedSkills = 0;
    let diffOffTargetSkills = 0;
    let diffWrongSupsTotal = 0;
    let diffMissingSupsTotal = 0;
    let diffUpgradeSupsTotal = 0;
    let firstMismatchGi = -1;
    let firstOffTargetGi = -1;
    const mismatchSkillNames = [];
    const offTargetSkillNames = [];
    const rowDiffByGi = new Map();

    if (hasTargetSkills && showGuideTargetsInGPanel) {
      groups.forEach((grp, gi) => {
        const allGems = Array.isArray(grp.gems) ? grp.gems : [];
        const leadName = (allGems[0] && allGems[0].name) || "";
        const sups = allGems.slice(1);
        const guideMatch = findTargetForSkill(leadName);
        if (!guideMatch) {
          diffOffTargetSkills++;
          if (firstOffTargetGi < 0) firstOffTargetGi = gi;
          if (leadName) offTargetSkillNames.push(leadName);
          rowDiffByGi.set(gi, { status: "off-target", guideMatch: null, missingTargetSups: [], wrongCount: 0, upgradeCount: 0, matchedSupCount: 0, targetSupCount: 0, spectreSwapNote: "" });
          return;
        }
        diffMatchedSkills++;
        const targetSups = guideMatch.supports || [];
        const targetSupNames = new Set(targetSups.map(s => s.name.toLowerCase()));
        const targetByFamily = new Map(targetSups.map(s => [gemBaseFamily(s.name), s]));
        const equippedSupNames = new Set(sups.map(s => (s.name || "").toLowerCase()));
        const equippedFamilies = new Set(sups.map(s => gemBaseFamily(s.name)));
        const missingTargetSups = targetSups.filter(s => !equippedSupNames.has(s.name.toLowerCase()) && !equippedFamilies.has(gemBaseFamily(s.name)));
        let wrongCount = 0;
        let upgradeCount = 0;
        let matchedSupCount = 0;
        for (const gm of sups) {
          const gLo = (gm.name || "").toLowerCase();
          const fam = gemBaseFamily(gm.name);
          const famTarget = targetByFamily.get(fam);
          const isExact = targetSupNames.has(gLo) || (famTarget && famTarget.name.toLowerCase() === gLo);
          const isUpgrade = !isExact && !!famTarget;
          if (isExact) matchedSupCount++;
          else if (isUpgrade) { upgradeCount++; matchedSupCount++; }
          else wrongCount++;
        }
        const spectreSwapNote = (isSpectreSkillName(leadName) && isSpectreSkillName(guideMatch.name) && leadName.toLowerCase() !== guideMatch.name.toLowerCase())
          ? guideMatch.name.replace(/^Spectre:\s*/i, "")
          : "";
        diffWrongSupsTotal += wrongCount;
        diffMissingSupsTotal += missingTargetSups.length;
        diffUpgradeSupsTotal += upgradeCount;
        const needsWork = wrongCount > 0 || missingTargetSups.length > 0 || upgradeCount > 0 || !!spectreSwapNote;
        if (needsWork) {
          if (firstMismatchGi < 0) firstMismatchGi = gi;
          if (leadName) mismatchSkillNames.push(leadName);
        }
        rowDiffByGi.set(gi, {
          status: needsWork ? "needs-work" : "matched",
          guideMatch,
          targetSups,
          targetSupNames,
          targetByFamily,
          missingTargetSups,
          wrongCount,
          upgradeCount,
          matchedSupCount,
          targetSupCount: targetSups.length,
          spectreSwapNote
        });
      });
    }

    // Live DPS & Real Mana/s sustain
    const clearDpsVal = Number((pobSheet && pobSheet.metrics && pobSheet.metrics.combinedDps) || 0);
    const bossInfo = getBossDpsInfo(pobSheet);
    const bossDpsVal = bossInfo ? bossInfo.dps : Number((pobSheet && pobSheet.bossDps) || 0);
    const apsVal = Number((pobSheet && pobSheet.metrics && pobSheet.metrics.speed) || 0);
    const manaInfo = getManaSustainInfo(pobSheet);
    const clearGrpIdxForMana = findPrimaryClearSkillGroupIndex(groups);
    const clearGrpForMana = clearGrpIdxForMana >= 0 ? groups[clearGrpIdxForMana] : groups[0];
    const clearNameForMana = (clearGrpForMana && clearGrpForMana.gems && clearGrpForMana.gems[0] && clearGrpForMana.gems[0].name)
      || (pobSheet && pobSheet.clearSkillName)
      || "Main Skill";
    const clearGems = (clearGrpForMana && Array.isArray(clearGrpForMana.gems)) ? clearGrpForMana.gems : [];
    const hasEleArm = clearGems.some((gm, idx) => idx > 0 && /elemental armament|elemental confluence|primal armament/i.test(gm.name || ""));
    const hasEff1 = clearGems.some((gm, idx) => idx > 0 && /^efficiency\s+i$/i.test((gm.name || "").trim()));
    const hasEff2 = clearGems.some((gm, idx) => idx > 0 && /^efficiency\s+ii$/i.test((gm.name || "").trim()));
    const clarityTarget = findSpiritBuffForClarity(groups);

    const missingGuideSkills = (hasTargetSkills && showGuideTargetsInGPanel)
      ? guideOrderedSkills.filter(g => !equippedLeadNames.has(g.name.toLowerCase()) && (!g.canonicalKey || !equippedLeadKeys.has(g.canonicalKey)))
      : [];

    const totalSupportChanges = diffWrongSupsTotal + diffMissingSupsTotal + diffUpgradeSupsTotal;
    const targetDiffSummary = (hasTargetSkills && showGuideTargetsInGPanel) ? {
      sourceLabel: targetPlanSourceLabel,
      totalTargetSkills: guideOrderedSkills.length,
      matchedSkills: diffMatchedSkills,
      missingSkills: missingGuideSkills.length,
      offTargetSkills: diffOffTargetSkills,
      supportChanges: totalSupportChanges,
      wrongSups: diffWrongSupsTotal,
      missingSups: diffMissingSupsTotal,
      upgradeSups: diffUpgradeSupsTotal,
      firstMismatchGi,
      firstOffTargetGi,
      mismatchSkillNames,
      offTargetSkillNames
    } : null;

    // Optional Guide Pack Gem & Spirit Notes for the player's current level
    let guideGemNotesHtml = "";
    const packGemAdv = activeGuidePack && activeGuidePack.gemAdvice;
    if (packGemAdv && typeof packGemAdv === "object") {
      const pickRule = (arr) => {
        if (!Array.isArray(arr) || !arr.length) return null;
        return arr.find(r => curLvl <= (Number(r.maxLevel) || 100)) || arr[arr.length - 1];
      };
      const advCards = [
        { title: "Skill Gems", rule: pickRule(packGemAdv.skill) },
        { title: "Spirit Budget", rule: pickRule(packGemAdv.spirit) },
        { title: "Support Priority", rule: pickRule(packGemAdv.support) },
        { title: "Boss & Defense Tip", rule: pickRule(packGemAdv.bossTip) }
      ].filter(x => x.rule && (x.rule.text || x.rule.warning));
      if (advCards.length) {
        guideGemNotesHtml = `
          <details class="poe2-guide-gem-notes">
            <summary>
              <span>Guide Gem &amp; Spirit Notes (Lv ${curLvl}) — ${escHtml(activeGuidePack.name || "Active Guide")}</span>
              <span class="dim" style="font-size:10.5px;font-weight:500;">Expand</span>
            </summary>
            <div class="poe2-guide-gem-grid">
              ${advCards.map(c => `
                <div class="poe2-guide-gem-card">
                  <div style="font-weight:700;color:var(--gold-bright);margin-bottom:3px;">${escHtml(c.title)}</div>
                  ${c.rule.text ? `<div>${formatSafeGuideText(c.rule.text)}</div>` : ""}
                  ${c.rule.warning ? `<div class="poe2-guide-gem-warn"><b>Watch out:</b> ${formatSafeGuideText(c.rule.warning)}</div>` : ""}
                </div>
              `).join("")}
            </div>
          </details>
        `;
      }
    }

    // Universal Target Gem Diff Summary Banner + Unified Multi-Stage Switcher
    let targetDiffBannerHtml = "";
    const skillSetSelHtml = stageSwitcherMod
      ? stageSwitcherMod.renderTargetHtml(omenCtx, { kind: "skillSet", fallbackAny: true, compact: true })
      : "";
    const charSkillSetHtml = stageSwitcherMod
      ? stageSwitcherMod.renderCharacterHtml(omenCtx, { kind: "skillSet", fallbackAny: true, label: "My Stage", compact: true })
      : "";
    const hasSkillSetSwitcher = Boolean(skillSetSelHtml);
    const hasSkillNotes = Boolean(skillsIntel.notes && skillsIntel.notes.trim().length > 0 && skillsIntel.hasIntel);
    const skillNotesBtnHtml = hasSkillNotes
      ? `<button id="skillsBuildNotesBtn" type="button" class="btn btn-sm btn-ghost" style="font-size:10.5px;padding:2px 8px;" title="Read target build notes">Notes</button>`
      : "";

    if (targetDiffSummary) {
      const allSynced = targetDiffSummary.missingSkills === 0 && targetDiffSummary.offTargetSkills === 0 && targetDiffSummary.supportChanges === 0;
      targetDiffBannerHtml = `
        <div class="poe2-target-diff-bar">
          <div class="poe2-target-diff-left">
            <span class="pill pill-pink pill-xs">Target Gems</span>
            <b style="color:#f4efe3;">${escHtml(targetDiffSummary.sourceLabel)}</b>
            <span class="pill ${targetDiffSummary.matchedSkills === targetDiffSummary.totalTargetSkills ? "pill-green" : "pill-amber"} pill-xs num">${targetDiffSummary.matchedSkills}/${targetDiffSummary.totalTargetSkills} Skills</span>
            ${targetDiffSummary.missingSkills > 0 ? `<button id="jumpMissingSkillsBtn" type="button" class="pill pill-pink pill-xs num" style="cursor:pointer;" title="Scroll to missing target skills to add">${targetDiffSummary.missingSkills} to Add</button>` : ""}
            ${targetDiffSummary.supportChanges > 0 ? `<span class="pill pill-amber pill-xs num" title="${targetDiffSummary.missingSups} missing · ${targetDiffSummary.wrongSups} to swap out · ${targetDiffSummary.upgradeSups} tier upgrades">${targetDiffSummary.supportChanges} Support Change${targetDiffSummary.supportChanges === 1 ? "" : "s"}</span>` : ""}
            ${targetDiffSummary.offTargetSkills > 0 ? `<span class="pill pill-red pill-xs num" title="Equipped skills not used in target build">${targetDiffSummary.offTargetSkills} Off-Target</span>` : ""}
            ${allSynced ? `<span class="pill pill-green pill-xs">${ico("check")} All Target Links Matched</span>` : ""}
          </div>
          <div class="poe2-target-diff-actions">
            ${charSkillSetHtml}
            ${skillSetSelHtml}
            ${skillNotesBtnHtml}
            ${!allSynced ? `<button id="toggleSkillsOnlyChangesBtn" type="button" class="btn btn-sm ${skillsDiffOnlyChanges ? "btn-brass" : "btn-ghost"}" style="font-size:10.5px;padding:2px 8px;" title="Hide already-matched skills and show only gems that need changing">${skillsDiffOnlyChanges ? "Showing Changes Only" : "Only Changes"}</button>` : ""}
          </div>
        </div>
      `;
    } else if (hasSkillSetSwitcher || hasSkillNotes || charSkillSetHtml) {
      targetDiffBannerHtml = `
        <div class="poe2-target-diff-bar">
          <div class="poe2-target-diff-left">
            ${(hasSkillSetSwitcher || hasSkillNotes) ? `<span class="pill pill-pink pill-xs">Target Gems</span><b style="color:#f4efe3;">${escHtml(skillsIntel.sourceLabel || "Target Build")}</b>` : `<span class="pill pill-amber pill-xs">My Character</span>`}
          </div>
          <div class="poe2-target-diff-actions">
            ${charSkillSetHtml}
            ${skillSetSelHtml}
            ${skillNotesBtnHtml}
          </div>
        </div>
      `;
    }

    const renderTierBadge = (gemName) => {
      const meta = lookupGemMeta(gemName);
      if (!meta || !meta.tier) return "";
      const isLate = meta.isSupport && meta.tier >= 4 && curLvl < 55;
      return `<span class="poe2-sup-tier ${isLate ? "late" : ""}" title="${isLate ? `Tier ${meta.tier} Uncut Support Gem (drops late Act 4 / Endgame)` : `Uncut Support Gem Tier ${meta.tier}`}">T${meta.tier}</span>`;
    };

    // Real Mana/s Header Strip HTML (ONLY show Elemental Armament swap button when character actually has Elemental Armament equipped!)
    let manaHeaderHtml = "";
    if (manaInfo && (manaInfo.burn > 0 || manaInfo.rec > 0)) {
      const isOom = manaInfo.burn > 0 && manaInfo.net < 0;
      const netSigned = `${manaInfo.net >= 0 ? "+" : ""}${manaInfo.net.toFixed(1)}/s`;
      const swapTargetTier = curLvl >= 45 ? "Efficiency II" : "Efficiency I";
      const swapPctLbl = curLvl >= 45 ? "-40%" : "-30%";
      const showEleSwapBtn = isOom && hasEleArm && !hasEff2;
      const showEffUpgradeBtn = isOom && hasEff1 && !hasEff2 && curLvl >= 45;
      const swapBtnText = showEffUpgradeBtn
        ? `Upgrade Efficiency I → Efficiency II (-40%)`
        : `Swap Ele Armament → ${swapTargetTier} (${swapPctLbl})`;
      const swapBtnTip = showEffUpgradeBtn
        ? `Upgrades Efficiency I to Efficiency II (-40% cost) on ${clearNameForMana}`
        : `Replaces Elemental Armament in-place on ${clearNameForMana} (never pushes an extra socket!)`;
      manaHeaderHtml = `
        <div class="poe2-mana-header-strip ${isOom ? "mana-oom" : "mana-ok"}">
          <div>
            <b style="color:${isOom ? "var(--crimson)" : "var(--sage)"};">${escHtml(clearNameForMana)} Burn: ${manaInfo.burn.toFixed(1)}/s</b>
            <span class="muted"> vs </span>
            <b>Boss Recovery: ${manaInfo.rec.toFixed(1)}/s</b>
            <span class="dim num"> (Regen ${manaInfo.regen.toFixed(1)} + Leech ${manaInfo.leech.toFixed(1)})</span>
            <span class="pill ${isOom ? "pill-red" : "pill-green"} pill-xs num" style="margin-left:6px;">Net ${netSigned}</span>
          </div>
          <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;">
            ${(showEleSwapBtn || showEffUpgradeBtn) ? `<button id="swapEffQuickBtn" type="button" class="btn btn-sm btn-brass" data-tier="${escHtml(swapTargetTier)}" title="${escHtml(swapBtnTip)}">${escHtml(swapBtnText)}</button>` : ""}
            ${isOom && clarityTarget.idx >= 0 && !clarityTarget.hasClarityAnywhere && spiritFree >= 10 ? `<button type="button" class="btn btn-sm pg-mana-quick" data-gi="${clarityTarget.idx}" data-gname="Clarity I" title="Link Clarity I (+10 Spirit) to ${escHtml(clarityTarget.buffName || "Spirit buff")}">+ Clarity I (+10 Sp)</button>` : ""}
          </div>
        </div>
      `;
    }

    // Inline Str/Dex/Int (have/need) Attribute Requirement Status from pobSheet.metrics
    const pmSk = (pobSheet && pobSheet.metrics) ? pobSheet.metrics : null;
    const attrReqHtml = pmSk ? (() => {
      const sHave = Math.round(Number(pmSk.str || 0)), sNeed = Math.round(Number(pmSk.reqStr || 0));
      const dHave = Math.round(Number(pmSk.dex || 0)), dNeed = Math.round(Number(pmSk.reqDex || 0));
      const iHave = Math.round(Number(pmSk.intel || 0)), iNeed = Math.round(Number(pmSk.reqInt || 0));
      const sBad = sNeed > 0 && sHave < sNeed;
      const dBad = dNeed > 0 && dHave < dNeed;
      const iBad = iNeed > 0 && iHave < iNeed;
      const anyBad = sBad || dBad || iBad;
      return `<div class="poe2-attr-req-strip num ${anyBad ? "has-deficit" : ""}" title="${anyBad ? "Attribute requirement deficit — check gems &amp; gear" : "Attributes vs gem &amp; gear requirements (have/need)"}">
        <span style="color:${sBad ? "var(--crimson-bright);font-weight:700" : "#f0a0a0"};">Str ${sHave}/${sNeed}</span>
        <span class="dim">·</span>
        <span style="color:${dBad ? "var(--crimson-bright);font-weight:700" : "#8ee0b0"};">Dex ${dHave}/${dNeed}</span>
        <span class="dim">·</span>
        <span style="color:${iBad ? "var(--crimson-bright);font-weight:700" : "#93c5fd"};">Int ${iHave}/${iNeed}</span>
      </div>`;
    })() : "";

    // Callout 1: Live Spirit Action Callout (all classes, ARC-aware — concise & actionable!)
    let spiritActionCalloutHtml = "";
    if (spiritTotal > 0 || spiritUsed > 0) {
      let spTone = "";
      let spIcon = ico("spirit");
      let spTag = "";
      let spMsg = "";
      const missingCoreBuff = (missingGuideSkills || []).find(ms =>
        getBaseSpiritCostForSkillName(ms.name) > 0 && !/virtuous barrier/i.test(ms.name)
      );
      if (spiritOver) {
        spTone = "is-crit";
        spIcon = ico("warn");
        spTag = `Spirit Overcap · ${spiritUsed}/${spiritTotal} Sp`;
        spMsg = `Over budget by <b>${Math.abs(spiritFree)} Spirit</b> — disable an aura or drop a Spirit-taxing support so PoE 2 does not automatically turn off your buff.`;
      } else if (hasCombatFrenzyOn && !hasChargeRegOn) {
        spTone = "is-warn";
        spIcon = ico("warn");
        spTag = `Spirit Action · ${spiritUsed}/${spiritTotal} Sp (${spiritFree} free)`;
        if (spiritTotal < 120) {
          spMsg = `<b>Combat Frenzy gives 0% DPS without Charge Regulation</b> (needs 120 Sp; you have ${spiritTotal} Sp). Turn <b>OFF</b> Combat Frenzy and slot <b>Clarity II (+20 Sp)</b> + <b>Cannibalism I (+15 Sp)</b> on Herald of Thunder (<b>95/100 Sp</b>) until you get <b>+${Math.max(1, 120 - spiritTotal)} Spirit</b> on Amulet or Body Armour!`;
        } else {
          spMsg = `<b>Combat Frenzy is ON without Charge Regulation</b> — enable <b>Charge Regulation (30 Sp bare)</b> to convert Frenzy Charges into Skill Speed &amp; Combat Prowess!`;
        }
      } else if (hasCombatFrenzyOn && hasChargeRegOn) {
        spTone = "is-ok";
        spIcon = ico("check");
        spTag = `120+ Spirit Overdrive Active · ${spiritUsed}/${spiritTotal} Sp (${spiritFree} free)`;
        spMsg = spiritFree === 0
          ? `Combat Frenzy + Charge Regulation paired cleanly at exact <b>${spiritUsed}/${spiritTotal} Sp</b> — keep Charge Regulation &amp; Combat Frenzy bare (0 headroom).`
          : `Combat Frenzy + Charge Regulation paired cleanly with <b>${spiritFree} Spirit</b> headroom.`;
      } else if (spiritFree >= 30 && groups.length > 0) {
        spTone = "is-warn";
        spIcon = ico("spirit");
        spTag = `Unreserved Spirit · ${spiritUsed}/${spiritTotal} Sp (${spiritFree} free)`;
        if (arcMerc && spiritTotal < 120 && hasHeraldOn && hasWindDancerOn && (!hasClarityOn || !hasCannibalismOn)) {
          spMsg = `You have <b>${spiritFree} free Spirit</b> — slot <b>Clarity II (+20 Sp)</b> + <b>Cannibalism I (+15 Sp)</b> on Herald of Thunder (<b>95/100 Sp</b>) until gear hits <b>120+ Spirit</b> for Overdrive!`;
        } else if (missingCoreBuff) {
          spMsg = `You have <b>${spiritFree} unreserved Spirit</b> — room to enable <b>${escHtml(missingCoreBuff.name)}</b> (${getBaseSpiritCostForSkillName(missingCoreBuff.name)} Sp).`;
        } else {
          spMsg = `You have <b>${spiritFree} unreserved Spirit</b> — room to activate another persistent buff or utility Spirit support (Clarity / Cannibalism / Vitality / Precision).`;
        }
      } else if (arcMerc && hasHeraldOn && hasWindDancerOn && hasClarityOn && hasCannibalismOn && spiritTotal < 120) {
        spTone = "is-ok";
        spIcon = ico("check");
        spTag = `100-Sp Sustain Active · ${spiritUsed}/${spiritTotal} Sp (${spiritFree} free)`;
        spMsg = `Herald + Wind Dancer + Clarity II + Cannibalism I running cleanly — add <b>+${Math.max(1, 120 - spiritTotal)} Spirit</b> on Amulet/Body Armour to unlock <b>120-Sp Combat Frenzy + Charge Regulation Overdrive</b>.`;
      }
      if (spMsg) {
        spiritActionCalloutHtml = `
          <div class="poe2-live-callout ${spTone}" role="status">
            <div class="poe2-live-callout-head">
              <span class="poe2-live-callout-ico">${spIcon}</span>
              <span class="poe2-live-callout-tag num">${spTag}</span>
            </div>
            <div class="poe2-live-callout-body">${spMsg}</div>
          </div>
        `;
      }
    }

    // Callout 2: Live Gemling Support Color Tracker (ONLY shown when Ascendancy is Gemling Legionnaire!)
    let gemlingTrackerHtml = "";
    const maxSupCol = Math.max(cntR, cntG, cntB);
    const isTripleTie10 = cntR >= 10 && cntR === cntG && cntG === cntB;
    const isAnyTripleTie = maxSupCol > 0 && cntR === cntG && cntG === cntB;
    if (isGemlingAsc) {
      const sHave = pmSk ? Math.floor(Number(pmSk.str || 0)) : 0;
      const dHave = pmSk ? Math.floor(Number(pmSk.dex || 0)) : 0;
      const iHave = pmSk ? Math.floor(Number(pmSk.intel || 0)) : 0;
      const capR = Math.floor(sHave / 5);
      const capG = Math.floor(dHave / 5);
      const capB = Math.floor(iHave / 5);
      const redStudded = maxSupCol > 0 && cntR === maxSupCol;
      const greenStudded = maxSupCol > 0 && cntG === maxSupCol;
      const blueStudded = maxSupCol > 0 && cntB === maxSupCol;
      const needR = Math.max(0, 10 - cntR);
      const needG = Math.max(0, 10 - cntG);
      const needB = Math.max(0, 10 - cntB);
      const trimR = Math.max(0, cntR - 10);
      const trimG = Math.max(0, cntG - 10);
      const trimB = Math.max(0, cntB - 10);
      const attrGaps = [];
      if (pmSk && capR < 10) attrGaps.push(`+${Math.max(1, 50 - sHave)} Str`);
      if (pmSk && capG < 10) attrGaps.push(`+${Math.max(1, 50 - dHave)} Dex`);
      if (pmSk && capB < 10) attrGaps.push(`+${Math.max(1, 50 - iHave)} Int`);

      let actionText = "";
      if (isTripleTie10) {
        actionText = `<b>${cntR}R = ${cntG}G = ${cntB}B Triple-Tie Locked!</b> All 3 <b>Gem Studded</b> bonuses (Crit Immunity, -40% Move Penalty, -30% Skill Cost) &amp; all 3 <b>Gem Enthusiast</b> bonuses (+5% Life/MS/Mana) are ACTIVE.`;
      } else {
        const adds = [];
        if (needR > 0) adds.push(`<b style="color:#f0a0a0;">+${needR} Red</b>`);
        if (needG > 0) adds.push(`<b style="color:#8ee0b0;">+${needG} Green</b>`);
        if (needB > 0) adds.push(`<b style="color:#93c5fd;">+${needB} Blue</b>`);
        const trims = [];
        if (trimR > 0) trims.push(`drop ${trimR} Red`);
        if (trimG > 0) trims.push(`drop ${trimG} Green`);
        if (trimB > 0) trims.push(`drop ${trimB} Blue`);
        const missingBonuses = [];
        if (!redStudded) missingBonuses.push("Crit Immunity");
        if (!greenStudded) missingBonuses.push("-40% Move Penalty");
        if (!blueStudded) missingBonuses.push("-30% Skill Cost");
        const parts = [];
        if (trims.length) parts.push(`Trim excess (${trims.join(" &amp; ")} off utility skills to hit 10)`);
        if (adds.length) parts.push(`Add ${adds.join(" &amp; ")} (0-Spirit utility slots on Herald / Wind Dancer / Voltaic Mark / Emergency Reload)`);
        const effSwapNote = (hasEff1 || hasEff2) && !blueStudded
          ? ` — then swap <b>Efficiency → Elemental Armament II</b> (+25% MORE DPS)!`
          : "";
        const attrWarnNote = attrGaps.length
          ? ` <span style="color:var(--gold-bright);">(Attr cap needs ${attrGaps.join(", ")} for 10/10/10!)</span>`
          : "";
        actionText = `${parts.join(" and ")} for <b>10R = 10G = 10B</b>${missingBonuses.length ? ` → unlocks <b>${missingBonuses.join(" &amp; ")}</b>` : ""}${effSwapNote}${attrWarnNote}`;
      }

      const capMeta = pmSk
        ? `<span class="poe2-gemling-caps num" title="Attribute Support Capacity: 1 support per 5 Str/Dex/Int">Cap: <b style="color:${capR >= 10 ? "#f0a0a0" : "var(--crimson-bright)"};">${capR}R</b> · <b style="color:${capG >= 10 ? "#8ee0b0" : "var(--crimson-bright)"};">${capG}G</b> · <b style="color:${capB >= 10 ? "#93c5fd" : "var(--crimson-bright)"};">${capB}B</b></span>`
        : "";
      gemlingTrackerHtml = `
        <div class="poe2-live-callout poe2-gemling-callout ${isTripleTie10 ? "is-ok" : "is-gold"}" role="status">
          <div class="poe2-gemling-top">
            <div class="poe2-live-callout-head">
              <span class="poe2-live-callout-ico">${ico("spark")}</span>
              <span class="poe2-live-callout-tag">Gemling Gem Studded</span>
              <span class="poe2-gemling-counts num">
                <span style="color:#f0a0a0;"><span class="socket-orb orb-r"></span>${cntR}R</span>
                <span class="dim">·</span>
                <span style="color:#8ee0b0;"><span class="socket-orb orb-g"></span>${cntG}G</span>
                <span class="dim">·</span>
                <span style="color:#93c5fd;"><span class="socket-orb orb-b"></span>${cntB}B</span>
              </span>
              ${capMeta}
            </div>
            <div class="poe2-gemling-badges">
              <span class="poe2-gs-badge ${redStudded ? "is-active-r" : ""}" title="Red most numerous (or tied): Hits against you have no Critical Damage Bonus">${redStudded ? ico("check") : ""} Crit Immunity [R]</span>
              <span class="poe2-gs-badge ${greenStudded ? "is-active-g" : ""}" title="Green most numerous (or tied): 40% less Movement Speed Penalty while using Skills">${greenStudded ? ico("check") : ""} -40% Move Pen [G]</span>
              <span class="poe2-gs-badge ${blueStudded ? "is-active-b" : ""}" title="Blue most numerous (or tied): Skills have 30% less Cost">${blueStudded ? ico("check") : ""} -30% Cost [B]</span>
            </div>
          </div>
          <div class="poe2-live-callout-body">${actionText}</div>
        </div>
      `;
    }

    const tallyStatusPillHtml = isGemlingAsc
      ? (isTripleTie10
        ? `<span class="pill pill-green pill-xs" style="font-size:9.5px;">${ico("check")} 10R=10G=10B Triple-Tie</span>`
        : (isAnyTripleTie
          ? `<span class="pill pill-green pill-xs" style="font-size:9.5px;">${ico("check")} ${cntR}=${cntG}=${cntB} Tied</span>`
          : (cntG >= cntR && cntG >= cntB && cntG > 0
            ? `<span class="pill pill-amber pill-xs" style="font-size:9.5px;">Green Highest · Tie 10/10/10</span>`
            : `<span class="pill pill-amber pill-xs" style="font-size:9.5px;">Balance 10R=10G=10B</span>`)))
      : "";

    // Priority Missing Gems & Slot-Wise Level-Up / Quality / Links Queue (Universal + ARC-aware!)
    const getSkillSlotPriorityRank = (leadName, grpRole, guideMatch) => {
      if (guideMatch && Number.isFinite(Number(guideMatch.rank)) && Number(guideMatch.rank) < 50) {
        return Number(guideMatch.rank);
      }
      if (grpRole === "clear") return 1;
      if (grpRole === "boss") return 2;
      const lo = String(leadName || "").toLowerCase();
      if (/voltaic|mark|curse|exposure|galvanic|contagion|despair|conductivity|flammability|hypothermia|orb of storms|reload/i.test(lo)) return 4;
      if (grpRole === "buff" || getBaseSpiritCostForSkillName(leadName) > 0) return 8;
      return 6;
    };
    const getQualityPriorityInfo = (leadName, grpRole, guideMatch) => {
      const lo = String(leadName || "").toLowerCase();
      if (arcMerc) {
        if (lo.includes("shockburst")) return { prio: 1, tag: "20%Q #1", note: "+2 fragments (+25% MORE boss DPS)" };
        if (lo.includes("voltaic mark")) return { prio: 2, tag: "20%Q #2", note: "+Extra Lightning burst (Trial 4 scales!)" };
        if (lo.includes("rapid shot")) return { prio: 3, tag: "20%Q #3", note: "Before Trial 4 Adv. Thaumaturgy (+20–26% MORE AS)" };
        return null;
      }
      if (guideMatch && Number(guideMatch.quality || 0) >= 20) {
        return { prio: grpRole === "clear" ? 1 : (grpRole === "boss" ? 2 : 3), tag: "20%Q Target", note: "Target build runs 20% Quality" };
      }
      if (curLvl >= 50 && (grpRole === "clear" || grpRole === "boss")) {
        return { prio: grpRole === "clear" ? 1 : 2, tag: grpRole === "clear" ? "20%Q #1" : "20%Q #2", note: "Primary DPS skill quality" };
      }
      return null;
    };

    const missingGemActions = [];
    if (hasCombatFrenzyOn && !hasChargeRegOn && spiritTotal < 120) {
      const cfGi = groups.findIndex(g => g && g.enabled !== false && g.gems && g.gems[0] && /combat frenzy/i.test(g.gems[0].name || ""));
      missingGemActions.push({
        prio: 0,
        kind: "spirit-off",
        actionLabel: "Turn OFF",
        pillCls: "pill-red",
        gemName: "Combat Frenzy",
        isSupport: false,
        slotName: "Spirit Buff",
        detail: `Frees 30 Sp (0% DPS without Charge Regulation at ${spiritTotal} Sp)`,
        gi: cfGi
      });
    }
    if (hasTargetSkills && showGuideTargetsInGPanel) {
      // 1. Missing active skills (non-spirit-gated first; 120-Sp gated clearly tagged at end!)
      missingGuideSkills.forEach(ms => {
        const isGated = Number(ms.spiritGated || 0) > spiritTotal;
        const isVirtBarrier = /virtuous barrier/i.test(ms.name || "");
        if (isVirtBarrier && curLvl < 60) return;
        const baseRank = Number(ms.rank || 50);
        missingGemActions.push({
          prio: isGated ? (90 + baseRank) : (baseRank * 10),
          kind: isGated ? "gated-skill" : "missing-skill",
          actionLabel: isGated ? `Needs ${ms.spiritGated}+ Sp` : (isVirtBarrier ? "3rd Trial" : "Cut Skill"),
          pillCls: isGated ? "pill-amber" : "pill-pink",
          gemName: ms.name,
          isSupport: false,
          slotName: ms.role === "clear" ? "Clear Slot" : (ms.role === "boss" ? "Boss Slot" : (ms.role === "buff" ? "Spirit Slot" : "Active Slot")),
          detail: isGated
            ? `Hold until gear hits ${ms.spiritGated}+ Spirit`
            : (isVirtBarrier ? "Granted by 3rd Ascendancy Trial (run bare 0 Sp)" : `Cut Lv ${defaultGemLvl} Uncut Gem${ms.supports && ms.supports.length ? ` (${ms.supports.length} target links)` : ""}`),
          gi: -1,
          msObj: ms
        });
      });

      // 2. Per-equipped-skill tier upgrades, missing supports & off-target swaps ordered by slot priority
      groups.forEach((grp, gi) => {
        const rDiff = rowDiffByGi.get(gi);
        if (!rDiff || !rDiff.guideMatch) return;
        const lead = (grp.gems && grp.gems[0]) || { name: "" };
        const sups = (grp.gems || []).slice(1);
        const slotRank = getSkillSlotPriorityRank(lead.name, grp.role, rDiff.guideMatch);
        const isBuffRow = getBaseSpiritCostForSkillName(lead.name) > 0;
        const baseBuffSp = isBuffRow ? getBaseSpiritCostForSkillName(lead.name) : 0;

        // Tier upgrades (e.g., Cooldown Recovery I -> II)
        sups.forEach((gm, si) => {
          const gmi = si + 1;
          const fam = gemBaseFamily(gm.name);
          const famTarget = rDiff.targetByFamily.get(fam);
          const isExact = rDiff.targetSupNames.has((gm.name || "").toLowerCase()) || (famTarget && famTarget.name.toLowerCase() === (gm.name || "").toLowerCase());
          if (!isExact && famTarget) {
            const tm = lookupGemMeta(famTarget.name);
            missingGemActions.push({
              prio: slotRank * 10 + 1,
              kind: "upgrade-sup",
              actionLabel: "Upgrade Tier",
              pillCls: "pill-amber",
              gemName: famTarget.name,
              oldName: gm.name,
              tier: tm && tm.tier ? tm.tier : 0,
              isSupport: true,
              slotName: lead.name,
              detail: `Replace ${gm.name} → ${famTarget.name}`,
              gi,
              gmi
            });
          }
        });

        // Missing target supports
        (rDiff.missingTargetSups || []).forEach((gt, idx) => {
          const tm = lookupGemMeta(gt.name);
          const extraSp = isBuffRow ? getSpiritSupportExtraCost(gt.name, baseBuffSp) : { total: 0 };
          const needLinkNum = sups.length + idx + 2; // 2 = active + 1st sup -> 5L/6L
          const jewellerTag = needLinkNum === 5 ? " · Needs 5L (Greater Jeweller's)" : (needLinkNum >= 6 ? " · Needs 6L (Perfect Jeweller's)" : "");
          const colOrb = gemColorOrbClass(gt.name);
          const colLabel = colOrb === "orb-r" ? "Red" : (colOrb === "orb-b" ? "Blue" : "Green");
          const colorTieHint = isGemlingAsc && !isTripleTie10 && ((colOrb === "orb-r" && cntR < 10) || (colOrb === "orb-b" && cntB < 10))
            ? ` · Builds 10R=10G=10B (${colLabel})`
            : "";
          missingGemActions.push({
            prio: slotRank * 10 + 2 + idx * 0.1,
            kind: "missing-sup",
            actionLabel: extraSp.total > 0 ? `+${extraSp.total} Sp` : "Cut & Link",
            pillCls: extraSp.total > 0 ? "pill-blue" : "pill-gold",
            gemName: gt.name,
            tier: tm && tm.tier ? tm.tier : 0,
            isSupport: true,
            slotName: lead.name,
            detail: `${colLabel}${tm && tm.tier ? ` T${tm.tier}` : ""}${colorTieHint}${jewellerTag}`,
            gi,
            spiritLocked: isBuffRow && extraSp.total > 0 && extraSp.total > spiritFree
          });
        });

        // Off-target supports equipped (swap out)
        sups.forEach((gm, si) => {
          const gmi = si + 1;
          const fam = gemBaseFamily(gm.name);
          const famTarget = rDiff.targetByFamily.get(fam);
          const isExact = rDiff.targetSupNames.has((gm.name || "").toLowerCase()) || (famTarget && famTarget.name.toLowerCase() === (gm.name || "").toLowerCase());
          const isUpgrade = !isExact && !!famTarget;
          if (!isExact && !isUpgrade) {
            const extraSp = isBuffRow ? getSpiritSupportExtraCost(gm.name, baseBuffSp) : { total: 0 };
            missingGemActions.push({
              prio: extraSp.total > 0 ? 5 : (slotRank * 10 + 6),
              kind: "swap-out",
              actionLabel: extraSp.total > 0 ? `Drop (+${extraSp.total}Sp)` : "Swap Out",
              pillCls: "pill-red",
              gemName: gm.name,
              isSupport: true,
              slotName: lead.name,
              detail: extraSp.total > 0
                ? `Stealing +${extraSp.total} Spirit on ${lead.name}`
                : (isGemlingAsc && gemColorOrbClass(gm) === "orb-g" && cntG > 10
                  ? `Excess Green breaking 10R=10G=10B tie on ${lead.name}`
                  : `Not in ${targetPlanSourceLabel} for ${lead.name}`),
              gi,
              gmi
            });
          }
        });
      });
    }
    missingGemActions.sort((a, b) => a.prio - b.prio);

    // Slot-Wise Level-Up, Links & Quality Priority Queue (Ranked #1 -> #N across equipped active skills)
    const slotUpgradeQueue = [];
    groups.forEach((grp, gi) => {
      const allGems = Array.isArray(grp.gems) ? grp.gems : [];
      const lead = allGems[0];
      if (!lead || !lead.name) return;
      if (isBuiltInGrantedSkill(lead.name)) return;
      const rDiff = rowDiffByGi.get(gi) || null;
      const guideMatch = rDiff ? rDiff.guideMatch : null;
      if (rDiff && rDiff.status === "off-target" && grp.enabled === false) return;
      const slotRank = getSkillSlotPriorityRank(lead.name, grp.role, guideMatch);
      const curGemLvl = Math.max(0, Number(lead.level || 0));
      const curGemQual = Math.max(0, Number(lead.quality || 0));
      const lvlCap = defaultGemLvl;
      const lvlGap = curGemLvl > 0 ? Math.max(0, lvlCap - curGemLvl) : 0;
      const equippedSupsCnt = allGems.slice(1).filter(s => s && s.name).length;
      const targetSupsCnt = guideMatch && Array.isArray(guideMatch.supports) ? guideMatch.supports.length : 0;
      const linkGap = targetSupsCnt > 0 ? Math.max(0, targetSupsCnt - equippedSupsCnt) : 0;
      const qualInfo = getQualityPriorityInfo(lead.name, grp.role, guideMatch);
      const needsQual = !!(qualInfo && curGemQual < 20);
      const isSpiritGatedOff = Boolean(arcMerc && spiritTotal < 120 && /combat frenzy|charge regulation|charge infusion/i.test(lead.name));
      slotUpgradeQueue.push({
        gi,
        rank: isSpiritGatedOff ? (90 + slotRank) : slotRank,
        name: lead.name,
        role: grp.role || "",
        enabled: grp.enabled !== false,
        curGemLvl,
        lvlCap,
        lvlGap,
        curGemQual,
        needsQual,
        qualInfo,
        equippedSupsCnt,
        targetSupsCnt,
        linkGap,
        isSpiritGatedOff
      });
    });
    slotUpgradeQueue.sort((a, b) => a.rank - b.rank || b.lvlGap - a.lvlGap);

    const underLeveledCount = slotUpgradeQueue.filter(s => !s.isSpiritGatedOff && s.lvlGap > 0).length;
    const missingActionableCount = missingGemActions.filter(a => a.kind !== "gated-skill").length;
    const totalLinkGaps = slotUpgradeQueue.filter(s => !s.isSpiritGatedOff && s.linkGap > 0).length;
    const hasQueueContent = missingGemActions.length > 0 || slotUpgradeQueue.length > 0;

    let gemPriorityQueueHtml = "";
    if (hasQueueContent) {
      const visibleMissing = skillsQueueShowAllMissing ? missingGemActions : missingGemActions.slice(0, 8);
      const hiddenMissingCnt = Math.max(0, missingGemActions.length - visibleMissing.length);
      gemPriorityQueueHtml = `
        <details id="skillsPriorityQueueDetails" class="poe2-gem-queue-panel" ${skillsPriorityQueueOpen ? "open" : ""}>
          <summary class="poe2-gem-queue-summary">
            <div class="poe2-gem-queue-title">
              <span class="poe2-live-callout-ico">${ico("spark")}</span>
              <span>Gem Priority Queue</span>
              ${missingActionableCount > 0 ? `<span class="pill pill-amber pill-xs num">${missingActionableCount} Missing / Swap</span>` : `<span class="pill pill-green pill-xs">${ico("check")} Links Matched</span>`}
              ${underLeveledCount > 0 ? `<span class="pill pill-pink pill-xs num">${underLeveledCount} Under Lv ${defaultGemLvl}</span>` : `<span class="pill pill-green pill-xs num">Levels Capped (Lv ${defaultGemLvl})</span>`}
              ${totalLinkGaps > 0 ? `<span class="pill pill-blue pill-xs num">${totalLinkGaps} Need Jeweller's</span>` : ""}
            </div>
            <span class="dim" style="font-size:10.5px;">Click any item to jump to slot</span>
          </summary>
          <div class="poe2-gem-queue-grid">
            <div class="poe2-gem-queue-col">
              <div class="poe2-gem-queue-col-hdr">
                <span>1. Missing &amp; Swap Order (Get In First)</span>
                <span class="dim num">${missingGemActions.length} item${missingGemActions.length === 1 ? "" : "s"}</span>
              </div>
              ${visibleMissing.length ? `<div class="poe2-gem-queue-list">
                ${visibleMissing.map((act, idx) => {
                  const iconHtml = act.isSupport
                    ? renderSupportGemVisual(act.gemName, 18)
                    : resolveSkillMedallionVisual(act.gemName, 20, "default");
                  const quickBtn = act.kind === "missing-sup" && !act.spiritLocked && act.gi >= 0
                    ? `<button type="button" class="btn btn-sm btn-ghost pg-q-add-sup" data-gi="${act.gi}" data-gname="${escHtml(act.gemName)}" title="Slot ${escHtml(act.gemName)} into ${escHtml(act.slotName)} in PoB2 sim">+ Sim</button>`
                    : (act.kind === "upgrade-sup" && act.gi >= 0
                      ? `<button type="button" class="btn btn-sm btn-ghost pg-q-upg-sup" data-gi="${act.gi}" data-gmi="${act.gmi}" data-gname="${escHtml(act.gemName)}" title="Upgrade to ${escHtml(act.gemName)} in PoB2 sim">↑ Sim</button>`
                      : (act.kind === "spirit-off" && act.gi >= 0
                        ? `<button type="button" class="btn btn-sm btn-ghost pg-q-toggle-off" data-gi="${act.gi}" title="Disable ${escHtml(act.gemName)} in PoB2 sim">Off</button>`
                        : ""));
                  return `<div class="poe2-gem-q-row ${act.kind === "gated-skill" ? "is-gated" : ""}" data-q-gi="${act.gi}" data-q-kind="${escHtml(act.kind)}" role="button" tabindex="0">
                    <span class="poe2-gem-q-rank num">#${idx + 1}</span>
                    <span class="poe2-gem-q-ico">${iconHtml}</span>
                    <div class="poe2-gem-q-info">
                      <div class="poe2-gem-q-name">
                        <b>${escHtml(act.gemName)}</b>
                        <span class="dim">→ ${escHtml(act.slotName)}</span>
                      </div>
                      <div class="poe2-gem-q-sub">${escHtml(act.detail)}</div>
                    </div>
                    <span class="pill ${escHtml(act.pillCls)} pill-xs">${escHtml(act.actionLabel)}</span>
                    ${quickBtn}
                  </div>`;
                }).join("")}
              </div>
              ${(hiddenMissingCnt > 0 || skillsQueueShowAllMissing && missingGemActions.length > 8) ? `<button id="skillsQueueToggleMoreBtn" type="button" class="btn btn-sm btn-ghost" style="margin-top:6px;width:100%;justify-content:center;font-size:10.5px;">${skillsQueueShowAllMissing ? "Show Top 8 Only" : `Show All ${missingGemActions.length} Missing / Swap Gems (+${hiddenMissingCnt} more)`}</button>` : ""}`
              : `<div class="dim" style="font-size:11.5px;padding:8px 4px;">All target skills and supports are matched!</div>`}
            </div>

            <div class="poe2-gem-queue-col">
              <div class="poe2-gem-queue-col-hdr">
                <span>2. Level-Up, Links &amp; Quality Order (By Slot)</span>
                <span class="dim num">Char Lv ${curLvl} → Max Gem Lv ${defaultGemLvl}</span>
              </div>
              ${slotUpgradeQueue.length ? `<div class="poe2-gem-queue-list">
                ${slotUpgradeQueue.map((sq, idx) => {
                  const roleTag = sq.role === "clear" ? "Clear" : (sq.role === "boss" ? "Boss" : (sq.role === "buff" ? "Spirit" : "Utility"));
                  const lvlPill = sq.isSpiritGatedOff
                    ? `<span class="pill pill-amber pill-xs">Hold (120+ Sp)</span>`
                    : (sq.lvlGap > 0
                      ? `<button type="button" class="poe2-gem-gap-pill is-lvl pg-quick-lvl" data-gi="${sq.gi}" data-target-lvl="${sq.lvlCap}" title="Cut Lv ${sq.lvlCap} Uncut Gem (currently Lv ${sq.curGemLvl}, -${sq.lvlGap} behind cap) — Click to preview Lv ${sq.lvlCap} in PoB2">Lv ${sq.curGemLvl}→${sq.lvlCap}</button>`
                      : `<span class="pill pill-green pill-xs num">Lv ${sq.curGemLvl}</span>`);
                  const linkNeedNum = sq.targetSupsCnt + 1;
                  const jewellerName = linkNeedNum >= 6 ? "Perfect Jeweller's (6L)" : (linkNeedNum === 5 ? "Greater Jeweller's (5L)" : "Lesser Jeweller's (4L)");
                  const linkPill = !sq.isSpiritGatedOff && sq.linkGap > 0
                    ? `<span class="pill pill-blue pill-xs num" title="Equipped ${sq.equippedSupsCnt}/${sq.targetSupsCnt} supports — needs ${jewellerName}">${sq.equippedSupsCnt}/${sq.targetSupsCnt}L</span>`
                    : "";
                  const qualPill = !sq.isSpiritGatedOff && sq.needsQual && sq.qualInfo
                    ? `<button type="button" class="poe2-gem-gap-pill is-qual pg-quick-qual" data-gi="${sq.gi}" data-target-qual="20" title="${escHtml(sq.qualInfo.note)} — Click to preview 20%Q in PoB2">${escHtml(sq.qualInfo.tag)}</button>`
                    : (sq.curGemQual >= 20 ? `<span class="pill pill-green pill-xs num">20%Q</span>` : "");
                  const subParts = [];
                  if (sq.isSpiritGatedOff) subParts.push("Turn OFF until 120+ Spirit");
                  else {
                    if (sq.lvlGap > 0) subParts.push(`Cut Lv ${sq.lvlCap} Uncut Gem (+${sq.lvlGap} lvl${sq.lvlGap === 1 ? "" : "s"})`);
                    if (sq.linkGap > 0) subParts.push(`Open ${sq.targetSupsCnt} links (${jewellerName})`);
                    if (sq.needsQual && sq.qualInfo) subParts.push(sq.qualInfo.note);
                    if (!subParts.length) subParts.push("Up to date for your level");
                  }
                  return `<div class="poe2-gem-q-row ${sq.isSpiritGatedOff ? "is-gated" : ""}" data-q-gi="${sq.gi}" data-q-kind="slot" role="button" tabindex="0">
                    <span class="poe2-gem-q-rank num">#${idx + 1}</span>
                    <span class="poe2-gem-q-ico">${resolveSkillMedallionVisual(sq.name, 20, sq.role || "default")}</span>
                    <div class="poe2-gem-q-info">
                      <div class="poe2-gem-q-name">
                        <b>${escHtml(sq.name)}</b>
                        <span class="dim">${escHtml(roleTag)}</span>
                      </div>
                      <div class="poe2-gem-q-sub">${escHtml(subParts.join(" · "))}</div>
                    </div>
                    <div class="poe2-gem-q-pills">${lvlPill}${linkPill}${qualPill}</div>
                  </div>`;
                }).join("")}
              </div>`
              : `<div class="dim" style="font-size:11.5px;padding:8px 4px;">No active skills detected yet.</div>`}
            </div>
          </div>
        </details>
      `;
    }

    body.innerHTML = `
      <div class="poe2-g-topbar">
        <div class="poe2-spirit-meter" title="${escHtml(spInfo.warning || "Live strict Spirit reservation from embedded Path of Building 2")}">
          <span class="poe2-spirit-orb">S</span>
          <div>
            <div style="font-weight:700;color:${spiritOver ? "var(--crimson)" : (spInfo.zeroHeadroom ? "var(--gold-bright)" : "var(--gold-bright)")};line-height:1.1;">
              Spirit: ${spiritUsed} / ${spiritTotal}
              <span class="muted" style="font-weight:500;">(${spiritOver ? `${spiritFree} OVERCAP!` : `${spiritFree} free`})</span>
              ${spInfo.zeroHeadroom ? `<span class="pill pill-amber pill-xs" style="margin-left:4px;font-size:9.5px;">0 headroom — don't add mult supports!</span>` : ""}
              ${spiritOver ? `<span class="pill pill-red pill-xs" style="margin-left:4px;font-size:9.5px;">Buff Disabled!</span>` : ""}
            </div>
            <div class="poe2-spirit-bar" style="margin-top:3px;"><div class="poe2-spirit-fill ${spiritOver ? "over" : ""}" style="transform:scaleX(${(spiritPct / 100).toFixed(4)});"></div></div>
          </div>
        </div>
        ${attrReqHtml}
        <div class="poe2-color-tally" title="${isGemlingAsc ? "Equipped active support colors — Gemling 'Gem Studded' activates each color tied for highest (10R = 10G = 10B activates ALL THREE!)" : "Equipped active support gem color tally"}">
          <span class="dim" style="font-size:10px;text-transform:uppercase;letter-spacing:.04em;">Supports:</span>
          <span class="ct-item" style="color:var(--crimson);"><span class="socket-orb orb-r"></span>${cntR}</span>
          <span class="ct-item" style="color:var(--sage);"><span class="socket-orb orb-g"></span>${cntG}</span>
          <span class="ct-item" style="color:var(--cyan);"><span class="socket-orb orb-b"></span>${cntB}</span>
          ${tallyStatusPillHtml}
        </div>
        ${hasTargetSkills ? `<label class="pob-cfg-inline" style="font-size:11px;cursor:pointer;" title="Overlay target build skills, off-target swaps, tier upgrades, and missing ghost sockets right on each row">
          <input type="checkbox" id="toggleGuideTargetsG" ${showGuideTargetsInGPanel ? "checked" : ""} /> Show Target Diff
        </label>` : ""}
      </div>

      ${targetDiffBannerHtml}
      ${spiritActionCalloutHtml}
      ${gemlingTrackerHtml}
      ${gemPriorityQueueHtml}
      ${guideGemNotesHtml}
      ${manaHeaderHtml}

      <div class="gem-picker-bar">
        <div class="gem-picker-wrap">
          <input id="addSkillPickerInput" type="text" class="gem-picker-input" autocomplete="off" spellcheck="false"
            placeholder="+ Cut / Add Skill or Spirit Gem (${activeCatalogCnt || "all"} PoE 2 1.0 gems)…" aria-label="Search and add Skill or Spirit Gem" />
          <div id="addSkillPickerMenu" class="gem-picker-menu" style="display:none;" role="listbox"></div>
        </div>
      </div>

      ${pobSkillsFreshScan ? `<div class="subbox" style="margin-bottom:10px;border-color:var(--sage);background:var(--sage-bg);color:var(--sage-bright);font-size:12px;">
        <b>Clean Slate Ready:</b> Search &amp; pick your real <b>Skill / Spirit Gems</b> above (or press <b>Ctrl+C</b> on Skill Gems in PoE 2's <b>G</b> panel while <b>F6</b> is ON), then click any ghost socket or <b>+ Add Support…</b> to link supports!
      </div>` : ""}

      <div class="poe2-g-rows">
        ${(() => {
          if (!groups.length) {
            return `<div class="subbox muted" style="text-align:center;font-size:12px;">0 real skills added yet — search &amp; pick a Skill Gem above, or press <b>Ctrl+C</b> on a Skill Gem in PoE 2!</div>`;
          }
          const icons = window.ICONS || window.ARC_ICONS || {};
          const rowHtmlArr = groups.map((grp, gi) => {
            const allGems = Array.isArray(grp.gems) ? grp.gems : [];
            const lead = allGems[0] || { name: "", level: defaultGemLvl, quality: 0, enabled: true };
            const sups = allGems.slice(1);
            const leadOrb = gemColorOrbClass(lead);
            const accentCls = leadOrb === "orb-r" ? "accent-r" : (leadOrb === "orb-b" ? "accent-b" : "accent-g");
            const leadMeta = lookupGemMeta(lead.name);
            const isMinionActive = isActiveMinionSkillNameGlobal(lead.name, leadMeta);
            const isCountableSkill = isCountableSkillNameGlobal(lead.name, lead, leadMeta);
            const isSpiritSkill = !!(leadMeta && leadMeta.isSpirit) || getBaseSpiritCostForSkillName(lead.name) > 0;
            const isPersistentBuff = isSpiritSkill && !isMinionActive;
            if (skillsViewFilter === "active" && isPersistentBuff) return "";
            if (skillsViewFilter === "buffs" && !isSpiritSkill) return "";
            if (skillsSearchQuery) {
              const sq = skillsSearchQuery.toLowerCase();
              const matchLead = (lead.name || "").toLowerCase().includes(sq);
              const matchSup = sups.some(s => (s.name || "").toLowerCase().includes(sq));
              if (!matchLead && !matchSup) return "";
            }
            const baseBuffSp = isSpiritSkill ? getBaseSpiritCostForSkillName(lead.name) : 0;
            const rowDiff = rowDiffByGi.get(gi) || null;
            const guideMatch = rowDiff ? rowDiff.guideMatch : null;
            const isOffTargetSkill = !!(rowDiff && rowDiff.status === "off-target");
            const isRowNeedsWork = !!(rowDiff && rowDiff.status === "needs-work");
            const isRowMatchedExact = !!(rowDiff && rowDiff.status === "matched");
            if (skillsDiffOnlyChanges && hasTargetSkills && showGuideTargetsInGPanel && isRowMatchedExact) {
              return "";
            }
            const targetSups = (rowDiff && rowDiff.targetSups) || [];
            const targetSupNames = (rowDiff && rowDiff.targetSupNames) || new Set();
            const targetByFamily = (rowDiff && rowDiff.targetByFamily) || new Map();
            const missingTargetSups = (rowDiff && rowDiff.missingTargetSups) || [];
            const wsNum = Number(grp.weaponSet || 0);
            const statChip = grp.role === "clear" && clearDpsVal > 0
              ? `<span class="pill pill-green pill-xs num">${Math.round(clearDpsVal).toLocaleString()} DPS · ${apsVal.toFixed(1)} APS</span>`
              : (grp.role === "boss" && bossDpsVal > 0
                ? `<span class="pill pill-red pill-xs num" title="${escHtml((bossInfo && bossInfo.tip) || "")}">${Math.round(bossDpsVal).toLocaleString()} Boss${bossInfo && bossInfo.sub ? ` (${escHtml(bossInfo.sub)})` : ""}</span>`
                : (isPersistentBuff
                  ? `<span class="pill pill-blue pill-xs">${grp.enabled !== false ? `Spirit ON (${baseBuffSp})` : "Spirit OFF"}</span>`
                  : ""));
            const emblemInner = resolveSkillMedallionVisual(lead.name, 34, grp.role || "default");

            const slotsHtml = [];
            sups.forEach((gm, si) => {
              const gmi = si + 1;
              const fam = gemBaseFamily(gm.name);
              const famTarget = targetByFamily.get(fam);
              const isExactTarget = !!guideMatch && (targetSupNames.has((gm.name || "").toLowerCase()) || (famTarget && famTarget.name.toLowerCase() === (gm.name || "").toLowerCase()));
              const isFamilyUpgrade = !!guideMatch && !isExactTarget && !!famTarget;
              const isTargetHit = isExactTarget || isFamilyUpgrade;
              const isOffTargetSup = !!guideMatch && !isTargetHit;
              if (slotsHtml.length > 0) slotsHtml.push(`<span class="poe2-link-bar"></span>`);
              const supTitle = isExactTarget
                ? "Matches Target Build"
                : (isFamilyUpgrade
                  ? `Lower-tier version equipped · Upgrade to ${famTarget.name} once it drops`
                  : (isOffTargetSup
                    ? "Not in Target Build — swap this out"
                    : "Equipped support"));
              const isSupDisabled = gm.enabled === false;
              slotsHtml.push(`<span class="poe2-sup-slot filled pg-sup-toggle ${isTargetHit ? "matched" : (isOffTargetSup ? "off-target" : "")} ${isSupDisabled ? "is-off" : ""}" data-gi="${gi}" data-gmi="${gmi}" role="button" tabindex="0" title="${escHtml(supTitle)} · Click to ${isSupDisabled ? "enable" : "disable"} · Click × to unsocket">
                ${renderSupportGemVisual(gm.name, 18)}
                <span class="poe2-sup-name">${escHtml(gm.name)}</span>
                ${renderTierBadge(gm.name)}
                ${isExactTarget ? `<span class="poe2-sup-check" title="Matches target build">${ico("check")}</span>` : ""}
                ${isFamilyUpgrade ? `<button type="button" class="poe2-sup-tier late pg-upgrade-sup" data-gi="${gi}" data-gmi="${gmi}" data-gname="${escHtml(famTarget.name)}" style="cursor:pointer;" title="Replace ${escHtml(gm.name)} with ${escHtml(famTarget.name)} once you cut it in-game">↑ ${escHtml(famTarget.name)}</button>` : ""}
                ${isOffTargetSup ? `<span class="poe2-sup-swap-tag" title="Not in target build — drop or replace">Swap Out</span>` : ""}
                <button type="button" class="gem-sup-rm pg-del" data-gi="${gi}" data-gmi="${gmi}" aria-label="Remove ${escHtml(gm.name)}">×</button>
              </span>`);
            });
            // Always show ALL missing target supports (never hide them behind wrong equipped supports!)
            const ghostsToShow = missingTargetSups;
            if (ghostsToShow.length > 0 && rowDiff && rowDiff.wrongCount > 0) {
              slotsHtml.push(`<span class="poe2-swap-divider" title="Target supports to slot into ${escHtml(lead.name)}">Swap In</span>`);
            }
            ghostsToShow.forEach((gt, gti) => {
              if (slotsHtml.length > 0 && !(gti === 0 && rowDiff && rowDiff.wrongCount > 0)) {
                slotsHtml.push(`<span class="poe2-link-bar dimmed"></span>`);
              }
              const extraSp = isPersistentBuff ? getSpiritSupportExtraCost(gt.name, baseBuffSp) : { total: 0 };
              const spiritLocked = isPersistentBuff && extraSp.total > 0 && extraSp.total > spiritFree;
              if (spiritLocked) {
                slotsHtml.push(`<button type="button" class="poe2-sup-slot ghost spirit-locked" disabled title="Needs +${extraSp.total} Spirit headroom — socketing at ${spiritFree} headroom disables this buff!">
                  ${renderSupportGemVisual(gt.name, 18, "opacity:.45;")}
                  <span class="poe2-sup-name">${escHtml(gt.name)}</span>
                  <span class="spirit-lock-tag">${ico("lockSm")} +${extraSp.total} Sp</span>
                </button>`);
              } else {
                slotsHtml.push(`<button type="button" class="poe2-sup-slot ghost pg-add-ghost" data-gi="${gi}" data-gname="${escHtml(gt.name)}" title="Target link: ${escHtml(gt.note || gt.name)}${extraSp.total > 0 ? ` (+${extraSp.total} Spirit)` : ""} — Click to slot into ${escHtml(lead.name)}">
                  ${renderSupportGemVisual(gt.name, 18, "opacity:.75;")}
                  <span class="poe2-sup-name">+ ${escHtml(gt.name)}</span>
                  ${extraSp.total > 0 ? `<span class="poe2-sup-tier" title="Reserves +${extraSp.total} Spirit">+${extraSp.total}Sp</span>` : renderTierBadge(gt.name)}
                </button>`);
              }
            });
            const emptyCount = Math.max(0, 5 - sups.length - ghostsToShow.length);
            for (let ei = 0; ei < emptyCount; ei++) {
              if (slotsHtml.length > 0) slotsHtml.push(`<span class="poe2-link-bar dimmed"></span>`);
              slotsHtml.push(`<span class="poe2-sup-slot empty" title="Open support socket — use the + Support search box">○</span>`);
            }

            const rowTargetPill = isOffTargetSkill
              ? `<span class="pill pill-red pill-xs" title="Not in ${escHtml(targetPlanSourceLabel)} — safe to drop once swapped">Drop / Off-Target</span>`
              : (isRowMatchedExact
                ? `<span class="pill pill-green pill-xs" title="All target links matched">${ico("check")} Target</span>`
                : (isRowNeedsWork && rowDiff
                  ? `<span class="pill pill-amber pill-xs num" title="Target links matched vs required">${rowDiff.matchedSupCount}/${rowDiff.targetSupCount} Target${rowDiff.wrongCount ? ` · ${rowDiff.wrongCount} drop` : ""}</span>`
                  : ""));
            const spectreBadge = (rowDiff && rowDiff.spectreSwapNote)
              ? `<span class="pill pill-pink pill-xs" title="Target build binds Spectre: ${escHtml(rowDiff.spectreSwapNote)}">Bind: ${escHtml(rowDiff.spectreSwapNote)}</span>`
              : "";
            const syncRowBtn = (isRowNeedsWork && guideMatch && targetSups.length > 0)
              ? `<button type="button" class="btn btn-sm btn-ghost pg-sync-row-target" data-gi="${gi}" data-tname="${escHtml(guideMatch.name)}" style="font-size:10px;padding:2px 7px;color:#ecc4d7;border-color:rgba(212,106,156,0.30);" title="Replace this row's supports in PoB2 sim with all ${targetSups.length} target links">Sync Links</button>`
              : "";

            return `
            <div class="poe2-skill-row ${accentCls} ${isOffTargetSkill ? "is-off-target" : (isRowMatchedExact ? "is-target-matched" : "")} ${grp.enabled === false ? "is-disabled" : ""}" data-skill-gi="${gi}" style="${pobSkillsLastGroup === gi ? "border-color:var(--sage);" : ""}">
              <div class="poe2-skill-left">
                <input type="checkbox" class="psg-en" data-gi="${gi}" ${grp.enabled !== false ? "checked" : ""} title="Enable / toggle this skill" />
                <div class="poe2-gem-medallion ${leadOrb}" title="${escHtml(lead.name)} (${escHtml((leadMeta && leadMeta.tags) || "Skill Gem")})">
                  ${emblemInner}
                  <span class="poe2-gem-lvl-badge">L${Number(lead.level || 0) || "?"}</span>
                </div>
                <div class="poe2-skill-meta">
                  <div class="poe2-skill-title-row">
                    <span class="poe2-skill-title" title="${escHtml(lead.name)}">${escHtml(lead.name || "Unnamed Skill")}</span>
                    ${guideMatch && guideMatch.keyHint ? `<span class="keycap" style="font-size:9px;padding:0 4px;">${escHtml(guideMatch.keyHint)}</span>` : ""}
                    ${rowTargetPill}
                    ${spectreBadge}
                  </div>
                  <div class="poe2-skill-sub">
                    <span>Lv <input type="number" min="0" max="40" class="poe2-mini-num pg-lvl" data-gi="${gi}" data-gmi="0" value="${Number(lead.level || 0)}" title="Gem level" /></span>
                    ${(!isBuiltInGrantedSkill(lead.name) && Number(lead.level || 0) > 0 && Number(lead.level || 0) < defaultGemLvl) ? `<button type="button" class="poe2-gem-gap-pill is-lvl pg-quick-lvl" data-gi="${gi}" data-target-lvl="${defaultGemLvl}" title="Char Lv ${curLvl} can equip Lv ${defaultGemLvl} gems (currently Lv ${Number(lead.level || 0)}) — Click to preview Lv ${defaultGemLvl} in PoB2">↑ Lv ${defaultGemLvl}</button>` : ""}
                    <span>Q <input type="number" min="0" max="30" class="poe2-mini-num pg-qual" data-gi="${gi}" data-gmi="0" value="${Number(lead.quality || 0)}" title="Gem quality %" />%</span>
                    ${(() => {
                      const qi = !isBuiltInGrantedSkill(lead.name) ? getQualityPriorityInfo(lead.name, grp.role, guideMatch) : null;
                      return (qi && Number(lead.quality || 0) < 20)
                        ? `<button type="button" class="poe2-gem-gap-pill is-qual pg-quick-qual" data-gi="${gi}" data-target-qual="20" title="${escHtml(qi.note)} — Click to preview 20%Q in PoB2">${escHtml(qi.tag)}</button>`
                        : "";
                    })()}
                    ${(isCountableSkill || Number(lead.count || 1) > 1 || (guideMatch && Number(guideMatch.count || 1) > 1)) ? `<span title="Active minion / totem / instance count in PoB2 DPS &amp; Spirit">×<input type="number" min="1" max="30" class="poe2-mini-num pg-cnt" data-gi="${gi}" data-gmi="0" value="${Math.max(1, Number(lead.count || 1))}" aria-label="Skill instance count" /></span>` : ""}
                    ${(guideMatch && Number(guideMatch.count || 1) > 1 && Math.max(1, Number(lead.count || 1)) !== Number(guideMatch.count)) ? `<span class="pill pill-amber pill-xs num" title="Target build uses ×${guideMatch.count} active instances">Target ×${guideMatch.count}</span>` : ""}
                    <span class="poe2-ws-group" title="Weapon Set binding (I / II / Both)">
                      <button type="button" class="poe2-ws-btn psg-ws-pill ${wsNum === 1 ? "active" : ""}" data-gi="${gi}" data-ws="1">I</button>
                      <button type="button" class="poe2-ws-btn psg-ws-pill ${wsNum === 2 ? "active" : ""}" data-gi="${gi}" data-ws="2">II</button>
                      <button type="button" class="poe2-ws-btn psg-ws-pill ${wsNum === 0 ? "active" : ""}" data-gi="${gi}" data-ws="0">I+II</button>
                    </span>
                  </div>
                  <div class="poe2-skill-sub">
                    <select class="pob-cfg-select psg-role" data-gi="${gi}" title="Skill role" style="font-size:10px;padding:1px 4px;">
                      <option value="clear" ${grp.role === "clear" ? "selected" : ""}>Clear (Main)</option>
                      <option value="boss" ${grp.role === "boss" ? "selected" : ""}>Boss</option>
                      <option value="buff" ${grp.role === "buff" ? "selected" : ""}>Spirit Buff</option>
                      <option value="" ${!["clear", "boss", "buff"].includes(grp.role) ? "selected" : ""}>Utility</option>
                    </select>
                    ${!isPersistentBuff ? `<label class="poe2-fulldps-lbl ${grp.includeInFullDPS ? "is-on" : ""}" title="Include this skill in PoB2 Full DPS calculation"><input type="checkbox" class="psg-fulldps" data-gi="${gi}" ${grp.includeInFullDPS ? "checked" : ""} />Full DPS</label>` : ""}
                    ${statChip}
                  </div>
                </div>
              </div>
              <div class="poe2-socket-strip">
                ${slotsHtml.join("")}
                ${allGems.length < 10 ? `<div class="gem-picker-wrap compact" style="margin-left:8px;flex:0 1 165px;min-width:135px;">
                  <input type="text" class="gem-picker-input add-sup-picker-input" data-gi="${gi}" autocomplete="off" spellcheck="false"
                    placeholder="+ Support (${supportCatalogCnt || "search"})…" aria-label="Search and add support gem for ${escHtml(lead.name)}" />
                  <div class="gem-picker-menu add-sup-picker-menu" data-gi="${gi}" style="display:none;" role="listbox"></div>
                </div>` : ""}
                <div class="poe2-row-actions">
                  ${syncRowBtn}
                  <button type="button" class="btn btn-sm btn-ghost psg-del-grp" data-gi="${gi}" title="Remove entire skill row" aria-label="Remove skill group">×</button>
                </div>
              </div>
            </div>`;
          }).filter(Boolean);
          if (!rowHtmlArr.length) {
            return `<div class="subbox muted" style="text-align:center;font-size:12px;display:flex;align-items:center;justify-content:center;gap:10px;flex-wrap:wrap;">
              <span>${skillsDiffOnlyChanges && !skillsSearchQuery && skillsViewFilter === "all" ? "All equipped skills match the target build!" : `No skills match the current filter${skillsSearchQuery ? ` ("${escHtml(skillsSearchQuery)}")` : ""}.`}</span>
              <button id="skillsResetFilterBtn" type="button" class="btn btn-sm btn-ghost">Show All Skills</button>
            </div>`;
          }
          return rowHtmlArr.join("");
        })()}

        ${missingGuideSkills.length ? `
          <div id="missingTargetSkillsSection" class="poe2-missing-skills-hdr">
            <span>Missing Target Skills (${missingGuideSkills.length} to Cut / Add for ${escHtml(targetPlanSourceLabel)})</span>
            <span style="font-weight:500;text-transform:none;letter-spacing:0;color:var(--text-2);font-size:10.5px;">Click "+ Add w/ Links" to preview in PoB2 sim</span>
          </div>
        ` : ""}

        ${missingGuideSkills.map(ms => {
          const msEmb = resolveSkillMedallionVisual(ms.name, 34, ms.role || "default");
          const supListStr = (ms.supports || []).map(s => s.name).join("||");
          return `
          <div class="poe2-skill-row is-ghost">
            <div class="poe2-skill-left">
              <div class="poe2-gem-medallion ${gemColorOrbClass(ms.name)}" style="opacity:.86;">
                ${msEmb}
              </div>
              <div class="poe2-skill-meta">
                <div class="poe2-skill-title-row">
                  <span class="poe2-skill-title" style="color:#ecc4d7;">${escHtml(ms.name)}</span>
                  ${Number(ms.count || 1) > 1 ? `<span class="pill pill-amber pill-xs num" title="Target active count">×${Number(ms.count)}</span>` : ""}
                  ${Number(ms.spiritGated || 0) > spiritTotal ? `<span class="pill pill-amber pill-xs" title="Hold until gear reaches ${Number(ms.spiritGated)}+ Spirit">Needs ${Number(ms.spiritGated)}+ Sp</span>` : `<span class="pill pill-pink pill-xs">Add Skill</span>`}
                  ${ms.keyHint ? `<span class="keycap" style="font-size:9px;padding:0 4px;">${escHtml(ms.keyHint)}</span>` : ""}
                </div>
                <div class="poe2-skill-sub">
                  <span>${ms.label ? `${escHtml(ms.label)} · ` : ""}${ms.supports.length ? `${ms.supports.length} target link${ms.supports.length === 1 ? "" : "s"}` : "Target build skill"}${ms.quality >= 20 ? " · 20%Q priority" : ""} · Not in your equipped gems yet</span>
                </div>
              </div>
            </div>
            <div class="poe2-socket-strip">
              ${ms.supports.slice(0, 6).map((sp, i) => `
                ${i > 0 ? `<span class="poe2-link-bar dimmed"></span>` : ""}
                <span class="poe2-sup-slot ghost" style="pointer-events:none;opacity:.88;">
                  ${renderSupportGemVisual(sp.name, 18)}
                  <span class="poe2-sup-name">${escHtml(sp.name)}</span>
                  ${renderTierBadge(sp.name)}
                </span>
              `).join("")}
              <div class="poe2-row-actions" style="margin-left:auto;">
                ${ms.supports.length ? `<button type="button" class="btn btn-sm btn-brass pg-add-guide-skill" data-sname="${escHtml(ms.name)}" data-srole="${escHtml(ms.role)}" data-sws="${Number(ms.weaponSet || 0)}" data-scount="${Math.max(1, Number(ms.count || 1))}" data-sminion="${escHtml(ms.skillMinion || "")}" data-sminionskill="${ms.skillMinionSkill != null ? escHtml(String(ms.skillMinionSkill)) : ""}" data-ssups="${escHtml(supListStr)}" title="Add ${escHtml(ms.name)} with all ${ms.supports.length} target supports to your PoB2 sim">+ Add w/ Links</button>` : ""}
                <button type="button" class="btn btn-sm ${ms.supports.length ? "btn-ghost" : "btn-brass"} pg-add-guide-skill" data-sname="${escHtml(ms.name)}" data-srole="${escHtml(ms.role)}" data-sws="${Number(ms.weaponSet || 0)}" data-scount="${Math.max(1, Number(ms.count || 1))}" data-sminion="${escHtml(ms.skillMinion || "")}" data-sminionskill="${ms.skillMinionSkill != null ? escHtml(String(ms.skillMinionSkill)) : ""}" data-ssups="" title="Add bare ${escHtml(ms.name)} gem">${ms.supports.length ? "+ Bare" : "+ Add Skill"}</button>
              </div>
            </div>
          </div>`;
        }).join("")}
      </div>

      <details style="margin-top:10px;">
        <summary class="dim" style="font-size:11px;cursor:pointer;">Advanced: Paste raw Ctrl+C Gem text</summary>
        <div style="display:flex;gap:6px;flex-wrap:wrap;margin-top:6px;align-items:center;">
          <textarea id="pasteGemRawInput" rows="2" class="mono-textarea" style="flex:1 1 220px;" placeholder="Paste a PoE 2 Ctrl+C Skill / Support / Spirit Gem here…">${escHtml(pobPasteGemDraft)}</textarea>
          <select id="scanGemGroupSel" class="pob-cfg-select" aria-label="Target skill group">
            <option value="">Target: Last Scanned / Auto</option>
            ${groups.map((grp, gi) => `<option value="${gi}">Group #${gi + 1}: ${escHtml((grp.gems && grp.gems[0] ? grp.gems[0].name : grp.label) || `Group ${gi + 1}`)}</option>`).join("")}
          </select>
          <button id="scanGemRawBtn" class="btn btn-sm btn-green" type="button" ${pobSkillsLoading ? "disabled" : ""}>Scan Gem</button>
        </div>
      </details>
    `;

    const cleanDraftForSave = () => sanitizeSkillDraftForSave(pobSkillsDraft);

    const applyDraftNow = (toastMsg) => {
      const cleaned = cleanDraftForSave();
      if (!cleaned.length) {
        postPobSkills({ clearForScan: true }, "Cleared all skills");
      } else {
        postPobSkills({ skills: cleaned }, toastMsg || "Updated PoB2 skills");
      }
    };

    const wireGemPicker = (inp, menu, filterFn, onPick) => {
      if (!inp || !menu) return;
      let activeIdx = 0;
      let matches = [];
      const renderMenu = () => {
        const q = inp.value.trim().toLowerCase();
        const pool = pobGemCatalog.filter(filterFn);
        if (!q) {
          matches = pool.slice(0, 24);
        } else {
          const starts = [];
          const contains = [];
          for (const g of pool) {
            const nl = g.name.toLowerCase();
            if (nl.startsWith(q)) starts.push(g);
            else if (nl.includes(q) || (g.tags && g.tags.toLowerCase().includes(q))) contains.push(g);
          }
          matches = [...starts, ...contains].slice(0, 24);
        }
        activeIdx = 0;
        if (!matches.length) {
          menu.innerHTML = `<div class="dim" style="padding:8px 10px;font-size:11px;">${pobGemCatalog.length ? "No matching PoE 2 gems" : "Loading PoE 2 gem database…"}</div>`;
        } else {
          menu.innerHTML = matches.map((g, i) => {
            const gOrb = `<span class="socket-orb orb-${escHtml(g.color || "w")}"></span>`;
            const gIcon = g.isSupport
              ? (renderSkillGemArt(g.name, 18, true, gOrb) || gOrb)
              : (renderSkillGemArt(g.name, 18, false) || gOrb);
            return `
            <button type="button" class="gem-picker-item ${i === 0 ? "active" : ""}" data-pidx="${i}">
              <span class="gem-picker-item-left">
                ${gIcon}
                <b>${escHtml(g.name)}</b>
                ${g.isSpirit ? `<span class="pill pill-blue pill-xs" style="font-size:9px;padding:0 4px;">Spirit</span>` : ""}
                ${g.isLineage ? `<span class="pill pill-amber pill-xs" style="font-size:9px;padding:0 4px;" title="Lineage Support Gem">Lineage</span>` : ""}
              </span>
              <span class="gem-picker-item-meta">${g.tier ? `T${g.tier} · ` : ""}${escHtml(g.tags || g.gemType || "")}</span>
            </button>
          `;
          }).join("");
          menu.querySelectorAll(".gem-picker-item").forEach(btn => {
            btn.onmousedown = (ev) => {
              ev.preventDefault();
              const picked = matches[Number(btn.dataset.pidx)];
              if (picked) {
                inp.value = "";
                menu.style.display = "none";
                onPick(picked);
              }
            };
          });
        }
        menu.style.display = "block";
      };
      inp.onfocus = renderMenu;
      inp.oninput = renderMenu;
      inp.onblur = () => { setTimeout(() => { menu.style.display = "none"; }, 140); };
      inp.onkeydown = (ev) => {
        if (ev.key === "ArrowDown" && matches.length) {
          ev.preventDefault();
          activeIdx = (activeIdx + 1) % matches.length;
          menu.querySelectorAll(".gem-picker-item").forEach((el, i) => el.classList.toggle("active", i === activeIdx));
          const actEl = menu.querySelector(".gem-picker-item.active");
          if (actEl) actEl.scrollIntoView({ block: "nearest" });
        } else if (ev.key === "ArrowUp" && matches.length) {
          ev.preventDefault();
          activeIdx = (activeIdx - 1 + matches.length) % matches.length;
          menu.querySelectorAll(".gem-picker-item").forEach((el, i) => el.classList.toggle("active", i === activeIdx));
          const actEl = menu.querySelector(".gem-picker-item.active");
          if (actEl) actEl.scrollIntoView({ block: "nearest" });
        } else if (ev.key === "Enter" && matches.length) {
          ev.preventDefault();
          const picked = matches[activeIdx] || matches[0];
          if (picked) {
            inp.value = "";
            menu.style.display = "none";
            onPick(picked);
          }
        } else if (ev.key === "Escape") {
          menu.style.display = "none";
          inp.blur();
        }
      };
    };

    // Wire top "+ Add Skill / Spirit Gem" picker
    wireGemPicker(
      document.getElementById("addSkillPickerInput"),
      document.getElementById("addSkillPickerMenu"),
      (g) => !g.isSupport,
      (picked) => {
        if (!Array.isArray(pobSkillsDraft)) pobSkillsDraft = [];
        if (pobSkillsDraft.length >= 20) { showToast("Maximum of 20 skill groups reached"); return; }
        const hasClear = pobSkillsDraft.some(gr => gr.enabled !== false && gr.role === "clear");
        const hasBoss = pobSkillsDraft.some(gr => gr.role === "boss");
        const role = picked.isSpirit ? "buff"
          : (!hasClear ? "clear"
          : (!hasBoss && isArcMercBuild() && /shockburst/i.test(picked.name) ? "boss" : ""));
        pobSkillsDraft.push({
          label: picked.name,
          role,
          enabled: true,
          includeInFullDPS: role === "clear",
          weaponSet: 0,
          gems: [{ name: picked.name, level: defaultGemLvl, quality: 0, enabled: true, count: 1 }]
        });
        applyDraftNow(`Added ${picked.name} (Lv ${defaultGemLvl})`);
      }
    );

    // Wire per-group "+ Add Support…" pickers
    body.querySelectorAll(".add-sup-picker-input").forEach(inp => {
      const gi = Number(inp.dataset.gi);
      const menu = body.querySelector(`.add-sup-picker-menu[data-gi="${gi}"]`);
      const existingNames = new Set(((pobSkillsDraft[gi] && pobSkillsDraft[gi].gems) || []).map(x => (x.name || "").toLowerCase()));
      wireGemPicker(
        inp,
        menu,
        (g) => g.isSupport && !existingNames.has(g.name.toLowerCase()),
        (picked) => {
          const grp = pobSkillsDraft[gi];
          if (!grp || grp.gems.length >= 10) return;
          grp.gems.push({ name: picked.name, level: 1, quality: 0, enabled: true, count: 1 });
          const leadName = (grp.gems[0] && grp.gems[0].name) || grp.label || "Skill";
          applyDraftNow(`Linked ${picked.name} → ${leadName}`);
        }
      );
    });

    const swapEffBtn = document.getElementById("swapEffQuickBtn");
    if (swapEffBtn) swapEffBtn.onclick = () => swapEleArmamentToEfficiency(swapEffBtn.dataset.tier || null);
    body.querySelectorAll(".pg-swap-eff").forEach(b => { b.onclick = () => swapEleArmamentToEfficiency(b.dataset.tier || "Efficiency I"); });
    const pasteInp = document.getElementById("pasteGemRawInput");
    if (pasteInp) pasteInp.oninput = () => { pobPasteGemDraft = pasteInp.value; };
    const tGuide = document.getElementById("toggleGuideTargetsG");
    if (tGuide) tGuide.onchange = () => { showGuideTargetsInGPanel = tGuide.checked; renderPobSkillsManager(true); };
    if (stageSwitcherMod) stageSwitcherMod.wire(body, omenCtx);
    const skNotesBtn = document.getElementById("skillsBuildNotesBtn");
    if (skNotesBtn) skNotesBtn.onclick = () => openBuildNotesModal();
    const onlyChgBtn = document.getElementById("toggleSkillsOnlyChangesBtn");
    if (onlyChgBtn) onlyChgBtn.onclick = () => { skillsDiffOnlyChanges = !skillsDiffOnlyChanges; renderPobSkillsManager(true); };
    const jumpMissBtn = document.getElementById("jumpMissingSkillsBtn");
    if (jumpMissBtn) {
      jumpMissBtn.onclick = () => {
        const el = document.getElementById("missingTargetSkillsSection");
        if (el) el.scrollIntoView({ behavior: "smooth", block: "start" });
      };
    }
    const resolveSubGemLevel = (nm) => {
      const m = lookupGemMeta(nm);
      return (m && m.isSupport === false) ? defaultGemLvl : 1;
    };
    body.querySelectorAll(".psg-en").forEach(el => { el.onchange = () => { pobSkillsDraft[Number(el.dataset.gi)].enabled = el.checked; applyDraftNow("Toggled skill group"); }; });
    body.querySelectorAll(".psg-fulldps").forEach(el => { el.onchange = () => { const gi = Number(el.dataset.gi); if (!pobSkillsDraft[gi]) return; pobSkillsDraft[gi].includeInFullDPS = el.checked; applyDraftNow(el.checked ? "Included in Full DPS" : "Excluded from Full DPS"); }; });
    body.querySelectorAll(".psg-role").forEach(el => { el.onchange = () => { pobSkillsDraft[Number(el.dataset.gi)].role = el.value; applyDraftNow("Updated skill role"); }; });
    body.querySelectorAll(".pg-sup-toggle").forEach(chip => {
      const toggleSup = (ev) => {
        if (ev.target && ev.target.closest && ev.target.closest(".pg-del, .pg-upgrade-sup")) return;
        const gi = Number(chip.dataset.gi);
        const gmi = Number(chip.dataset.gmi);
        const grp = pobSkillsDraft[gi];
        if (!grp || !grp.gems || !grp.gems[gmi]) return;
        const nextEn = grp.gems[gmi].enabled === false;
        grp.gems[gmi].enabled = nextEn;
        applyDraftNow(`${nextEn ? "Enabled" : "Disabled"} ${grp.gems[gmi].name || "support"}`);
      };
      chip.onclick = toggleSup;
      chip.onkeydown = (ev) => {
        if (ev.target && ev.target.closest && ev.target.closest(".pg-del, .pg-upgrade-sup")) return;
        if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); toggleSup(ev); }
      };
    });
    body.querySelectorAll(".psg-ws-pill").forEach(btn => {
      btn.onclick = () => {
        const gi = Number(btn.dataset.gi);
        pobSkillsDraft[gi].weaponSet = Number(btn.dataset.ws) || 0;
        applyDraftNow("Updated weapon set");
      };
    });
    body.querySelectorAll(".pg-upgrade-sup").forEach(btn => {
      btn.onclick = () => {
        const gi = Number(btn.dataset.gi);
        const gmi = Number(btn.dataset.gmi);
        const gname = btn.dataset.gname;
        const grp = pobSkillsDraft[gi];
        if (!grp || !grp.gems || !grp.gems[gmi] || !gname) return;
        const oldName = grp.gems[gmi].name;
        grp.gems[gmi] = sanitizeGemForSave({ ...grp.gems[gmi], name: gname });
        applyDraftNow(`Upgraded ${oldName} → ${gname}`);
      };
    });
    body.querySelectorAll(".pg-add-ghost, .pg-mana-quick").forEach(btn => {
      btn.onclick = () => {
        const gi = Number(btn.dataset.gi);
        const gname = btn.dataset.gname;
        const grp = pobSkillsDraft[gi];
        if (!grp || !gname || grp.gems.length >= 10) return;
        if (grp.gems.some(x => (x.name || "").toLowerCase() === gname.toLowerCase())) return;
        grp.gems.push({ name: gname, level: resolveSubGemLevel(gname), quality: 0, enabled: true, count: 1 });
        applyDraftNow(`Linked ${gname} → ${(grp.gems[0] && grp.gems[0].name) || grp.label}`);
      };
    });
    body.querySelectorAll(".pg-sync-row-target").forEach(btn => {
      btn.onclick = () => {
        const gi = Number(btn.dataset.gi);
        const tname = btn.dataset.tname || "";
        const grp = pobSkillsDraft[gi];
        const targetMatch = findTargetForSkill(tname || (grp && grp.gems && grp.gems[0] && grp.gems[0].name) || "");
        if (!grp || !grp.gems || !grp.gems[0] || !targetMatch) return;
        const leadBase = grp.gems[0];
        const leadGem = sanitizeGemForSave({
          ...leadBase,
          count: Math.max(1, Number(leadBase.count || 1) > 1 ? Number(leadBase.count) : Number(targetMatch.count || 1)),
          ...(leadBase.skillMinion || targetMatch.skillMinion ? { skillMinion: leadBase.skillMinion || targetMatch.skillMinion } : {}),
          ...(leadBase.skillMinionSkill != null ? { skillMinionSkill: leadBase.skillMinionSkill } : (targetMatch.skillMinionSkill != null ? { skillMinionSkill: targetMatch.skillMinionSkill } : {}))
        });
        grp.gems = [
          leadGem,
          ...(targetMatch.supports || []).map(sp => sanitizeGemForSave({
            name: sp.name,
            level: resolveSubGemLevel(sp.name),
            quality: 0,
            enabled: true,
            count: Math.max(1, Number(sp.count || 1))
          }))
        ];
        applyDraftNow(`Synced ${leadGem.name} to ${(targetMatch.supports || []).length} target links`);
      };
    });
    body.querySelectorAll(".pg-add-guide-skill").forEach(btn => {
      btn.onclick = () => {
        const sname = btn.dataset.sname;
        const srole = btn.dataset.srole || "";
        const sws = Number(btn.dataset.sws || 0);
        const scount = Math.max(1, Math.min(30, Math.round(Number(btn.dataset.scount || 1))));
        const sminion = String(btn.dataset.sminion || "").trim();
        const sminionskillRaw = btn.dataset.sminionskill;
        const rawSups = String(btn.dataset.ssups || "").trim();
        const extraSups = rawSups ? rawSups.split("||").map(x => x.trim()).filter(Boolean) : [];
        if (!sname) return;
        if (!Array.isArray(pobSkillsDraft)) pobSkillsDraft = [];
        if (pobSkillsDraft.length >= 20) { showToast("Maximum of 20 skill groups reached"); return; }
        const leadGemObj = { name: sname, level: defaultGemLvl, quality: 0, enabled: true, count: scount };
        if (sminion) leadGemObj.skillMinion = sminion;
        if (sminionskillRaw !== undefined && sminionskillRaw !== "" && Number.isFinite(Number(sminionskillRaw))) {
          leadGemObj.skillMinionSkill = Number(sminionskillRaw);
        }
        pobSkillsDraft.push({
          label: sname,
          role: srole,
          enabled: true,
          includeInFullDPS: srole === "clear",
          weaponSet: sws,
          gems: [
            leadGemObj,
            ...extraSups.map(spName => ({ name: spName, level: resolveSubGemLevel(spName), quality: 0, enabled: true, count: 1 }))
          ]
        });
        applyDraftNow(extraSups.length ? `Added ${sname}${scount > 1 ? ` ×${scount}` : ""} + ${extraSups.length} target links` : `Added ${sname}${scount > 1 ? ` ×${scount}` : ""} (Lv ${defaultGemLvl})`);
      };
    });
    body.querySelectorAll(".pg-lvl").forEach(el => { el.onchange = () => { pobSkillsDraft[Number(el.dataset.gi)].gems[Number(el.dataset.gmi)].level = Math.max(0, Math.min(40, Number(el.value) || 0)); applyDraftNow("Updated gem level"); }; });
    body.querySelectorAll(".pg-qual").forEach(el => { el.onchange = () => { pobSkillsDraft[Number(el.dataset.gi)].gems[Number(el.dataset.gmi)].quality = Math.max(0, Math.min(30, Number(el.value) || 0)); applyDraftNow("Updated gem quality"); }; });
    body.querySelectorAll(".pg-cnt").forEach(el => { el.onchange = () => { pobSkillsDraft[Number(el.dataset.gi)].gems[Number(el.dataset.gmi)].count = Math.max(1, Math.min(30, Math.round(Number(el.value) || 1))); applyDraftNow("Updated active skill count"); }; });
    const qDetails = document.getElementById("skillsPriorityQueueDetails");
    if (qDetails) qDetails.ontoggle = () => { skillsPriorityQueueOpen = qDetails.open; };
    const qMoreBtn = document.getElementById("skillsQueueToggleMoreBtn");
    if (qMoreBtn) qMoreBtn.onclick = () => { skillsQueueShowAllMissing = !skillsQueueShowAllMissing; renderPobSkillsManager(true); };
    body.querySelectorAll(".pg-quick-lvl").forEach(btn => {
      btn.onclick = (ev) => {
        ev.stopPropagation();
        const gi = Number(btn.dataset.gi);
        const tLvl = Math.max(1, Math.min(20, Number(btn.dataset.targetLvl) || defaultGemLvl));
        const grp = pobSkillsDraft[gi];
        if (!grp || !grp.gems || !grp.gems[0]) return;
        grp.gems[0].level = tLvl;
        applyDraftNow(`Previewed ${grp.gems[0].name} at Lv ${tLvl}`);
      };
    });
    body.querySelectorAll(".pg-quick-qual").forEach(btn => {
      btn.onclick = (ev) => {
        ev.stopPropagation();
        const gi = Number(btn.dataset.gi);
        const tQual = Math.max(0, Math.min(30, Number(btn.dataset.targetQual) || 20));
        const grp = pobSkillsDraft[gi];
        if (!grp || !grp.gems || !grp.gems[0]) return;
        grp.gems[0].quality = tQual;
        applyDraftNow(`Previewed ${grp.gems[0].name} at ${tQual}% Quality`);
      };
    });
    body.querySelectorAll(".pg-q-add-sup").forEach(btn => {
      btn.onclick = (ev) => {
        ev.stopPropagation();
        const gi = Number(btn.dataset.gi);
        const gname = btn.dataset.gname;
        const grp = pobSkillsDraft[gi];
        if (!grp || !gname || grp.gems.length >= 10) return;
        if (grp.gems.some(x => (x.name || "").toLowerCase() === gname.toLowerCase())) return;
        grp.gems.push({ name: gname, level: resolveSubGemLevel(gname), quality: 0, enabled: true, count: 1 });
        applyDraftNow(`Linked ${gname} → ${(grp.gems[0] && grp.gems[0].name) || grp.label}`);
      };
    });
    body.querySelectorAll(".pg-q-upg-sup").forEach(btn => {
      btn.onclick = (ev) => {
        ev.stopPropagation();
        const gi = Number(btn.dataset.gi);
        const gmi = Number(btn.dataset.gmi);
        const gname = btn.dataset.gname;
        const grp = pobSkillsDraft[gi];
        if (!grp || !grp.gems || !grp.gems[gmi] || !gname) return;
        const oldName = grp.gems[gmi].name;
        grp.gems[gmi] = sanitizeGemForSave({ ...grp.gems[gmi], name: gname });
        applyDraftNow(`Upgraded ${oldName} → ${gname}`);
      };
    });
    body.querySelectorAll(".pg-q-toggle-off").forEach(btn => {
      btn.onclick = (ev) => {
        ev.stopPropagation();
        const gi = Number(btn.dataset.gi);
        const grp = pobSkillsDraft[gi];
        if (!grp) return;
        grp.enabled = false;
        applyDraftNow(`Disabled ${(grp.gems && grp.gems[0] && grp.gems[0].name) || "Spirit Buff"}`);
      };
    });
    body.querySelectorAll(".poe2-gem-q-row").forEach(row => {
      const jump = (ev) => {
        if (ev.target && ev.target.closest && ev.target.closest("button")) return;
        const gi = Number(row.dataset.qGi);
        const kind = row.dataset.qKind || "";
        if (Number.isInteger(gi) && gi >= 0) {
          focusSkillRowInGMenu(gi);
        } else if (kind === "missing-skill" || kind === "gated-skill") {
          const el = document.getElementById("missingTargetSkillsSection");
          if (el) el.scrollIntoView({ behavior: "smooth", block: "start" });
        }
      };
      row.onclick = jump;
      row.onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); jump(ev); } };
    });
    body.querySelectorAll(".psg-del-grp").forEach(b => {
      b.onclick = () => {
        const removed = pobSkillsDraft.splice(Number(b.dataset.gi), 1)[0];
        const nm = (removed && removed.gems && removed.gems[0] && removed.gems[0].name) || "skill";
        applyDraftNow(`Removed ${nm}`);
      };
    });
    body.querySelectorAll(".pg-del").forEach(b => {
      b.onclick = (ev) => {
        ev.stopPropagation();
        const grp = pobSkillsDraft[Number(b.dataset.gi)];
        if (!grp) return;
        const removed = grp.gems.splice(Number(b.dataset.gmi), 1)[0];
        applyDraftNow(`Removed ${(removed && removed.name) || "support"}`);
      };
    });
    const resetFilterBtn = document.getElementById("skillsResetFilterBtn");
    if (resetFilterBtn) {
      resetFilterBtn.onclick = () => {
        skillsViewFilter = "all";
        skillsSearchQuery = "";
        skillsDiffOnlyChanges = false;
        const skInp = document.getElementById("skillsSearchInput");
        const skClr = document.getElementById("skillsSearchClear");
        const skKbd = document.getElementById("skillsSearchKbd");
        if (skInp) skInp.value = "";
        if (skClr) skClr.style.display = "none";
        if (skKbd) skKbd.style.display = "inline-block";
        renderPobSkillsManager(true);
      };
    }
    const scanBtn = document.getElementById("scanGemRawBtn");
    if (scanBtn) {
      scanBtn.onclick = async () => {
        const rawEl = document.getElementById("pasteGemRawInput");
        const rawTxt = rawEl ? rawEl.value.trim() : "";
        pobPasteGemDraft = rawTxt;
        if (!rawTxt) { showToast("Copy a PoE 2 Skill/Support/Spirit Gem (Ctrl+C) and paste it first"); return; }
        const grpSel = document.getElementById("scanGemGroupSel");
        const payload = { parseGemRaw: rawTxt };
        if (grpSel && grpSel.value !== "") payload.groupIndex = Number(grpSel.value);
        postPobSkills(payload, "Scanned gem into PoB2");
      };
    }

    const focusSkillRowInGMenu = (origIdx) => {
      const highlightRow = () => {
        const row = body.querySelector(`.poe2-skill-row[data-skill-gi="${origIdx}"]`);
        if (!row) return;
        row.scrollIntoView({ behavior: "smooth", block: "center" });
        const prevBorder = row.style.borderColor;
        const prevShadow = row.style.boxShadow;
        row.style.borderColor = "var(--gold-bright, #e8c57b)";
        row.style.boxShadow = "0 0 0 1px rgba(232,197,123,0.48), 0 0 18px rgba(200,158,79,0.22)";
        setTimeout(() => {
          row.style.borderColor = prevBorder;
          row.style.boxShadow = prevShadow;
        }, 1200);
      };
      if (!body.querySelector(`.poe2-skill-row[data-skill-gi="${origIdx}"]`)) {
        skillsViewFilter = "all";
        skillsSearchQuery = "";
        skillsDiffOnlyChanges = false;
        const skInp = document.getElementById("skillsSearchInput");
        const skClr = document.getElementById("skillsSearchClear");
        const skKbd = document.getElementById("skillsSearchKbd");
        if (skInp) skInp.value = "";
        if (skClr) skClr.style.display = "none";
        if (skKbd) skKbd.style.display = "inline-block";
        renderPobSkillsManager(true);
        requestAnimationFrame(highlightRow);
      } else {
        highlightRow();
      }
    };

    const syncAllTargetLinks = () => {
      if (!hasTargetSkills) return;
      let changedCnt = 0;
      for (const [gi, rDiff] of rowDiffByGi.entries()) {
        if (!rDiff || rDiff.status !== "needs-work" || !rDiff.guideMatch) continue;
        const grp = pobSkillsDraft[gi];
        if (!grp || !grp.gems || !grp.gems[0]) continue;
        const tm = rDiff.guideMatch;
        const leadBase = grp.gems[0];
        const leadGem = sanitizeGemForSave({
          ...leadBase,
          count: Math.max(1, Number(leadBase.count || 1) > 1 ? Number(leadBase.count) : Number(tm.count || 1)),
          ...(leadBase.skillMinion || tm.skillMinion ? { skillMinion: leadBase.skillMinion || tm.skillMinion } : {}),
          ...(leadBase.skillMinionSkill != null ? { skillMinionSkill: leadBase.skillMinionSkill } : (tm.skillMinionSkill != null ? { skillMinionSkill: tm.skillMinionSkill } : {}))
        });
        grp.gems = [
          leadGem,
          ...(tm.supports || []).map(sp => sanitizeGemForSave({
            name: sp.name,
            level: resolveSubGemLevel(sp.name),
            quality: 0,
            enabled: true,
            count: Math.max(1, Number(sp.count || 1))
          }))
        ];
        changedCnt++;
      }
      for (const mg of missingGuideSkills) {
        if (pobSkillsDraft.length >= 20) break;
        const leadObj = { name: mg.name, level: defaultGemLvl, quality: 0, enabled: true, count: Math.max(1, Number(mg.count || 1)) };
        if (mg.skillMinion) leadObj.skillMinion = mg.skillMinion;
        if (mg.skillMinionSkill != null) leadObj.skillMinionSkill = mg.skillMinionSkill;
        pobSkillsDraft.push({
          label: mg.name,
          role: mg.role || "",
          enabled: true,
          includeInFullDPS: mg.role === "clear",
          weaponSet: Number(mg.weaponSet || 0),
          gems: [
            leadObj,
            ...(mg.supports || []).map(sp => sanitizeGemForSave({
              name: sp.name,
              level: resolveSubGemLevel(sp.name),
              quality: 0,
              enabled: true,
              count: Math.max(1, Number(sp.count || 1))
            }))
          ]
        });
        changedCnt++;
      }
      if (changedCnt > 0) {
        applyDraftNow(`Synced ${changedCnt} target skill group${changedCnt === 1 ? "" : "s"}`);
      } else {
        pollPobCharacterSheet(true);
        showToast("All target skill links are already synced!");
      }
    };

    // Render Right Sticky Rail (Links / Spirit Sim · 132px Spirit Ring · Top 3 Fix Cards · Boss Rotation Dock)
    renderSkillsInspectorRail({
      groups, spInfo, manaInfo, clearNameForMana, curLvl, hasEleArm, hasEff1, hasEff2, clarityTarget,
      missingGuideSkills, targetDiffSummary, cntG, cntR, cntB, arcMerc, applyDraftNow,
      syncAllTargetLinks,
      onSelectSkillRow: focusSkillRowInGMenu
    });
  }

  function renderSkillsInspectorRail({ groups, spInfo, manaInfo, clearNameForMana, curLvl, hasEleArm = false, hasEff1 = false, hasEff2 = false, clarityTarget = { idx: -1, hasClarityAnywhere: false, buffName: "" }, missingGuideSkills = [], targetDiffSummary = null, cntG = 0, cntR = 0, cntB = 0, arcMerc = false, applyDraftNow = null, syncAllTargetLinks = null, onSelectSkillRow = null }) {
    const rail = document.getElementById("skillsInspectorRail");
    const vfGrp = document.getElementById("skillsViewFilterGroup");
    if (vfGrp) {
      vfGrp.querySelectorAll("[data-skview]").forEach(b => {
        const isAct = b.dataset.skview === skillsViewFilter;
        b.classList.toggle("active", isAct);
        b.setAttribute("aria-selected", String(isAct));
        b.onclick = () => {
          skillsViewFilter = b.dataset.skview || "all";
          renderPobSkillsManager(true);
        };
      });
    }

    // Sync Right Rail Top 2-Tab Bar: Links (N) | Spirit Sim
    const activeLinksCnt = (groups || []).filter(g => g && g.enabled !== false && Array.isArray(g.gems) && g.gems[0]).length;
    const linksTabBtn = document.getElementById("skillsRailLinksTab");
    const spiritTabBtn = document.getElementById("skillsRailSpiritTab");
    if (linksTabBtn) {
      linksTabBtn.textContent = `Links (${activeLinksCnt})`;
      linksTabBtn.classList.toggle("active", skillsRailTab === "links");
      linksTabBtn.setAttribute("aria-selected", String(skillsRailTab === "links"));
      linksTabBtn.onclick = () => { skillsRailTab = "links"; renderPobSkillsManager(true); };
    }
    if (spiritTabBtn) {
      spiritTabBtn.classList.toggle("active", skillsRailTab === "spirit");
      spiritTabBtn.setAttribute("aria-selected", String(skillsRailTab === "spirit"));
      spiritTabBtn.onclick = () => { skillsRailTab = "spirit"; renderPobSkillsManager(true); };
    }
    if (!rail) return;

    const icons = window.ICONS || window.ARC_ICONS || {};
    const emblemFor = (key, sizePx = 22) => resolveSkillMedallionVisual(key || "default", sizePx, "default");
    const spUsed = Number(spInfo && spInfo.used) || 0;
    const spTot = Number(spInfo && spInfo.total) || 0;
    const spFree = Number(spInfo && spInfo.free) || 0;
    const spPct = spTot > 0 ? Math.min(100, Math.round((spUsed / spTot) * 100)) : (spUsed > 0 ? 100 : 0);
    const isOom = !!(manaInfo && manaInfo.burn > 0 && manaInfo.net < 0);
    const effTier = curLvl >= 45 ? "Efficiency II" : "Efficiency I";

    // Top 3 Actionable Fix Cards with PoE 2 skillEmblem icons (prioritizing Target Gem Changes + Critical Alerts!)
    const recs = [];
    if (spInfo && spInfo.overcap) {
      recs.push({
        title: "Resolve Spirit Overcap",
        sub: `${spUsed}/${spTot} Sp (${spFree} deficit)`,
        pill: "Fix Buff",
        pillCls: "is-crimson",
        emblemKey: "clarity",
        action: "open_spirit_sim"
      });
    }
    if (isOom && !hasEff2 && (hasEleArm || (hasEff1 && curLvl >= 45)) && (!targetDiffSummary || recs.length < 1)) {
      recs.push({
        title: hasEff1 && curLvl >= 45 ? `Upgrade → Efficiency II` : `${effTier} Swap`,
        sub: clearNameForMana,
        pill: "Solves OOM",
        pillCls: "is-crimson",
        emblemKey: "efficiency",
        action: "mana_fix"
      });
    } else if (isOom && (!targetDiffSummary || recs.length < 1)) {
      recs.push({
        title: "Mana Sustain Deficit",
        sub: `${clearNameForMana} (${manaInfo.net.toFixed(1)}/s)`,
        pill: "Check Mana",
        pillCls: "is-crimson",
        emblemKey: clearNameForMana,
        action: "focus_active"
      });
    }
    if (targetDiffSummary) {
      if (targetDiffSummary.missingSkills > 0) {
        const previewNames = (missingGuideSkills || []).slice(0, 2).map(s => s.name).join(", ");
        recs.push({
          title: `Add ${targetDiffSummary.missingSkills} Target Skill${targetDiffSummary.missingSkills === 1 ? "" : "s"}`,
          sub: previewNames || targetDiffSummary.sourceLabel,
          pill: "Cut / Add",
          pillCls: "is-violet",
          emblemKey: (missingGuideSkills && missingGuideSkills[0] && missingGuideSkills[0].name) || "default",
          action: "jump_missing_skills"
        });
      }
      if (targetDiffSummary.supportChanges > 0) {
        const swNames = (targetDiffSummary.mismatchSkillNames || []).slice(0, 2).join(", ");
        recs.push({
          title: `${targetDiffSummary.supportChanges} Support Swap${targetDiffSummary.supportChanges === 1 ? "" : "s"}`,
          sub: swNames || "Check Swap Out / Swap In tags",
          pill: targetDiffSummary.wrongSups > 0 ? `${targetDiffSummary.wrongSups} Drop` : `${targetDiffSummary.missingSups} Add`,
          pillCls: "is-gold",
          emblemKey: (targetDiffSummary.mismatchSkillNames && targetDiffSummary.mismatchSkillNames[0]) || "default",
          action: "jump_first_mismatch"
        });
      }
      if (targetDiffSummary.offTargetSkills > 0 && recs.length < 3) {
        const dropNames = (targetDiffSummary.offTargetSkillNames || []).slice(0, 2).join(", ");
        recs.push({
          title: `${targetDiffSummary.offTargetSkills} Off-Target Skill${targetDiffSummary.offTargetSkills === 1 ? "" : "s"}`,
          sub: dropNames || "Not in target build",
          pill: "Drop",
          pillCls: "is-crimson",
          emblemKey: (targetDiffSummary.offTargetSkillNames && targetDiffSummary.offTargetSkillNames[0]) || "default",
          action: "jump_first_off_target"
        });
      }
    }
    if (recs.length < 3) {
      if (!(spInfo && spInfo.overcap)) {
        if (isOom && clarityTarget && clarityTarget.idx >= 0 && !clarityTarget.hasClarityAnywhere && spFree >= 10) {
          recs.push({
            title: spFree >= 20 ? "Clarity II" : "Clarity I",
            sub: clarityTarget.buffName || "Spirit Buff",
            pill: spFree >= 20 ? "+20 Sp" : "+10 Sp",
            pillCls: "is-cyan",
            emblemKey: "clarity",
            action: "add_clarity"
          });
        } else {
          recs.push({
            title: spInfo && spInfo.zeroHeadroom ? "0 Spirit Headroom" : "Spirit Headroom OK",
            sub: `${spFree} Sp available`,
            pill: `${spUsed}/${spTot} Sp`,
            pillCls: spInfo && spInfo.zeroHeadroom ? "is-gold" : "is-violet",
            emblemKey: "wind dancer",
            action: "open_spirit_sim"
          });
        }
      }
    }
    if (recs.length < 3) {
      const leadClear = (groups || []).find(g => g.enabled !== false && (g.role === "clear" || g.role === "boss")) || (groups || [])[0];
      const supCount = leadClear && Array.isArray(leadClear.gems) ? Math.max(0, leadClear.gems.length - 1) : 0;
      const leadName = (leadClear && leadClear.gems && leadClear.gems[0] && leadClear.gems[0].name) || clearNameForMana;
      recs.push({
        title: supCount < 4 ? "Open 5th Link" : "Gem Quality 20%",
        sub: leadName,
        pill: supCount < 4 ? `${supCount}/5 Links` : "Max DPS",
        pillCls: "is-gold",
        emblemKey: leadName,
        action: "focus_active"
      });
    }
    if (recs.length < 3) {
      const liveAscRail = String((pobSheet && pobSheet.ascendancyName) || state.charClass || "").toLowerCase();
      if (liveAscRail.includes("gemling") && !(cntR >= 10 && cntR === cntG && cntG === cntB)) {
        recs.push({
          title: "Gem Studded 10/10/10",
          sub: `Live ${cntR}R · ${cntG}G · ${cntB}B`,
          pill: "Balance R/G/B",
          pillCls: "is-gold",
          emblemKey: "wind dancer",
          action: "focus_all"
        });
      } else {
        recs.push({
          title: `${activeLinksCnt} Active Skill Links`,
          sub: targetDiffSummary ? `All ${targetDiffSummary.totalTargetSkills} target skills matched` : "F6 + Ctrl+C scans gems live",
          pill: targetDiffSummary ? "Synced" : "PoB2 Live",
          pillCls: "is-cyan",
          emblemKey: clearNameForMana,
          action: "focus_all"
        });
      }
    }

    // Boss Rotation 3-Slot Emblem Dock (includes Spirit-reserving Minions/Spectres as active combat skills!)
    const activeNonBuffs = (groups || []).map((g, gi) => ({ g, gi })).filter(({ g }) => {
      if (!g || g.enabled === false || !g.gems || !g.gems[0]) return false;
      const nm = g.gems[0].name || "";
      const meta = lookupGemMeta(nm);
      if (isActiveMinionSkillNameGlobal(nm, meta)) return true;
      return g.role !== "buff" && !(meta && meta.isSpirit) && getBaseSpiritCostForSkillName(nm) === 0 && !/virtuous barrier|blasphemy/i.test(nm);
    });
    const pickRot = [];
    const pushUnique = (entry, fallbackKey) => {
      if (!entry || !entry.g || !entry.g.gems || !entry.g.gems[0]) return;
      const nm = entry.g.gems[0].name;
      if (pickRot.some(x => x.name.toLowerCase() === nm.toLowerCase())) return;
      const tone = /shockburst|grenade|burst/i.test(nm) ? "is-amber"
        : (/voltaic|galvanic|mark|lightning|frost|cold/i.test(nm) ? "is-cyan"
        : (/herald|chaos|curse|hex/i.test(nm) ? "is-violet" : "is-gold"));
      const shortNm = nm.split(" ").slice(0, 2).join(" ");
      pickRot.push({ name: nm, shortName: shortNm, gi: entry.gi, key: fallbackKey, tone });
    };
    pushUnique(activeNonBuffs.find(({ g }) => g.role === "clear") || activeNonBuffs[0], "1");
    pushUnique(activeNonBuffs.find(({ g }) => /mark|curse|exposure|voltaic|galvanic|reload|orb of storms/i.test(g.gems[0].name)), "2");
    pushUnique(activeNonBuffs.find(({ g }) => g.role === "boss") || activeNonBuffs[1] || activeNonBuffs[0], "3");
    for (const entry of activeNonBuffs) {
      if (pickRot.length >= 3) break;
      pushUnique(entry, String(pickRot.length + 1));
    }

    // Build middle section for either 'Links' tab OR 'Spirit Sim' tab
    let middleHtml = "";
    if (skillsRailTab === "spirit") {
      const buffGroups = (groups || []).map((g, gi) => ({ g, gi })).filter(({ g }) => {
        if (!g || !g.gems || !g.gems[0]) return false;
        const nm = g.gems[0].name || "";
        const leadMeta = lookupGemMeta(nm);
        return g.role === "buff" || !!(leadMeta && leadMeta.isSpirit) || getBaseSpiritCostForSkillName(nm) > 0 || /virtuous barrier|blasphemy/i.test(nm);
      });
      middleHtml = `
        <div class="omen-rec-list">
          <div style="display:flex;align-items:center;justify-content:space-between;font-size:11px;color:var(--text-2);padding:0 2px;">
            <span style="font-weight:700;text-transform:uppercase;letter-spacing:.05em;color:var(--gold-bright);">Spirit Buffs</span>
            <span class="num">${spFree >= 0 ? `${spFree} Sp free` : `${spFree} OVERCAP`}</span>
          </div>
          ${buffGroups.length ? buffGroups.map(({ g, gi }) => {
            const lead = g.gems[0];
            const baseSp = getBaseSpiritCostForSkillName(lead.name);
            let extraSp = 0;
            for (const sp of g.gems.slice(1)) {
              if (sp && sp.enabled !== false) extraSp += getSpiritSupportExtraCost(sp.name, baseSp).total;
            }
            const countN = Math.max(1, Number(lead.count || 1));
            const perUnitSp = Math.max(0, baseSp + extraSp);
            const totSp = perUnitSp * countN;
            const isOn = g.enabled !== false;
            const unitDesc = extraSp > 0 ? `Base ${baseSp} + ${extraSp} sup` : (extraSp < 0 ? `Base ${baseSp} ${extraSp} sup` : `Base ${baseSp}`);
            const supDesc = countN > 1 ? `${countN}× ${perUnitSp} Sp (${unitDesc})` : `${unitDesc} Spirit`;
            return `<label class="omen-rec-card" style="padding:8px 10px;opacity:${isOn ? "1" : "0.55"};">
              <span class="omen-rec-icon ${isOn ? (spInfo && spInfo.overcap ? "is-crimson" : "is-violet") : ""}">${emblemFor(lead.name)}</span>
              <div class="omen-rec-info">
                <div class="omen-rec-title">${escHtml(lead.name)}${countN > 1 ? ` <span class="dim num">×${countN}</span>` : ""}</div>
                <div class="omen-rec-sub">${supDesc}</div>
              </div>
              <span class="omen-rec-pill ${isOn ? (spInfo && spInfo.overcap ? "is-crimson" : "is-violet") : ""} num">${totSp} Sp</span>
              <input type="checkbox" class="sk-rail-sp-toggle" data-gi="${gi}" ${isOn ? "checked" : ""} style="accent-color:var(--gold);cursor:pointer;margin-left:2px;" />
            </label>`;
          }).join("") : `<div class="omen-empty-state" style="padding:12px 10px;"><span>No persistent Spirit buffs or minions equipped yet.</span></div>`}
        </div>
      `;
    } else {
      middleHtml = `
        <div class="omen-rec-list">
          ${recs.slice(0, 3).map((rc, idx) => `
            <div class="omen-rec-card" tabindex="0" role="button" data-rec-act="${escHtml(rc.action)}" data-rec-idx="${idx}">
              <span class="omen-rec-icon ${escHtml(rc.pillCls)}">${emblemFor(rc.emblemKey)}</span>
              <div class="omen-rec-info">
                <div class="omen-rec-title">${escHtml(rc.title)}</div>
                <div class="omen-rec-sub">· ${escHtml(rc.sub)}</div>
              </div>
              <span class="omen-rec-pill ${escHtml(rc.pillCls)}">${escHtml(rc.pill)}</span>
            </div>
          `).join("")}
        </div>
      `;
    }

    const rotCaption = pickRot.length ? pickRot.map(s => s.shortName).join(" → ") : "Assign Clear / Boss skills";

    const hasTargetDiffPending = Boolean(targetDiffSummary && (targetDiffSummary.supportChanges > 0 || targetDiffSummary.missingSkills > 0));
    const canSwapEleToEff = Boolean(isOom && !hasEff2 && (hasEleArm || (hasEff1 && curLvl >= 45)));
    const primaryCtaLabel = hasTargetDiffPending
      ? "Sync All Target Links"
      : (canSwapEleToEff ? "Apply Mana Fix" : "Refresh PoB2");

    rail.innerHTML = `
      <div class="omen-spirit-hero">
        ${renderRingGaugeHtml({
          pct: spPct,
          valueText: `${spUsed} / ${spTot} Sp`,
          subText: spInfo && spInfo.overcap ? "Spirit Overcap" : "Allocated Spirit",
          size: 132,
          large: true,
          danger: Boolean(spInfo && spInfo.overcap),
          idSuffix: "skillSp"
        })}
        <button id="skillsRailPrimaryCta" type="button" class="btn btn-gold-cta" style="width:100%;justify-content:center;">
          ${escHtml(primaryCtaLabel)}
        </button>
      </div>

      ${middleHtml}

      <div class="omen-rotation-dock">
        <div class="omen-rot-hdr">
          ${icons.rotationCrest || ""}
          <span>Boss Rotation</span>
        </div>
        <div class="omen-rot-slots">
          ${[0, 1, 2].map(i => {
            const slot = pickRot[i];
            if (!slot) {
              return `<div class="omen-rot-item" style="display:flex;flex-direction:column;align-items:center;gap:4px;flex:1;min-width:68px;">
                <div class="omen-rot-tile" style="opacity:0.42;border-style:dashed;cursor:default;" title="Empty rotation slot"><span style="font-size:10px;color:var(--muted);">—</span></div>
                <span style="font-size:10px;color:var(--muted);">Empty</span>
              </div>`;
            }
            return `<div class="omen-rot-item" style="display:flex;flex-direction:column;align-items:center;gap:4px;flex:1;min-width:68px;">
              <button type="button" class="omen-rot-tile ${escHtml(slot.tone)}" data-rot-gi="${slot.gi}" title="${escHtml(slot.name)} — Click to locate in Skills &amp; Gems">
                ${emblemFor(slot.name, 34)}
                <span class="omen-rot-tile-key">${escHtml(slot.key)}</span>
              </button>
              <span class="omen-rot-name" style="font-size:10px;color:var(--text-2);font-weight:600;max-width:76px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;text-align:center;" title="${escHtml(slot.name)}">${escHtml(slot.shortName)}</span>
            </div>`;
          }).join("")}
        </div>
        <div class="omen-rot-caption" title="${escHtml(pickRot.map(s => s.name).join(" → "))}">${escHtml(rotCaption)}</div>
      </div>
    `;

    const primaryCta = document.getElementById("skillsRailPrimaryCta");
    if (primaryCta) {
      primaryCta.onclick = () => {
        if (hasTargetDiffPending && typeof syncAllTargetLinks === "function") {
          syncAllTargetLinks();
        } else if (canSwapEleToEff) {
          swapEleArmamentToEfficiency(effTier);
        } else {
          pollPobCharacterSheet(true);
          showToast("Refreshed active skill gems with embedded PoB2!");
        }
      };
    }
    rail.querySelectorAll("[data-rec-act]").forEach(card => {
      const runAct = () => {
        const act = card.dataset.recAct;
        if (act === "mana_fix") swapEleArmamentToEfficiency(effTier);
        else if (act === "filter_buffs") { skillsViewFilter = "buffs"; renderPobSkillsManager(true); }
        else if (act === "open_spirit_sim") { skillsRailTab = "spirit"; skillsViewFilter = "buffs"; renderPobSkillsManager(true); }
        else if (act === "focus_active") { skillsViewFilter = "active"; renderPobSkillsManager(true); }
        else if (act === "focus_all") { skillsViewFilter = "all"; renderPobSkillsManager(true); }
        else if (act === "jump_missing_skills") {
          const el = document.getElementById("missingTargetSkillsSection");
          if (el) el.scrollIntoView({ behavior: "smooth", block: "start" });
        }
        else if (act === "jump_first_mismatch" && targetDiffSummary && targetDiffSummary.firstMismatchGi >= 0) {
          if (typeof onSelectSkillRow === "function") onSelectSkillRow(targetDiffSummary.firstMismatchGi);
        }
        else if (act === "jump_first_off_target" && targetDiffSummary && targetDiffSummary.firstOffTargetGi >= 0) {
          if (typeof onSelectSkillRow === "function") onSelectSkillRow(targetDiffSummary.firstOffTargetGi);
        }
        else if (act === "add_clarity" && clarityTarget && clarityTarget.idx >= 0 && pobSkillsDraft[clarityTarget.idx]) {
          const cname = spFree >= 20 ? "Clarity II" : "Clarity I";
          const targetGrp = pobSkillsDraft[clarityTarget.idx];
          if (!targetGrp.gems.some(gm => /\bclarity\b/i.test(gm.name || ""))) {
            targetGrp.gems.push({ name: cname, level: 1, quality: 0, enabled: true, count: 1 });
            postPobSkills({ skills: pobSkillsDraft }, `Linked ${cname} → ${clarityTarget.buffName || "Spirit buff"}`);
          }
        }
      };
      card.onclick = runAct;
      card.onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); runAct(); } };
    });
    rail.querySelectorAll(".sk-rail-sp-toggle").forEach(chk => {
      chk.onchange = () => {
        const gi = Number(chk.dataset.gi);
        if (!pobSkillsDraft[gi]) return;
        pobSkillsDraft[gi].enabled = chk.checked;
        if (typeof applyDraftNow === "function") {
          applyDraftNow(`${chk.checked ? "Enabled" : "Disabled"} ${(pobSkillsDraft[gi].gems && pobSkillsDraft[gi].gems[0] && pobSkillsDraft[gi].gems[0].name) || "Spirit Buff"}`);
        } else {
          postPobSkills({ skills: pobSkillsDraft }, "Toggled Spirit buff");
        }
      };
    });
    rail.querySelectorAll("[data-rot-gi]").forEach(btn => {
      btn.onclick = () => {
        const gi = Number(btn.dataset.rotGi);
        if (typeof onSelectSkillRow === "function" && Number.isInteger(gi)) onSelectSkillRow(gi);
      };
    });
  }

  function renderSkillsAndZone() {
    const arcMerc = isArcMercBuild();
    const customGuide = isCustomGuidePackActive();
    const hasGuidePlaybook = arcMerc || customGuide;
    const refBar = document.getElementById("nonMercSkillsRefBar");
    const mercRoadmapCard = document.getElementById("mercenaryRoadmapCard");
    const playbookCard = document.getElementById("combatPlaybookCard");
    const lvl = Number((pobSheet && pobSheet.level) || state.level || 1);
    const packStage = activeGuidePack && Array.isArray(activeGuidePack.stages) && activeGuidePack.stages.length
      ? (activeGuidePack.stages.find(s => lvl >= (s.minLevel || 1) && lvl <= (s.maxLevel || 100)) || activeGuidePack.stages[activeGuidePack.stages.length - 1])
      : null;
    const hasPackPlaybookSteps = Boolean(packStage && ((packStage.clearingSteps && packStage.clearingSteps.length) || (packStage.bossingSteps && packStage.bossingSteps.length)));
    const showRoadmap = hasGuidePlaybook && Array.isArray(LEVEL_UPGRADE_ROADMAP) && LEVEL_UPGRADE_ROADMAP.length > 0;
    const showPlaybook = arcMerc || (customGuide && hasPackPlaybookSteps);

    if (!hasGuidePlaybook) {
      const clsLbl = getActiveClassLabel();
      const hasTgt = hasCustomTargetBuild();
      if (refBar) {
        if (hasTgt) {
          refBar.style.display = "none";
        } else {
          refBar.style.display = "block";
          refBar.innerHTML = `<div class="subbox" style="display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;margin-bottom:10px;border-color:var(--border-brass);">
            <div style="font-size:12px;"><b style="color:var(--gold-bright);">${escHtml(clsLbl)}</b> active — showing your live Path of Building 2 G-Menu below (set a Target Build on the Passive Tree or load a <code>.guide.json</code> to see gem &amp; support swaps).</div>
          </div>`;
        }
      }
    } else {
      if (refBar) refBar.style.display = "none";
    }
    if (mercRoadmapCard) mercRoadmapCard.style.display = showRoadmap ? "block" : "none";
    if (playbookCard) playbookCard.style.display = showPlaybook ? "block" : "none";

    renderLevelUpgradeRoadmap();
    renderPobSkillsManager();
    const st = STAGES.find(s => lvl >= s.min && lvl <= s.max) || STAGES[STAGES.length - 1] || null;
    const actBadgeEl = document.getElementById("actBadge");
    if (actBadgeEl) actBadgeEl.textContent = st ? st.act : detectCurrentActKey();

    // Render honest Combat Playbook (hydrated dynamically from activeGuidePack if present, NEVER falling through to ARC on non-ARC builds!)
    const pbEl = document.getElementById("combatPlaybookBody");
    const jwEl = document.getElementById("jewellerOrderStrip");
    const pbStyleEl = document.getElementById("combatPlaybookStyle");
    if (pbStyleEl) {
      pbStyleEl.textContent = activeGuidePack
        ? `${activeGuidePack.name} (${getActiveClassLabel()})`
        : (arcMerc ? "WASD + Full-Auto Crossbow (ARC Overdrive v2.1)" : getActiveClassLabel());
    }
    if (pbEl && showPlaybook) {
      if (hasPackPlaybookSteps) {
        const cSteps = (packStage.clearingSteps || []).map(s => formatSafeGuideText(s));
        const bSteps = (packStage.bossingSteps || []).map(s => formatSafeGuideText(s));
        pbEl.innerHTML = `
          <div class="playbook-box">
            <div class="playbook-hdr"><b style="color:var(--blue);">Clearing Packs</b><span class="pill pill-blue pill-xs">${escHtml(packStage.actLabel || "Clear")}</span></div>
            <div class="playbook-steps">
              ${cSteps.map((s, idx) => `<div class="playbook-step"><span class="playbook-num">${idx + 1}</span><div>${s}</div></div>`).join("") || `<div class="dim">No clearing steps specified.</div>`}
            </div>
          </div>
          <div class="playbook-box">
            <div class="playbook-hdr"><b style="color:var(--red);">Bosses &amp; Tanky Rares</b><span class="pill pill-red pill-xs">Boss Rotation</span></div>
            <div class="playbook-steps">
              ${bSteps.map((s, idx) => `<div class="playbook-step"><span class="playbook-num boss">${idx + 1}</span><div>${s}</div></div>`).join("") || `<div class="dim">No bossing steps specified.</div>`}
            </div>
          </div>
        `;
        if (jwEl) jwEl.innerHTML = packStage.jewellerAndSpiritNote ? formatSafeGuideText(packStage.jewellerAndSpiritNote) : "";
        renderCraftingNotesPane();
        return;
      }
      if (!arcMerc) {
        renderCraftingNotesPane();
        return;
      }
      let clearSteps = [], bossSteps = [], jwNote = "";
      if (lvl < 14) {
        clearSteps = [
          "<b>Right-Click — Permafrost Bolts:</b> Freeze packs safely as you move.",
          "<b>Q — Fragmentation Rounds:</b> Shatter frozen packs &amp; tough rares."
        ];
        bossSteps = [
          "<b>Drop Frost Bomb</b> under the boss to strip Cold Resistance.",
          "<b>Freeze with Permafrost Bolts</b> → blast with <b>Fragmentation Rounds</b>."
        ];
        jwNote = "<b>Save a Level 5+ Uncut Skill Gem</b> for <b>Rapid Shot</b> &amp; <b>Galvanic Rounds</b> at Level 14!";
      } else if (lvl < 31) {
        clearSteps = [
          "<b>Hold Right-Click — Rapid Shot + WASD:</b> Full-auto hose (no overheat!). Link Rapid Attacks I + Elemental Armament I (or Efficiency I if OOM) + Fresh Clip (Lv 20+).",
          "<b>Tap Q — Galvanic Rounds:</b> Tap on dense packs or tough rares to Shock/Electrocute + trigger <b>Innervate</b> (+25% Added Lightning) &amp; <b>Herald of Thunder</b>!",
          "<b>Stop using</b> Permafrost Bolts, Fragmentation Rounds &amp; Frost Bomb."
        ];
        bossSteps = [
          "<b>Cast W — Voltaic Mark (Lv 22+):</b> Boosts Electrocute buildup &amp; grants <b>+30% Gain as Extra Lightning</b> for 10s + +8% Phys Mana Leech!",
          "<b>Tap Q — Galvanic Rounds</b> to Shock &amp; Electrocute (procs Voltaic Mark + Innervate!).",
          "<b>Hold Right-Click — Rapid Shot</b> while strafing boss slams."
        ];
        jwNote = "<b>Upgrade &amp; Jeweller's Order:</b> 1st 4-Link → <b>Rapid Shot</b> (#1) · Spirit (30/30) → <b>Herald of Thunder + Lightning Attunement</b> · Keep <b>GREEN supports</b> highest for Gem Studded!";
      } else if (lvl < 65) {
        clearSteps = [
          "<b>Hold Right-Click — Rapid Shot + WASD (Set I):</b> Human Rhoa full-auto clear (Rapid Attacks + Efficiency I/II or Elemental Armament II + Fresh Clip + 5L Mobility).",
          "<b>Tap Q — Galvanic Rounds:</b> Instant Shock/Electrocute/Exposure + Innervate (+25% Lightning) on tanky rares."
        ];
        bossSteps = [
          "<b>Cast W — Voltaic Mark</b> (+30% Extra Lightning + +8% Phys Mana Leech!).",
          "<b>Tap Q — Galvanic Rounds</b> to Shock &amp; Electrocute (procs Voltaic Mark + Innervate).",
          "<b>Tap R — Emergency Reload</b>, then <b>keep holding 5L Rapid Shot</b> on bosses! Do NOT swap to 3L–4L Shockburst Shards until it is <b>5L + 20% Quality + Weapon Set II</b>."
        ];
        jwNote = "<b>Honest Lv 31–64 Order:</b> 5L <b>Rapid Shot</b> out-DPSes 3L–4L Shockburst during campaign! Put your <b>1st 20% Quality</b> into <b>Shockburst Shards</b> (+2 fragments) so it is ready at Lv 65+ maps. At <b>120/120 Spirit</b> (0 headroom), NEVER socket multiplier supports like Charge Profusion (+6 Sp) or Surprise Attack (+3 Sp)!";
      } else {
        clearSteps = [
          "<b>Hold Right-Click — Rapid Shot + WASD (Set I):</b> Human Rhoa sprint-shooting! (Rapid Attacks II + Elemental Armament II / Efficiency II + Fresh Clip + 5L Mobility — NEVER Streamlined/Momentum/Close Combat!).",
          "<b>Tap Q — Galvanic Rounds:</b> Instant Electrocute/Shock/Exposure + Innervate (+25% Lightning) on tough rares."
        ];
        bossSteps = [
          "<b>Cast W — Voltaic Mark</b> (+30–42% Extra Lightning + 8% Phys Mana Leech!).",
          "<b>Tap Q — Galvanic Rounds</b> to Shock + Electrocute + Exposure + Innervate.",
          "<b>Tap R — Emergency Reload</b> + Life Flask, then <b>Hold E — 5L+ 20%Q Shockburst Shards (Set II)</b> point-blank (&lt;1.5m so all 8–10 frags + Pulse hit)!"
        ];
        jwNote = "<b>Endgame Quality &amp; Spirit Order:</b> <b>#1 Shockburst Shards (20%Q FIRST = +2 fragments!)</b> · <b>#2 Voltaic Mark</b> · <b>#3 Rapid Shot (20%Q after Trial 4 Adv Thaumaturgy!)</b> · Spirit: 120/120 exact (Herald + Wind Dancer + Combat Frenzy + Charge Regulation bare — zero headroom unless +Spirit gear!).";
      }
      pbEl.innerHTML = `
        <div class="playbook-box">
          <div class="playbook-hdr"><b style="color:var(--blue);">Clearing Packs (95% of Gameplay)</b><span class="pill pill-blue pill-xs">Hold + Strafe</span></div>
          <div class="playbook-steps">
            ${clearSteps.map((s, idx) => `<div class="playbook-step"><span class="playbook-num">${idx + 1}</span><div>${s}</div></div>`).join("")}
          </div>
        </div>
        <div class="playbook-box">
          <div class="playbook-hdr"><b style="color:var(--red);">Bosses &amp; Tanky Rares</b><span class="pill pill-red pill-xs">${lvl >= 65 ? "Point-Blank Burst" : "5L Rapid Shot Bossing"}</span></div>
          <div class="playbook-steps">
            ${bossSteps.map((s, idx) => `<div class="playbook-step"><span class="playbook-num boss">${idx + 1}</span><div>${s}</div></div>`).join("")}
          </div>
        </div>
      `;
      if (jwEl) jwEl.innerHTML = jwNote;
    }

    renderCraftingNotesPane();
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

  function countEmptyRuneSockets() {
    if (pobSheet && pobSheet.equippedSlots && typeof pobSheet.equippedSlots === "object") {
      const entries = Array.isArray(pobSheet.equippedSlots)
        ? pobSheet.equippedSlots.map((sl, i) => [String(i), sl])
        : Object.entries(pobSheet.equippedSlots);
      if (entries.length > 0) {
        let empty = 0;
        for (const [, sl] of entries) {
          if (!sl || !sl.name) continue;
          const tot = Number(sl.sockets || sl.runeSockets || 0);
          const filled = Number(sl.runesFilled || (Array.isArray(sl.runes) ? sl.runes.length : 0));
          if (tot > filled) empty += (tot - filled);
        }
        return empty;
      }
    }
    const eff = getEffectiveGearMap();
    let emptyRaw = 0;
    for (const k of ["Weapon", "BodyArmour", "Helm", "Gloves", "Boots"]) {
      const it = eff[k];
      if (!it || !it.raw) continue;
      const sm = it.raw.match(/^Sockets:\s*([^\r\n]+)/im);
      if (!sm) continue;
      const sCount = (sm[1].match(/[SRGBW]/gi) || []).length;
      const runeLines = (it.raw.match(/^\s*Rune:\s*(?!None\b).+/gim) || []).length;
      const filledCnt = runeLines > 0
        ? Math.min(sCount, runeLines)
        : (/\(rune\)|\(soul core\)|\(augment\)|\{rune\}|iron rune|storm rune|glacial rune|desert rune|vision rune|mind rune|body rune|rebirth rune|inspiration rune|soul core|talisman|idol of|primate idol/i.test(it.raw) ? sCount : 0);
      if (sCount > filledCnt) emptyRaw += (sCount - filledCnt);
    }
    return emptyRaw;
  }

  function renderActsAndTools() {
    renderDynamicClassRegex();

    const all = ACTS.flatMap(a => a.items);
    const progEl = document.getElementById("overallProgress");
    if (progEl) progEl.textContent = `${all.filter(i => state.checked[i.id]).length}/${all.length}`;

    const autoCntEl = document.getElementById("autoBonusCount");
    const autoCount = all.filter(i => autoCheckedSet.has(i.id)).length;
    if (autoCntEl) {
      autoCntEl.style.display = autoCount > 0 ? "inline-flex" : "none";
      autoCntEl.textContent = `${autoCount} Auto`;
    }

    const activeActKey = detectCurrentActKey();
    const resolvedFilter = (!state.actFilter || state.actFilter === "AUTO") ? activeActKey : state.actFilter;

    const bar = document.getElementById("actFilterBar");
    if (bar) {
      bar.innerHTML = [
        `<button type="button" data-act="AUTO" class="btn btn-sm ${(!state.actFilter || state.actFilter === "AUTO") ? "btn-blue active" : ""}" title="Auto-follow your current Act (${escHtml(activeActKey)})">${escHtml(activeActKey)} (Now)</button>`,
        `<button type="button" data-act="ALL" class="btn btn-sm ${state.actFilter === "ALL" ? "btn-blue active" : ""}">All Acts</button>`,
        ...ACTS.map(a => `<button type="button" data-act="${a.act}" class="btn btn-sm ${state.actFilter === a.act ? "btn-blue active" : ""}">${a.act.replace("Act ", "A")}</button>`)
      ].join("");
      bar.querySelectorAll("button").forEach(btn => {
        btn.onclick = () => { state.actFilter = btn.dataset.act; saveState(); renderActsAndTools(); };
      });
    }

    const visible = resolvedFilter === "ALL" ? ACTS : ACTS.filter(a => a.act === resolvedFilter);
    const wrap = document.getElementById("actsContainer");
    if (wrap) {
      wrap.innerHTML = visible.map(a => {
        const rows = a.items.filter(i => !(state.hideDone && state.checked[i.id])).map(i => {
          const d = !!state.checked[i.id];
          const isAuto = autoCheckedSet.has(i.id);
          const qChoice = activeGuidePack && activeGuidePack.questChoices && activeGuidePack.questChoices[i.id];
          const taskTxt = (i.id === "a2_asc1" && !isArcMercBuild())
            ? "Balbala's Barya → 1st Ascendancy"
            : i.task;
          return `<label class="subbox check-card" style="opacity:${d ? 0.54 : 1};">
            <input type="checkbox" data-id="${i.id}" ${d ? "checked" : ""} />
            <div style="flex:1;min-width:0;">
              <b style="${d ? "text-decoration:line-through;" : "color:var(--text);"}">${escHtml(i.reward)}</b>
              ${isAuto ? `<span class="pill pill-green pill-xs" style="margin-left:5px;" title="Auto-detected from PoE 2 Client.txt">Auto</span>` : ""}
              <span class="muted"> · ${escHtml(i.zone)}: ${escHtml(taskTxt)}</span>
              ${qChoice ? `<div style="font-size:10.5px;color:var(--gold);margin-top:2px;">Guide Pick: ${formatSafeGuideText(qChoice)}</div>` : ""}
            </div>
          </label>`;
        }).join("");
        return `<div><div style="font-weight:600;color:var(--text-2);font-size:12px;margin-bottom:5px;">${a.act}</div><div style="display:flex;flex-direction:column;gap:5px;">${rows || `<div class="dim" style="font-size:11.5px;">${ico("check")} All permanent bonuses checked</div>`}</div></div>`;
      }).join("");
      wrap.querySelectorAll('input[type="checkbox"]').forEach(cb => {
        cb.onchange = () => { state.checked[cb.dataset.id] = cb.checked; saveState(); renderAll(); syncHud(); };
      });
    }

    const hdBtn = document.getElementById("hideDoneToggle");
    if (hdBtn) {
      hdBtn.textContent = state.hideDone ? "Show Checked" : "Hide Checked";
      hdBtn.onclick = () => {
        state.hideDone = !state.hideDone;
        saveState();
        renderActsAndTools();
      };
    }
    const rstBtn = document.getElementById("resetChecks");
    if (rstBtn) {
      rstBtn.onclick = (e) => {
        confirmTwice(e.currentTarget, "Reset", () => {
          state.checked = {};
          saveState(); renderAll(); syncHud();
          showToast("Reset campaign checklist");
        });
      };
    }
  }

  function renderOverview() {
    const vitalsEl = document.getElementById("overviewVitals");
    const movesEl = document.getElementById("overviewMoves");
    const campEl = document.getElementById("overviewCampaign");
    const onbEl = document.getElementById("onboardingStrip");
    if (!vitalsEl || !movesEl || !campEl) return;

    const sum = computeGearSummary();
    const arcMerc = isArcMercBuild();
    const effLvl = Number((pobSheet && pobSheet.level) || state.level || 1);
    const m = (pobSheet && pobSheet.metrics) ? pobSheet.metrics : null;
    const bossInfo = getBossDpsInfo(pobSheet);
    const manaInfo = getManaSustainInfo(pobSheet);
    const spInfo = getStrictSpiritInfo(pobSheet);
    const hasPobImport = !!(pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0);

    // 1. 30-Second First-Run Onboarding Wizard (re-openable anytime from Sync Center)
    if (onbEl) {
      onboardingWizardMod.render(onbEl, { equippedCount: sum.equippedCount, hasPobImport });
    }

    // 2. Single Compact Vitals & Sustain Strip (#overviewVitals)
    const resCol = (v, isChaos = false) => {
      if (isChaos) return v >= 30 ? "var(--sage)" : (v >= 0 ? "var(--gold-bright)" : "var(--crimson)");
      return v >= 75 ? "var(--sage)" : (v >= 50 ? "var(--gold-bright)" : "var(--crimson)");
    };
    const fRes = m ? Math.round(m.fireRes) : sum.fireRes;
    const cRes = m ? Math.round(m.coldRes) : sum.coldRes;
    const lRes = m ? Math.round(m.lightRes) : sum.lightRes;
    const chRes = m ? Math.round(m.chaosRes) : sum.chaosRes;
    const minEleRes = Math.min(fRes, cRes, lRes);

    const clearSkillLabel = (pobSheet && pobSheet.clearSkillName) || (arcMerc ? "Rapid Shot" : "Main Skill");
    const clearDpsTxt = m ? fmtPobNum(m.combinedDps) : (sum.xbowDps ? `${Math.round(sum.xbowDps)} Wep` : "—");
    const clearSubTxt = m ? `${clearSkillLabel} · ${Number(m.speed || 0).toFixed(2)}/s` : (pobEngineStatus.booting ? "PoB2 booting…" : "Scan weapon (F6)");

    const bossValTxt = bossInfo ? fmtPobNum(bossInfo.dps) : "—";
    const ehpValTxt = m ? fmtPobNum(m.totalEhp) : "—";
    const worstHitTxt = m ? `Worst: ${m.worstMaxHitType} ${fmtPobNum(m.worstMaxHit)}` : `Life +${sum.totalGearLife || 0} (gear)`;

    const strV = m ? Math.round(m.str || 0) : 0;
    const dexV = m ? Math.round(m.dex || 0) : 0;
    const intV = m ? Math.round(m.intel || 0) : 0;
    const strLow = !!(m && m.reqStr > 0 && strV < m.reqStr);
    const dexLow = !!(m && m.reqDex > 0 && dexV < m.reqDex);
    const intLow = !!(m && m.reqInt > 0 && intV < m.reqInt);
    const attrBad = strLow || dexLow || intLow;

    const burnRate = manaInfo ? Math.max(0, Number(manaInfo.burn || 0)) : 0;
    const recRate = manaInfo ? Math.max(0, Number(manaInfo.rec || 0)) : 0;
    const hasManaData = Boolean(manaInfo && (burnRate > 0.01 || recRate > 0.01));
    const rawPoolVal = Number((m && m.mana) || 0);
    const manaPool = Number.isFinite(rawPoolVal) && rawPoolVal > 0 ? rawPoolVal : 100;
    const manaNet = recRate - burnRate;
    const isDraining = hasManaData && burnRate > 0.05 && manaNet < -0.5;
    const oomSecRaw = isDraining ? (manaPool / (-manaNet)) : null;
    const oomSecLabel = isDraining ? (oomSecRaw > 99 ? ">99s" : `${oomSecRaw.toFixed(1)}s`) : "Sustainable";

    // v7.4.0 Clean Above-the-Fold PoE 2 Command Center (honest zero-state when no character/gear loaded!)
    const hasLoadedCharData = Boolean(
      hasPobImport ||
      sum.equippedCount > 0 ||
      pobSkillsCustomActive ||
      (Array.isArray(state.freeformNodeIds) && state.freeformNodeIds.length > 0) ||
      (pobSheet && pobSheet.equippedSlots && Object.keys(pobSheet.equippedSlots).length > 0)
    );
    const emptyRuneCntV = countEmptyRuneSockets();
    const chaosReq = effLvl < 65 ? 0 : 20;
    const isMinionSheet = Boolean(m && m.isMinionDps);
    const mainDpsLabel = isMinionSheet ? "Minion DPS" : "Clear DPS";
    const lifePoolStr = m ? `${fmtPobInt(m.life || 0)} Life${(m.energyShield || 0) >= 30 ? ` · ${fmtPobInt(m.energyShield)} ES` : ""}` : "Waiting for PoB2";
    const weakestEleName = fRes <= cRes && fRes <= lRes ? "Fire" : (cRes <= lRes ? "Cold" : "Lightning");
    const pobLiveReady = Boolean(pobEngineStatus && pobEngineStatus.ready);
    const checklistItems = hasLoadedCharData ? [
      {
        ok: minEleRes >= 75,
        label: minEleRes >= 75 ? "Ele Res Capped" : `${weakestEleName} Res ${minEleRes}% / 75%`,
        tip: `Fire ${fRes}% · Cold ${cRes}% · Lightning ${lRes}% — click to inspect Gear & Runes`,
        navTab: "gear",
        tone: minEleRes >= 75 ? "is-ok" : "is-bad"
      },
      {
        ok: chRes >= chaosReq,
        label: chRes >= chaosReq ? `Chaos Res ${chRes}%` : `Chaos Res ${chRes}% / ${chaosReq}%`,
        tip: "Chaos resistance target (0%+ campaign, 20%+ endgame)",
        navTab: "gear",
        tone: chRes >= chaosReq ? "is-ok" : "is-warn"
      },
      {
        ok: !isDraining,
        label: isDraining ? `OOM @ ${oomSecLabel} (${manaNet.toFixed(1)}/s)` : (burnRate > 0 ? `Mana Sustained (${manaNet >= 0 ? "+" : ""}${manaNet.toFixed(1)}/s)` : "Mana Healthy"),
        tip: hasManaData ? `Pool ${fmtPobInt(m ? m.mana : 0)} · Burn ${burnRate.toFixed(1)}/s vs Recovery ${recRate.toFixed(1)}/s` : "Click to inspect Skills & Supports",
        navTab: "skills",
        tone: isDraining ? "is-bad" : "is-ok"
      },
      {
        ok: !spInfo.overcap,
        label: spInfo.overcap ? `Spirit Overcap (${spInfo.used}/${spInfo.total})` : `Spirit ${spInfo.used}/${spInfo.total}`,
        tip: spInfo.overcap ? "A persistent buff is disabled — remove a Spirit multiplier support" : `${spInfo.free} Spirit free`,
        navTab: "skills",
        tone: spInfo.overcap ? "is-bad" : (spInfo.zeroHeadroom ? "is-warn" : "is-ok")
      },
      {
        ok: emptyRuneCntV === 0,
        label: emptyRuneCntV === 0 ? "Runes Socketed" : `${emptyRuneCntV} Empty Rune Socket${emptyRuneCntV === 1 ? "" : "s"}`,
        tip: emptyRuneCntV > 0 ? "Open Gear & Trade to socket free DPS or Resist Runes" : "All gear rune sockets filled",
        navTab: "gear",
        tone: emptyRuneCntV === 0 ? "is-ok" : "is-warn"
      }
    ] : [];
    const checksPassed = checklistItems.filter(c => c.ok).length;

    vitalsEl.innerHTML = `
      <div class="ov-cmd-header">
        <div class="ov-cmd-title-group">
          <span class="ov-cmd-title">${escHtml(getActiveClassLabel())} · Lv ${effLvl}</span>
          <span class="dim" style="font-size:11.5px;">${escHtml(hasLoadedCharData ? clearSkillLabel : "No character imported yet")}${state.currentZone ? ` · ${escHtml(state.currentZone)}` : ""}</span>
        </div>
        <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
          ${hasLoadedCharData
            ? `<span class="pill ${checksPassed === 5 ? "pill-green" : (checksPassed >= 3 ? "pill-amber" : "pill-red")} pill-xs num">${checksPassed}/5 Checks Clean</span>`
            : `<span class="pill pill-amber pill-xs">Load Character</span>`}
          <span class="omen-badge-live" style="padding:3px 8px;font-size:10px;${pobLiveReady ? "" : "border-color:rgba(200,158,79,0.45);background:rgba(200,158,79,0.14);color:#e8c57b;"}">
            <span class="omen-live-dot" style="${pobLiveReady ? "" : "background:#c89e4f;box-shadow:0 0 8px rgba(200,158,79,0.75);"}"></span>${pobLiveReady ? "PoB2 LIVE" : "WARMING"}
          </span>
          <button id="ovImportBuildBtn" type="button" class="btn btn-sm btn-brass" title="Import or update My Character (PoB2 code, URL, GGG JSON, or Auto-Watch) or set a Target Build">Import Build</button>
          <button id="ovExportPobBtn" type="button" class="btn btn-sm btn-ghost" title="Copy full Path of Building 2 Share Code (Tree + Skills + Gear + Config)">Export PoB2</button>
          <button id="ovRunFullPobSimBtn" type="button" class="btn btn-sm btn-ghost" title="Refresh embedded Path of Building 2 calculations" aria-label="Refresh PoB2">${ico("refresh")}</button>
        </div>
      </div>

      <div class="ov-vitals-grid num">
        <div class="ov-vital-card" tabindex="0" role="button" data-diag-tab="skills" title="${escHtml(clearSubTxt)}">
          <div class="ov-vital-lbl">${escHtml(mainDpsLabel)}</div>
          <div class="ov-vital-val is-gold">${escHtml(hasLoadedCharData ? clearDpsTxt : "—")}</div>
          <div class="ov-vital-sub">${hasLoadedCharData ? (bossInfo && bossInfo.dps > 0 ? `Boss: ${escHtml(bossValTxt)}` : escHtml(clearSkillLabel)) : "Import PoB2 or F6 Sweep"}</div>
        </div>

        <div class="ov-vital-card" tabindex="0" role="button" data-diag-tab="gear" title="${escHtml(worstHitTxt)}">
          <div class="ov-vital-lbl">Effective HP</div>
          <div class="ov-vital-val is-cyan">${escHtml(hasLoadedCharData ? ehpValTxt : "—")}</div>
          <div class="ov-vital-sub">${escHtml(hasLoadedCharData ? lifePoolStr : "No gear scanned yet")}</div>
        </div>

        <div class="ov-vital-card" tabindex="0" role="button" data-diag-tab="gear" title="Fire / Cold / Lightning / Chaos Resistances (Cap 75%)">
          <div class="ov-vital-lbl">Resistances</div>
          <div class="ov-vital-res">
            ${hasLoadedCharData ? `
              <span style="color:${resCol(fRes)};">F ${fRes}%</span>
              <span style="color:${resCol(cRes)};">C ${cRes}%</span>
              <span style="color:${resCol(lRes)};">L ${lRes}%</span>
              <span style="color:${resCol(chRes, true)};">Ch ${chRes}%</span>
            ` : `<span class="dim">—</span>`}
          </div>
          <div class="ov-vital-sub">${hasLoadedCharData ? (minEleRes < 75 ? `${weakestEleName} needs +${75 - minEleRes}%` : "All elemental capped") : "Waiting for character"}</div>
        </div>

        <div class="ov-vital-card" tabindex="0" role="button" data-diag-tab="skills" title="Live Boss Mana sustain &amp; Spirit reservation">
          <div class="ov-vital-lbl">Mana &amp; Spirit</div>
          <div class="ov-vital-val" style="font-size:15px;color:${hasLoadedCharData ? (isDraining ? "var(--crimson-bright)" : "var(--sage-bright)") : "var(--muted)"};">${hasLoadedCharData ? (isDraining ? `OOM @ ${oomSecLabel}` : (burnRate > 0 ? `${manaNet >= 0 ? "+" : ""}${manaNet.toFixed(1)}/s` : `${m ? fmtPobInt(m.mana || 0) : "—"} Mana`)) : "—"}</div>
          <div class="ov-vital-sub" style="color:${spInfo.overcap ? "var(--crimson-bright)" : "var(--text-2)"};">${hasLoadedCharData ? `Spirit ${spInfo.used}/${spInfo.total}${spInfo.overcap ? " (OVERCAP)" : ` (${spInfo.free} free)`}` : "Waiting for skills"}</div>
        </div>

        <div class="ov-vital-card" tabindex="0" role="button" data-diag-tab="tree" title="${m && hasLoadedCharData ? (attrBad ? `Need ${m.reqStr} Str / ${m.reqDex} Dex / ${m.reqInt} Int` : "All gem & gear attribute requirements met") : "Attributes"}">
          <div class="ov-vital-lbl">Attributes</div>
          <div class="ov-vital-res">
            ${hasLoadedCharData && m ? `
              <span style="color:${strLow ? "var(--crimson)" : "#f0a0a0"};">${strV} S</span>
              <span style="color:${dexLow ? "var(--crimson)" : "#8ee0b0"};">${dexV} D</span>
              <span style="color:${intLow ? "var(--crimson)" : "#93c5fd"};">${intV} I</span>
            ` : `<span class="dim">—</span>`}
          </div>
          <div class="ov-vital-sub">${hasLoadedCharData ? (attrBad ? "Missing stat requirement!" : "All requirements met") : "Import tree or gear"}</div>
        </div>
      </div>

      ${hasLoadedCharData ? `
        <div class="ov-checklist-bar">
          ${checklistItems.map(ci => `
            <button type="button" class="ov-check-chip ${ci.tone}" data-diag-tab="${escHtml(ci.navTab)}" title="${escHtml(ci.tip)}">
              <span>${ci.ok ? ico("check") : ico("warn")}</span>
              <span>${escHtml(ci.label)}</span>
            </button>
          `).join("")}
        </div>
      ` : `
        <div class="ov-zero-state-bar">
          <span><b style="color:var(--gold-bright);">Step 1: Load Your Character</b> — browse curated PoE 2 1.0 starter builds, import a PoB2 link, or run an F6 sweep.</span>
          <div style="display:flex;gap:6px;flex-wrap:wrap;">
            <button id="ovZeroStartersBtn" type="button" class="btn btn-sm btn-gold-cta">Browse 10-Class Starters</button>
            <button id="ovZeroImportBtn" type="button" class="btn btn-sm btn-brass">Import / Sync</button>
            <button id="ovZeroSweepBtn" type="button" class="btn btn-sm btn-green">Start F6 Sweep</button>
          </div>
        </div>
      `}
    `;
    vitalsEl.classList.remove("vitals-strip");
    vitalsEl.querySelectorAll("[data-diag-tab]").forEach(card => {
      const go = () => {
        const dest = card.dataset.diagTab;
        if (dest) setTab(dest);
      };
      card.onclick = go;
      card.onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); go(); } };
    });
    const ovImpBtn = document.getElementById("ovImportBuildBtn");
    if (ovImpBtn) ovImpBtn.onclick = () => openSyncCenter(true, true);
    const ovExpBtn = document.getElementById("ovExportPobBtn");
    if (ovExpBtn) ovExpBtn.onclick = (e) => exportCurrentBuildToPob(e.currentTarget);
    const ovZeroSt = document.getElementById("ovZeroStartersBtn");
    if (ovZeroSt) ovZeroSt.onclick = () => openStarterBrowser({ className: getActiveClassLabel() });
    const ovZeroImp = document.getElementById("ovZeroImportBtn");
    if (ovZeroImp) ovZeroImp.onclick = () => openSyncCenter(true, true);
    const ovZeroSw = document.getElementById("ovZeroSweepBtn");
    if (ovZeroSw) ovZeroSw.onclick = () => { const tb = document.getElementById("toggleScanModeBtn"); if (tb) tb.click(); };
    const runSimBtn = document.getElementById("ovRunFullPobSimBtn");
    if (runSimBtn) {
      runSimBtn.onclick = async () => {
        runSimBtn.disabled = true;
        try {
          await pollPobCharacterSheet(true);
          ensurePobSlotAdvisor(true);
          ensurePobNodePower(true);
          showToast("Refreshed Path of Building 2 calculations!");
        } finally {
          runSimBtn.disabled = false;
        }
      };
    }

    // 2b. Unified Target Build Progress Strip & Multi-Stage Switcher (#overviewTargetStrip)
    const targetStripEl = document.getElementById("overviewTargetStrip");
    if (targetStripEl) {
      const showTargetStrip = hasCustomTargetBuild() || isCustomGuidePackActive();
      const charOverviewStageHtml = stageSwitcherMod
        ? stageSwitcherMod.renderCharacterHtml(omenCtx, { kind: "spec", fallbackAny: true, label: "My Stage", compact: true })
        : "";
      if (!showTargetStrip && !charOverviewStageHtml) {
        targetStripEl.style.display = "none";
        targetStripEl.innerHTML = "";
      } else if (!showTargetStrip && charOverviewStageHtml) {
        targetStripEl.style.display = "flex";
        targetStripEl.innerHTML = `
          <div class="ov-target-strip-hdr">
            <div class="ov-target-strip-title">
              <span class="pill pill-amber pill-xs">My Character</span>
              <span>${escHtml((pobImportState && (pobImportState.specTitle || pobImportState.ascendClassName || pobImportState.className)) || getActiveClassLabel())}</span>
            </div>
            <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
              ${charOverviewStageHtml}
            </div>
          </div>
        `;
        if (stageSwitcherMod) stageSwitcherMod.wire(targetStripEl, omenCtx);
      } else {
        const ovIntel = getActiveTargetIntel();
        const ovAttrSwaps = computeTargetAttrMismatches("main");

        // Tree gap summary
        let treeMatched = 0, treeTotal = 0, treeRefunds = 0;
        if (hasCustomTargetBuild()) {
          const td = computeUniversalTargetDiff("main");
          treeMatched = td ? td.matched.length : 0;
          treeTotal = td ? (td.matched.length + td.remaining.length) : 0;
          treeRefunds = td ? td.refunds.length : 0;
        } else if (hasPobImport && isPobImportMatchingActiveGuide()) {
          const gd = computeGuidePackDiff("main");
          treeMatched = gd ? gd.matched.length : 0;
          treeTotal = gd ? Math.max(gd.totalTarget || 0, gd.matched.length + gd.remaining.length) : getMainTargetCount();
          treeRefunds = gd ? gd.refunds.length : 0;
        } else {
          treeMatched = getAllocatedCount();
          treeTotal = getMainTargetCount();
        }
        const treePct = treeTotal > 0 ? Math.min(100, Math.round((treeMatched / treeTotal) * 100)) : 0;
        const treeSubParts = [];
        if (treeRefunds > 0) treeSubParts.push(`${treeRefunds} refund${treeRefunds === 1 ? "" : "s"}`);
        if (ovAttrSwaps.length > 0) treeSubParts.push(`${ovAttrSwaps.length} attr swap${ovAttrSwaps.length === 1 ? "" : "s"}`);
        if (!treeSubParts.length) treeSubParts.push(treeTotal > 0 && treeMatched >= treeTotal ? "On target" : `${Math.max(0, treeTotal - treeMatched)} pts left`);

        // Gems gap summary
        const gemStats = computeTargetGemsOverviewStats();
        const gemValTxt = gemStats ? `${gemStats.matchedSkills}/${gemStats.totalTargetSkills} target skills` : "Inspect Skills";
        const gemSubTxt = gemStats
          ? (gemStats.supportChanges > 0
            ? `${gemStats.supportChanges} support change${gemStats.supportChanges === 1 ? "" : "s"}${gemStats.missingSkills ? ` · ${gemStats.missingSkills} to add` : ""}`
            : (gemStats.missingSkills > 0 ? `${gemStats.missingSkills} skill${gemStats.missingSkills === 1 ? "" : "s"} to add` : "All target links matched"))
          : "Open Skills & Gems";
        const gemPillCls = gemStats
          ? ((gemStats.missingSkills === 0 && gemStats.supportChanges === 0) ? "pill-green" : "pill-amber")
          : "pill-pink";

        // Gear / Anoint gap summary
        const eqAnointOv = getEquippedAmuletAnoint();
        const tgtAnointOv = ovIntel.targetAnoint || "";
        const anointIsMatched = Boolean(tgtAnointOv && eqAnointOv && eqAnointOv.toLowerCase() === tgtAnointOv.toLowerCase());
        const eqGearMap = getEffectiveGearMap();
        const eqItemNamesLow = Object.values(eqGearMap)
          .filter(Boolean)
          .map(it => `${it.name || ""} ${it.displayName || ""}`.toLowerCase());
        const targetUniques = (ovIntel.targetItems || []).filter(it => it && /^(UNIQUE|RELIC)$/i.test(String(it.rarity || "")));
        let equippedUniquesCnt = 0;
        for (const tu of targetUniques) {
          const tLow = String(tu.title || "").trim().toLowerCase();
          if (tLow && eqItemNamesLow.some(en => en.includes(tLow))) equippedUniquesCnt++;
        }
        const gearValTxt = tgtAnointOv
          ? (anointIsMatched ? "Anoint: Matched" : `Need: ${tgtAnointOv}`)
          : (targetUniques.length ? `Uniques: ${equippedUniquesCnt}/${targetUniques.length} equipped` : `${ovIntel.targetItems.length} Target Blueprint${ovIntel.targetItems.length === 1 ? "" : "s"}`);
        const gearSubParts = [];
        if (targetUniques.length > 0 && tgtAnointOv) gearSubParts.push(`Uniques: ${equippedUniquesCnt}/${targetUniques.length} equipped`);
        if (Object.keys(ovIntel.targetJewels || {}).length > 0) gearSubParts.push(`${Object.keys(ovIntel.targetJewels).length} target jewel${Object.keys(ovIntel.targetJewels).length === 1 ? "" : "s"}`);
        if (!gearSubParts.length) gearSubParts.push(ovIntel.targetItems.length ? `${ovIntel.targetItems.length} slot blueprints ready` : "Open Gear & Anoint Advisor");
        const gearPillCls = (tgtAnointOv && !anointIsMatched) || (targetUniques.length > 0 && equippedUniquesCnt < targetUniques.length)
          ? "pill-amber" : "pill-green";

        const ovStageSelectHtml = stageSwitcherMod
          ? stageSwitcherMod.renderTargetHtml(omenCtx, { kind: "spec", fallbackAny: true, compact: true })
          : "";
        const ovNotesBtnHtml = (ovIntel.notes && ovIntel.notes.trim().length > 0)
          ? `<button id="ovTargetNotesBtn" type="button" class="btn btn-sm btn-ghost" title="Read target build notes">Notes</button>`
          : "";

        targetStripEl.style.display = "flex";
        targetStripEl.innerHTML = `
          <div class="ov-target-strip-hdr">
            <div class="ov-target-strip-title">
              <span class="pill pill-pink pill-xs">Target Gap</span>
              <span>${escHtml(ovIntel.sourceLabel || "Active Target Build")}</span>
            </div>
            <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;">
              ${charOverviewStageHtml}
              ${ovStageSelectHtml}
              ${ovNotesBtnHtml}
            </div>
          </div>
          <div class="ov-target-strip-grid">
            <button type="button" class="ov-target-metric" data-ov-gap-tab="tree">
              <div class="ov-target-metric-top">
                <span class="ov-target-metric-kicker">Tree</span>
                <span class="pill ${treeRefunds > 0 ? "pill-red" : (ovAttrSwaps.length > 0 ? "pill-attr-swap" : "pill-pink")} pill-xs num">${treePct}%</span>
              </div>
              <div class="ov-target-metric-val num">${treeMatched}/${treeTotal} pts</div>
              <div class="ov-target-metric-sub">${escHtml(treeSubParts.join(" · "))}</div>
            </button>
            <button type="button" class="ov-target-metric" data-ov-gap-tab="skills">
              <div class="ov-target-metric-top">
                <span class="ov-target-metric-kicker">Gems</span>
                <span class="pill ${gemPillCls} pill-xs num">${gemStats ? `${gemStats.matchedSkills}/${gemStats.totalTargetSkills}` : "View"}</span>
              </div>
              <div class="ov-target-metric-val">${escHtml(gemValTxt)}</div>
              <div class="ov-target-metric-sub">${escHtml(gemSubTxt)}</div>
            </button>
            <button type="button" class="ov-target-metric" data-ov-gap-tab="gear">
              <div class="ov-target-metric-top">
                <span class="ov-target-metric-kicker">Gear / Anoint</span>
                <span class="pill ${gearPillCls} pill-xs">${anointIsMatched ? "Matched" : (tgtAnointOv ? "Anoint" : "Blueprints")}</span>
              </div>
              <div class="ov-target-metric-val" style="color:${anointIsMatched ? "var(--sage-bright)" : "var(--gold-bright)"};">${escHtml(gearValTxt)}</div>
              <div class="ov-target-metric-sub">${escHtml(gearSubParts.join(" · "))}</div>
            </button>
          </div>
        `;
        targetStripEl.querySelectorAll("[data-ov-gap-tab]").forEach(btn => {
          btn.onclick = () => {
            const dest = btn.dataset.ovGapTab;
            if (dest) setTab(dest);
          };
        });
        if (stageSwitcherMod) stageSwitcherMod.wire(targetStripEl, omenCtx);
        const ovNtBtn = document.getElementById("ovTargetNotesBtn");
        if (ovNtBtn) ovNtBtn.onclick = () => openBuildNotesModal();
      }
    }

    // 3. "Your Next 3 Moves" Trio (#overviewMoves)
    const movesSub = document.getElementById("overviewMovesSub");
    if (movesSub) {
      movesSub.textContent = `${getActiveClassLabel()} · Lv ${effLvl}${state.currentZone ? ` · ${state.currentZone}` : ""}`;
    }

    // --- Move Card 1: Next Passive ---
    const pts = getTotalEarnedPoints();
    const allocCnt = getAllocatedCount();
    const unspentPts = Math.max(0, pts.total - allocCnt);
    let move1Html = "";
    let activeStepForDone = null;
    if (hasCustomTargetBuild()) {
      const td = computeUniversalTargetDiff("main");
      const totT = td ? (td.matched.length + td.remaining.length) : 0;
      const pctT = totT > 0 ? Math.round((td.matched.length / totT) * 100) : 0;
      const tTitle = targetBuildState.specTitle || targetBuildState.ascendClassName || targetBuildState.className || "Target Build";
      move1Html = `
        <div class="move-card ${td && td.refunds.length ? "move-warn" : ""}">
          <div class="move-top">
            <span class="move-kicker">1 · Passive Tree</span>
            <span class="pill ${td && td.refunds.length ? "pill-red" : "pill-pink"} pill-xs num">${td && td.refunds.length ? `${td.refunds.length} to refund` : `${pctT}% target match`}</span>
          </div>
          <div class="move-title">${escHtml(td && td.refunds.length ? `Refund ${td.refunds.length} Off-Target Node${td.refunds.length > 1 ? "s" : ""}` : `${tTitle} (${td ? td.remaining.length : 0} left)`)}</div>
          <div class="move-body">
            <b>${td ? td.matched.length : 0} / ${totT}</b> nodes matched on your tree${td && td.refunds.length ? ` — <b style="color:#fca5a5;">${td.refunds.length} Red refund${td.refunds.length > 1 ? "s" : ""}</b> at The Hooded One` : ""}. Open the tree to follow the <b style="color:#ecc4d7;">Rose target path</b>.
          </div>
          <div class="move-actions">
            <button id="ovOpenTreeBtn" type="button" class="btn btn-sm btn-brass">Open Target Tree →</button>
            <button id="ovOpenTreePowerBtn" type="button" class="btn btn-sm btn-ghost">Optimize</button>
          </div>
        </div>
      `;
    } else if (hasPobImport && isPobImportMatchingActiveGuide()) {
      const gd = computeGuidePackDiff("main");
      const curStep = getCurrentActiveStep("main");
      const totG = gd ? Math.max(1, gd.totalTarget || (gd.matched.length + gd.remaining.length)) : getMainTargetCount();
      const pctG = gd ? Math.min(100, Math.round((gd.matched.length / totG) * 100)) : 0;
      const refCnt = gd ? gd.refunds.length : 0;
      const stepLabel = curStep && MAIN_TREE_STEPS.length ? `Step ${curStep.idx}/${MAIN_TREE_STEPS.length}` : "Guide";
      move1Html = `
        <div class="move-card ${refCnt ? "move-warn" : (gd && gd.remaining.length === 0 ? "move-good" : "")}">
          <div class="move-top">
            <span class="move-kicker">1 · Guide Passive Tree</span>
            <span class="pill ${refCnt ? "pill-red" : "pill-pink"} pill-xs num">${refCnt ? `${refCnt} to refund` : `${pctG}% · ${stepLabel}`}</span>
          </div>
          <div class="move-title">${escHtml(refCnt ? `Refund ${refCnt} Off-Guide Node${refCnt > 1 ? "s" : ""}` : (curStep ? `Next: ${curStep.title}` : "Guide Tree Complete"))}</div>
          <div class="move-body">
            <b>${gd ? gd.matched.length : 0} / ${totG}</b> guide nodes matched${refCnt ? ` — <b style="color:#fca5a5;">${refCnt} Red refund${refCnt > 1 ? "s" : ""}</b> at The Hooded One` : ""}${curStep ? `. Next step: <b>${escHtml(curStep.title)}</b> (${escHtml(curStep.benefit || curStep.hint || "")})` : ""}.
          </div>
          <div class="move-actions">
            <button id="ovOpenTreeBtn" type="button" class="btn btn-sm btn-brass">Open Guide Tree →</button>
            <button id="ovOpenTreePowerBtn" type="button" class="btn btn-sm btn-ghost">Optimize</button>
          </div>
        </div>
      `;
    } else if (hasActiveTreeGuide() && !hasPobImport) {
      const curStep = getCurrentActiveStep("main");
      activeStepForDone = curStep || null;
      const nextOrd = getNextUnallocatedOrders(1)[0];
      const nextNode = nextOrd ? treeState.mainNodes.find(n => n.build && !n.build.isAsc && n.build.weaponSet === 0 && n.build.order === nextOrd) : null;
      const canSyncLv = (pts.total - allocCnt) >= 2;
      const allTreeDone = allocCnt >= getMainTargetCount() && getMainTargetCount() > 0;
      const stepLabel = curStep && MAIN_TREE_STEPS.length ? `Step ${curStep.idx} of ${MAIN_TREE_STEPS.length}` : "Route";
      const attrNote = (arcMerc && curStep && curStep.hasAttr)
        ? ((curStep.idx === 2 || curStep.idx === 3)
          ? " · Pick 7× +5 STR first (51 Str), then +5 DEX"
          : (curStep.idx >= 4 ? " · Travel attributes: +5 DEX" : ""))
        : "";
      const stepSummary = curStep ? (curStep.benefit || curStep.hint || "Follow step path") : "Follow the guided passive tree steps.";
      move1Html = `
        <div class="move-card ${unspentPts >= 2 ? "" : (allTreeDone ? "move-good" : "")}">
          <div class="move-top">
            <span class="move-kicker">1 · Next Passive</span>
            <span class="pill ${unspentPts > 0 ? "pill-green" : "pill-xs"} pill-xs num">${allTreeDone ? `${ico("check")} Complete` : `${unspentPts} ready · ${stepLabel}`}</span>
          </div>
          <div class="move-title">${escHtml(allTreeDone ? "Main Passive Tree Complete" : (nextNode ? nextNode.name : (curStep ? curStep.title : "Open Passive Tree")))}</div>
          <div class="move-body">
            ${curStep ? `<b>${escHtml(curStep.title)}</b> — ${escHtml(stepSummary)}${escHtml(attrNote)}` : "Follow the guided passive tree steps."}
          </div>
          <div class="move-actions">
            ${canSyncLv ? `<button id="ovSyncTreeBtn" type="button" class="btn btn-sm btn-brass">Sync Tree to Lv ${state.level}</button>` : ""}
            ${!allTreeDone && curStep ? `<button id="ovMarkStepBtn" type="button" class="btn btn-sm btn-green">Mark Step Done</button>` : ""}
            <button id="ovOpenTreeBtn" type="button" class="btn btn-sm btn-ghost">Open Tree →</button>
          </div>
        </div>
      `;
    } else {
      const topNp = (Array.isArray(pobNodePowerNodes) && pobNodePowerNodes.length) ? pobNodePowerNodes[0] : null;
      const nodeCount = hasPobImport ? pobImportState.nodes.size : Number((pobSheet && pobSheet.allocatedPassives) || 0);
      move1Html = `
        <div class="move-card">
          <div class="move-top">
            <span class="move-kicker">1 · Passive Tree</span>
            <span class="pill pill-blue pill-xs num">${nodeCount} nodes</span>
          </div>
          <div class="move-title">${escHtml(topNp ? `Best Next Node: ${topNp.name}` : `${getActiveClassLabel()} Passive Tree`)}</div>
          <div class="move-body">
            ${topNp
              ? `<b>${fmtPobPct(topNp.clearDpsPct)} ${pobNodePowerIsMinion ? "Minion DPS" : "DPS"} · ${fmtPobPct(topNp.ehpPct)} eHP</b> (${Math.max(1, Number(topNp.hops || 1))} pt${Number(topNp.hops || 1) > 1 ? "s" : ""}). Open <b>Optimize</b> to see best next nodes &amp; refund candidates, or set a <b>Target Build</b>.`
              : `Open the Passive Tree to set a <b>Target Build</b> (Red refunds &amp; Pink path) or run <b>Optimize</b> for best next passives &amp; respecs.`}
          </div>
          <div class="move-actions">
            <button id="ovOpenTreePowerBtn" type="button" class="btn btn-sm btn-brass">Optimize Tree</button>
            <button id="ovOpenTreeBtn" type="button" class="btn btn-sm btn-ghost">Open Tree →</button>
          </div>
        </div>
      `;
    }

    // --- Move Card 2: Next Gem / Mana Fix ---
    let move2Html = "";
    let dueUpgradeItem = null;
    const isSpellCaster = /sorceress|stormweaver|chronomancer|disciple of varashta|witch|infernalist|blood mage|abyssal lich|\blich\b/i.test(getActiveClassLabel());
    const severeManaStarve = Boolean(manaInfo && manaInfo.starving && (!isSpellCaster || (oomSecRaw !== null && oomSecRaw < 6.0) || manaInfo.net < -35));
    if (severeManaStarve) {
      const swapTier = effLvl >= 45 ? "Efficiency II" : "Efficiency I";
      const swapPct = effLvl >= 45 ? "-40%" : "-30%";
      const ovGroups = Array.isArray(pobSkillsDraft) ? pobSkillsDraft : ((pobSheet && Array.isArray(pobSheet.skills)) ? pobSheet.skills : []);
      const ovClearIdx = findPrimaryClearSkillGroupIndex(ovGroups);
      const ovClearGrp = ovClearIdx >= 0 ? ovGroups[ovClearIdx] : ovGroups[0];
      const ovClearGems = (ovClearGrp && Array.isArray(ovClearGrp.gems)) ? ovClearGrp.gems : [];
      const ovHasEleArm = ovClearGems.some((gm, idx) => idx > 0 && /elemental armament|elemental confluence|primal armament/i.test(gm.name || ""));
      const ovHasEff1 = ovClearGems.some((gm, idx) => idx > 0 && /^efficiency\s+i$/i.test((gm.name || "").trim()));
      const ovHasEff2 = ovClearGems.some((gm, idx) => idx > 0 && /^efficiency\s+ii$/i.test((gm.name || "").trim()));
      const canShowOvSwapBtn = !ovHasEff2 && (ovHasEleArm || (ovHasEff1 && effLvl >= 45));
      const ovSwapBody = ovHasEleArm
        ? `Swap Elemental Armament in-place for <b>${escHtml(swapTier)} (${swapPct} cost)</b>!`
        : (ovHasEff1 && effLvl >= 45
          ? `Upgrade Efficiency I to <b>Efficiency II (-40% cost)</b> on <b>${escHtml(clearSkillLabel)}</b>!`
          : `Consider Mana Regen / Leech on rings &amp; amulet, Clarity on a Spirit buff, or cost-reduction supports if your Mana Flask can't keep up.`);
      const ovSwapBtnLabel = ovHasEff1 && effLvl >= 45
        ? `Upgrade Efficiency I → Efficiency II`
        : `Swap Ele Armament → ${swapTier}`;
      move2Html = `
        <div class="move-card ${isSpellCaster ? "move-warn" : "move-urgent"}">
          <div class="move-top">
            <span class="move-kicker">2 · ${isSpellCaster ? "Mana Sustain Note" : "Boss Mana Fix"}</span>
            <span class="pill ${isSpellCaster ? "pill-amber" : "pill-red"} pill-xs num">OOM ${manaInfo.net.toFixed(1)}/s</span>
          </div>
          <div class="move-title">${isSpellCaster ? "High Mana Burn During Chain-Casting" : "Boss Mana Starvation Detected!"}</div>
          <div class="move-body">
            <b>${escHtml(clearSkillLabel)}</b> burns <b>${manaInfo.burn.toFixed(1)}/s</b> vs <b>${manaInfo.rec.toFixed(1)}/s</b> passive recovery. ${ovSwapBody}
          </div>
          <div class="move-actions">
            ${canShowOvSwapBtn ? `<button id="ovSwapEffBtn" type="button" class="btn btn-sm btn-brass" data-tier="${escHtml(swapTier)}">${escHtml(ovSwapBtnLabel)}</button>` : ""}
            <button id="ovOpenSkillsBtn" type="button" class="btn btn-sm ${canShowOvSwapBtn ? "btn-ghost" : "btn-brass"}">Open Gems →</button>
          </div>
        </div>
      `;
    } else if (spInfo.overcap) {
      move2Html = `
        <div class="move-card move-urgent">
          <div class="move-top">
            <span class="move-kicker">2 · Spirit Overcap</span>
            <span class="pill pill-red pill-xs num">${spInfo.free} / ${spInfo.total}</span>
          </div>
          <div class="move-title">Persistent Spirit Buff Disabled!</div>
          <div class="move-body">
            You reserved <b>${spInfo.used} / ${spInfo.total} Spirit</b>. Remove a Spirit multiplier or flat-Spirit support in the G-Menu!
          </div>
          <div class="move-actions">
            <button id="ovOpenSkillsBtn" type="button" class="btn btn-sm btn-brass">Fix in G-Menu →</button>
          </div>
        </div>
      `;
    } else if ((arcMerc || isCustomGuidePackActive()) && LEVEL_UPGRADE_ROADMAP.length > 0) {
      const eqGemSetOv = getEquippedGemNameSet();
      for (const tier of LEVEL_UPGRADE_ROADMAP) {
        if (effLvl >= tier.minLvl) {
          for (const it of tier.items) {
            if (!state.checkedUpgrades[it.id] && !isRoadmapItemAutoDone(it, eqGemSetOv)) {
              dueUpgradeItem = { ...it, tierLabel: tier.label };
              break;
            }
          }
          if (dueUpgradeItem) break;
        }
      }
      if (dueUpgradeItem) {
        move2Html = `
          <div class="move-card">
            <div class="move-top">
              <span class="move-kicker">2 · Next Gem / Link</span>
              <span class="pill pill-amber pill-xs">${escHtml(dueUpgradeItem.tierLabel)}</span>
            </div>
            <div class="move-title">${escHtml(dueUpgradeItem.head)}</div>
            <div class="move-body">${escHtml(dueUpgradeItem.note)}</div>
            <div class="move-actions">
              <button id="ovMarkGemDoneBtn" type="button" class="btn btn-sm btn-green" data-upid="${escHtml(dueUpgradeItem.id)}">${ico("check")} Mark Done</button>
              <button id="ovOpenSkillsBtn" type="button" class="btn btn-sm btn-ghost">Open Gems →</button>
            </div>
          </div>
        `;
      } else {
        const nextTier = LEVEL_UPGRADE_ROADMAP.find(t => t.minLvl > effLvl);
        const nextHead = nextTier && Array.isArray(nextTier.items) && nextTier.items[0] && nextTier.items[0].head
          ? ` — ${nextTier.items[0].head}`
          : "";
        const activeGuideTitle = (activeGuidePack && activeGuidePack.name) ? activeGuidePack.name : "ARC Overdrive v2.0";
        move2Html = `
          <div class="move-card move-good">
            <div class="move-top">
              <span class="move-kicker">2 · Skills &amp; Gems</span>
              <span class="pill pill-green pill-xs">${ico("check")} Caught Up</span>
            </div>
            <div class="move-title">${escHtml(nextTier ? `Next Milestone: ${nextTier.label}` : "All Gem Milestones Done")}</div>
            <div class="move-body">${escHtml(nextTier ? `${nextTier.title || nextTier.label}${nextHead}` : `Your ${activeGuideTitle} gem setup is fully caught up!`)}</div>
            <div class="move-actions">
              <button id="ovOpenSkillsBtn" type="button" class="btn btn-sm btn-ghost">Open Gems →</button>
            </div>
          </div>
        `;
      }
    } else {
      const grpCount = Array.isArray(pobSkillsDraft) ? pobSkillsDraft.length : ((pobSheet && Array.isArray(pobSheet.skills)) ? pobSheet.skills.length : 0);
      move2Html = `
        <div class="move-card">
          <div class="move-top">
            <span class="move-kicker">2 · Skills &amp; Sustain</span>
            <span class="pill pill-blue pill-xs num">${grpCount} groups</span>
          </div>
          <div class="move-title">${escHtml(clearSkillLabel)}</div>
          <div class="move-body">
            ${spInfo.zeroHeadroom ? `<b style="color:var(--gold-bright);">Spirit at 0 headroom</b> — avoid multiplier supports on buffs. ` : ""}
            Manage active gems, support links, and weapon-set bindings live in the G-Menu.
          </div>
          <div class="move-actions">
            <button id="ovOpenSkillsBtn" type="button" class="btn btn-sm btn-ghost">Open Gems →</button>
          </div>
        </div>
      `;
    }

    // --- Move Card 3: #1 Gear Bottleneck ---
    const topSlot = (pobSlotAdvisor && Array.isArray(pobSlotAdvisor.slots) && pobSlotAdvisor.slots[0]) ? pobSlotAdvisor.slots[0] : null;
    const emptyRuneCnt = countEmptyRuneSockets();
    const uncappedList = [];
    if (fRes < 75) uncappedList.push(`Fire ${fRes}%`);
    if (cRes < 75) uncappedList.push(`Cold ${cRes}%`);
    if (lRes < 75) uncappedList.push(`Light ${lRes}%`);
    const gearCallouts = [];
    if (uncappedList.length) gearCallouts.push(`Uncapped: ${uncappedList.join(", ")}`);
    if (emptyRuneCnt > 0) gearCallouts.push(`${emptyRuneCnt} empty Rune socket${emptyRuneCnt === 1 ? "" : "s"}`);

    let move3Html = "";
    if (topSlot) {
      const slLabel = topSlot.slotName || "Gear Slot";
      const reasonTxt = topSlot.reason || topSlot.why || `Priority #1 upgrade target (${topSlot.equippedName || "Empty"})`;
      move3Html = `
        <div class="move-card ${uncappedList.length ? "move-urgent" : ""}">
          <div class="move-top">
            <span class="move-kicker">3 · #1 Gear Bottleneck</span>
            <span class="pill pill-red pill-xs">#1 ${escHtml(slLabel)}</span>
          </div>
          <div class="move-title">Upgrade ${escHtml(slLabel)}</div>
          <div class="move-body">
            ${escHtml(reasonTxt)}
            ${gearCallouts.length ? `<div style="margin-top:5px;color:var(--gold-bright);font-weight:600;font-size:11px;">${ico("warn")} ${escHtml(gearCallouts.join(" · "))}</div>` : ""}
          </div>
          <div class="move-actions">
            <button id="ovScanMarketSlotBtn" type="button" class="btn btn-sm btn-brass" data-slot="${escHtml(slLabel)}">Scan Market</button>
            <button id="ovOpenGearBtn" type="button" class="btn btn-sm btn-ghost">Open Gear →</button>
          </div>
        </div>
      `;
    } else if (sum.equippedCount === 0 && !hasPobImport) {
      move3Html = `
        <div class="move-card">
          <div class="move-top">
            <span class="move-kicker">3 · #1 Gear Bottleneck</span>
            <span class="pill pill-amber pill-xs">0 Slots</span>
          </div>
          <div class="move-title">Scan Equipped Gear (F6)</div>
          <div class="move-body">
            Press <b>F6</b> in PoE 2 and hover your gear with <b>Ctrl+C</b> (or connect Official GGG OAuth in Sync Center) so PoB2 ranks your weakest slot automatically.
          </div>
          <div class="move-actions">
            <button id="ovStartSweepCardBtn" type="button" class="btn btn-sm btn-green">Start F6 Sweep</button>
            <button id="ovOpenGearBtn" type="button" class="btn btn-sm btn-ghost">Open Gear →</button>
          </div>
        </div>
      `;
    } else {
      move3Html = `
        <div class="move-card">
          <div class="move-top">
            <span class="move-kicker">3 · #1 Gear Bottleneck</span>
            <span class="pill pill-xs">${pobSlotAdvisorLoadingKey ? "Analyzing…" : `${sum.equippedCount} slots`}</span>
          </div>
          <div class="move-title">${escHtml(uncappedList.length ? "Cap Elemental Resistances" : (emptyRuneCnt > 0 ? "Socket Empty Runes" : "Inspect Gear Upgrades"))}</div>
          <div class="move-body">
            ${gearCallouts.length ? `<b style="color:var(--gold-bright);">${escHtml(gearCallouts.join(" · "))}</b>. ` : ""}Open Gear &amp; Trade to run a live PoB2-ranked Trade 2 Market Scan.
          </div>
          <div class="move-actions">
            <button id="ovScanMarketAnyBtn" type="button" class="btn btn-sm btn-brass">Scan Market</button>
            <button id="ovOpenGearBtn" type="button" class="btn btn-sm btn-ghost">Open Gear →</button>
          </div>
        </div>
      `;
    }

    movesEl.innerHTML = move1Html + move2Html + move3Html;

    // Wire Move Trio Buttons
    const ovSyncBtn = document.getElementById("ovSyncTreeBtn");
    if (ovSyncBtn) ovSyncBtn.onclick = (e) => syncTreeToLevel(e.currentTarget);
    const ovMarkStepBtn = document.getElementById("ovMarkStepBtn");
    if (ovMarkStepBtn && activeStepForDone) {
      ovMarkStepBtn.onclick = () => {
        const st = activeStepForDone;
        const s = getAllocatedOrderSet();
        for (let o = st.start; o <= st.end; o++) s.add(o);
        setAllocatedOrderSet(s);
        saveState();
        renderAll();
        syncHud();
        schedulePobResync(220);
        showToast(`Completed Step ${st.idx}: ${st.title}`);
      };
    }
    const ovTreeBtn = document.getElementById("ovOpenTreeBtn");
    if (ovTreeBtn) ovTreeBtn.onclick = () => setTab("tree");
    const ovTreePwrBtn = document.getElementById("ovOpenTreePowerBtn");
    if (ovTreePwrBtn) ovTreePwrBtn.onclick = () => { setTab("tree"); setInspectorTab("power"); };
    const ovSwapBtn = document.getElementById("ovSwapEffBtn");
    if (ovSwapBtn) ovSwapBtn.onclick = () => swapEleArmamentToEfficiency(ovSwapBtn.dataset.tier || null);
    const ovMarkGemBtn = document.getElementById("ovMarkGemDoneBtn");
    if (ovMarkGemBtn) {
      ovMarkGemBtn.onclick = () => {
        state.checkedUpgrades[ovMarkGemBtn.dataset.upid] = true;
        saveState();
        renderAll();
        showToast("Marked gem upgrade done!");
      };
    }
    const ovSkillsBtn = document.getElementById("ovOpenSkillsBtn");
    if (ovSkillsBtn) ovSkillsBtn.onclick = () => setTab("skills");
    const ovGearBtn = document.getElementById("ovOpenGearBtn");
    if (ovGearBtn) ovGearBtn.onclick = () => setTab("gear");
    const ovSweepBtn = document.getElementById("ovStartSweepCardBtn");
    if (ovSweepBtn) ovSweepBtn.onclick = () => { const tb = document.getElementById("toggleScanModeBtn"); if (tb) tb.click(); };
    const ovScanSlotBtn = document.getElementById("ovScanMarketSlotBtn");
    if (ovScanSlotBtn) {
      ovScanSlotBtn.onclick = () => {
        const sl = ovScanSlotBtn.dataset.slot;
        state.advisorView = "market";
        if (sl) marketScanSlot = sl;
        saveState();
        setTab("gear");
        const mktSlotSel = document.getElementById("mktSlotSel");
        if (mktSlotSel && sl && Array.from(mktSlotSel.options).some(o => o.value === sl)) {
          mktSlotSel.value = sl;
        }
        const adv = document.getElementById("upgradeAdvisorCard");
        if (adv) adv.scrollIntoView({ behavior: "smooth", block: "start" });
      };
    }
    const ovScanAnyBtn = document.getElementById("ovScanMarketAnyBtn");
    if (ovScanAnyBtn) {
      ovScanAnyBtn.onclick = () => {
        state.advisorView = "market";
        saveState();
        setTab("gear");
      };
    }

    // 4. Active Campaign Strip (< Lv 65) OR Endgame Waystone & Boss Readiness (>= Lv 65)
    const allBonuses = ACTS.flatMap(a => a.items);
    const remainingBonuses = allBonuses.filter(i => !state.checked[i.id]).length;
    const bonusesInnerHtml = `
      <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;flex-wrap:wrap;margin-bottom:8px;">
        <div id="actFilterBar" class="act-filter-bar" style="display:flex;gap:4px;flex-wrap:wrap;"></div>
        <div style="display:flex;gap:4px;flex-wrap:wrap;align-items:center;">
          <button id="ovMarkZoneDoneBtn" type="button" class="btn btn-sm btn-green" title="Mark bonuses in your current zone done (F7)">F7 Zone Done</button>
          <button id="hideDoneToggle" type="button" class="btn btn-sm btn-ghost">${state.hideDone ? "Show Checked" : "Hide Checked"}</button>
          <button id="resetChecks" type="button" class="btn btn-sm btn-ghost">Reset</button>
        </div>
      </div>
      <div id="actsContainer" style="display:flex;flex-direction:column;gap:8px;max-height:285px;overflow-y:auto;padding-right:2px;"></div>
    `;

    if (effLvl < 65) {
      const zl = (state.currentZone || "").toLowerCase();
      const gps = overviewZoneOverrideKey
        ? ZONE_GPS.find(z => z.key === overviewZoneOverrideKey)
        : (isTownZone(zl) ? null : ZONE_GPS.find(z => zoneMatches(zl, z.key)));
      const rx = getClassAwareVendorRegex();
      campEl.innerHTML = `
        <div class="campaign-split">
          <div class="card">
            <div class="card-hdr">
              <div class="hdr-left">
                <span class="card-title">Active Zone GPS</span>
                <span class="pill pill-blue pill-xs">${escHtml(gps ? gps.name : (state.currentZone || "In Town / Waiting"))}</span>
              </div>
              <div class="hdr-actions">
                <button id="quickCopyRegexBtn" type="button" class="btn btn-sm btn-brass" title="${escHtml(rx.label)}">Copy Vendor Regex (F10)</button>
                <select id="gpsManualSelect" class="pob-cfg-select" aria-label="Jump to campaign zone" style="max-width:155px;">
                  <option value="">Jump to Zone…</option>
                  ${ZONE_GPS.map(z => `<option value="${escHtml(z.key)}" ${overviewZoneOverrideKey === z.key ? "selected" : ""}>${escHtml(z.name)}</option>`).join("")}
                </select>
              </div>
            </div>
            ${gps ? `
              <div style="display:flex;flex-direction:column;gap:7px;">
                <div class="subbox"><div style="font-weight:600;color:var(--blue);margin-bottom:2px;">Objective</div><div class="muted" style="font-size:12px;">${escHtml(gps.goal)}</div></div>
                <div class="subbox"><div style="font-weight:600;color:var(--text);margin-bottom:2px;">Next Exit</div><div class="muted" style="font-size:12px;">${escHtml(gps.next)}</div></div>
                <div class="subbox"><div style="font-weight:600;color:var(--red);margin-bottom:2px;">Boss: ${escHtml(gps.boss)}</div><div class="muted" style="font-size:12px;">${escHtml(gps.counter)}</div></div>
                ${(activeGuidePack && activeGuidePack.zoneTipOverrides && activeGuidePack.zoneTipOverrides[gps.key])
                  ? `<div class="subbox" style="border-color:var(--border-brass);"><div style="font-weight:600;color:var(--gold-bright);margin-bottom:2px;">Guide Tip</div><div class="muted" style="font-size:12px;">${formatSafeGuideText(activeGuidePack.zoneTipOverrides[gps.key])}</div></div>` : ""}
              </div>
            ` : `<div class="subbox muted" style="font-size:12px;">Enter any Act 1–6 combat zone (or choose one in <b>Jump to Zone…</b> above) to see its objective, exit direction, and boss tip.</div>`}
          </div>

          <div class="card">
            <div class="card-hdr">
              <div class="hdr-left">
                <span class="card-title">Permanent Act Bonuses</span>
                <span id="overallProgress" class="pill pill-green pill-xs num">0/${allBonuses.length}</span>
                <span id="autoBonusCount" class="pill pill-blue pill-xs num" style="display:none;">0 Auto</span>
              </div>
              <span class="dim" style="font-size:11px;">Auto-tracks via Client.txt</span>
            </div>
            ${bonusesInnerHtml}
          </div>
        </div>
      `;
      const qBtn = document.getElementById("quickCopyRegexBtn");
      if (qBtn) qBtn.onclick = () => copyText(rx.str, `Copied ${rx.label}!`);
      const gpsSel = document.getElementById("gpsManualSelect");
      if (gpsSel) {
        gpsSel.onchange = () => {
          overviewZoneOverrideKey = gpsSel.value || null;
          renderOverview();
        };
      }
    } else {
      const hitTarget = effLvl >= 85 ? 5000 : 3000;
      const hitVal = m ? Math.round(m.worstMaxHit || 0) : 0;
      const hitOk = hasLoadedCharData && hitVal >= hitTarget;
      const msVal = m ? Math.round(m.moveSpeedPct || 0) : (sum.moveSpeed || 0);
      const msOk = hasLoadedCharData && msVal >= 20;
      const wsProf = waystoneMod.getProfile();
      const wsCompiled = wsProf && wsProf.waystoneRegex ? wsProf.waystoneRegex : null;
      const waystoneRx = (wsCompiled && wsCompiled.part1)
        ? wsCompiled.part1
        : NEUTRAL_WAYSTONE_FALLBACK_REGEX;
      const topBricks = wsProf && Array.isArray(wsProf.mods)
        ? wsProf.mods.filter(x => x.effectiveTier === "brick").slice(0, 3)
        : [];
      const wsOk = Boolean(wsCompiled && wsCompiled.part1);
      const endgameChecksPassed = [hitOk, msOk, wsOk].filter(Boolean).length;
      const roi = roiMod.getSessionData();
      const divRateTxt = liveDivinePrice ? `1 Div = ${Math.round(liveDivinePrice)} Ex` : "1 Div = — Ex";
      const roiStripTxt = roi
        ? `Session: ${roi.totalMaps || 0} Map${roi.totalMaps === 1 ? "" : "s"} · ${roi.netProfitEx >= 0 ? "+" : ""}${Number(roi.netProfitEx || 0).toFixed(0)} Ex (${Number(roi.netProfitDiv || 0).toFixed(1)} Div) · ${Number(roi.exPerHour || 0).toFixed(0)} Ex/hr`
        : "Session: 0 Maps · +0 Ex · 0 Ex/hr";

      campEl.innerHTML = `
        <div class="card">
          <div class="card-hdr">
            <div class="hdr-left">
              <span class="card-title">Endgame Waystone &amp; Boss Readiness</span>
              <span class="pill ${endgameChecksPassed >= 3 ? "pill-green" : "pill-amber"} pill-xs num">${endgameChecksPassed} / 3 Map Checks</span>
            </div>
            <div class="hdr-actions">
              <button id="ovCopyWaystoneRxBtn" type="button" class="btn btn-sm btn-brass" title="${escHtml(waystoneRx)}">Copy Safe Waystone Regex${wsCompiled ? ` (${wsCompiled.charCount}/${wsCompiled.budget})` : ""}</button>
              <button id="ovTuneWaystoneModsBtn" type="button" class="btn btn-sm btn-ghost">${ico("gear")} Tune Mods</button>
              <button id="ovCopyEndgameVendorBtn" type="button" class="btn btn-sm btn-ghost">Vendor Regex (F10)</button>
            </div>
          </div>
          ${topBricks.length ? `<div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;margin-bottom:9px;font-size:11px;">
            <span class="dim" style="font-weight:600;">Top PoB2 Lethal Mods:</span>
            ${topBricks.map(bm => `<span class="pill pill-red pill-xs" title="${escHtml(bm.reason)}">${ico("x")} ${escHtml(bm.label)}</span>`).join("")}
          </div>` : ""}
          <div class="endgame-readiness-grid">
            <div class="subbox" style="border-color:${hitOk ? "rgba(52, 211, 153, 0.36)" : "var(--border-brass)"};">
              <div style="font-weight:700;color:${hitOk ? "var(--sage)" : "var(--gold-bright)"};">${hitOk ? ico("check") : ico("warn")} Worst Max Hit</div>
              <div class="muted num" style="font-size:11.5px;margin-top:2px;">${m && hasLoadedCharData ? `${m.worstMaxHitType} ${fmtPobNum(hitVal)} (Target ${fmtPobNum(hitTarget)}+)` : "Load character to compute"}</div>
            </div>
            <div class="subbox" style="border-color:${msOk ? "rgba(52, 211, 153, 0.36)" : "var(--border-brass)"};">
              <div style="font-weight:700;color:${msOk ? "var(--sage)" : "var(--gold-bright)"};">${msOk ? ico("check") : ico("warn")} Movement Speed</div>
              <div class="muted num" style="font-size:11.5px;margin-top:2px;">${hasLoadedCharData ? `${msVal >= 0 ? `+${msVal}%` : `${msVal}%`} (Target: +20–35% Boots)` : "Load gear to compute"}</div>
            </div>
            <div class="subbox" style="border-color:${wsOk ? "rgba(52, 211, 153, 0.36)" : "var(--border-brass)"};">
              <div style="font-weight:700;color:${wsOk ? "var(--sage)" : "var(--gold-bright)"};">${wsOk ? ico("check") : ico("warn")} Waystone Danger Filter</div>
              <div class="muted num" style="font-size:11.5px;margin-top:2px;">${topBricks.length ? `${topBricks.length} lethal mod${topBricks.length === 1 ? "" : "s"} blocked (${wsCompiled ? `${wsCompiled.charCount}/${wsCompiled.budget}c` : "50c"})` : "Safe regex compiled"}</div>
            </div>
          </div>

          <!-- Compact 1-line Economy & Map ROI Strip -->
          <div class="roi-strip-inline mt-10">
            <div class="num" style="font-size:11.5px;color:var(--text-2);">
              <b style="color:var(--gold-bright);">${escHtml(divRateTxt)}</b>
              <span class="dim"> · </span>
              <span>${escHtml(roiStripTxt)}</span>
            </div>
            <div style="display:flex;gap:5px;align-items:center;">
              <button id="ovOpenEconRatesBtn" type="button" class="btn btn-sm btn-ghost">Rates</button>
              <button id="ovOpenRoiLedgerBtn" type="button" class="btn btn-sm btn-ghost">Ledger</button>
            </div>
          </div>
        </div>

        <details class="clean-details mt-12">
          <summary>
            <span style="display:inline-flex;align-items:center;gap:8px;flex-wrap:wrap;">
              <span>Act 1–6 Permanent Bonuses</span>
              <span id="overallProgress" class="pill ${remainingBonuses === 0 ? "pill-green" : "pill-amber"} pill-xs num">${allBonuses.length - remainingBonuses}/${allBonuses.length}</span>
              <span id="autoBonusCount" class="pill pill-blue pill-xs num" style="display:none;">0 Auto</span>
              ${remainingBonuses > 0 ? `<span class="dim" style="font-size:11px;">(${remainingBonuses} remaining!)</span>` : `<span class="dim" style="font-size:11px;">All complete</span>`}
            </span>
            <span class="summary-hint">Expand</span>
          </summary>
          <div class="mt-10">${bonusesInnerHtml}</div>
        </details>
      `;
      const wsRxBtn = document.getElementById("ovCopyWaystoneRxBtn");
      if (wsRxBtn) wsRxBtn.onclick = () => copyText(waystoneRx, "Copied Auto-PoB2 Safe Waystone Regex!");
      const tuneWsBtn = document.getElementById("ovTuneWaystoneModsBtn");
      if (tuneWsBtn) tuneWsBtn.onclick = () => {
        openToolsDrawer(true, "utilities");
        setTimeout(() => {
          const card = document.getElementById("waystoneRegexBuilderCard");
          if (card) card.scrollIntoView({ behavior: "smooth", block: "start" });
        }, 60);
      };
      const evBtn = document.getElementById("ovCopyEndgameVendorBtn");
      if (evBtn) evBtn.onclick = () => { const rx = getClassAwareVendorRegex(); copyText(rx.str, `Copied ${rx.label}!`); };
      const econBtn = document.getElementById("ovOpenEconRatesBtn");
      if (econBtn) econBtn.onclick = (ev) => { ev.stopPropagation(); openEconomyPopover(!economyMod.isOpen()); };
      const ledgerBtn = document.getElementById("ovOpenRoiLedgerBtn");
      if (ledgerBtn) ledgerBtn.onclick = () => {
        openToolsDrawer(true, "diag");
        setTimeout(() => {
          const card = document.getElementById("roiLedgerCard");
          if (card) card.scrollIntoView({ behavior: "smooth", block: "start" });
        }, 60);
      };
    }

    const markZoneBtn = document.getElementById("ovMarkZoneDoneBtn");
    if (markZoneBtn) {
      markZoneBtn.onclick = () => {
        const zl = (state.currentZone || "").toLowerCase();
        let marked = 0;
        for (const a2 of ACTS) for (const it of a2.items) {
          if (!state.checked[it.id] && (it.matchZones || []).some(mz => zoneMatches(zl, mz))) {
            state.checked[it.id] = true;
            marked++;
          }
        }
        if (marked > 0) {
          saveState(); renderAll(); syncHud();
          showToast(`Marked ${marked} bonus${marked === 1 ? "" : "es"} done in ${state.currentZone}!`);
        } else {
          showToast("No unchecked permanent bonus matches your current zone.");
        }
      };
    }

    renderActsAndTools();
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
    const gearCnt = Object.keys(getEffectiveGearMap()).length;
    const hasImp = !!(pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0);
    const hasChar = hasImp || gearCnt > 0 || pobSkillsCustomActive || (Array.isArray(state.freeformNodeIds) && state.freeformNodeIds.length > 0);

    const syncedLvl = Number((pobImportState && pobImportState.level) || (pobSheet && pobSheet.level) || 0);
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
    const skillCnt = Array.isArray(pobSkillsDraft) ? pobSkillsDraft.length : ((pobSheet && Array.isArray(pobSheet.skills)) ? pobSheet.skills.length : 0);
    const hasImp = !!(pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0);
    const passiveCnt = hasImp
      ? pobImportState.nodes.size
      : (hasActiveTreeGuide() ? getAllocatedCount() : (state.freeformNodeIds || []).length);
    const effLvl = Number((pobSheet && pobSheet.level) || (pobImportState && pobImportState.level) || state.level || 1);
    const hasChar = hasImp || gearCnt > 0 || skillCnt > 0 || passiveCnt > 0;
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
    lastTreeDirectiveSig = "";
    await refreshTreeAtlas(true);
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
        lastTreeDirectiveSig = "";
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
    toolsDrawerTab = tab === "diag" ? "diag" : "utilities";
    const ut = document.getElementById("toolsTabUtilities");
    const dg = document.getElementById("toolsTabDiag");
    if (ut) ut.style.display = toolsDrawerTab === "utilities" ? "flex" : "none";
    if (dg) dg.style.display = toolsDrawerTab === "diag" ? "flex" : "none";
    const tabsEl = document.getElementById("toolsDrawerTabs");
    if (tabsEl) {
      tabsEl.querySelectorAll("[data-tools-tab]").forEach(b => {
        const act = b.dataset.toolsTab === toolsDrawerTab;
        b.classList.toggle("active", act);
        b.setAttribute("aria-selected", String(act));
      });
    }
    if (toolsDrawerTab === "diag") {
      renderAppUpdaterCard();
      renderPobUpdaterCard();
      renderTelemetry(true);
      renderSplitsAndCoop();
      fetchRoiSession();
      renderDiagEconomyTicker();
      if (!updatersMod.getPobUpdateStatus()) fetchPobUpdateStatus(false);
    } else {
      renderDynamicClassRegex();
      updateCoopArchetypeUi();
      fetchWaystoneProfile();
      fetchChatMacros();
    }
  }

  function openToolsDrawer(open, tab = null) {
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
    lastTreeDirectiveSig = "";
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
    window.addEventListener("dragenter", (ev) => {
      if (!hasFiles(ev)) return;
      ev.preventDefault();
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
    const compactGear = {};
    for (const k of Object.keys(state.equippedGear || {})) {
      if (state.equippedGear[k]) compactGear[k] = compactItemForState(state.equippedGear[k]);
    }
    const allocSet = getAllocatedOrderSet();
    let allocatedNodeIds = [];
    let effectiveAllocCount = getAllocatedCount();
    if (pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0) {
      allocatedNodeIds = [...pobImportState.nodes];
      effectiveAllocCount = pobImportState.nodes.size;
    } else if (!hasActiveTreeGuide()) {
      allocatedNodeIds = [...(state.freeformNodeIds || [])];
      effectiveAllocCount = allocatedNodeIds.length;
    } else if (treeState.mainNodes && treeState.mainNodes.length) {
      const useKeys = isCustomGuidePackActive();
      for (const n of treeState.mainNodes) {
        if (n.build && !n.build.isAsc && n.build.weaponSet === 0 && allocSet.has(n.build.order)) {
          if (useKeys && n.key) allocatedNodeIds.push(String(n.key));
          else if (n.id) allocatedNodeIds.push(n.id);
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
      passiveHint: latestPassiveHint,
      stepPct: latestStepPct,
      stepLabel: latestStepLabel,
      allocatedCount: effectiveAllocCount,
      allocatedNodeIds,
      pobImportNodes: (pobImportDirty && pobImportState && pobImportState.nodes) ? [...pobImportState.nodes] : undefined,
      ascAllocatedCount: state.ascAllocatedCount || 0,
      charName: state.charName || "",
      areaLevel: state.currentAreaLevel,
      zoneDeaths: state.zoneDeaths || 0,
      checkedBonuses: Object.keys(state.checked || {}).filter(k => state.checked[k]),
      equippedXbow: compactItemForState(state.equippedGear.Weapon || state.equippedXbow),
      equippedGear: compactGear,
      baseStateRev: lastServerStateRev >= 0 ? lastServerStateRev : undefined,
      gearSummary: gSum,
      lastEvaluatedItem: compactItemForState(state.lastEvaluated)
    });
    if (bodyStr === lastHudPostBody) return;
    lastHudPostBody = bodyStr;
    pobImportDirty = false;
    apiFetch("/api/hud", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: bodyStr
    }).catch(() => {});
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
    const valid = ["overview", "tree", "skills", "gear"];
    const resolved = valid.includes(name) ? name : "overview";
    state.activeTab = resolved;
    saveState();
    document.querySelectorAll(".tab-btn").forEach(b => b.setAttribute("aria-selected", String(b.dataset.tab === resolved)));
    valid.forEach(t => {
      const el = document.getElementById(`tab-${t}`);
      if (el) el.classList.toggle("active", t === resolved);
    });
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
    if (resolved === "gear") { renderGear(); fetchPriceHistory(false); }
  }

  function mergeServerAutoBonuses(stObj) {
    if (!stObj || !Array.isArray(stObj.autoCheckedBonuses)) return false;
    let added = false;
    for (const bid of stObj.autoCheckedBonuses) {
      if (!bid) continue;
      autoCheckedSet.add(bid);
      if (!state.checked[bid]) {
        state.checked[bid] = true;
        added = true;
      }
    }
    return added;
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
          if (stRes.character.level > 1) state.level = stRes.character.level;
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
              else if (scanMode) autoEquipFromScan(raw);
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
              const actTs = Number(act.ts || 0);
              if (actTs > 0 && actTs <= lastCraftHandoffTs) continue;
              if (actTs > lastCraftHandoffTs) lastCraftHandoffTs = actTs;
              openCraftLabFromHandoff(act.rawText || act.raw || null, act.slotName || null);
            } else if (act.action === "mark_zone_done") {
              const zl = (state.currentZone || "").toLowerCase();
              for (const a2 of ACTS) for (const it of a2.items) {
                if (!state.checked[it.id] && (it.matchZones || []).some(mz => zoneMatches(zl, mz))) state.checked[it.id] = true;
              }
              saveState(); renderAll(); syncHud();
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
            if (skillsChanged && !pobSkillsDirty) {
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
                    hydrateEquippedGearFromServer(stObj, true);
                    if (stObj.pobCalc) pobSheet = stObj.pobCalc;
                    maybeApplyBackgroundPobImport(stObj);
                    maybeHydrateMirroredItem(stObj);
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
      const skSearchEl = document.getElementById("skillsSearchInput");
      if (skSearchEl && skSearchEl.value && state.activeTab === "skills") {
        skillsSearchQuery = "";
        skSearchEl.value = "";
        const skClr = document.getElementById("skillsSearchClear");
        const skKbd = document.getElementById("skillsSearchKbd");
        if (skClr) skClr.style.display = "none";
        if (skKbd) skKbd.style.display = "inline-block";
        renderPobSkillsManager(true);
        skSearchEl.blur();
        return;
      }
      if (searchInput && (searchInput.value || (searchResultsEl && searchResultsEl.style.display === "block") || treeState.searchHighlight)) {
        clearTreeSearch();
        searchInput.blur();
      }
      const bBan = document.getElementById("bossBanner");
      if (bBan && bBan.style.display === "block") {
        const bClose = document.getElementById("bossBannerClose");
        if (bClose) bClose.click();
      }
      return;
    }
    if (inEditable) return;

    if (e.key === "1") setTab("overview");
    else if (e.key === "2") setTab("tree");
    else if (e.key === "3") setTab("skills");
    else if (e.key === "4") setTab("gear");
    else if (e.key === "5" || e.key === ",") {
      e.preventDefault();
      openToolsDrawer(!toolsDrawerOpen);
    } else if (e.key === "/") {
      e.preventDefault();
      if (state.activeTab === "skills") {
        const skSearch = document.getElementById("skillsSearchInput");
        if (skSearch) { skSearch.focus(); skSearch.select(); }
      } else {
        if (state.activeTab !== "tree") setTab("tree");
        if (searchInput) {
          searchInput.focus();
          searchInput.select();
        }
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
  if (syncBrowseStartersBtn) syncBrowseStartersBtn.onclick = () => openStarterBrowser({ className: getActiveClassLabel() });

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

  // PoB2 Config Popover Toggle & Gear Inspector 3-Tab Switcher
  const pobCfgTogBtn = document.getElementById("pobConfigToggleBtn");
  if (pobCfgTogBtn) {
    pobCfgTogBtn.onclick = (ev) => {
      ev.stopPropagation();
      pobConfigOpen = !pobConfigOpen;
      if (pobConfigOpen && syncCenterOpen) openSyncCenter(false);
      renderPobConfigBar();
    };
  }
  const inspTabBar = document.getElementById("inspTabBar");
  if (inspTabBar) {
    inspTabBar.querySelectorAll("[data-insp-tab]").forEach(b => {
      b.onclick = () => {
        state.inspectorTab = b.dataset.inspTab;
        saveState();
        renderGear();
      };
    });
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

  const allocMinusBtn = document.getElementById("allocMinusBtn");
  if (allocMinusBtn) {
    allocMinusBtn.onclick = () => {
      if (treeState.mode === "asc") {
        state.ascAllocatedCount = Math.max(0, (state.ascAllocatedCount || 0) - 1);
      } else {
        const s = getAllocatedOrderSet();
        if (s.size > 0) {
          const arr = [...s].sort((a, b) => a - b);
          s.delete(arr[arr.length - 1]);
          setAllocatedOrderSet(s);
        }
      }
      saveState(); updateTreeDirective(); drawTree(); renderOverview(); renderGear(); syncHud(); schedulePobResync(220);
    };
  }
  const allocPlusBtn = document.getElementById("allocPlusBtn");
  if (allocPlusBtn) {
    allocPlusBtn.onclick = () => {
      if (treeState.mode === "asc") {
        state.ascAllocatedCount = Math.min(8, (state.ascAllocatedCount || 0) + 1);
      } else {
        const nxt = getNextUnallocatedOrders(1);
        if (nxt.length) {
          const s = getAllocatedOrderSet();
          s.add(nxt[0]);
          setAllocatedOrderSet(s);
        }
      }
      saveState(); updateTreeDirective(); drawTree(); renderOverview(); renderGear(); syncHud(); schedulePobResync(220);
    };
  }
  const allocResetBtn = document.getElementById("allocResetBtn");
  if (allocResetBtn) {
    allocResetBtn.onclick = (e) => {
      confirmTwice(e.currentTarget, "Reset", () => {
        if (treeState.mode === "asc") state.ascAllocatedCount = 0;
        else setAllocatedOrderSet(new Set());
        saveState(); focusNextPassiveNode(true); renderOverview(); renderGear(); syncHud(); schedulePobResync(220);
        showToast(treeState.mode === "asc" ? "Ascendancy reset to 0" : "Spent points reset to 0");
      });
    };
  }
  const syncTreeBtn = document.getElementById("syncTreeToLvlBtn");
  if (syncTreeBtn) syncTreeBtn.onclick = (e) => syncTreeToLevel(e.currentTarget);

  // Decoupled Sidebar Inspector Tabs (Route / Target | Optimize) + Opt-In Canvas Tree Heatmap toggle!
  const toggleNpBtn = document.getElementById("toggleNodePowerBtn");
  function setTreeHeatmapOn(on) {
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
  if (toggleNpBtn) {
    toggleNpBtn.onclick = () => {
      const next = !treeState.showNodePower;
      setTreeHeatmapOn(next);
      if (next) {
        showToast("Tree Heatmap ON — highlights best next passives (DPS/pt) on the tree.");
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
              if (r.state.character.level > 1) state.level = r.state.character.level;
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

  const viewMainBtn = document.getElementById("viewMainBtn");
  const viewAscBtn = document.getElementById("viewAscBtn");
  if (viewMainBtn) {
    viewMainBtn.onclick = () => {
      treeState.mode = "main"; treeState.focusedStepIdx = null;
      viewMainBtn.classList.add("active");
      if (viewAscBtn) viewAscBtn.classList.remove("active");
      syncTreeAscSelectUi();
      focusNextPassiveNode(true); updateTreeDirective(); drawTree();
    };
  }
  if (viewAscBtn) {
    viewAscBtn.onclick = () => {
      treeState.mode = "asc"; treeState.focusedStepIdx = null;
      viewAscBtn.classList.add("active");
      if (viewMainBtn) viewMainBtn.classList.remove("active");
      syncTreeAscSelectUi();
      fitNodesInView(getActiveTreeNodes(), 100, true); updateTreeDirective(); drawTree();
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
  if (focusNextBtn) focusNextBtn.onclick = () => { focusNextPassiveNode(true); drawTree(); };
  const fitBuildBtn = document.getElementById("fitBuildBtn");
  if (fitBuildBtn) fitBuildBtn.onclick = () => fitBuildNodes(true);
  const zoomInBtn = document.getElementById("zoomInBtn");
  if (zoomInBtn) zoomInBtn.onclick = () => { setCameraTarget(treeState.camX, treeState.camY, Math.min(0.85, treeState.zoom * 1.28), true); };
  const zoomOutBtn = document.getElementById("zoomOutBtn");
  if (zoomOutBtn) zoomOutBtn.onclick = () => { setCameraTarget(treeState.camX, treeState.camY, Math.max(0.05, treeState.zoom * 0.78), true); };

  // Wire Tab 3 G-Menu Search Bar
  const skSearchInp = document.getElementById("skillsSearchInput");
  const skSearchClr = document.getElementById("skillsSearchClear");
  const skSearchKbd = document.getElementById("skillsSearchKbd");
  if (skSearchInp) {
    const syncSkSearchUi = () => {
      skillsSearchQuery = skSearchInp.value.trim();
      const hasVal = skillsSearchQuery.length > 0;
      if (skSearchClr) skSearchClr.style.display = hasVal ? "inline-block" : "none";
      if (skSearchKbd) skSearchKbd.style.display = hasVal ? "none" : "inline-block";
      renderPobSkillsManager(true);
    };
    skSearchInp.addEventListener("input", syncSkSearchUi);
    if (skSearchClr) {
      skSearchClr.onclick = () => {
        skSearchInp.value = "";
        syncSkSearchUi();
        skSearchInp.focus();
      };
    }
  }

  const upFilterGrp = document.getElementById("upgradeFilterGroup");
  if (upFilterGrp) {
    upFilterGrp.querySelectorAll("[data-upfilter]").forEach(b => {
      b.onclick = () => {
        state.upgradeFilter = b.dataset.upfilter;
        saveState();
        renderLevelUpgradeRoadmap();
      };
    });
  }
  const tickPastUpBtn = document.getElementById("tickPastUpgradesBtn");
  if (tickPastUpBtn) {
    tickPastUpBtn.onclick = () => {
      const lvl = state.level || 1;
      for (const tier of LEVEL_UPGRADE_ROADMAP) {
        if (tier.maxLvl < lvl) {
          for (const it of tier.items) state.checkedUpgrades[it.id] = true;
        }
      }
      saveState();
      renderLevelUpgradeRoadmap();
      renderOverview();
      showToast("Marked earlier level upgrades done!");
    };
  }

  const toggleScanBtn = document.getElementById("toggleScanModeBtn");
  if (toggleScanBtn) {
    toggleScanBtn.onclick = () => {
      setScanModeState(!scanMode);
      if (isLocalBridge) {
        apiFetch("/api/action", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ action: "toggle_scan_mode", value: scanMode })
        }).catch(() => {});
      }
      showToast(scanMode
        ? "Scan Mode ON — hover equipped gear or carved gems in PoE 2 & press Ctrl+C (F6 done)"
        : "Scan Mode OFF — back to Upgrade Compare Mode");
    };
  }
  const importRecentBtn = document.getElementById("importRecentGearBtn");
  if (importRecentBtn) {
    importRecentBtn.onclick = async () => {
      if (isLocalBridge) {
        try { liveServerState = await (await apiFetch("/api/state", { cache: "no-store" })).json(); } catch (_) {}
      }
      importRecentLoadout(false);
    };
  }

  const bisStripEl = document.getElementById("bisAnointStrip");
  if (bisStripEl) {
    const openAnointRanker = () => {
      state.advisorView = "augments";
      saveState();
      setTab("gear");
      const adv = document.getElementById("upgradeAdvisorCard");
      if (adv) adv.scrollIntoView({ behavior: "smooth", block: "start" });
    };
    bisStripEl.onclick = openAnointRanker;
    bisStripEl.onkeydown = (ev) => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); openAnointRanker(); } };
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
  const treeExportPobBtn = document.getElementById("treeExportPobBtn");
  if (treeExportPobBtn) treeExportPobBtn.onclick = (e) => exportCurrentBuildToPob(e.currentTarget);

  const clearAllGearBtn = document.getElementById("clearAllGearBtn");
  if (clearAllGearBtn) {
    clearAllGearBtn.onclick = (e) => {
      confirmTwice(e.currentTarget, "Clear", () => {
        state.equippedGear = {};
        state.equippedXbow = null;
        state.lastEvaluated = null;
        selectedPaperdollSlot = null;
        saveState(); renderGear(); renderOverview(); renderSyncCenter(); syncHud(); schedulePobResync(180);
        showToast(Object.keys(pobImportedGear).length ? "Cleared scanned overrides (PoB2 imported gear kept)" : "Cleared all equipped gear slots");
      });
    };
  }
  const evalManualBtn = document.getElementById("evalManualBtn");
  if (evalManualBtn) {
    evalManualBtn.onclick = () => {
      const el = document.getElementById("manualItemPaste");
      const t = el ? el.value.trim() : "";
      if (!t.includes("Item Class:")) { showToast("Paste PoE 2 Ctrl+C item text"); return; }
      evaluateItem(t, true);
    };
  }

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
            await apiFetch("/api/pob-target", {
              method: "POST",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({ clear: true })
            });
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

  // Cross-Window Handoff from popup.html ("Full Craft Lab ↗") — handles both Wave 3C's localStorage keys + postMessage + URL!
  let lastCraftHandoffTs = 0;
  async function openCraftLabFromHandoff(rawText = null, slotName = null) {
    if (rawText && typeof rawText === "string" && rawText.trim()) {
      const parsed = parsePoE2Item(rawText);
      if (parsed) {
        if (slotName) parsed._equippedSlotKey = UI_SLOT_FROM_POB[slotName] || slotName;
        state.lastEvaluated = parsed;
        selectedPaperdollSlot = null;
        craftLabMod.resetCache(true);
      }
    } else if (isLocalBridge) {
      try {
        const stObj = await (await apiFetch("/api/state", { cache: "no-store" })).json();
        if (stObj && stObj.lastEvaluatedItem && stObj.lastEvaluatedItem.raw) {
          const parsed = parsePoE2Item(stObj.lastEvaluatedItem.raw);
          if (parsed) {
            state.lastEvaluated = parsed;
            selectedPaperdollSlot = null;
            craftLabMod.resetCache(false);
          }
        }
      } catch (_) {}
    }
    state.inspectorTab = "craft";
    saveState();
    setTab("gear");
    renderGear();
    ensureCraftAnalysis(true);
  }
  function readPendingCraftPayload() {
    try {
      const rawPay = localStorage.getItem("omen_open_craft_lab_payload");
      if (!rawPay) return null;
      const payload = JSON.parse(rawPay);
      return (payload && typeof payload === "object") ? payload : null;
    } catch (_) {
      return null;
    }
  }
  function checkPendingPopupCraftHandoff() {
    const payload = readPendingCraftPayload();
    if (!payload) return false;
    const ts = Number(payload.ts || 0);
    if (ts > lastCraftHandoffTs && (Date.now() - ts) < 15000) {
      lastCraftHandoffTs = ts;
      openCraftLabFromHandoff(payload.rawText || null, payload.slotName || null);
      return true;
    }
    return false;
  }
  window.addEventListener("storage", (ev) => {
    if (ev.key === "omen_open_craft_lab_payload" && ev.newValue) {
      checkPendingPopupCraftHandoff();
    } else if (ev.key === "omen_open_craft_lab" && ev.newValue) {
      const sigTs = Number(ev.newValue);
      if (Number.isFinite(sigTs) && sigTs > 0 && sigTs <= lastCraftHandoffTs) return;
      setTimeout(() => {
        if (Number.isFinite(sigTs) && sigTs > 0 && sigTs <= lastCraftHandoffTs) return;
        if (checkPendingPopupCraftHandoff()) return;
        const existingPay = readPendingCraftPayload();
        const existingTs = Number((existingPay && existingPay.ts) || 0);
        if (existingTs > 0 && existingTs <= lastCraftHandoffTs) return;
        try {
          const p = JSON.parse(ev.newValue);
          if (p && typeof p === "object") {
            const pTs = Number(p.ts || 0);
            if (pTs > 0 && pTs <= lastCraftHandoffTs) return;
            if (pTs > lastCraftHandoffTs) lastCraftHandoffTs = pTs;
            openCraftLabFromHandoff(p.rawText || null, p.slotName || null);
            return;
          }
        } catch (_) {}
        if (Number.isFinite(sigTs) && sigTs > lastCraftHandoffTs) lastCraftHandoffTs = sigTs;
        openCraftLabFromHandoff(null, null);
      }, 35);
    }
  });
  window.addEventListener("focus", () => { checkPendingPopupCraftHandoff(); });
  window.addEventListener("message", (ev) => {
    if (ev.data && ev.data.type === "omen_open_craft_lab") {
      openCraftLabFromHandoff(ev.data.rawText || null, ev.data.slotName || null);
    }
  });
  window.addEventListener("hashchange", () => {
    if (/craftlab/i.test(window.location.hash || "")) openCraftLabFromHandoff(null, null);
  });

  // Keep Passive Tree canvas sized & centered whenever window appears or resizes
  if (typeof ResizeObserver !== "undefined" && treeWrap) {
    new ResizeObserver(() => {
      const r = treeWrap.getBoundingClientRect();
      if (r.width > 40 && r.height > 40) {
        resizeTreeCanvas();
        if (liveTreeData && !treeState.initializedCamera) {
          focusNextPassiveNode(false);
        } else {
          drawTree();
        }
      }
    }).observe(treeWrap);
  }

  // Enable global drag-and-drop (.xml, poe_api_response.json, .build), custom Obsidian & Gold titlebar, PoE 2 art manifests & Recent Price Checks
  initCustomTitlebar();
  loadPoe2ArtManifests();
  const rpDetailsEl = document.getElementById("recentPriceChecksDetails");
  if (rpDetailsEl) {
    rpDetailsEl.addEventListener("toggle", () => {
      if (rpDetailsEl.open) fetchPriceHistory(true);
    });
  }
  setupGlobalDragAndDrop();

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
    setTab(["overview", "tree", "skills", "gear"].includes(initialTab) ? initialTab : "overview");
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
